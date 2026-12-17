use std::collections::HashMap;

use crate::dedup;
use crate::discord::DiscordClient;
use crate::enricher::Enricher;
use crate::error::EngineResult;
use crate::fetcher::{decode_text, HttpClient};
use crate::logs::redact_secrets;
use crate::parser::{self, Article};
use crate::renderer::{self, RenderContext, Template};
use crate::scorer::{self, Importance, ScoredArticle, ThemeProfile};
use crate::store::{ChannelRow, FeedRow, Store, WatchPreferences};
use crate::text::{contains_phrase, normalize_title};
use crate::timeutil::now_rfc3339;

#[derive(Debug, Clone)]
pub struct CycleOptions {
    /// Send backfill articles on a feed's first successful fetch.
    pub send_backfill: bool,
    /// Build payloads but send nothing; collects them in the report.
    pub dry_run: bool,
    /// Global default max article age (hours) when a channel doesn't override.
    pub max_article_age_hours: f64,
    /// Title-similarity dedup window (hours).
    pub dedup_window_hours: i64,
    /// Retention purge in days (0 = disabled).
    pub retention_days: i64,
    /// Optional AI digest (Ollama, GitHub Models, OpenAI-compatible).
    /// `None` or unreachable -> extractive digests; the cycle never breaks
    /// on an AI failure.
    pub ollama: Option<crate::ollama::OllamaConfig>,
    /// Preview: nothing is written (no seen URL, no feed state, no purge,
    /// no feedback import). The UI preview must not consume articles.
    pub preview: bool,
    /// Look up CISA KEV and FIRST EPSS for CVEs (network). Off in tests.
    pub threat_intel: bool,
}

impl Default for CycleOptions {
    fn default() -> Self {
        Self {
            send_backfill: false,
            dry_run: false,
            max_article_age_hours: 48.0,
            dedup_window_hours: 168,
            retention_days: 90,
            ollama: None,
            preview: false,
            threat_intel: false,
        }
    }
}

