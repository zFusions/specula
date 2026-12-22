use serde::Serialize;
use serde_json::{json, Value};

use crate::ollama::ArticleDigest;
use crate::scorer::{Importance, ScoredArticle};
use crate::store::FeedRow;
use crate::text::{clean_text, truncate_chars};

// Discord limits (https://discord.com/developers/docs/resources/message)
pub const MAX_EMBED_TITLE: usize = 256;
pub const MAX_EMBED_DESCRIPTION: usize = 4096;
pub const MAX_EMBED_TOTAL: usize = 6000;
pub const MAX_EMBED_FIELDS: usize = 25;
pub const MAX_FIELD_NAME: usize = 256;
pub const MAX_FIELD_VALUE: usize = 1024;
pub const MAX_FOOTER: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    Compact,
    Standard,
    Detailed,
}

impl Template {
    pub fn parse(s: &str) -> Self {
        match s {
            "compact" => Template::Compact,
            "detailed" => Template::Detailed,
            _ => Template::Standard,
        }
    }
}

/// Everything needed to render one Discord message payload.
pub struct RenderContext<'a> {
    pub feed: &'a FeedRow,
    pub theme_name: Option<&'a str>,
    pub theme_color_hex: Option<&'a str>,
    pub template: Template,
    /// Number of independent sources relaying this story (consensus, M4).
    pub source_count: usize,
    /// Names of the other feeds relaying this story (empty when unique).
    pub related_names: &'a [String],
    /// Theme id, used to word the risk line ("Risque" for security themes,
    /// "Impact" elsewhere).
    pub theme_id: Option<&'a str>,
    /// Verified CVE facts (CVSS, CISA KEV, EPSS) shown under the summary.
    pub facts: Option<&'a crate::intel::ThreatFacts>,
}

impl RenderContext<'_> {
    /// Security-flavoured wording ("Pourquoi c'est grave ?", "Risque").
    pub fn is_security(&self) -> bool {
        let probe = format!(
            "{} {}",
            self.theme_id.unwrap_or(""),
            self.theme_name.unwrap_or("")
        )
        .to_lowercase();
        probe.contains("cyber") || probe.contains("secu") || probe.contains("sécu")
    }
}

#[derive(Debug, Serialize)]
pub struct DiscordPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    pub embeds: Vec<Embed>,
    pub allowed_mentions: AllowedMentions,
}

#[derive(Debug, Serialize)]
pub struct AllowedMentions {
    pub parse: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct Embed {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub color: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<Footer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<ImageRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EmbedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Footer {
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct ImageRef {
    pub url: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Serialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "is_false")]
    pub inline: bool,
}

/// Build a Discord message payload for a scored article.
/// `allowed_mentions.parse` is always empty — feed content can never ping.
/// Role pings (M4) are added by the caller via `with_role_ping`, which sets
/// `content` to an app-generated `<@&id>` and `roles: [id]`.
pub fn build_payload(scored: &ScoredArticle, ctx: &RenderContext) -> DiscordPayload {
    let embed = build_embed(scored, ctx, None);
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
    }
}

/// Build a payload whose embed carries a structured digest (§4.10):
/// title (possibly translated), summary, key points, **Pourquoi c'est
/// important**. `digest` may be LLM-generated or extractive — same layout.
pub fn build_payload_with_digest(
    scored: &ScoredArticle,
    ctx: &RenderContext,
    digest: Option<&ArticleDigest>,
) -> DiscordPayload {
    let embed = build_embed(scored, ctx, digest);
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
    }
}

/// Add an application-generated role ping (critical articles only, M4).
/// The `<@&id>` string is built by us, never taken from feed content.
pub fn with_role_ping(payload: DiscordPayload, role_id: &str) -> DiscordPayload {
    with_mentions(payload, Some(role_id), None)
}

/// Add application-generated mention pings for high-importance articles.
/// `role_id` produces `<@&id>` + `allowed_mentions.roles`, `user_id`
/// produces `<@id>` + `allowed_mentions.users`. Both may be set — the
/// strings are built by us, never taken from feed content.
pub fn with_mentions(
    mut payload: DiscordPayload,
    role_id: Option<&str>,
    user_id: Option<&str>,
) -> DiscordPayload {
    let mut mentions = Vec::new();
    if let Some(r) = role_id.filter(|s| !s.trim().is_empty()) {
        mentions.push(format!("<@&{r}>"));
        payload.allowed_mentions.roles = Some(vec![r.to_string()]);
    }
    if let Some(u) = user_id.filter(|s| !s.trim().is_empty()) {
        mentions.push(format!("<@{u}>"));
        payload.allowed_mentions.users = Some(vec![u.to_string()]);
    }
    if !mentions.is_empty() {
        payload.content = Some(mentions.join(" "));
    }
    payload
}

