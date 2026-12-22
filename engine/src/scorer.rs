use crate::dedup;
use crate::parser::Article;
use crate::store::FeedRow;
use crate::text::{contains_phrase, normalize_title};
use crate::timeutil::older_than_hours;

#[derive(Debug, Clone, PartialEq)]
pub enum Importance {
    Normal,
    High,
    Critical,
}

impl Importance {
    pub fn as_str(&self) -> &'static str {
        match self {
            Importance::Normal => "normal",
            Importance::High => "high",
            Importance::Critical => "critical",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScoredArticle {
    pub article: Article,
    pub url_hash: String,
    pub canonical_url: String,
    pub score: f64,
    /// Event importance used to order alerts independently from personalization.
    pub priority_score: f64,
    pub importance: Importance,
    /// Human-readable explanation of the score (shown in UI).
    pub reasons: Vec<String>,
    /// Thematic keyword hits (title+summary). 0 on unthemed channels is
    /// meaningless — gate on `themed` instead.
    pub keyword_hits: usize,
    /// Thematic keyword hits in the title alone — the strong signal.
    pub title_keyword_hits: usize,
    /// Whether the channel had a theme profile attached.
    pub themed: bool,
}

#[derive(Debug, Clone)]
pub struct ThemeProfile {
    pub id: String,
    pub keywords: Vec<String>,
    pub critical_keywords: Vec<String>,
}

/// Deterministic rule-based score in [0,1].
/// score = 0.4*trust + 0.3*freshness + 0.3*keyword
pub fn score_article(
    article: &Article,
    feed: &FeedRow,
    theme: Option<&ThemeProfile>,
) -> ScoredArticle {
    let canonical_url = dedup::canonicalize_url(&article.url);
    let url_hash = dedup::url_hash(&canonical_url);
    let mut reasons = Vec::new();

    // --- source trust (0..1) ---
    let trust = match feed.trust_level {
        Some(1) => 0.34,
        Some(2) => 0.67,
        Some(3) => 1.0,
        _ => 0.5,
    };
    reasons.push(format!(
        "source trust level {}",
        feed.trust_level.unwrap_or(2)
    ));

    // --- freshness (0..1) ---
    let freshness = match &article.published {
        Some(ts) => {
            let age_hours = crate::timeutil::parse_rfc3339(ts)
                .map(|t| {
                    let now = time::OffsetDateTime::now_utc();
                    (now - t).whole_hours().max(0) as f64
                })
                .unwrap_or(999.0);
            let f = if age_hours < 6.0 {
                1.0
            } else if age_hours < 24.0 {
                0.8
            } else if age_hours < 72.0 {
                0.6
            } else if age_hours < 168.0 {
                0.4
            } else {
                0.2
            };
            reasons.push(format!("published {age_hours:.0}h ago"));
            f
        }
        None => {
            reasons.push("no publication date".to_string());
            0.3
        }
    };

    // --- keyword relevance (0..1) ---
    let (keyword_score, critical_hit, keyword_hits, title_keyword_hits) = match theme {
        Some(t) => keyword_scores(article, t),
        None => (0.5, false, vec![], 0),
    };
    let keyword_hit_count = keyword_hits.len();
    for kw in &keyword_hits {
        reasons.push(format!("keyword \"{kw}\""));
    }
    if critical_hit {
        reasons.push("critical keyword matched".to_string());
    }

    let mut relevance_score = (0.4 * trust + 0.3 * freshness + 0.3 * keyword_score).clamp(0.0, 1.0);
    // Vendor blogs mix real advisories with product marketing: a small
    // handicap so an independent report of the same news wins.
    if feed.source_type.as_deref() == Some("official_blog") {
        relevance_score = (relevance_score - 0.05).max(0.0);
    }

    // Broad keywords contribute less than a direct title match. Critical event
    // indicators dominate source trust so a severe incident cannot be buried.
    let title = normalize_title(&article.title);
    let direct_critical_hit = theme.is_some_and(|t| {
        t.critical_keywords.iter().any(|kw| {
            let kw = normalize_title(kw);
            !kw.is_empty() && contains_phrase(&title, &kw)
        })
    });
    let priority_score = if direct_critical_hit {
        1.0
    } else {
        let impact_terms = [
            "breach",
            "ransomware",
            "attack",
            "outage",
            "critical",
            "actively exploited",
            "zero-day",
            "zero day",
        ];
        let impact_hits = impact_terms
            .iter()
            .filter(|term| title.contains(**term))
            .count();
        (0.25 * trust
            + 0.25 * freshness
            + 0.2 * keyword_score
            + 0.3 * (impact_hits.min(2) as f64 / 2.0))
            .clamp(0.0, 1.0)
    };
    reasons.push(format!("importance {:.0}/100", priority_score * 100.0));

    // Critical means "alert now": the critical term must be in the title. A
    // CVE mentioned in passing in an AI post's excerpt is not an alert.
    let importance = if direct_critical_hit {
        Importance::Critical
    } else if priority_score >= 0.75 {
        // Importance follows the event, not the outlet: a trusted source
        // writing about anything on-theme is not "high" by itself.
        Importance::High
    } else {
        Importance::Normal
    };

    ScoredArticle {
        article: article.clone(),
        url_hash,
        canonical_url,
        score: relevance_score,
        priority_score,
        importance,
        reasons,
        keyword_hits: keyword_hit_count,
        title_keyword_hits,
        themed: theme.is_some(),
    }
}

/// Raise importance from verified facts: a CVE listed in CISA KEV is being
/// exploited now (critical); a CVSS >= 9 flaw or EPSS >= 50 % is high.
pub fn apply_threat_facts(s: &mut ScoredArticle, facts: &crate::intel::ThreatFacts) {
    if facts.is_empty() {
        return;
    }
    if facts.exploited() {
        s.importance = Importance::Critical;
        s.priority_score = 1.0;
        s.reasons.push("CVE exploitée (catalogue CISA KEV)".into());
        return;
    }
    let cvss = facts.max_cvss().unwrap_or(0.0);
    let epss = facts.max_epss().unwrap_or(0.0);
    if cvss >= 9.0 || epss >= 0.5 {
        if s.importance == Importance::Normal {
            s.importance = Importance::High;
        }
        s.priority_score = s.priority_score.max(0.8);
        s.reasons
            .push(format!("CVSS {cvss:.1} / EPSS {:.0} %", epss * 100.0));
    }
}

/// Raise (never lower) importance from facts stated by the article: breach
/// size, sensitive data, flaw already exploited, ransomware.
pub fn apply_signals(s: &mut ScoredArticle, signals: &crate::signals::ArticleSignals) {
    use crate::signals::Severity;
    match signals.severity() {
        Some(Severity::Critical) => {
            s.importance = Importance::Critical;
            s.priority_score = 1.0;
        }
        Some(Severity::High) => {
            if s.importance == Importance::Normal {
                s.importance = Importance::High;
            }
            s.priority_score = s.priority_score.max(0.8);
        }
        None => return,
    }
    s.reasons
        .push("gravité tirée des faits de l'article".into());
}

fn keyword_scores(article: &Article, theme: &ThemeProfile) -> (f64, bool, Vec<String>, usize) {
    let title = normalize_title(&article.title);
    let haystack = normalize_title(&format!(
        "{} {}",
        article.title,
        article.summary.as_deref().unwrap_or("")
    ));
    let mut hits = Vec::new();
    let mut title_hits = 0;
    let mut critical_hit = false;
    for kw in &theme.keywords {
        let norm = normalize_title(kw);
        if contains_phrase(&haystack, &norm) {
            hits.push(kw.clone());
            if contains_phrase(&title, &norm) {
                title_hits += 1;
            }
        }
    }
    for kw in &theme.critical_keywords {
        let norm = normalize_title(kw);
        if contains_phrase(&haystack, &norm) {
            critical_hit = true;
            hits.push(format!("!{kw}"));
            if contains_phrase(&title, &norm) {
                title_hits += 1;
            }
        }
    }
    let score = (hits.len() as f64 / 3.0).min(1.0);
    (score, critical_hit, hits, title_hits)
}

/// True if the article is too old for the channel's realtime window.
pub fn exceeds_max_age(article: &Article, max_age_hours: f64) -> bool {
    match &article.published {
        Some(ts) => older_than_hours(ts, max_age_hours),
        // Undated articles are allowed but scored low on freshness.
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Article;

    fn feed(trust: Option<i64>) -> FeedRow {
        FeedRow {
            id: "f".into(),
            name: "F".into(),
            site_url: None,
            feed_url: "https://x/feed".into(),
            language: None,
            source_type: None,
            trust_level: trust,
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

    fn article(title: &str, published: Option<&str>) -> Article {
        Article {
            title: title.into(),
            url: "https://ex.com/a".into(),
            published: published.map(str::to_string),
            summary: Some("summary".into()),
            image: None,
            author: None,
        }
    }

    #[test]
    fn critical_keyword_marks_critical() {
        let theme = ThemeProfile {
            id: "cyber".into(),
            keywords: vec!["security".into()],
            critical_keywords: vec!["zero-day".into()],
        };
        let a = article(
            "New zero-day exploited in the wild",
            Some("2026-11-17T10:00:00Z"),
        );
        let s = score_article(&a, &feed(Some(3)), Some(&theme));
        assert_eq!(s.importance, Importance::Critical);
        assert!(s.reasons.iter().any(|r| r.contains("critical")));
    }

    #[test]
    fn old_article_scores_lower() {
        let theme = ThemeProfile {
            id: "t".into(),
            keywords: vec![],
            critical_keywords: vec![],
        };
        // Dates relative to now — hardcoded dates rot as time passes and
        // both articles eventually fall into the same freshness bucket.
        let fmt = |t: time::OffsetDateTime| {
            t.format(&time::format_description::well_known::Rfc3339)
                .unwrap()
        };
        let now = time::OffsetDateTime::now_utc();
        let fresh = article("Fresh news", Some(&fmt(now - time::Duration::hours(2))));
        let old = article("Old news", Some(&fmt(now - time::Duration::days(30))));
        let sf = score_article(&fresh, &feed(Some(2)), Some(&theme));
        let so = score_article(&old, &feed(Some(2)), Some(&theme));
        assert!(sf.priority_score > so.priority_score);
    }

    #[test]
    fn critical_exploited_incident_outranks_minor_library_release() {
        let theme = ThemeProfile {
            id: "cybersecurity".into(),
            keywords: vec!["security".into(), "node".into(), "library".into()],
            critical_keywords: vec!["actively exploited".into(), "zero-day".into()],
        };
        let attack = article(
            "Critical zero-day actively exploited in major infrastructure",
            None,
        );
        let minor = article("Small Node library release adds helper", None);
        let attack_score = score_article(&attack, &feed(Some(2)), Some(&theme));
        let minor_score = score_article(&minor, &feed(Some(3)), Some(&theme));
        assert_eq!(attack_score.importance, Importance::Critical);
        assert!(attack_score.priority_score > minor_score.priority_score);
    }

    #[test]
    fn a_generic_keyword_does_not_make_a_minor_release_critical() {
        let theme = ThemeProfile {
            id: "development".into(),
            keywords: vec!["node".into(), "library".into()],
            critical_keywords: vec!["security fix".into(), "breaking change".into()],
        };
        let article = article("Small Node library release", None);
        let scored = score_article(&article, &feed(Some(3)), Some(&theme));
        assert_ne!(scored.importance, Importance::Critical);
    }
}