#[derive(Debug, Default, serde::Serialize)]
pub struct CycleReport {
    pub feeds_fetched: usize,
    pub feeds_not_modified: usize,
    pub feeds_failed: Vec<(String, String)>,
    pub articles_seen: usize,
    pub articles_duplicate_url: usize,
    pub articles_duplicate_title: usize,
    /// Catalog articles the local LLM judged off-theme (RELEVANT: non).
    pub articles_filtered_irrelevant: usize,
    /// Feed-marked paid placements ("Sponsored:", "Promoted"…) — seen for
    /// dedup, never delivered.
    pub articles_sponsored: usize,
    /// Podcasts, webinars, newsletters: no news in the post itself.
    pub articles_low_value: usize,
    /// No AI and no usable excerpt: nothing to summarise.
    pub articles_no_summary: usize,
    /// Stories already posted: the original message got a new source
    /// instead of a second post.
    pub stories_merged_into_sent: usize,
    pub sent: Vec<SentRecord>,
    pub skipped_already_delivered: usize,
    pub dry_run_payloads: Vec<serde_json::Value>,
    pub interrupted_deliveries: usize,
    pub purged_deliveries: usize,
    pub purged_seen: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SentRecord {
    pub channel_id: String,
    pub channel_name: String,
    pub title: String,
    pub url: String,
    pub message_id: Option<String>,
    pub score: f64,
    pub importance: String,
}

struct Candidate {
    feed: FeedRow,
    article: Article,
    canonical_url: String,
    url_hash: String,
    source_count: usize,
    source_ids: Vec<String>,
    related_sources: Vec<String>,
    keys: dedup::StoryKeys,
}

/// Run one watch cycle: fetch eligible feeds, dedup, score, render, deliver.
/// A failing feed never interrupts the others. `progress` receives coarse
/// stage updates (`fetch i/n`, `analyse`, `envoi`, `digest`, `termine`) so
/// UIs can show the cycle is alive during long runs.
pub fn run_cycle(
    store: &Store,
    http: &HttpClient,
    discord: Option<&DiscordClient>,
    opts: &CycleOptions,
    progress: Option<&dyn Fn(&str)>,
) -> CycleReport {
    let emit = |msg: &str| {
        if let Some(p) = progress {
            p(msg);
        }
    };
    let mut report = CycleReport {
        interrupted_deliveries: if opts.preview {
            0
        } else {
            store.mark_interrupted_deliveries().unwrap_or(0)
        },
        ..Default::default()
    };
    if opts.retention_days > 0 && !opts.preview {
        if let Ok((d, s)) = store.purge_older_than(opts.retention_days) {
            report.purged_deliveries = d;
            report.purged_seen = s;
        }
    }

    let feeds = match store.eligible_feeds() {
        Ok(f) => f,
        Err(e) => {
            report
                .feeds_failed
                .push(("store".into(), redact_secrets(&e.to_string())));
            return report;
        }
    };
    let active_theme_ids: std::collections::HashSet<String> = store
        .active_theme_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let channels: Vec<_> = store
        .channels(true)
        .unwrap_or_default()
        .into_iter()
        .filter(|channel| match channel.theme_id.as_deref() {
            None => true,
            Some(theme_id) => active_theme_ids.contains(theme_id),
        })
        .collect();
    let themes = store.themes().unwrap_or_default();
    let theme_profiles: HashMap<String, ThemeProfile> = themes
        .iter()
        .map(|t| {
            (
                t.id.clone(),
                ThemeProfile {
                    id: t.id.clone(),
                    keywords: t.keywords.clone(),
                    critical_keywords: t.critical_keywords.clone(),
                },
            )
        })
        .collect();
    let theme_rows: HashMap<String, crate::store::ThemeRow> =
        themes.into_iter().map(|t| (t.id.clone(), t)).collect();
    if let Some(dc) = discord.filter(|d| !opts.preview && !d.is_webhook()) {
        let n = crate::feedback::collect(store, dc, &channels);
        if n > 0 {
            emit(&format!("feedback Discord : {n} retours intégrés"));
        }
        if let Some(guild_id) = channels.first().map(|c| c.guild_id.as_str()) {
            let q = crate::feedback::collect_queue(store, dc, guild_id);
            if q > 0 {
                emit(&format!("feedback boutons : {q} retours intégrés"));
            }
        }
    }
    let feedback_notes = store.recent_feedback_notes(12).unwrap_or_default();
    let feedback_deltas = store.theme_feedback_deltas().unwrap_or_default();
    let interest_answers = store.interest_answers_by_theme().unwrap_or_default();
    let watch_preferences = store.watch_preferences().unwrap_or_default();

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut enricher = Enricher::new(http);

    let feed_total = feeds.len();
    for (feed_idx, feed) in feeds.iter().enumerate() {
        if (feed_idx + 1) % 5 == 0 || feed_idx + 1 == feed_total {
            emit(&format!("fetch {}/{}", feed_idx + 1, feed_total));
        }
        match fetch_and_parse(feed, http) {
            Ok(FetchOutcome::NotModified) => {
                if !opts.preview {
                    let _ = store.mark_feed_success(&feed.id, None, None, true);
                }
                report.feeds_not_modified += 1;
            }
            Ok(FetchOutcome::Articles {
                articles,
                etag,
                last_modified,
            }) => {
                let first_fetch = feed.last_fetched_at.is_none();
                let mut feed_articles = 0usize;
                for article in articles {
                    feed_articles += 1;
                    process_article(
                        store,
                        feed,
                        article,
                        first_fetch,
                        opts,
                        &mut candidates,
                        &mut report,
                    );
                }
                if !opts.preview {
                    let _ = store.mark_feed_success(
                        &feed.id,
                        etag.as_deref(),
                        last_modified.as_deref(),
                        false,
                    );
                }
                report.feeds_fetched += 1;
                tracing::debug!(feed = %feed.id, articles = feed_articles, "feed cycle done");
            }
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                if !opts.preview {
                    let _ = store.mark_feed_failure(&feed.id, &msg);
                }
                report.feeds_failed.push((feed.id.clone(), msg));
                tracing::warn!(feed = %feed.id, error = %redact_secrets(&e.to_string()), "feed failed");
            }
        }
    }

    // Too old for every channel: never sent, so not worth comparing (the
    // grouping below is quadratic).
    let max_age = channels
        .iter()
        .map(|c| c.max_article_age_hours)
        .fold(opts.max_article_age_hours, f64::max);
    candidates.retain(|c| !scorer::exceeds_max_age(&c.article, max_age));