fn build_embed(
    scored: &ScoredArticle,
    ctx: &RenderContext,
    digest: Option<&ArticleDigest>,
) -> Embed {
    let a = &scored.article;
    let color = theme_color(ctx.theme_color_hex, &scored.importance);

    let mut description = match digest {
        Some(d) => digest_description(d, ctx),
        None => a
            .summary
            .as_deref()
            .map(|s| escape_markdown(&clean_text(s)))
            .unwrap_or_default(),
    };
    // Reserve room for fields/footer inside the 6000-char embed budget.
    let overhead = estimate_overhead(scored, ctx);
    let desc_budget = MAX_EMBED_DESCRIPTION.min(MAX_EMBED_TOTAL.saturating_sub(overhead));
    description = truncate_preserving_codeblocks(&description, desc_budget);

    // One footer line instead of side-by-side inline fields: inline columns
    // wrap unevenly on Discord and made embeds hard to scan. The date is
    // already shown by `timestamp`.
    // "BleepingComputer • 🔴 Risque critique · Pertinence 82 %", Discord
    // appends "• <date>" from `timestamp`.
    let relevance = match digest.and_then(|d| d.relevance) {
        // Blend the model's judgement with the rule score: neither alone.
        Some(r) => (scored.score * 100.0 + f64::from(r)) / 2.0,
        None => scored.score * 100.0,
    };
    let footer_text = match ctx.template {
        Template::Compact => ctx.feed.name.clone(),
        Template::Standard | Template::Detailed => format!(
            "{} • {} · Pertinence {:.0} %",
            ctx.feed.name,
            risk_label(
                &scored.importance,
                digest.and_then(|d| d.risk.as_deref()),
                ctx.is_security()
            ),
            relevance.clamp(0.0, 100.0)
        ),
    };

    let mut fields = Vec::new();
    if ctx.template != Template::Compact && !ctx.related_names.is_empty() {
        fields.push(EmbedField {
            name: "Aussi couvert par".into(),
            value: truncate_chars(&short_list(ctx.related_names, 3), MAX_FIELD_VALUE, "…"),
            inline: false,
        });
    }
    if ctx.template == Template::Detailed {
        if let Some(src) = a.author.as_deref() {
            fields.push(EmbedField {
                name: "Auteur".into(),
                value: truncate_chars(&escape_markdown(src), MAX_FIELD_VALUE, "…"),
                inline: false,
            });
        }
    }
    fields.truncate(MAX_EMBED_FIELDS);

    Embed {
        title: truncate_chars(
            &clean_text(digest.map(|d| d.title.as_str()).unwrap_or(&a.title)),
            MAX_EMBED_TITLE,
            "…",
        ),
        url: Some(a.url.clone()),
        description: if description.is_empty() {
            None
        } else {
            Some(description)
        },
        color,
        footer: Some(Footer {
            text: truncate_chars(&footer_text, MAX_FOOTER, "…"),
        }),
        image: a.image.as_ref().map(|u| ImageRef { url: u.clone() }),
        thumbnail: None,
        fields,
        timestamp: a.published.clone(),
    }
}

/// Structured embed body: summary, "why it matters" section, verified
/// facts line (CVE · CVSS · KEV · EPSS).
fn digest_description(d: &ArticleDigest, ctx: &RenderContext) -> String {
    let mut out = escape_markdown(&clean_text(&d.tldr));
    if !d.key_points.is_empty() {
        out.push('\n');
        for p in &d.key_points {
            out.push_str(&format!("\n• {}", escape_markdown(&clean_text(p))));
        }
    }
    if !d.why_it_matters.trim().is_empty() {
        let heading = if ctx.is_security() {
            "Pourquoi c'est grave ?"
        } else {
            "Pourquoi c'est important ?"
        };
        out.push_str(&format!(
            "\n\n**{heading}**\n{}",
            escape_markdown(&clean_text(&d.why_it_matters))
        ));
    }
    if let Some(line) = ctx.facts.and_then(|f| f.embed_line()) {
        out.push_str(&format!("\n\n{line}"));
    }
    out.trim().to_string()
}

