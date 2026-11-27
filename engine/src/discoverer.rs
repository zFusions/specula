//! Local import and classification of an existing RSS collection.
//!
//! Per the product spec §9: a future version may let the user plug in their own
//! API key to discover new feeds worth watching. Same constraints as
//! [`crate::summarizer`]: user-provided key, local keychain storage, provider
//! of the user's choice. Intentionally unimplemented in V1.

/// Discovers candidate feed URLs for a theme. V2 implementations return
/// candidates that still go through the normal catalog validation pipeline —
/// discovery never bypasses feed verification.
#[allow(dead_code)]
pub trait Discoverer {
    /// Suggest feed candidates for a theme description/keywords.
    /// Returns candidate URLs only; validation happens elsewhere.
    fn discover(&self, theme: &str, keywords: &[String]) -> Vec<String>;
}

use sha2::{Digest, Sha256};

use crate::catalog::FeedDef;
use crate::error::EngineResult;
use crate::opml::OpmlFeed;
use crate::store::{Store, ThemeRow};
use crate::text::{contains_phrase, normalize_title};

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped_existing: usize,
    pub classified: usize,
    pub unclassified: usize,
}

/// Picks a theme only where at least one local keyword has an exact normalized
/// hit in the OPML label, source name or URL. Ties are deliberately unclassified.
pub fn classify_imported_feed(feed: &OpmlFeed, themes: &[ThemeRow]) -> Option<String> {
    let corpus = normalize_title(&format!(
        "{} {} {}",
        feed.name,
        feed.feed_url,
        feed.groups.join(" ")
    ));
    let mut ranked: Vec<(usize, &str)> = themes
        .iter()
        .filter_map(|theme| {
            let score = theme
                .keywords
                .iter()
                .chain(std::iter::once(&theme.name))
                .filter(|keyword| {
                    let keyword = normalize_title(keyword);
                    contains_phrase(&corpus, &keyword)
                })
                .count();
            (score > 0).then_some((score, theme.id.as_str()))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    match ranked.as_slice() {
        [(score, id)] if *score > 0 => Some((*id).to_string()),
        [(best, id), (second, _), ..] if best > second => Some((*id).to_string()),
        _ => None,
    }
}

pub fn import_opml(store: &Store, feeds: &[OpmlFeed]) -> EngineResult<ImportReport> {
    let themes = store.themes()?;
    let mut report = ImportReport::default();
    for feed in feeds {
        let theme = classify_imported_feed(feed, &themes);
        let id = imported_id(&feed.feed_url);
        let definition = FeedDef {
            id,
            name: feed.name.clone(),
            feed_url: feed.feed_url.clone(),
            site_url: feed.site_url.clone(),
            language: None,
            themes: theme.clone().into_iter().collect(),
            subthemes: Vec::new(),
            source_type: Some("media".into()),
            trust_level: Some(1),
            avg_publish_frequency_hours: None,
            status: Some("active".into()),
            last_verified_at: None,
        };
        if store.insert_imported_feed(&definition)? {
            report.imported += 1;
            if theme.is_some() {
                report.classified += 1;
            } else {
                report.unclassified += 1;
            }
        } else {
            report.skipped_existing += 1;
        }
    }
    Ok(report)
}

fn imported_id(feed_url: &str) -> String {
    let digest = Sha256::digest(feed_url.as_bytes());
    let prefix: String = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("import-{prefix}")
}