    // Fold articles about the same story (across feeds) into one candidate.
    // The best source becomes the representative (most trusted feed, then
    // the richest excerpt); the others only count as corroboration.
    let mut clustered: Vec<Candidate> = Vec::new();
    for candidate in candidates {
        // Never within one feed: "CISA Adds One Known Exploited Vulnerability
        // to Catalog" comes back with a new CVE each time.
        let Some(existing) = clustered.iter_mut().find(|item| {
            !item.source_ids.contains(&candidate.feed.id)
                && dedup::same_story_keys(
                    &candidate.article.title,
                    &candidate.keys,
                    &item.article.title,
                    &item.keys,
                )
        }) else {
            clustered.push(candidate);
            continue;
        };
        report.articles_duplicate_title += 1;
        existing.source_count += 1;
        existing.source_ids.push(candidate.feed.id.clone());
        existing.keys.absorb(&candidate.keys);
        let mut other = candidate;
        if representative_rank(&other) > representative_rank(existing) {
            std::mem::swap(&mut existing.feed, &mut other.feed);
            std::mem::swap(&mut existing.article, &mut other.article);
            std::mem::swap(&mut existing.canonical_url, &mut other.canonical_url);
            std::mem::swap(&mut existing.url_hash, &mut other.url_hash);
        }
        // `other` now holds the non-representative source.
        existing
            .related_sources
            .retain(|n| *n != existing.feed.name);
        if other.feed.name != existing.feed.name
            && !existing.related_sources.contains(&other.feed.name)
        {
            existing.related_sources.push(other.feed.name);
        }
    }
    // A story already sent in an earlier cycle (another outlet, new wording)
    // is not posted again: the original message gains an "Aussi couvert par"
    // entry instead.
    let mut sent_stories = store
        .recent_sent_stories(&window_start(opts.dedup_window_hours), 500)
        .unwrap_or_default();
    let sent_keys: Vec<dedup::StoryKeys> = sent_stories
        .iter()
        .map(|s| {
            if s.story_keys.is_empty() {
                dedup::StoryKeys::from_article(&s.title, None)
            } else {
                dedup::StoryKeys::from_vec(&s.story_keys)
            }
        })
        .collect();
    let mut kept = Vec::with_capacity(clustered.len());
    for c in clustered {
        let matches: Vec<usize> = sent_stories
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                !c.source_ids.contains(&s.feed_id)
                    && dedup::same_story_keys(&c.article.title, &c.keys, &s.title, &sent_keys[*i])
            })
            .map(|(i, _)| i)
            .collect();
        if matches.is_empty() {
            kept.push(c);
            continue;
        }
        report.articles_duplicate_title += 1;
        report.stories_merged_into_sent += 1;
        if opts.dry_run || opts.preview {
            continue;
        }
        let Some(dc) = discord else { continue };
        let mut names: Vec<String> = vec![c.feed.name.clone()];
        names.extend(c.related_sources.iter().cloned());
        for i in matches {
            let story = &mut sent_stories[i];
            let mut related = story.related_sources.clone();
            let before = related.len();
            for n in &names {
                if !related.contains(n) {
                    related.push(n.clone());
                }
            }
            if related.len() == before {
                continue;
            }
            let (Some(message_id), Some(payload)) =
                (story.message_id.as_deref(), story.payload_json.as_ref())
            else {
                continue;
            };
            let updated = renderer::payload_with_related(payload, &related);
            match dc.edit_channel_message(&story.channel_id, message_id, &updated) {
                Ok(()) => {
                    let _ = store.delivery_update_related(story.delivery_id, &updated, &related);
                    story.related_sources = related;
                    story.payload_json = Some(updated);
                }
                Err(e) => {
                    tracing::info!(error = %redact_secrets(&e.to_string()), "could not add source to sent message");
                }
            }
        }
    }
    let candidates = kept;
    emit("analyse");

    // ---- delivery phase ----
    // Local LLM digest client (optional). One availability probe per cycle;
    // every per-article failure falls back to the extractive digest.
    let ollama =
        opts.ollama
            .as_ref()
            .and_then(|c| match crate::ollama::OllamaClient::new(c.clone()) {
                Ok(client) => {
                    if client.is_available() {
                        Some(client)
                    } else {
                        tracing::info!(
                            "AI provider not configured or unreachable: extractive digests only"
                        );
                        None
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "AI client init failed: extractive digests only");
                    None
                }
            });
    // One digest per (article, theme): the same story on two channels must
    // not cost two model calls.
    let mut digest_cache: HashMap<(String, String), crate::ollama::ArticleDigest> = HashMap::new();
    let mut digest_for = |article: &Article,
                          url_hash: &str,
                          feed_name: &str,
                          theme: Option<crate::ollama::ThemeContext>,
                          facts: &str|
     -> crate::ollama::ArticleDigest {
        let key = (
            url_hash.to_string(),
            theme
                .as_ref()
                .map(|t| t.name.to_string())
                .unwrap_or_default(),
        );
        if let Some(d) = digest_cache.get(&key) {
            return d.clone();
        }
        let d = match &ollama {
            Some(client) => client.digest_article_for(
                article,
                feed_name,
                &watch_preferences,
                theme,
                &feedback_notes,
                facts,
            ),
            None => crate::ollama::extractive_digest(article, feed_name),
        };
        digest_cache.insert(key, d.clone());
        d
    };

    // Verified CVE facts, once per story.
    let mut intel = crate::intel::IntelCache::new(if opts.threat_intel && !opts.preview {
        Some(http)
    } else {
        None
    });
    let facts_by_hash: HashMap<String, crate::intel::ThreatFacts> = candidates
        .iter()
        .filter(|c| !c.keys.cves.is_empty())
        .map(|c| {
            let text = format!(
                "{} {}",
                c.article.title,
                c.article.summary.as_deref().unwrap_or("")
            );
            (c.url_hash.clone(), intel.facts_for(&c.keys.cves, &text))
        })
        .collect();

    let realtime_total = channels.iter().filter(|c| c.mode == "realtime").count();
    let mut realtime_idx = 0usize;
    let mut sent_url_this_cycle: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    for channel in &channels {
        if channel.mode != "realtime" {
            continue; // daily/weekly digests handled below
        }
        realtime_idx += 1;
        emit(&format!("envoi {realtime_idx}/{realtime_total}"));
        // A channel without theme (webhook mode, cross-theme channel) is
        // scored against the article's own active theme, so the keyword gate
        // still applies instead of letting every post through.
        let profile_for = |c: &Candidate| {
            channel
                .theme_id
                .as_deref()
                .or_else(|| {
                    c.feed
                        .themes
                        .iter()
                        .find(|t| active_theme_ids.contains(*t))
                        .map(String::as_str)
                })
                .and_then(|id| theme_profiles.get(id))
        };
        let theme_row = channel
            .theme_id
            .as_deref()
            .and_then(|id| theme_rows.get(id));

        let mut scored: Vec<(&Candidate, ScoredArticle)> = candidates
            .iter()
            .filter(|c| feed_matches_channel(&c.feed, channel, &active_theme_ids))
            .map(|c| {
                let mut s = scorer::score_article(&c.article, &c.feed, profile_for(c));
                if let Some(f) = facts_by_hash.get(&c.url_hash) {
                    scorer::apply_threat_facts(&mut s, f);
                }
                if let Some(preference) = theme_row.and_then(|theme| theme.preference.as_deref()) {
                    match preference {
                        "like" => {
                            s.score = (s.score + 0.06).min(1.0);
                            s.reasons.push("thème apprécié par vous".into());
                        }
                        "pass" if s.importance != Importance::Critical => {
                            s.score = (s.score - 0.12).max(0.0);
                            s.reasons.push("thème moins prioritaire pour vous".into());
                        }
                        _ => {}
                    }
                }
                if let Some(theme_id) = channel.theme_id.as_deref() {
                    if let Some(delta) = feedback_deltas.get(theme_id) {
                        s.score = (s.score + delta).clamp(0.0, 1.0);
                        if delta.abs() >= 0.01 {
                            s.reasons.push("ajusté selon vos retours précédents".into());
                        }
                    }
                    if s.importance != Importance::Critical {
                        if let Some(answers) = interest_answers.get(theme_id) {
                            let searchable = normalize_title(&format!(
                                "{} {}",
                                c.article.title,
                                c.article.summary.as_deref().unwrap_or("")
                            ));
                            let interest_delta: f64 = answers
                                .iter()
                                .filter(|answer| {
                                    answer.keywords.iter().any(|keyword| {
                                        let keyword = normalize_title(keyword);
                                        contains_phrase(&searchable, &keyword)
                                    })
                                })
                                .map(|answer| (answer.rating as f64 - 1.5) * 0.035)
                                .sum::<f64>()
                                .clamp(-0.14, 0.14);
                            if interest_delta.abs() >= 0.01 {
                                s.score = (s.score + interest_delta).clamp(0.0, 1.0);
                                s.reasons.push("ajusté selon vos sujets préférés".into());
                            }
                        }
                    }
                }
                if s.importance != Importance::Critical {
                    let delta = watch_preference_delta(&c.article, &watch_preferences);
                    if delta.abs() >= 0.01 {
                        s.score = (s.score + delta).clamp(0.0, 1.0);
                        s.priority_score = (s.priority_score + delta).clamp(0.0, 1.0);
                        s.reasons
                            .push("ajusté selon vos préférences de veille".into());
                    }
                }
                (c, s)
            })
            .filter(|(c, s)| {
                // Feeds the user imported themselves (OPML → `import-` ids)
                // bypass the relevance gate: they asked for them explicitly,
                // so we deliver and format — never silently drop their picks.
                if c.feed.id.starts_with("import-") {
                    return true;
                }
                let volume_adjustment = match watch_preferences.volume.as_str() {
                    "essential" => 0.12,
                    "complete" => -0.08,
                    _ => 0.0,
                };
                // Catalog feeds on a themed channel must land on at least one
                // curated keyword: trust+freshness alone floor around 0.7 for
                // trust-3 sources, which let off-topic posts (e.g. a squid
                // column on a security blog) slip through the score gate.
                // A keyword only in the excerpt is weak (a Datasette post that
                // mentions GPT once is not AI news): ask for a title hit or
                // at least two distinct keywords.
                let keyword_gate = !s.themed || s.title_keyword_hits > 0 || s.keyword_hits >= 2;
                s.importance == Importance::Critical
                    || (keyword_gate
                        && s.score >= (channel.min_score + volume_adjustment).clamp(0.0, 1.0))
            })
            .filter(|(c, _)| !scorer::exceeds_max_age(&c.article, channel.max_article_age_hours))
            .collect();

        for (candidate, score) in &mut scored {
            let corroboration = (candidate.source_count.saturating_sub(1).min(3) as f64) * 0.04;
            score.priority_score = (score.priority_score + corroboration).min(1.0);
            if candidate.source_count > 1 {
                score.reasons.push(format!(
                    "confirmé par {} flux indépendants",
                    candidate.source_count
                ));
            }
        }
        scored.sort_by(|a, b| b.1.priority_score.total_cmp(&a.1.priority_score));
        scored.truncate(channel.max_articles_per_cycle.max(0) as usize);

        for (cand, mut scored_article) in scored {
            if sent_url_this_cycle.contains(&cand.url_hash) {
                continue;
            }
            let facts = facts_by_hash.get(&cand.url_hash);
            let exploited = facts.is_some_and(|f| f.exploited());

            // Digest first (AI if available, extractive otherwise): the
            // relevance verdict can drop the article before any image fetch.
            // On themed channels catalog articles the model judges off-topic
            // are dropped, critical ones included (a podcast that says
            // "zero-day" is still a podcast); imported feeds and CVEs listed
            // in CISA KEV always pass.
            let theme_ctx = theme_row.map(|t| crate::ollama::ThemeContext {
                name: t.name.as_str(),
                description: t.description.as_deref(),
                keywords: t.keywords.as_slice(),
            });
            let facts_line = facts.map(|f| f.prompt_line()).unwrap_or_default();
            let mut digest = digest_for(
                &scored_article.article,
                &cand.url_hash,
                &cand.feed.name,
                theme_ctx,
                &facts_line,
            );
            if digest.relevant == Some(false) && !exploited && !cand.feed.id.starts_with("import-")
            {
                report.articles_filtered_irrelevant += 1;
                continue;
            }
            // Without AI, an item with no usable excerpt is a bare headline:
            // only critical alerts are worth that.
            if !digest.ai_generated
                && digest.tldr.is_empty()
                && scored_article.importance != Importance::Critical
            {
                report.articles_no_summary += 1;
                continue;
            }
            if digest.why_it_matters.trim().is_empty() {
                if let Some(f) = facts {
                    digest.why_it_matters = f.fallback_why();
                }
            }
            // Enrich image once per article (cache inside enricher).
            if scored_article.article.image.is_none() {
                if let Some(img) =
                    enricher.image_for(&cand.canonical_url, cand.article.image.as_deref())
                {
                    scored_article.article.image = Some(img);
                }
            }
            let ctx = RenderContext {
                feed: &cand.feed,
                theme_name: theme_row.map(|t| t.name.as_str()),
                theme_color_hex: theme_row.and_then(|t| t.color_hex.as_deref()),
                template: Template::parse(&channel.template),
                source_count: cand.source_count,
                related_names: &cand.related_sources,
                theme_id: channel
                    .theme_id
                    .as_deref()
                    .or_else(|| cand.feed.themes.first().map(String::as_str)),
                facts,
            };
            let mut payload =
                renderer::build_payload_with_digest(&scored_article, &ctx, Some(&digest));
            // Configured ping: threshold per channel ("critical" default,
            // "high" also pings elevated stories, "off" never) and targets
            // can be a role, a user, or both.
            let ping_fires = match channel.ping_min_importance.as_str() {
                "off" => false,
                "high" => matches!(
                    scored_article.importance,
                    Importance::High | Importance::Critical
                ),
                _ => scored_article.importance == Importance::Critical,
            };
            if ping_fires {
                payload = renderer::with_mentions(
                    payload,
                    channel.ping_role_id.as_deref(),
                    channel.ping_user_id.as_deref(),
                );
            }

            if opts.dry_run || opts.preview || discord.is_none() {
                report
                    .dry_run_payloads
                    .push(renderer::payload_json(&payload));
                continue;
            }

            let Some(discord) = discord else { continue };
            let begin = store.delivery_begin(
                &cand.url_hash,
                &channel.id,
                &scored_article.article.title,
                &scored_article.article.url,
                Some(scored_article.score),
                Some(scored_article.importance.as_str()),
            );
            let delivery_id = match begin {
                Ok(Some(id)) => id,
                Ok(None) => {
                    report.skipped_already_delivered += 1;
                    continue;
                }
                Err(e) => {
                    report
                        .feeds_failed
                        .push((channel.id.clone(), redact_secrets(&e.to_string())));
                    continue;
                }
            };
            let _ = store.delivery_set_note(delivery_id, &digest.why_it_matters);

            match discord.send_channel_message(&channel.id, &payload) {
                Ok(msg) => {
                    let _ = store.delivery_confirm(delivery_id, &msg.id);
                    let _ = store.delivery_set_story(
                        delivery_id,
                        &cand.keys.to_vec(),
                        &renderer::payload_json(&payload),
                        &cand.feed.id,
                        &cand.related_sources,
                    );
                    sent_url_this_cycle.insert(cand.url_hash.clone());
                    report.sent.push(SentRecord {
                        channel_id: channel.id.clone(),
                        channel_name: channel.name.clone(),
                        title: scored_article.article.title.clone(),
                        url: scored_article.article.url.clone(),
                        message_id: Some(msg.id),
                        score: scored_article.score,
                        importance: scored_article.importance.as_str().to_string(),
                    });
                }
                Err(e) => {
                    let msg = redact_secrets(&e.to_string());
                    let _ = store.delivery_fail(delivery_id, &msg);
                    report.feeds_failed.push((channel.id.clone(), msg));
                }
            }
        }
    }

    // ---- digest phase: daily/weekly channels ----
    emit("digest");
    for channel in &channels {
        if channel.mode == "realtime" {
            continue;
        }
        maybe_send_digest(store, discord, opts, channel, &theme_rows, &mut report);
    }

    emit("termine");
    report
}