/// Feed and model text must not create links, mentions or headings.
fn escape_markdown(s: &str) -> String {
    s.replace("@everyone", "@\u{200b}everyone")
        .replace("@here", "@\u{200b}here")
        .replace("](", "] (")
}

/// Copy of a sent payload with an updated "Aussi couvert par" field, used to
/// edit the original message when another outlet covers the same story.
pub fn payload_with_related(payload: &Value, related: &[String]) -> Value {
    let mut out = payload.clone();
    // Mentions are never re-sent on edit: no second ping.
    if let Some(obj) = out.as_object_mut() {
        obj.remove("content");
        obj.insert("allowed_mentions".into(), json!({ "parse": [] }));
    }
    let Some(embed) = out
        .get_mut("embeds")
        .and_then(|e| e.as_array_mut())
        .and_then(|a| a.first_mut())
    else {
        return out;
    };
    let value = truncate_chars(&short_list(related, 4), MAX_FIELD_VALUE, "…");
    let field = json!({ "name": "Aussi couvert par", "value": value });
    let fields = embed
        .as_object_mut()
        .map(|o| o.entry("fields").or_insert_with(|| json!([])));
    if let Some(Value::Array(arr)) = fields {
        match arr
            .iter_mut()
            .find(|f| f["name"].as_str() == Some("Aussi couvert par"))
        {
            Some(existing) => *existing = field,
            None => arr.insert(0, field),
        }
    }
    out
}

/// One entry of the curated digest: article + optional LLM justification.
pub struct DigestItem {
    pub title: String,
    pub url: String,
    pub source_name: String,
    /// Compact DD/MM date.
    pub date: String,
    pub importance: String,
    pub reason: Option<String>,
}

/// Weekly/daily top: one embed, a numbered list in the description (field
/// names do not render markdown links on Discord, descriptions do).
pub fn build_digest_payload(
    title: &str,
    theme_color_hex: Option<&str>,
    channel_name: &str,
    items: &[DigestItem],
) -> DiscordPayload {
    let mut description = String::new();
    for (i, it) in items.iter().take(15).enumerate() {
        let marker = match it.importance.as_str() {
            "critical" => "🔴 ",
            "high" => "🟠 ",
            _ => "🟢 ",
        };
        let link_title = truncate_chars(&clean_text(&it.title), 120, "…").replace(['[', ']'], "");
        // `<...>` keeps parentheses inside the URL from closing the link.
        let safe_url = it.url.replace(['<', '>', ' '], "");
        let mut meta: Vec<String> = Vec::new();
        if !it.source_name.is_empty() {
            meta.push(it.source_name.clone());
        }
        if !it.date.is_empty() {
            meta.push(it.date.clone());
        }
        let mut entry = format!("**{}.** {marker}[{link_title}](<{safe_url}>)\n", i + 1);
        if let Some(r) = it.reason.as_deref().filter(|r| !r.trim().is_empty()) {
            entry.push_str(&format!("{}\n", truncate_chars(&clean_text(r), 200, "…")));
        }
        entry.push_str(&format!("↳ {}\n\n", meta.join(" · ")));
        if description.chars().count() + entry.chars().count() > MAX_EMBED_DESCRIPTION - 64 {
            break;
        }
        description.push_str(&entry);
    }
    if description.is_empty() {
        description = "Rien de marquant sur la période.".into();
    }
    let embed = Embed {
        title: truncate_chars(title, MAX_EMBED_TITLE, "…"),
        url: None,
        description: Some(description.trim_end().to_string()),
        color: theme_color(theme_color_hex, &Importance::Normal),
        footer: Some(Footer {
            text: truncate_chars(&format!("Specula · {channel_name}"), MAX_FOOTER, "…"),
        }),
        image: None,
        thumbnail: None,
        fields: Vec::new(),
        timestamp: Some(crate::timeutil::now_rfc3339()),
    };
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
    }
}

/// "🔴 Risque critique", "🟠 Impact élevé", "🟢 Risque modéré"... The rule
/// level wins; the model can only raise a normal story to "élevé" (never to
/// critical, which needs a verified signal) or lower it to "faible".
fn risk_label(i: &Importance, model_risk: Option<&str>, security: bool) -> String {
    let noun = if security { "Risque" } else { "Impact" };
    let (emoji, level) = match (i, model_risk) {
        (Importance::Critical, _) => ("🔴", "critique"),
        (Importance::High, _) => ("🟠", "élevé"),
        (Importance::Normal, Some("high" | "critical")) => ("🟠", "élevé"),
        (Importance::Normal, Some("low")) => ("🟢", "faible"),
        (Importance::Normal, _) => ("🟢", "modéré"),
    };
    format!("{emoji} {noun} {level}")
}

