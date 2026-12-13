use std::path::Path;

use serde::Deserialize;

use crate::error::{EngineError, EngineResult};
use crate::store::Store;

/// One feed entry in a catalog YAML file (`catalog-seed/<theme>.yaml`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FeedDef {
    pub id: String,
    pub name: String,
    pub feed_url: String,
    #[serde(default)]
    pub site_url: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub themes: Vec<String>,
    #[serde(default)]
    pub subthemes: Vec<String>,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub trust_level: Option<i64>,
    #[serde(default)]
    pub avg_publish_frequency_hours: Option<f64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub last_verified_at: Option<String>,
}

/// Theme definition in `themes.yaml`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ThemeDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub critical_keywords: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    #[serde(default)]
    feeds: Vec<FeedDef>,
    #[serde(default)]
    themes: Vec<ThemeDef>,
}

/// All feeds + themes loaded from a seed directory.
pub struct SeedCatalog {
    pub feeds: Vec<FeedDef>,
    pub themes: Vec<ThemeDef>,
}

const VALID_SOURCE_TYPES: &[&str] = &[
    "media",
    "official_blog",
    "researcher",
    "security_bulletin",
    "releases",
];

impl FeedDef {
    pub fn validate(&self) -> EngineResult<()> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(EngineError::Catalog(format!(
                "invalid feed id {:?}",
                self.id
            )));
        }
        if self.name.trim().is_empty() {
            return Err(EngineError::Catalog(format!(
                "feed {}: empty name",
                self.id
            )));
        }
        let url = url::Url::parse(&self.feed_url)
            .map_err(|e| EngineError::Catalog(format!("feed {}: bad feed_url: {e}", self.id)))?;
        if url.scheme() != "https" {
            return Err(EngineError::Catalog(format!(
                "feed {}: feed_url must be https",
                self.id
            )));
        }
        if self.themes.is_empty() {
            return Err(EngineError::Catalog(format!(
                "feed {}: at least one theme required",
                self.id
            )));
        }
        if let Some(t) = self.trust_level {
            if !(1..=3).contains(&t) {
                return Err(EngineError::Catalog(format!(
                    "feed {}: trust_level must be 1-3",
                    self.id
                )));
            }
        }
        if let Some(st) = &self.source_type {
            if !VALID_SOURCE_TYPES.contains(&st.as_str()) {
                return Err(EngineError::Catalog(format!(
                    "feed {}: unknown source_type {st:?}",
                    self.id
                )));
            }
        }
        if let Some(u) = &self.site_url {
            url::Url::parse(u).map_err(|e| {
                EngineError::Catalog(format!("feed {}: bad site_url: {e}", self.id))
            })?;
        }
        Ok(())
    }
}

/// Load every `*.yaml` file in `dir` and return validated feed + theme defs.
pub fn load_seed_dir(dir: &Path) -> EngineResult<SeedCatalog> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .map(|e| e == "yaml" || e == "yml")
                .unwrap_or(false)
        })
        .collect();
    entries.sort();
    let mut sources = Vec::new();
    for path in entries {
        sources.push((
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            std::fs::read_to_string(&path)?,
        ));
    }
    load_seed_sources(&sources)
}

/// Parse catalog YAML from in-memory `(filename, contents)` pairs — used to
/// embed `catalog-seed/` into the desktop binary without shipping files.
pub fn load_seed_sources<S: AsRef<str>>(sources: &[(S, S)]) -> EngineResult<SeedCatalog> {
    let mut feeds = Vec::new();
    let mut themes = Vec::new();
    for (name, text) in sources {
        let name = name.as_ref();
        let file: CatalogFile = serde_yaml::from_str(text.as_ref())
            .map_err(|e| EngineError::Catalog(format!("embedded catalog {name}: {e}")))?;
        for feed in file.feeds {
            feed.validate()?;
            feeds.push(feed);
        }
        for theme in file.themes {
            if theme.id.is_empty() || theme.name.trim().is_empty() {
                return Err(EngineError::Catalog(format!(
                    "{name}: theme with empty id/name"
                )));
            }
            themes.push(theme);
        }
    }
    Ok(SeedCatalog { feeds, themes })
}

/// Import catalog feeds and themes into the store (upsert, idempotent).
pub fn import_catalog(store: &Store, catalog: &SeedCatalog) -> EngineResult<usize> {
    for t in &catalog.themes {
        store.upsert_theme(
            &t.id,
            &t.name,
            t.description.as_deref(),
            &t.keywords,
            &t.critical_keywords,
            t.color.as_deref(),
        )?;
    }
    for f in &catalog.feeds {
        store.upsert_feed(f)?;
    }
    // A feed removed from the catalog (dead, duplicate, too noisy) must stop
    // being fetched in existing databases too. User imports are untouched.
    let ids: Vec<&str> = catalog.feeds.iter().map(|f| f.id.as_str()).collect();
    store.disable_catalog_feeds_except(&ids)?;
    Ok(catalog.feeds.len())
}