fn watch_preference_delta(article: &Article, preferences: &WatchPreferences) -> f64 {
    let searchable = normalize_title(&format!(
        "{} {}",
        article.title,
        article.summary.as_deref().unwrap_or("")
    ));
    let matches = |term: &str| {
        let term = normalize_title(term);
        !term.is_empty() && format!(" {searchable} ").contains(&format!(" {term} "))
    };

    let focus_terms: &[(&str, &[&str])] = &[
        (
            "incidents",
            &[
                "incident",
                "attack",
                "breach",
                "ransomware",
                "vulnerability",
                "exploit",
                "zero day",
                "outage",
                "cve",
            ],
        ),
        (
            "releases",
            &[
                "release",
                "released",
                "launch",
                "version",
                "update",
                "changelog",
                "beta",
            ],
        ),
        (
            "research",
            &[
                "research",
                "study",
                "paper",
                "benchmark",
                "experiment",
                "arxiv",
                "dataset",
            ],
        ),
        (
            "guides",
            &[
                "tutorial",
                "guide",
                "walkthrough",
                "best practices",
                "how to",
            ],
        ),
        (
            "industry",
            &[
                "acquisition",
                "funding",
                "regulation",
                "policy",
                "partnership",
                "market",
                "company",
            ],
        ),
    ];

    let focus_hits = preferences
        .focus_types
        .iter()
        .filter_map(|selected| {
            focus_terms
                .iter()
                .find(|entry| entry.0 == selected.as_str())
        })
        .filter(|(_, terms)| terms.iter().any(|term| matches(term)))
        .count()
        .min(2);
    let keyword_hits = preferences
        .keywords
        .iter()
        .filter(|term| matches(term))
        .count()
        .min(3);
    let excluded_hits = preferences
        .excluded_keywords
        .iter()
        .filter(|term| matches(term))
        .count()
        .min(2);

    (focus_hits as f64 * 0.045 + keyword_hits as f64 * 0.035 - excluded_hits as f64 * 0.12)
        .clamp(-0.24, 0.15)
}