/// "A, B, C +2" — keeps the field on one or two lines.
fn short_list(names: &[String], max: usize) -> String {
    let shown = names
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match names.len().saturating_sub(max) {
        0 => shown,
        more => format!("{shown} +{more}"),
    }
}

/// Theme color if provided, else semantic color per importance.
fn theme_color(theme_hex: Option<&str>, importance: &Importance) -> u32 {
    if let Some(hex) = theme_hex {
        if let Some(c) = parse_hex_color(hex) {
            return c;
        }
    }
    match importance {
        // Specula brand accent (#0047ff in src/styles/tokens.css).
        Importance::Normal => 0x0047FF,
        Importance::High => 0x1A58FF,
        Importance::Critical => 0xE74C3C, // semantic red, kept for alerts
    }
}

pub fn parse_hex_color(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 || h.len() == 8 {
        u32::from_str_radix(h.get(..6).unwrap_or(h), 16).ok()
    } else {
        None
    }
}

fn estimate_overhead(scored: &ScoredArticle, ctx: &RenderContext) -> usize {
    // Conservative estimate of non-description embed content.
    let mut n =
        scored.article.title.chars().count() + scored.article.url.len() + ctx.feed.name.len() + 64;
    match ctx.template {
        Template::Compact => {}
        _ => n += 120,
    }
    if ctx.template == Template::Detailed {
        n += 200;
    }
    n.min(MAX_EMBED_TOTAL / 2)
}

/// Truncate to `max_chars` without breaking a fenced code block.
/// Two-pass: if the kept text ends inside an unclosed ``` fence, the keep
/// length is reduced so the closing fence + ellipsis still fit the budget.
pub fn truncate_preserving_codeblocks(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let suffix = "…";
    let fence_close = "\n```";
    let keep_plain = max_chars.saturating_sub(suffix.chars().count());
    let head: String = text.chars().take(keep_plain).collect();
    if head.matches("```").count().is_multiple_of(2) {
        let mut out = head;
        out.push_str(suffix);
        return out;
    }
    let keep_fenced =
        max_chars.saturating_sub(suffix.chars().count() + fence_close.chars().count());
    let head: String = text.chars().take(keep_fenced).collect();
    format!("{head}{fence_close}{suffix}")
}