/// True when a daily/weekly channel is due: at least `period` hours since the
/// last digest, and past `digest_hour` when configured (with a 24 h grace so
/// a machine that was off still gets its digest).
fn digest_due(channel: &ChannelRow) -> bool {
    let period_hours: i64 = if channel.mode == "weekly" { 168 } else { 24 };
    let now = time::OffsetDateTime::now_utc();
    let age_hours = match &channel.last_digest_at {
        Some(ts) => match crate::timeutil::parse_rfc3339(ts) {
            Ok(t) => (now - t).whole_hours(),
            Err(_) => period_hours,
        },
        None => period_hours,
    };
    if age_hours < period_hours {
        return false;
    }
    // Weekly digests land on Monday; the +24 h grace still lets a missed
    // Monday send on the following day rather than dropping the week.
    if channel.mode == "weekly"
        && now.weekday() != time::Weekday::Monday
        && age_hours < period_hours + 24
    {
        return false;
    }
    match channel.digest_hour {
        Some(h) => {
            let h = h.clamp(0, 23) as u8;
            now.hour() >= h || age_hours >= period_hours + 24
        }
        None => true,
    }
}

fn maybe_send_digest(
    store: &Store,
    discord: Option<&DiscordClient>,
    opts: &CycleOptions,
    channel: &ChannelRow,
    theme_rows: &HashMap<String, crate::store::ThemeRow>,
    report: &mut CycleReport,
) {
    if !digest_due(channel) {
        return;
    }
    let weekly = channel.mode == "weekly";
    let period_hours: i64 = if weekly { 168 } else { 24 };
    let since = match &channel.last_digest_at {
        Some(ts) => ts.clone(),
        None => window_start(period_hours),
    };
    // Themes covered: the channel's own theme, or every active theme for the
    // cross-theme top. Only articles actually delivered are listed, each with
    // the "why it matters" note captured at delivery time.
    let theme_ids: Vec<String> = match &channel.theme_id {
        Some(id) => vec![id.clone()],
        None => store.active_theme_ids().unwrap_or_default(),
    };
    let mut articles: Vec<crate::store::RecentArticle> = Vec::new();
    for theme_id in &theme_ids {
        for a in store
            .recent_delivered_articles(Some(theme_id), &since, 60)
            .unwrap_or_default()
        {
            // Same story through two themes or two outlets: list it once.
            let ka = dedup::StoryKeys::from_article(&a.title, None);
            if !articles.iter().any(|b| {
                b.url == a.url
                    || dedup::same_story_keys(
                        &a.title,
                        &ka,
                        &b.title,
                        &dedup::StoryKeys::from_article(&b.title, None),
                    )
            }) {
                articles.push(a);
            }
        }
    }
    articles.sort_by(|a, b| {
        importance_rank(b.importance.as_deref())
            .cmp(&importance_rank(a.importance.as_deref()))
            .then(b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)))
    });
    let cap = if weekly { 10 } else { 15 };
    let digest_items: Vec<renderer::DigestItem> = articles
        .iter()
        .take(cap)
        .map(|a| digest_item(a, a.digest_note.clone()))
        .collect();

    let theme_names: Vec<&str> = theme_ids
        .iter()
        .filter_map(|id| theme_rows.get(id).map(|t| t.name.as_str()))
        .collect();
    let label = if weekly {
        "Top de la semaine"
    } else {
        "Top du jour"
    };
    let title = if theme_names.is_empty() {
        format!("🏆 {label}")
    } else {
        format!("🏆 {label} · {}", theme_names.join(", "))
    };
    let color = channel
        .theme_id
        .as_deref()
        .and_then(|id| theme_rows.get(id))
        .and_then(|t| t.color_hex.as_deref());
    let payload = renderer::build_digest_payload(&title, color, &channel.name, &digest_items);

    // Dry-run / preview: build the payload but consume nothing.
    if opts.dry_run || opts.preview || discord.is_none() {
        report
            .dry_run_payloads
            .push(renderer::payload_json(&payload));
        return;
    }
    if digest_items.is_empty() {
        return; // nothing delivered this period: no empty post
    }
    let Some(discord) = discord else { return };

    // One key per calendar period → UNIQUE(url_hash, channel_id) makes the
    // post at-most-once even if the channel row is re-created.
    let now = time::OffsetDateTime::now_utc();
    let period = if weekly {
        let (year, week, _) = now.to_iso_week_date();
        format!("{year}-W{week:02}")
    } else {
        now.date().to_string()
    };
    let digest_key = format!("digest:{}:{}", channel.id, period);
    let url_hash = dedup::url_hash(&digest_key);
    let begin = store.delivery_begin(
        &url_hash,
        &channel.id,
        &title,
        "specula://digest",
        None,
        Some("digest"),
    );
    let delivery_id = match begin {
        Ok(Some(id)) => id,
        Ok(None) => return, // already sent this period
        Err(e) => {
            report
                .feeds_failed
                .push((channel.id.clone(), redact_secrets(&e.to_string())));
            return;
        }
    };

    match discord.send_channel_message(&channel.id, &payload) {
        Ok(msg) => {
            let _ = store.delivery_confirm(delivery_id, &msg.id);
            let mut updated = channel.clone();
            updated.last_digest_at = Some(now_rfc3339());
            let _ = store.upsert_channel(&updated);
            report.sent.push(SentRecord {
                channel_id: channel.id.clone(),
                channel_name: channel.name.clone(),
                title,
                url: "specula://digest".into(),
                message_id: Some(msg.id),
                score: 0.0,
                importance: "digest".into(),
            });
        }
        Err(e) => {
            let msg = redact_secrets(&e.to_string());
            let _ = store.delivery_fail(delivery_id, &msg);
            report.feeds_failed.push((channel.id.clone(), msg));
        }
    }
}

fn importance_rank(importance: Option<&str>) -> u8 {
    match importance {
        Some("critical") => 3,
        Some("high") => 2,
        Some("normal") => 1,
        _ => 0,
    }
}

enum FetchOutcome {
    NotModified,
    Articles {
        articles: Vec<Article>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

fn fetch_and_parse(feed: &FeedRow, http: &HttpClient) -> EngineResult<FetchOutcome> {
    match http.fetch_feed(
        &feed.feed_url,
        feed.etag.as_deref(),
        feed.last_modified.as_deref(),
    )? {
        crate::fetcher::FetchResult::NotModified => Ok(FetchOutcome::NotModified),
        crate::fetcher::FetchResult::Body(body) => {
            let text = decode_text(&body.bytes, body.charset.as_deref());
            let articles = parser::parse_feed(&feed.feed_url, text.as_bytes())?;
            Ok(FetchOutcome::Articles {
                articles,
                etag: body.etag,
                last_modified: body.last_modified,
            })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_article(
    store: &Store,
    feed: &FeedRow,
    article: Article,
    first_fetch: bool,
    opts: &CycleOptions,
    candidates: &mut Vec<Candidate>,
    report: &mut CycleReport,
) {
    let canonical_url = dedup::canonicalize_url(&article.url);
    let url_hash = dedup::url_hash(&canonical_url);

    let fresh = if opts.preview {
        store.is_url_seen(&url_hash).map(|seen| !seen)
    } else {
        store.check_and_record_url(&url_hash, &canonical_url)
    };
    match fresh {
        Ok(true) => {}
        Ok(false) => {
            report.articles_duplicate_url += 1;
            return;
        }
        Err(_) => return,
    }

    let title_norm = normalize_title(&article.title);

    // Record the sighting regardless of send decision: dedup history and the
    // similarity window need it. Anti-flood: on a feed's first fetch, articles
    // are marked seen but never sent (unless send_backfill is enabled).
    if !opts.preview {
        let _ = store.record_seen_article(&crate::store::SeenArticle {
            url_hash: &url_hash,
            canonical_url: &canonical_url,
            title: &article.title,
            title_norm: &title_norm,
            feed_id: Some(&feed.id),
            score: None,
            importance: None,
        });
    }
    report.articles_seen += 1;

    if first_fetch && !opts.send_backfill {
        return;
    }
    // Paid placements marked by the feed itself ("Sponsored:", "Promoted",
    // "En partenariat avec"…) are not editorial content — record the sighting
    // for dedup but never let them reach a channel.
    if is_sponsored_title(&article.title) {
        report.articles_sponsored += 1;
        return;
    }
    if is_low_value_title(&article.title, article.url.as_str()) {
        report.articles_low_value += 1;
        return;
    }
    let keys = dedup::StoryKeys::from_article(&article.title, article.summary.as_deref());
    candidates.push(Candidate {
        feed: feed.clone(),
        article,
        canonical_url,
        url_hash,
        source_count: 1,
        source_ids: vec![feed.id.clone()],
        related_sources: Vec::new(),
        keys,
    });
}

/// Posts with no news in themselves: podcast episodes, webinars, weekly
/// newsletters, livestreams. The underlying stories arrive through news
/// feeds anyway.
fn is_low_value_title(title: &str, url: &str) -> bool {
    let t = format!(" {} ", normalize_title(title));
    const MARKERS: &[&str] = &[
        " podcast ",
        " episode ",
        " ep ",
        " webinar ",
        " webcast ",
        " livestream ",
        " live stream ",
        " newsletter ",
        " this week in ",
        " week in review ",
        " weekly recap ",
        " recap week ",
        " risky bulletin ",
        " between two nerds ",
        " srsly risky biz ",
        " soap box ",
        " sponsor interview ",
    ];
    if MARKERS.iter().any(|m| t.contains(m)) {
        return true;
    }
    // "Risky Business #812 -- ..." style numbered shows.
    if title.contains(" #")
        && title
            .split(" #")
            .nth(1)
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
    {
        return true;
    }
    let u = url.to_ascii_lowercase();
    u.contains("/podcast") || u.contains("/episodes/") || u.contains("/webinar")
}

/// True when the feed itself flags the post as paid placement. Markers are
/// matched at the start of the title or inside brackets so real editorial
/// titles that merely mention "sponsor" mid-sentence still pass.
fn is_sponsored_title(title: &str) -> bool {
    let t = title.trim_start().to_lowercase();
    const PREFIXES: &[&str] = &[
        "sponsored:",
        "sponsored -",
        "sponsored –",
        "promoted:",
        "paid post",
        "advertisement:",
        "en partenariat avec",
        "sponsorisé",
        "sponsoring",
    ];
    if PREFIXES.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    let bracketed = [
        "[sponsored]",
        "(sponsored)",
        "{sponsored}",
        "[paid]",
        "[promo]",
    ];
    bracketed.iter().any(|m| t.contains(m))
}

/// Which source of a story gets published: trusted feed first, then the
/// longest excerpt (more material for the summary).
fn representative_rank(c: &Candidate) -> (i64, usize) {
    (
        c.feed.trust_level.unwrap_or(2),
        c.article.summary.as_deref().map_or(0, str::len),
    )
}

fn feed_matches_channel(
    feed: &FeedRow,
    channel: &ChannelRow,
    active_theme_ids: &std::collections::HashSet<String>,
) -> bool {
    // An imported feed with no detected theme would otherwise reach no
    // themed channel at all — deliver it everywhere rather than dropping it.
    if feed.id.starts_with("import-") && feed.themes.is_empty() {
        return true;
    }
    match &channel.theme_id {
        Some(theme) => feed.themes.iter().any(|t| t == theme),
        // Theme-less channel: only the themes the user picked.
        None => feed.themes.iter().any(|t| active_theme_ids.contains(t)),
    }
}

fn window_start(hours: i64) -> String {
    let dt = time::OffsetDateTime::now_utc() - time::Duration::hours(hours);
    dt.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| now_rfc3339())
}

/// Convert a delivered article into a digest line (DD/MM date from the
/// RFC3339 first_seen_at).
fn digest_item(a: &crate::store::RecentArticle, reason: Option<String>) -> renderer::DigestItem {
    let date = a
        .first_seen_at
        .get(8..10)
        .zip(a.first_seen_at.get(5..7))
        .map(|(d, m)| format!("{d}/{m}"))
        .unwrap_or_default();
    renderer::DigestItem {
        title: a.title.clone(),
        url: a.url.clone(),
        source_name: a.source_name.clone(),
        date,
        importance: a.importance.clone().unwrap_or_default(),
        reason,
    }
}