/// Serialize payload to the JSON body sent to Discord.
pub fn payload_json(payload: &DiscordPayload) -> Value {
    serde_json::to_value(payload).unwrap_or_else(|_| json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Article;
    use crate::scorer::{Importance, ScoredArticle};
    use crate::store::FeedRow;

    fn scored(summary: Option<&str>) -> ScoredArticle {
        ScoredArticle {
            article: Article {
                title: "T".into(),
                url: "https://ex.com/a".into(),
                published: Some("2026-11-17T10:00:00Z".into()),
                summary: summary.map(str::to_string),
                image: None,
                author: None,
            },
            url_hash: "h".into(),
            canonical_url: "https://ex.com/a".into(),
            score: 0.8,
            priority_score: 0.8,
            importance: Importance::Normal,
            reasons: vec![],
            keyword_hits: 0,
            title_keyword_hits: 0,
            themed: false,
        }
    }

    fn feed() -> FeedRow {
        FeedRow {
            id: "f".into(),
            name: "Feed".into(),
            site_url: None,
            feed_url: "https://x".into(),
            language: None,
            source_type: None,
            trust_level: Some(2),
            status: "active".into(),
            enabled: true,
            consecutive_failures: 0,
            next_fetch_at: None,
            etag: None,
            last_modified: None,
            last_fetched_at: None,
            last_error: None,
            last_verified_at: None,
            themes: vec![],
        }
    }

    #[test]
    fn payload_has_no_mentions() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
            theme_id: None,
            facts: None,
        };
        let p = build_payload(&scored(Some("hello")), &ctx);
        assert!(p.allowed_mentions.parse.is_empty());
        assert!(p.content.is_none());
        let v = payload_json(&p);
        assert_eq!(v["allowed_mentions"]["parse"], json!([]));
    }

    #[test]
    fn role_ping_only_via_explicit_call() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
            theme_id: None,
            facts: None,
        };
        let p = with_role_ping(build_payload(&scored(None), &ctx), "12345");
        assert_eq!(p.content.as_deref(), Some("<@&12345>"));
        assert_eq!(
            p.allowed_mentions.roles.as_deref(),
            Some(&["12345".to_string()][..])
        );
    }

    #[test]
    fn mentions_combine_role_and_user() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
            theme_id: None,
            facts: None,
        };
        let p = with_mentions(
            build_payload(&scored(None), &ctx),
            Some("999"),
            Some("12345"),
        );
        assert_eq!(p.content.as_deref(), Some("<@&999> <@12345>"));
        assert_eq!(
            p.allowed_mentions.roles.as_deref(),
            Some(&["999".to_string()][..])
        );
        assert_eq!(
            p.allowed_mentions.users.as_deref(),
            Some(&["12345".to_string()][..])
        );
    }

    #[test]
    fn truncation_closes_open_fence() {
        let long = format!("intro\n```rust\n{}\n```\noutro", "x".repeat(5000));
        // Force cut inside the code block.
        let cut_at = long.find("```rust").unwrap() + 20;
        let text = format!("{}{}", &long[..cut_at], &long[cut_at..]);
        let out = truncate_preserving_codeblocks(&text, cut_at + 10);
        assert_eq!(
            out.matches("```").count() % 2,
            0,
            "unbalanced fences: {out}"
        );
        assert!(out.chars().count() <= cut_at + 10 + 4);
    }

    #[test]
    fn embed_within_limits() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: Some("#FF5733"),
            template: Template::Detailed,
            source_count: 3,
            related_names: &[],
            theme_id: None,
            facts: None,
        };
        let s = scored(Some(&"word ".repeat(2000)));
        let p = build_payload(&s, &ctx);
        let e = &p.embeds[0];
        assert!(e.title.chars().count() <= MAX_EMBED_TITLE);
        if let Some(d) = &e.description {
            assert!(d.chars().count() <= MAX_EMBED_DESCRIPTION);
        }
        assert!(e.fields.len() <= MAX_EMBED_FIELDS);
    }

    #[test]
    fn digest_layout_and_footer() {
        let facts = crate::intel::ThreatFacts {
            cves: vec![crate::intel::CveFacts {
                id: "cve-2026-1".into(),
                cvss: Some(9.8),
                kev: true,
                kev_ransomware: false,
                epss: None,
            }],
        };
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: Some("Cybersécurité"),
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
            theme_id: Some("cybersecurity"),
            facts: Some(&facts),
        };
        let mut s = scored(None);
        s.importance = Importance::Critical;
        let d = ArticleDigest {
            title: "Clear title".into(),
            tldr: "Résumé en français.".into(),
            why_it_matters: "Les serveurs exposés sont visés.".into(),
            ai_generated: true,
            ..Default::default()
        };
        let p = build_payload_with_digest(&s, &ctx, Some(&d));
        let e = &p.embeds[0];
        let desc = e.description.as_deref().unwrap();
        assert!(desc.contains("**Pourquoi c'est grave ?**"), "{desc}");
        assert!(desc.contains("Exploitée (CISA KEV)"));
        let footer = &e.footer.as_ref().unwrap().text;
        assert_eq!(footer, "Feed • 🔴 Risque critique · Pertinence 80 %");
        assert_eq!(e.title, "Clear title");
    }

    #[test]
    fn related_edit_keeps_payload_and_drops_ping() {
        let v = json!({"content": "<@&1>", "embeds": [{"title": "t", "fields": []}], "allowed_mentions": {"parse": [], "roles": ["1"]}});
        let out = payload_with_related(&v, &["A".into(), "B".into()]);
        assert!(out.get("content").is_none());
        assert_eq!(out["embeds"][0]["fields"][0]["value"], "A, B");
        let again = payload_with_related(&out, &["A".into(), "B".into(), "C".into()]);
        assert_eq!(again["embeds"][0]["fields"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn digest_links_are_bracketed() {
        let items = vec![DigestItem {
            title: "Title [x]".into(),
            url: "https://ex.com/a_(b)".into(),
            source_name: "S".into(),
            date: "01/12".into(),
            importance: "normal".into(),
            reason: None,
        }];
        let p = build_digest_payload("Top", None, "c", &items);
        let d = p.embeds[0].description.as_deref().unwrap();
        assert!(d.contains("(<https://ex.com/a_(b)>)"), "{d}");
    }

    #[test]
    fn hex_color_parsed() {
        assert_eq!(parse_hex_color("#FF5733"), Some(0xFF5733));
        assert_eq!(parse_hex_color("bad"), None);
    }
}
