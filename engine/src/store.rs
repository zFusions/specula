use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::EngineResult;
use crate::timeutil::now_rfc3339;

pub const SCHEMA_VERSION: i64 = 10;

const MIGRATION_V1: &str = r#"
CREATE TABLE feeds (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    site_url TEXT,
    feed_url TEXT NOT NULL,
    language TEXT,
    source_type TEXT,
    trust_level INTEGER CHECK (trust_level BETWEEN 1 AND 3),
    avg_publish_frequency_hours REAL,
    status TEXT NOT NULL DEFAULT 'active',
    enabled INTEGER NOT NULL DEFAULT 1,
    consecutive_failures INTEGER NOT NULL DEFAULT 0,
    next_fetch_at TEXT,
    etag TEXT,
    last_modified TEXT,
    last_fetched_at TEXT,
    last_error TEXT,
    last_verified_at TEXT
);
CREATE TABLE feed_themes (
    feed_id TEXT NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    theme_id TEXT NOT NULL,
    PRIMARY KEY (feed_id, theme_id)
);

CREATE TABLE themes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    keywords TEXT,
    critical_keywords TEXT,
    color_hex TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE channels (
    id TEXT PRIMARY KEY,
    guild_id TEXT NOT NULL,
    name TEXT NOT NULL,
    theme_id TEXT REFERENCES themes(id),
    category_id TEXT,
    mode TEXT NOT NULL DEFAULT 'realtime',
    template TEXT NOT NULL DEFAULT 'standard',
    min_score REAL NOT NULL DEFAULT 0.0,
    max_articles_per_cycle INTEGER NOT NULL DEFAULT 10,
    max_article_age_hours REAL NOT NULL DEFAULT 48.0,
    digest_hour INTEGER,
    ping_role_id TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    last_digest_at TEXT,
    UNIQUE (guild_id, name)
);

CREATE TABLE dedup_hashes (
    url_hash TEXT PRIMARY KEY,
    first_seen_at TEXT NOT NULL
);

CREATE TABLE seen_articles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url_hash TEXT NOT NULL REFERENCES dedup_hashes(url_hash),
    canonical_url TEXT NOT NULL,
    title TEXT NOT NULL,
    title_norm TEXT NOT NULL,
    feed_id TEXT REFERENCES feeds(id),
    first_seen_at TEXT NOT NULL,
    score REAL,
    importance TEXT
);
CREATE INDEX idx_seen_title ON seen_articles(title_norm);
CREATE INDEX idx_seen_first_seen ON seen_articles(first_seen_at);

CREATE TABLE deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url_hash TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    article_title TEXT NOT NULL,
    article_url TEXT NOT NULL,
    message_id TEXT,
    sent_at TEXT NOT NULL,
    status TEXT NOT NULL,
    error TEXT,
    score REAL,
    importance TEXT,
    UNIQUE (url_hash, channel_id)
);
CREATE INDEX idx_deliveries_channel ON deliveries(channel_id, sent_at DESC);

CREATE TABLE scheduler_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

const MIGRATION_V2: &str = r#"
CREATE TABLE theme_preferences (
    theme_id TEXT PRIMARY KEY REFERENCES themes(id) ON DELETE CASCADE,
    preference TEXT NOT NULL CHECK (preference IN ('like', 'pass')),
    updated_at TEXT NOT NULL
);
CREATE TABLE article_feedback (
    url_hash TEXT PRIMARY KEY,
    feedback TEXT NOT NULL CHECK (feedback IN ('useful', 'noise', 'follow')),
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_article_feedback_updated ON article_feedback(updated_at DESC);
"#;

pub struct Store {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FeedRow {
    pub id: String,
    pub name: String,
    pub site_url: Option<String>,
    pub feed_url: String,
    pub language: Option<String>,
    pub source_type: Option<String>,
    pub trust_level: Option<i64>,
    pub status: String,
    pub enabled: bool,
    pub consecutive_failures: i64,
    pub next_fetch_at: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub last_fetched_at: Option<String>,
    pub last_error: Option<String>,
    pub last_verified_at: Option<String>,
    pub themes: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChannelRow {
    pub id: String,
    pub guild_id: String,
    pub name: String,
    pub theme_id: Option<String>,
    pub category_id: Option<String>,
    pub mode: String,
    pub template: String,
    pub min_score: f64,
    pub max_articles_per_cycle: i64,
    pub max_article_age_hours: f64,
    pub digest_hour: Option<i64>,
    pub ping_role_id: Option<String>,
    /// Discord user snowflake to mention on high-importance articles.
    #[serde(default)]
    pub ping_user_id: Option<String>,
    /// Minimum importance that triggers the ping: "critical" (default),
    /// "high" (critical + high), or "off".
    #[serde(default = "default_ping_min_importance")]
    pub ping_min_importance: String,
    pub enabled: bool,
    pub last_digest_at: Option<String>,
}

fn default_ping_min_importance() -> String {
    "critical".to_string()
}

/// Input for `Store::record_seen_article`.
#[derive(Debug, Clone, Copy)]
pub struct SeenArticle<'a> {
    pub url_hash: &'a str,
    pub canonical_url: &'a str,
    pub title: &'a str,
    pub title_norm: &'a str,
    pub feed_id: Option<&'a str>,
    pub score: Option<f64>,
    pub importance: Option<&'a str>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ThemeRow {
    pub id: String,
    pub name: String,
    /// Curated scope note from the catalog — fed to the LLM relevance
    /// judge so "on-topic keyword, off-topic subject" gets dropped.
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub critical_keywords: Vec<String>,
    pub color_hex: Option<String>,
    pub preference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InterestAnswer {
    pub question_id: String,
    pub theme_id: String,
    pub keywords: Vec<String>,
    pub rating: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchPreferences {
    pub focus_types: Vec<String>,
    pub keywords: Vec<String>,
    pub excluded_keywords: Vec<String>,
    pub volume: String,
    /// Free-text context the user wrote about their interests (keywords,
    /// phrases, anything). Fed to the profile generator as data.
    #[serde(default)]
    pub notes: String,
    /// Discord + scoring: only these catalog theme ids (e.g. `cybersecurity`, `ai`).
    /// Empty = derive from interest answers, else all themes (legacy).
    #[serde(default)]
    pub active_theme_ids: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProfileRevision {
    pub id: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProfileDocuments {
    pub profile_markdown: String,
    pub keywords_markdown: String,
}

impl Default for WatchPreferences {
    fn default() -> Self {
        Self {
            focus_types: Vec::new(),
            keywords: Vec::new(),
            excluded_keywords: Vec::new(),
            volume: "balanced".into(),
            notes: String::new(),
            active_theme_ids: Vec::new(),
        }
    }
}

/// Themes with interest rating ≥ 2 on at least one question.
pub fn derive_active_theme_ids(answers: &[InterestAnswer]) -> Vec<String> {
    let mut best: std::collections::HashMap<&str, i64> = std::collections::HashMap::new();
    for answer in answers {
        best.entry(answer.theme_id.as_str())
            .and_modify(|r| *r = (*r).max(answer.rating))
            .or_insert(answer.rating);
    }
    let mut ids: Vec<String> = best
        .into_iter()
        .filter(|(_, rating)| *rating >= 2)
        .map(|(id, _)| id.to_string())
        .collect();
    ids.sort();
    ids
}

fn parse_json_array(s: &Option<String>) -> Vec<String> {
    s.as_deref()
        .and_then(|v| serde_json::from_str(v).ok())
        .unwrap_or_default()
}

/// One row for digest building — a seen article with its source name.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RecentArticle {
    pub title: String,
    pub url: String,
    pub source_name: String,
    pub first_seen_at: String,
    pub score: Option<f64>,
    pub importance: Option<String>,
    /// One-line "why it matters" captured at delivery time — reused by the
    /// weekly/daily digest so it never needs a second LLM pass.
    pub digest_note: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeliveryRow {
    pub id: i64,
    pub channel_id: String,
    pub article_title: String,
    pub article_url: String,
    pub message_id: Option<String>,
    pub sent_at: String,
    pub status: String,
    pub error: Option<String>,
    pub score: Option<f64>,
    pub importance: Option<String>,
    pub feedback: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct FeedHealthSummary {
    pub total: i64,
    pub active: i64,
    pub degraded: i64,
    pub dead: i64,
    pub never_fetched: i64,
    pub disabled: i64,
}

#[derive(Debug, Clone)]
pub struct SentStory {
    pub delivery_id: i64,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub title: String,
    pub feed_id: String,
    pub story_keys: Vec<String>,
    pub payload_json: Option<serde_json::Value>,
    pub related_sources: Vec<String>,
    pub sent_at: String,
}

/// Send attempts per (article, channel) before giving up.
pub const MAX_DELIVERY_ATTEMPTS: i64 = 3;

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct FeedbackMetrics {
    pub total: i64,
    pub useful: i64,
    pub noise: i64,
    pub follow: i64,
}

impl Store {
    /// The connection lock. A panic while it was held (in the engine or a
    /// caller) must not brick every later call until the app restarts:
    /// SQLite transactions already roll back on drop, so the data is sound.
    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn open(path: &Path) -> EngineResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> EngineResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> EngineResult<()> {
        let mut conn = self.lock();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;
        let current: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if current > SCHEMA_VERSION {
            return Err(crate::error::EngineError::Config(format!(
                "base créée par une version plus récente de Specula (schéma {current} > {SCHEMA_VERSION})"
            )));
        }
        let migrations: [&str; 10] = [
            MIGRATION_V1,
            MIGRATION_V2,
            MIGRATION_V3,
            MIGRATION_V4,
            MIGRATION_V5,
            MIGRATION_V6,
            MIGRATION_V7,
            MIGRATION_V8,
            MIGRATION_V9,
            MIGRATION_V10,
        ];
        for (idx, sql) in migrations.iter().enumerate() {
            let version = idx as i64 + 1;
            if current >= version {
                continue;
            }
            // One transaction per migration: a crash between the DDL and the
            // version row can no longer leave a half-applied, non-idempotent
            // ALTER TABLE that blocks every later start.
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![version, now_rfc3339()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    // ---------- feeds ----------

    /// Insert or update a feed and replace its theme links.
    pub fn upsert_feed(&self, feed: &crate::catalog::FeedDef) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO feeds (id, name, site_url, feed_url, language, source_type,
                trust_level, avg_publish_frequency_hours, status, enabled,
                consecutive_failures, last_verified_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'active',1,0,?9)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, site_url=excluded.site_url,
                feed_url=excluded.feed_url, language=excluded.language,
                source_type=excluded.source_type, trust_level=excluded.trust_level,
                avg_publish_frequency_hours=excluded.avg_publish_frequency_hours,
                last_verified_at=excluded.last_verified_at",
            params![
                feed.id,
                feed.name,
                feed.site_url.as_deref(),
                feed.feed_url,
                feed.language.as_deref(),
                feed.source_type.as_deref(),
                feed.trust_level,
                feed.avg_publish_frequency_hours,
                feed.last_verified_at.as_deref()
            ],
        )?;
        conn.execute(
            "DELETE FROM feed_themes WHERE feed_id = ?1",
            params![feed.id],
        )?;
        for t in &feed.themes {
            conn.execute(
                "INSERT OR IGNORE INTO feed_themes (feed_id, theme_id) VALUES (?1, ?2)",
                params![feed.id, t],
            )?;
        }
        Ok(())
    }

    /// Disables catalog feeds whose id is not in `keep` (feeds dropped from
    /// the catalog). User-imported feeds (`import-` ids) are never touched.
    pub fn disable_catalog_feeds_except(&self, keep: &[&str]) -> EngineResult<usize> {
        let conn = self.lock();
        let mut stmt =
            conn.prepare("SELECT id FROM feeds WHERE enabled = 1 AND id NOT LIKE 'import-%'")?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        drop(stmt);
        let mut n = 0;
        for id in ids.iter().filter(|id| !keep.contains(&id.as_str())) {
            n += conn.execute("UPDATE feeds SET enabled = 0 WHERE id = ?1", params![id])?;
        }
        Ok(n)
    }

    /// Adds a user-imported feed only when its canonical feed URL is new.
    /// Unlike catalog updates this intentionally never overwrites existing data.
    pub fn insert_imported_feed(&self, feed: &crate::catalog::FeedDef) -> EngineResult<bool> {
        let conn = self.lock();
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM feeds WHERE feed_url = ?1",
                params![feed.feed_url],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO feeds (id, name, site_url, feed_url, language, source_type,
                trust_level, avg_publish_frequency_hours, status, enabled,
                consecutive_failures, last_verified_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'active',1,0,?9)",
            params![
                feed.id,
                feed.name,
                feed.site_url.as_deref(),
                feed.feed_url,
                feed.language.as_deref(),
                feed.source_type.as_deref(),
                feed.trust_level,
                feed.avg_publish_frequency_hours,
                feed.last_verified_at.as_deref()
            ],
        )?;
        for theme in &feed.themes {
            conn.execute(
                "INSERT OR IGNORE INTO feed_themes (feed_id, theme_id) VALUES (?1, ?2)",
                params![feed.id, theme],
            )?;
        }
        Ok(true)
    }

    /// Feeds ready to fetch: enabled, not dead, backoff elapsed.
    pub fn eligible_feeds(&self) -> EngineResult<Vec<FeedRow>> {
        let conn = self.lock();
        let now = now_rfc3339();
        let mut stmt = conn.prepare(
            "SELECT f.id, f.name, f.site_url, f.feed_url, f.language, f.source_type,
                    f.trust_level, f.status, f.enabled, f.consecutive_failures,
                    f.next_fetch_at, f.etag, f.last_modified, f.last_fetched_at,
                    f.last_error, f.last_verified_at
             FROM feeds f
             WHERE f.enabled = 1 AND f.status != 'dead'
               AND (f.next_fetch_at IS NULL OR f.next_fetch_at <= ?1)",
        )?;
        let rows = stmt.query_map(params![now], feed_row_from)?;
        let mut feeds = Vec::new();
        for row in rows {
            feeds.push(row?);
        }
        drop(stmt);
        self.attach_themes(&conn, &mut feeds)?;
        Ok(feeds)
    }

    pub fn all_feeds(&self) -> EngineResult<Vec<FeedRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, site_url, feed_url, language, source_type, trust_level,
                    status, enabled, consecutive_failures, next_fetch_at, etag,
                    last_modified, last_fetched_at, last_error, last_verified_at
             FROM feeds ORDER BY id",
        )?;
        let rows = stmt.query_map([], feed_row_from)?;
        let mut feeds = Vec::new();
        for row in rows {
            feeds.push(row?);
        }
        drop(stmt);
        self.attach_themes(&conn, &mut feeds)?;
        Ok(feeds)
    }

    /// Snapshot of the operational state used by the dashboard. No health
    /// probe is made here; it reflects the last local fetch cycle only.
    pub fn feed_health_summary(&self) -> EngineResult<FeedHealthSummary> {
        let conn = self.lock();
        conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(status = 'active'), 0),
                    COALESCE(SUM(status = 'degraded'), 0),
                    COALESCE(SUM(status = 'dead'), 0),
                    COALESCE(SUM(last_fetched_at IS NULL), 0),
                    COALESCE(SUM(enabled = 0), 0)
             FROM feeds",
            [],
            |row| {
                Ok(FeedHealthSummary {
                    total: row.get(0)?,
                    active: row.get(1)?,
                    degraded: row.get(2)?,
                    dead: row.get(3)?,
                    never_fetched: row.get(4)?,
                    disabled: row.get(5)?,
                })
            },
        )
        .map_err(Into::into)
    }

    fn attach_themes(&self, conn: &Connection, feeds: &mut [FeedRow]) -> EngineResult<()> {
        let mut stmt = conn.prepare("SELECT theme_id FROM feed_themes WHERE feed_id = ?1")?;
        for f in feeds.iter_mut() {
            let themes = stmt
                .query_map(params![f.id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            f.themes = themes;
        }
        Ok(())
    }

    /// Record a successful fetch. `not_modified` = 304.
    pub fn mark_feed_success(
        &self,
        id: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
        not_modified: bool,
    ) -> EngineResult<()> {
        let conn = self.lock();
        let now = now_rfc3339();
        conn.execute(
            "UPDATE feeds SET
                consecutive_failures = 0,
                status = 'active',
                next_fetch_at = NULL,
                last_error = NULL,
                last_fetched_at = ?2,
                etag = COALESCE(?3, etag),
                last_modified = COALESCE(?4, last_modified)
             WHERE id = ?1",
            params![id, now, etag, last_modified],
        )?;
        let _ = not_modified;
        Ok(())
    }

    /// Exponential backoff on failure: 5min * 2^(failures-1), capped at 6h.
    /// degraded at 3 consecutive failures, dead at 10.
    pub fn mark_feed_failure(&self, id: &str, error: &str) -> EngineResult<()> {
        let conn = self.lock();
        // last_fetched_at is only set on success: it drives the first-fetch
        // anti-flood policy and must reflect a real content fetch.
        conn.execute(
            "UPDATE feeds SET
                consecutive_failures = consecutive_failures + 1,
                last_error = ?2
             WHERE id = ?1",
            params![id, error],
        )?;
        let (failures,): (i64,) = conn.query_row(
            "SELECT consecutive_failures FROM feeds WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?,)),
        )?;
        let status = if failures >= 10 {
            "dead"
        } else if failures >= 3 {
            "degraded"
        } else {
            "active"
        };
        let backoff_secs =
            (300i64 * 2i64.saturating_pow((failures - 1).clamp(0, 6) as u32)).min(6 * 3600);
        let next = OffsetDateTimePlus::from_now_secs(backoff_secs);
        conn.execute(
            "UPDATE feeds SET status = ?2, next_fetch_at = ?3 WHERE id = ?1",
            params![id, status, next],
        )?;
        Ok(())
    }

    // ---------- dedup / seen ----------

    /// Returns true if this canonical URL was never seen. Records the hash.
    pub fn check_and_record_url(&self, url_hash: &str, _canonical_url: &str) -> EngineResult<bool> {
        let conn = self.lock();
        let exists: Option<String> = conn
            .query_row(
                "SELECT url_hash FROM dedup_hashes WHERE url_hash = ?1",
                params![url_hash],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO dedup_hashes (url_hash, first_seen_at) VALUES (?1, ?2)",
            params![url_hash, now_rfc3339()],
        )?;
        Ok(true)
    }

    /// Read-only twin of [`check_and_record_url`] for previews.
    pub fn is_url_seen(&self, url_hash: &str) -> EngineResult<bool> {
        let conn = self.lock();
        let exists: Option<String> = conn
            .query_row(
                "SELECT url_hash FROM dedup_hashes WHERE url_hash = ?1",
                params![url_hash],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    /// Record a seen article (after check_and_record_url returned true).
    pub fn record_seen_article(&self, article: &SeenArticle<'_>) -> EngineResult<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO seen_articles
                (url_hash, canonical_url, title, title_norm, feed_id, first_seen_at, score, importance)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                article.url_hash,
                article.canonical_url,
                article.title,
                article.title_norm,
                article.feed_id,
                now_rfc3339(),
                article.score,
                article.importance
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Recent normalized titles for similarity checks (dedup window).
    /// `(title, feed_id)` of articles actually sent since `since_rfc3339`
    /// (digests excluded): a later article on the same story from another
    /// feed is skipped against these.
    pub fn recent_sent_titles(
        &self,
        since_rfc3339: &str,
        limit: usize,
    ) -> EngineResult<Vec<(String, String)>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT d.article_title, COALESCE(s.feed_id, '')
             FROM deliveries d LEFT JOIN seen_articles s ON s.url_hash = d.url_hash
             WHERE d.status = 'sent' AND COALESCE(d.importance, '') != 'digest'
               AND d.sent_at >= ?1
             ORDER BY d.sent_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![since_rfc3339, limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------- deliveries ----------

    /// Insert a pending delivery. Returns Ok(Some(id)) or Ok(None) if the same
    /// article was already delivered to this channel (UNIQUE url_hash+channel_id).
    pub fn delivery_begin(
        &self,
        url_hash: &str,
        channel_id: &str,
        title: &str,
        url: &str,
        score: Option<f64>,
        importance: Option<&str>,
    ) -> EngineResult<Option<i64>> {
        let conn = self.lock();
        match conn.execute(
            "INSERT INTO deliveries
                (url_hash, channel_id, article_title, article_url, sent_at, status, score, importance, attempts)
             VALUES (?1,?2,?3,?4,?5,'pending',?6,?7,1)",
            params![url_hash, channel_id, title, url, now_rfc3339(), score, importance],
        ) {
            Ok(_) => Ok(Some(conn.last_insert_rowid())),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                // A transient failure (network, 5xx, rate limit) is retried a
                // few times. "interrupted" rows are never retried: the message
                // may have reached Discord before the crash.
                let retried = conn.execute(
                    "UPDATE deliveries SET status='pending', attempts=attempts+1,
                            sent_at=?3, error=NULL
                     WHERE url_hash=?1 AND channel_id=?2 AND status='failed'
                       AND COALESCE(error,'') != 'interrupted'
                       AND NOT (COALESCE(error,'') LIKE 'Discord API error 4%'
                                AND COALESCE(error,'') NOT LIKE 'Discord API error 429%')
                       AND attempts < ?4",
                    params![url_hash, channel_id, now_rfc3339(), MAX_DELIVERY_ATTEMPTS],
                )?;
                if retried == 0 {
                    return Ok(None);
                }
                let id: i64 = conn.query_row(
                    "SELECT id FROM deliveries WHERE url_hash=?1 AND channel_id=?2",
                    params![url_hash, channel_id],
                    |r| r.get(0),
                )?;
                Ok(Some(id))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Story memory attached to a delivery: merge keys, sent payload,
    /// representative feed. Used to fold later sources into the same message.
    pub fn delivery_set_story(
        &self,
        id: i64,
        story_keys: &[String],
        payload_json: &serde_json::Value,
        source_feed_id: &str,
        related_sources: &[String],
    ) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE deliveries SET story_keys=?2, payload_json=?3, source_feed_id=?4,
                    related_sources=?5 WHERE id=?1",
            params![
                id,
                serde_json::to_string(story_keys)?,
                payload_json.to_string(),
                source_feed_id,
                serde_json::to_string(related_sources)?
            ],
        )?;
        Ok(())
    }

    /// Sent stories of the window, newest first, for cross-cycle merging.
    pub fn recent_sent_stories(
        &self,
        since_rfc3339: &str,
        limit: usize,
    ) -> EngineResult<Vec<SentStory>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT d.id, d.channel_id, d.message_id, d.article_title,
                    COALESCE(d.source_feed_id, s.feed_id, ''), d.story_keys,
                    d.payload_json, d.related_sources, d.sent_at
             FROM deliveries d LEFT JOIN seen_articles s ON s.url_hash = d.url_hash
             WHERE d.status = 'sent' AND COALESCE(d.importance, '') != 'digest'
               AND d.sent_at >= ?1
             ORDER BY d.sent_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![since_rfc3339, limit as i64], |r| {
            let keys: Option<String> = r.get(5)?;
            let payload: Option<String> = r.get(6)?;
            let related: Option<String> = r.get(7)?;
            Ok(SentStory {
                delivery_id: r.get(0)?,
                channel_id: r.get(1)?,
                message_id: r.get(2)?,
                title: r.get(3)?,
                feed_id: r.get(4)?,
                story_keys: keys
                    .and_then(|k| serde_json::from_str(&k).ok())
                    .unwrap_or_default(),
                payload_json: payload.and_then(|p| serde_json::from_str(&p).ok()),
                related_sources: related
                    .and_then(|k| serde_json::from_str(&k).ok())
                    .unwrap_or_default(),
                sent_at: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// After a Discord message edit: remember the new payload and sources.
    pub fn delivery_update_related(
        &self,
        id: i64,
        payload_json: &serde_json::Value,
        related_sources: &[String],
    ) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE deliveries SET payload_json=?2, related_sources=?3 WHERE id=?1",
            params![
                id,
                payload_json.to_string(),
                serde_json::to_string(related_sources)?
            ],
        )?;
        Ok(())
    }

    /// Attach the one-line "why it matters" to a pending/sent delivery so the
    /// weekly digest can reuse it without a second LLM pass.
    pub fn delivery_set_note(&self, id: i64, note: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE deliveries SET digest_note=?2 WHERE id=?1",
            params![id, note.chars().take(300).collect::<String>()],
        )?;
        Ok(())
    }

    pub fn delivery_confirm(&self, id: i64, message_id: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE deliveries SET status='sent', message_id=?2, sent_at=?3 WHERE id=?1",
            params![id, message_id, now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn delivery_fail(&self, id: i64, error: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE deliveries SET status='failed', error=?2 WHERE id=?1",
            params![id, error],
        )?;
        Ok(())
    }

    /// At-most-once semantics: pending deliveries left by a crash are marked
    /// failed('interrupted') and never retried.
    pub fn mark_interrupted_deliveries(&self) -> EngineResult<usize> {
        let conn = self.lock();
        let n = conn.execute(
            "UPDATE deliveries SET status='failed', error='interrupted'
             WHERE status='pending'",
            [],
        )?;
        Ok(n)
    }

    pub fn deliveries_for_channel(
        &self,
        channel_id: &str,
        limit: usize,
    ) -> EngineResult<Vec<DeliveryRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT d.id, d.channel_id, d.article_title, d.article_url, d.message_id, d.sent_at,
                    d.status, d.error, d.score, d.importance, f.feedback
             FROM deliveries d LEFT JOIN article_feedback f ON f.url_hash=d.url_hash
             WHERE d.channel_id = ?1 ORDER BY d.sent_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![channel_id, limit as i64], |r| {
            Ok(DeliveryRow {
                id: r.get(0)?,
                channel_id: r.get(1)?,
                article_title: r.get(2)?,
                article_url: r.get(3)?,
                message_id: r.get(4)?,
                sent_at: r.get(5)?,
                status: r.get(6)?,
                error: r.get(7)?,
                score: r.get(8)?,
                importance: r.get(9)?,
                feedback: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------- themes ----------

    pub fn upsert_theme(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
        keywords: &[String],
        critical_keywords: &[String],
        color_hex: Option<&str>,
    ) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO themes (id, name, description, keywords, critical_keywords, color_hex, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, description=excluded.description,
                keywords=excluded.keywords,
                critical_keywords=excluded.critical_keywords,
                color_hex=excluded.color_hex",
            params![
                id,
                name,
                description,
                serde_json::to_string(keywords).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(critical_keywords).unwrap_or_else(|_| "[]".into()),
                color_hex,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn themes(&self) -> EngineResult<Vec<ThemeRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT t.id, t.name, t.description, t.keywords, t.critical_keywords, t.color_hex, p.preference
             FROM themes t LEFT JOIN theme_preferences p ON p.theme_id=t.id ORDER BY t.name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ThemeRow {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                keywords: parse_json_array(&r.get::<_, Option<String>>(3)?),
                critical_keywords: parse_json_array(&r.get::<_, Option<String>>(4)?),
                color_hex: r.get(5)?,
                preference: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------- channels ----------

    pub fn upsert_channel(&self, c: &ChannelRow) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO channels
                (id, guild_id, name, theme_id, category_id, mode, template, min_score,
                 max_articles_per_cycle, max_article_age_hours, digest_hour,
                 ping_role_id, ping_user_id, ping_min_importance, enabled, last_digest_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(id) DO UPDATE SET
                guild_id=excluded.guild_id, name=excluded.name,
                theme_id=excluded.theme_id, category_id=excluded.category_id,
                mode=excluded.mode, template=excluded.template,
                min_score=excluded.min_score,
                max_articles_per_cycle=excluded.max_articles_per_cycle,
                max_article_age_hours=excluded.max_article_age_hours,
                digest_hour=excluded.digest_hour, ping_role_id=excluded.ping_role_id,
                ping_user_id=excluded.ping_user_id,
                ping_min_importance=excluded.ping_min_importance,
                enabled=excluded.enabled, last_digest_at=excluded.last_digest_at",
            params![
                c.id,
                c.guild_id,
                c.name,
                c.theme_id,
                c.category_id,
                c.mode,
                c.template,
                c.min_score,
                c.max_articles_per_cycle,
                c.max_article_age_hours,
                c.digest_hour,
                c.ping_role_id,
                c.ping_user_id,
                c.ping_min_importance,
                c.enabled as i64,
                c.last_digest_at
            ],
        )?;
        Ok(())
    }

    pub fn channels(&self, enabled_only: bool) -> EngineResult<Vec<ChannelRow>> {
        let conn = self.lock();
        let cols = "id, guild_id, name, theme_id, category_id, mode, template, min_score,
                    max_articles_per_cycle, max_article_age_hours, digest_hour,
                    ping_role_id, ping_user_id, ping_min_importance, enabled, last_digest_at";
        let sql = if enabled_only {
            format!("SELECT {cols} FROM channels WHERE enabled = 1 ORDER BY name")
        } else {
            format!("SELECT {cols} FROM channels ORDER BY name")
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(ChannelRow {
                id: r.get(0)?,
                guild_id: r.get(1)?,
                name: r.get(2)?,
                theme_id: r.get(3)?,
                category_id: r.get(4)?,
                mode: r.get(5)?,
                template: r.get(6)?,
                min_score: r.get(7)?,
                max_articles_per_cycle: r.get(8)?,
                max_article_age_hours: r.get(9)?,
                digest_hour: r.get(10)?,
                ping_role_id: r.get(11)?,
                ping_user_id: r.get(12)?,
                ping_min_importance: r.get(13)?,
                enabled: r.get::<_, i64>(14)? != 0,
                last_digest_at: r.get(15)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Find a channel row by Discord snowflake id.
    pub fn channel_by_id(&self, id: &str) -> EngineResult<Option<ChannelRow>> {
        let all = self.channels(false)?;
        Ok(all.into_iter().find(|c| c.id == id))
    }

    // ---------- scheduler state ----------

    pub fn state_get(&self, key: &str) -> EngineResult<Option<String>> {
        let conn = self.lock();
        conn.query_row(
            "SELECT value FROM scheduler_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn state_set(&self, key: &str, value: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO scheduler_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Articles seen since `since_rfc3339`, optionally filtered to one theme
    /// (via feed_themes). Feeds the daily/weekly digest channels (§4.10).
    pub fn recent_articles_for_theme(
        &self,
        theme_id: Option<&str>,
        since_rfc3339: &str,
        limit: i64,
    ) -> EngineResult<Vec<RecentArticle>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.title, s.canonical_url, COALESCE(f.name, ''), s.first_seen_at,
                    s.score, s.importance, NULL
             FROM seen_articles s
             LEFT JOIN feeds f ON f.id = s.feed_id
             WHERE s.first_seen_at >= ?2
               AND (?1 IS NULL OR s.feed_id IN
                   (SELECT feed_id FROM feed_themes WHERE theme_id = ?1))
             ORDER BY s.importance = 'critical' DESC,
                      s.score IS NULL, s.score DESC,
                      s.first_seen_at DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![theme_id, since_rfc3339, limit], |r| {
            Ok(RecentArticle {
                title: r.get(0)?,
                url: r.get(1)?,
                source_name: r.get(2)?,
                first_seen_at: r.get(3)?,
                score: r.get(4)?,
                importance: r.get(5)?,
                digest_note: None,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Articles actually delivered to themed channels since `since`,
    /// deduplicated by url_hash across channels — the curated digest only
    /// surfaces what passed scoring and the relevance judge.
    pub fn recent_delivered_articles(
        &self,
        theme_id: Option<&str>,
        since_rfc3339: &str,
        limit: i64,
    ) -> EngineResult<Vec<RecentArticle>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.title, s.canonical_url, COALESCE(f.name, ''), s.first_seen_at,
                    MAX(d.score),
                    CASE MAX(CASE d.importance
                         WHEN 'critical' THEN 3 WHEN 'high' THEN 2 WHEN 'normal' THEN 1 ELSE 0 END)
                      WHEN 3 THEN 'critical' WHEN 2 THEN 'high' WHEN 1 THEN 'normal' ELSE 'low' END,
                    MAX(d.digest_note)
             FROM seen_articles s
             JOIN deliveries d ON d.url_hash = s.url_hash AND d.status = 'sent'
             LEFT JOIN feeds f ON f.id = s.feed_id
             WHERE s.first_seen_at >= ?2
               AND (?1 IS NULL OR s.feed_id IN
                   (SELECT feed_id FROM feed_themes WHERE theme_id = ?1))
             GROUP BY s.url_hash
             ORDER BY MAX(CASE d.importance
                 WHEN 'critical' THEN 3 WHEN 'high' THEN 2 WHEN 'normal' THEN 1 ELSE 0 END) DESC,
                 MAX(d.score) DESC,
                 s.first_seen_at DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![theme_id, since_rfc3339, limit], |r| {
            Ok(RecentArticle {
                title: r.get(0)?,
                url: r.get(1)?,
                source_name: r.get(2)?,
                first_seen_at: r.get(3)?,
                score: r.get(4)?,
                importance: r.get(5)?,
                digest_note: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Latest deliveries across all channels — powers the UI history screen.
    pub fn recent_deliveries(&self, limit: i64) -> EngineResult<Vec<DeliveryRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT d.id, d.channel_id, d.article_title, d.article_url, d.message_id, d.sent_at,
                    d.status, d.error, d.score, d.importance, f.feedback
             FROM deliveries d LEFT JOIN article_feedback f ON f.url_hash=d.url_hash
             ORDER BY d.sent_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(DeliveryRow {
                id: r.get(0)?,
                channel_id: r.get(1)?,
                article_title: r.get(2)?,
                article_url: r.get(3)?,
                message_id: r.get(4)?,
                sent_at: r.get(5)?,
                status: r.get(6)?,
                error: r.get(7)?,
                score: r.get(8)?,
                importance: r.get(9)?,
                feedback: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_theme_preference(&self, theme_id: &str, preference: &str) -> EngineResult<()> {
        let conn = self.lock();
        if preference == "like" || preference == "pass" {
            conn.execute(
                "INSERT INTO theme_preferences(theme_id, preference, updated_at) VALUES (?1,?2,?3)
                 ON CONFLICT(theme_id) DO UPDATE SET preference=excluded.preference, updated_at=excluded.updated_at",
                params![theme_id, preference, now_rfc3339()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM theme_preferences WHERE theme_id=?1",
                params![theme_id],
            )?;
        }
        Ok(())
    }

    pub fn replace_interest_answers(&self, answers: &[InterestAnswer]) -> EngineResult<()> {
        if answers.len() > 40
            || answers.iter().any(|answer| {
                answer.question_id.trim().is_empty()
                    || answer.question_id.len() > 100
                    || answer.rating < 0
                    || answer.rating > 3
                    || answer.keywords.len() > 20
            })
        {
            return Err(crate::error::EngineError::Other(
                "Invalid interest profile".into(),
            ));
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM interest_answers", [])?;
        for answer in answers {
            tx.execute(
                "INSERT INTO interest_answers(question_id, theme_id, keywords, rating, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    answer.question_id,
                    answer.theme_id,
                    serde_json::to_string(&answer.keywords).unwrap_or_else(|_| "[]".into()),
                    answer.rating,
                    now_rfc3339()
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn interest_answers(&self) -> EngineResult<Vec<InterestAnswer>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT question_id, theme_id, keywords, rating FROM interest_answers ORDER BY question_id",
        )?;
        let rows = stmt.query_map([], |row| {
            let keywords_json: String = row.get(2)?;
            Ok(InterestAnswer {
                question_id: row.get(0)?,
                theme_id: row.get(1)?,
                keywords: serde_json::from_str(&keywords_json).unwrap_or_default(),
                rating: row.get(3)?,
            })
        })?;
        let mut answers = Vec::new();
        for row in rows {
            answers.push(row?);
        }
        Ok(answers)
    }

    pub fn interest_answers_by_theme(
        &self,
    ) -> EngineResult<std::collections::HashMap<String, Vec<InterestAnswer>>> {
        let mut by_theme: std::collections::HashMap<String, Vec<InterestAnswer>> =
            std::collections::HashMap::new();
        for answer in self.interest_answers()? {
            by_theme
                .entry(answer.theme_id.clone())
                .or_default()
                .push(answer);
        }
        Ok(by_theme)
    }

    pub fn save_watch_preferences(&self, preferences: &WatchPreferences) -> EngineResult<()> {
        let valid_focus = ["incidents", "releases", "research", "guides", "industry"];
        let valid_volume = ["essential", "balanced", "complete"];
        let valid_terms = |terms: &[String]| {
            terms.len() <= 20
                && terms.iter().all(|term| {
                    let term = term.trim();
                    !term.is_empty() && term.chars().count() <= 60
                })
        };
        if preferences.focus_types.len() > 3
            || preferences
                .focus_types
                .iter()
                .any(|kind| !valid_focus.contains(&kind.as_str()))
            || !valid_volume.contains(&preferences.volume.as_str())
            || !valid_terms(&preferences.keywords)
            || !valid_terms(&preferences.excluded_keywords)
            || preferences.notes.chars().count() > 4_000
            || preferences.active_theme_ids.len() > 8
            || preferences
                .active_theme_ids
                .iter()
                .any(|id| id.len() > 80 || id.trim().is_empty())
        {
            return Err(crate::error::EngineError::Other(
                "Invalid watch preferences".into(),
            ));
        }

        let profile = serde_json::to_string(preferences)
            .map_err(|error| crate::error::EngineError::Other(error.to_string()))?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let current: Option<String> = tx
            .query_row(
                "SELECT profile FROM watch_preferences WHERE id=1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(current) = current {
            tx.execute(
                "INSERT INTO profile_revisions(profile, created_at) VALUES (?1, ?2)",
                params![current, now_rfc3339()],
            )?;
        }
        tx.execute(
            "INSERT INTO watch_preferences(id, profile, updated_at) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET profile=excluded.profile, updated_at=excluded.updated_at",
            params![profile, now_rfc3339()],
        )?;
        tx.execute(
            "DELETE FROM profile_revisions WHERE id NOT IN (SELECT id FROM profile_revisions ORDER BY id DESC LIMIT 12)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn watch_preferences(&self) -> EngineResult<WatchPreferences> {
        let conn = self.lock();
        let profile: Option<String> = conn
            .query_row(
                "SELECT profile FROM watch_preferences WHERE id=1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(profile
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    /// Theme ids used for Discord provisioning and realtime delivery.
    pub fn active_theme_ids(&self) -> EngineResult<Vec<String>> {
        let prefs = self.watch_preferences()?;
        if !prefs.active_theme_ids.is_empty() {
            return Ok(prefs.active_theme_ids);
        }
        let derived = derive_active_theme_ids(&self.interest_answers()?);
        if !derived.is_empty() {
            return Ok(derived);
        }
        Ok(self.themes()?.into_iter().map(|theme| theme.id).collect())
    }

    pub fn profile_revisions(&self) -> EngineResult<Vec<ProfileRevision>> {
        let conn = self.lock();
        let mut statement =
            conn.prepare("SELECT id, created_at FROM profile_revisions ORDER BY id DESC LIMIT 12")?;
        let rows = statement.query_map([], |row| {
            Ok(ProfileRevision {
                id: row.get(0)?,
                created_at: row.get(1)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn restore_profile_revision(&self, id: i64) -> EngineResult<WatchPreferences> {
        let conn = self.lock();
        let profile: String = conn.query_row(
            "SELECT profile FROM profile_revisions WHERE id=?1",
            params![id],
            |row| row.get(0),
        )?;
        let preferences: WatchPreferences = serde_json::from_str(&profile)?;
        drop(conn);
        self.save_watch_preferences(&preferences)?;
        Ok(preferences)
    }

    /// Write a readable export of the local watch profile. SQLite remains the
    /// source used by the engine; these files are always regenerated from it.
    pub fn write_profile_snapshot(&self, data_dir: &Path) -> EngineResult<()> {
        let answers = self.interest_answers()?;
        let preferences = self.watch_preferences()?;
        let themes = self.themes()?;
        let feedback = self.feedback_metrics()?;
        let theme_deltas = self.theme_feedback_deltas()?;
        let generated_at = now_rfc3339();

        let profile = serde_json::json!({
            "format_version": 1,
            "generated_at": generated_at,
            "managed_by": "Specula",
            "notice": "Generated file. Manual edits are not imported; update the profile in Specula.",
            "source_of_truth": "local SQLite database",
            "interests": answers,
            "preferences": preferences,
            "theme_preferences": themes.iter().filter_map(|theme| {
                theme.preference.as_ref().map(|preference| serde_json::json!({
                    "theme_id": theme.id,
                    "theme": theme.name,
                    "preference": preference,
                }))
            }).collect::<Vec<_>>(),
            "learning": {
                "article_feedback": feedback,
                "theme_score_adjustments": theme_deltas,
            },
        });
        let json = serde_json::to_vec_pretty(&profile)?;
        let markdown =
            render_profile_markdown(&generated_at, &answers, &preferences, &themes, &feedback);

        std::fs::create_dir_all(data_dir)?;
        write_profile_snapshot_file(&data_dir.join("specula-profile.json"), &json)?;
        let profile_path = data_dir.join("specula-profile.md");
        let keywords_path = data_dir.join("specula-keywords.md");
        if !profile_path.exists() {
            write_profile_snapshot_file(&profile_path, markdown.as_bytes())?;
        }
        if !keywords_path.exists() {
            write_profile_snapshot_file(
                &keywords_path,
                "# Mots-clés et signaux\n\nLe profil est en cours de préparation.\n".as_bytes(),
            )?;
        }
        Ok(())
    }

    pub fn write_profile_documents(
        &self,
        data_dir: &Path,
        profile: &str,
        keywords: &str,
    ) -> EngineResult<()> {
        std::fs::create_dir_all(data_dir)?;
        write_profile_snapshot_file(&data_dir.join("specula-profile.md"), profile.as_bytes())?;
        write_profile_snapshot_file(&data_dir.join("specula-keywords.md"), keywords.as_bytes())
    }

    pub fn read_profile_documents(&self, data_dir: &Path) -> EngineResult<ProfileDocuments> {
        let profile_path = data_dir.join("specula-profile.md");
        let keywords_path = data_dir.join("specula-keywords.md");
        let profile_markdown = std::fs::read_to_string(&profile_path).map_err(|e| {
            crate::error::EngineError::Other(format!("cannot read {}: {e}", profile_path.display()))
        })?;
        let keywords_markdown = std::fs::read_to_string(&keywords_path).map_err(|e| {
            crate::error::EngineError::Other(format!(
                "cannot read {}: {e}",
                keywords_path.display()
            ))
        })?;
        Ok(ProfileDocuments {
            profile_markdown,
            keywords_markdown,
        })
    }

    /// Deterministic profile copy (no LLM) from SQLite state.
    pub fn fallback_profile_documents(&self) -> EngineResult<ProfileDocuments> {
        let answers = self.interest_answers()?;
        let preferences = self.watch_preferences()?;
        let themes = self.themes()?;
        let feedback = self.feedback_metrics()?;
        let generated_at = now_rfc3339();
        Ok(ProfileDocuments {
            profile_markdown: render_profile_markdown(
                &generated_at,
                &answers,
                &preferences,
                &themes,
                &feedback,
            ),
            keywords_markdown: render_keywords_markdown(&answers, &preferences),
        })
    }

    pub fn set_article_feedback(&self, article_url: &str, feedback: &str) -> EngineResult<()> {
        let url_hash = crate::dedup::url_hash(&crate::dedup::canonicalize_url(article_url));
        let conn = self.lock();
        if feedback == "useful" || feedback == "noise" || feedback == "follow" {
            conn.execute(
                "INSERT INTO article_feedback(url_hash, feedback, updated_at) VALUES (?1,?2,?3)
                 ON CONFLICT(url_hash) DO UPDATE SET feedback=excluded.feedback, updated_at=excluded.updated_at",
                params![url_hash, feedback, now_rfc3339()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM article_feedback WHERE url_hash=?1",
                params![url_hash],
            )?;
        }
        Ok(())
    }

    /// Upsert feedback collected from Discord reactions/replies. `feedback`
    /// may be None when only a comment is provided: a fresh row then defaults
    /// to 'noise' (replying to an embed is a negative signal in practice),
    /// while an existing row keeps its rating.
    pub fn record_article_feedback(
        &self,
        article_url: &str,
        feedback: Option<&str>,
        comment: Option<&str>,
    ) -> EngineResult<()> {
        let feedback = feedback.filter(|f| matches!(*f, "useful" | "noise" | "follow"));
        let url_hash = crate::dedup::url_hash(&crate::dedup::canonicalize_url(article_url));
        let conn = self.lock();
        conn.execute(
            "INSERT INTO article_feedback(url_hash, feedback, comment, updated_at)
             VALUES (?1, COALESCE(?2, 'noise'), ?3, ?4)
             ON CONFLICT(url_hash) DO UPDATE SET
                feedback = COALESCE(?2, article_feedback.feedback),
                comment = COALESCE(?3, article_feedback.comment),
                updated_at = excluded.updated_at",
            params![url_hash, feedback, comment, now_rfc3339()],
        )?;
        Ok(())
    }

    /// Recent reader comments attached to deliveries, newest first — fed to
    /// the LLM relevance judge so it learns what the reader dislikes.
    pub fn recent_feedback_notes(&self, limit: usize) -> EngineResult<Vec<String>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT d.article_title, af.comment
             FROM article_feedback af
             JOIN deliveries d ON d.url_hash = af.url_hash
             WHERE af.comment IS NOT NULL AND af.comment != ''
             ORDER BY af.updated_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(format!(
                "« {} » : {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn feedback_metrics(&self) -> EngineResult<FeedbackMetrics> {
        let conn = self.lock();
        conn.query_row(
            "SELECT COUNT(*), SUM(feedback='useful'), SUM(feedback='noise'), SUM(feedback='follow') FROM article_feedback",
            [], |r| Ok(FeedbackMetrics { total: r.get::<_, i64>(0)?, useful: r.get::<_, Option<i64>>(1)?.unwrap_or(0), noise: r.get::<_, Option<i64>>(2)?.unwrap_or(0), follow: r.get::<_, Option<i64>>(3)?.unwrap_or(0) }),
        ).map_err(Into::into)
    }

    /// Small, bounded per-theme learning signal based on explicit article ratings.
    pub fn theme_feedback_deltas(&self) -> EngineResult<std::collections::HashMap<String, f64>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT ft.theme_id,
                    MAX(-0.10, MIN(0.10,
                        (COUNT(DISTINCT CASE WHEN af.feedback='useful' THEN af.url_hash END)
                        - COUNT(DISTINCT CASE WHEN af.feedback='noise' THEN af.url_hash END)) * 0.02
                        + COUNT(DISTINCT CASE WHEN af.feedback='follow' THEN af.url_hash END) * 0.01))
             FROM feed_themes ft
             JOIN seen_articles s ON s.feed_id=ft.feed_id
             JOIN article_feedback af ON af.url_hash=s.url_hash
             GROUP BY ft.theme_id",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut deltas = std::collections::HashMap::new();
        for row in rows {
            let (theme_id, delta) = row?;
            deltas.insert(theme_id, delta);
        }
        Ok(deltas)
    }

    /// Enable/disable a catalog feed locally.
    pub fn set_feed_enabled(&self, id: &str, enabled: bool) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE feeds SET enabled = ?2 WHERE id = ?1",
            params![id, enabled as i64],
        )?;
        Ok(())
    }

    /// Remove a channel configuration entirely.
    pub fn delete_channel(&self, id: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM channels WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Remove channel rows by (guild_id, name). Provisioning calls this
    /// before upserting: a Discord channel recreated under a new id would
    /// otherwise violate UNIQUE(guild_id, name).
    pub fn delete_channel_named(&self, guild_id: &str, name: &str) -> EngineResult<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM channels WHERE guild_id = ?1 AND name = ?2",
            params![guild_id, name],
        )?;
        Ok(())
    }

    // ---------- maintenance ----------

    /// Retention policy: deliveries and seen_articles older than `days` are
    /// purged. dedup_hashes survive → dedup never breaks.
    pub fn purge_older_than(&self, days: i64) -> EngineResult<(usize, usize)> {
        let conn = self.lock();
        let cutoff = OffsetDateTimePlus::from_now_secs(-days * 86400);
        let n_del = conn.execute("DELETE FROM deliveries WHERE sent_at < ?1", params![cutoff])?;
        let n_seen = conn.execute(
            "DELETE FROM seen_articles WHERE first_seen_at < ?1",
            params![cutoff],
        )?;
        Ok((n_del, n_seen))
    }
}

const MIGRATION_V3: &str = r#"
CREATE TABLE interest_answers (
    question_id TEXT PRIMARY KEY,
    theme_id TEXT NOT NULL REFERENCES themes(id) ON DELETE CASCADE,
    keywords TEXT NOT NULL,
    rating INTEGER NOT NULL CHECK (rating BETWEEN 0 AND 3),
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_interest_answers_theme ON interest_answers(theme_id);
"#;

const MIGRATION_V4: &str = r#"
CREATE TABLE watch_preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    profile TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"#;

const MIGRATION_V5: &str = r#"
CREATE TABLE profile_revisions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile TEXT NOT NULL,
    created_at TEXT NOT NULL
);
"#;

const MIGRATION_V6: &str = r#"
ALTER TABLE themes ADD COLUMN description TEXT;
"#;

const MIGRATION_V7: &str = r#"
ALTER TABLE channels ADD COLUMN ping_user_id TEXT;
ALTER TABLE channels ADD COLUMN ping_min_importance TEXT NOT NULL DEFAULT 'critical';
"#;

const MIGRATION_V8: &str = r#"
ALTER TABLE article_feedback ADD COLUMN comment TEXT;
"#;

const MIGRATION_V9: &str = r#"
ALTER TABLE deliveries ADD COLUMN digest_note TEXT;
"#;

/// Story memory for cross-cycle merging (CVE ids, named products), the sent
/// payload so a later source can be appended by editing the Discord message,
/// and a retry counter for transient send failures.
const MIGRATION_V10: &str = r#"
ALTER TABLE deliveries ADD COLUMN story_keys TEXT;
ALTER TABLE deliveries ADD COLUMN payload_json TEXT;
ALTER TABLE deliveries ADD COLUMN related_sources TEXT;
ALTER TABLE deliveries ADD COLUMN source_feed_id TEXT;
ALTER TABLE deliveries ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;
"#;

fn render_keywords_markdown(answers: &[InterestAnswer], preferences: &WatchPreferences) -> String {
    let mut markdown = String::from("# Mots-clés et signaux\n\n");
    let mut by_theme: std::collections::BTreeMap<&str, Vec<&str>> =
        std::collections::BTreeMap::new();
    for answer in answers.iter().filter(|a| a.rating >= 2) {
        for keyword in &answer.keywords {
            by_theme
                .entry(answer.theme_id.as_str())
                .or_default()
                .push(keyword.as_str());
        }
    }
    if by_theme.is_empty() {
        markdown.push_str("Aucun signal fort pour le moment.\n");
    } else {
        for (theme_id, terms) in by_theme {
            markdown.push_str(&format!("\n### {theme_id}\n"));
            let mut seen = std::collections::BTreeSet::new();
            for term in terms {
                if seen.insert(term.to_lowercase()) {
                    markdown.push_str(&format!("\n- {}", markdown_safe(term)));
                }
            }
            markdown.push('\n');
        }
    }
    if !preferences.keywords.is_empty() {
        markdown.push_str("\n## Prioritaires (saisie libre)\n");
        for term in &preferences.keywords {
            markdown.push_str(&format!("\n- {}", markdown_safe(term)));
        }
        markdown.push('\n');
    }
    if !preferences.excluded_keywords.is_empty() {
        markdown.push_str("\n## À réduire\n");
        for term in &preferences.excluded_keywords {
            markdown.push_str(&format!("\n- {}", markdown_safe(term)));
        }
        markdown.push('\n');
    }
    markdown
}

fn render_profile_markdown(
    generated_at: &str,
    answers: &[InterestAnswer],
    preferences: &WatchPreferences,
    themes: &[ThemeRow],
    feedback: &FeedbackMetrics,
) -> String {
    let mut markdown = format!(
        "# Mon profil de veille\n\nGénéré par Specula le {generated_at}.\n\nLes réponses dans l’application font foi. Ce fichier est une copie lisible : ses modifications seront remplacées à la prochaine mise à jour.\n"
    );
    markdown.push_str("\n## Sujets préférés\n");
    let preferred: Vec<_> = answers
        .iter()
        .filter(|answer| answer.rating >= 2)
        .flat_map(|answer| answer.keywords.iter())
        .collect();
    if preferred.is_empty() {
        markdown.push_str("\nAucun sujet précis sélectionné.\n");
    } else {
        let mut unique = std::collections::BTreeSet::new();
        for keyword in preferred {
            if unique.insert(keyword.to_lowercase()) {
                markdown.push_str(&format!("\n- {}", markdown_safe(keyword)));
            }
        }
        markdown.push('\n');
    }

    let less_preferred: Vec<_> = answers
        .iter()
        .filter(|answer| answer.rating <= 1)
        .flat_map(|answer| answer.keywords.iter())
        .collect();
    markdown.push_str("\n## Sujets moins prioritaires\n");
    if less_preferred.is_empty() {
        markdown.push_str("\nAucun sujet écarté.\n");
    } else {
        let mut unique = std::collections::BTreeSet::new();
        for keyword in less_preferred {
            if unique.insert(keyword.to_lowercase()) {
                markdown.push_str(&format!("\n- {}", markdown_safe(keyword)));
            }
        }
        markdown.push('\n');
    }

    markdown.push_str("\n## Priorités de lecture\n");
    let focus_names = preferences
        .focus_types
        .iter()
        .map(|focus| match focus.as_str() {
            "incidents" => "Incidents et failles",
            "releases" => "Nouveautés et sorties",
            "research" => "Recherche et analyses",
            "guides" => "Guides et conseils",
            "industry" => "Actualité du secteur",
            _ => "Autre",
        })
        .collect::<Vec<_>>();
    markdown.push_str(&format!(
        "\n- Types d’articles : {}\n- Volume : {}\n",
        if focus_names.is_empty() {
            "tous".into()
        } else {
            focus_names.join(", ")
        },
        match preferences.volume.as_str() {
            "essential" => "l’essentiel",
            "complete" => "plus complet",
            _ => "équilibré",
        }
    ));

    markdown.push_str("\n## Mots-clés\n\nÀ suivre : ");
    markdown.push_str(&format_term_list(&preferences.keywords));
    markdown.push_str("\n\nÀ moins voir : ");
    markdown.push_str(&format_term_list(&preferences.excluded_keywords));
    markdown.push('\n');

    let theme_preferences: Vec<_> = themes
        .iter()
        .filter_map(|theme| {
            theme.preference.as_ref().map(|preference| {
                format!(
                    "{} : {}",
                    markdown_safe(&theme.name),
                    if preference == "like" {
                        "j’aime"
                    } else {
                        "moins"
                    }
                )
            })
        })
        .collect();
    markdown.push_str("\n## Choix faits dans l’application\n");
    if theme_preferences.is_empty() {
        markdown.push_str("\nAucun retour sur les thèmes pour le moment.\n");
    } else {
        for preference in theme_preferences {
            markdown.push_str(&format!("\n- {preference}"));
        }
        markdown.push('\n');
    }

    markdown.push_str(&format!(
        "\n## Apprentissage local\n\nSpecula a reçu {} avis sur des articles : {} pertinents, {} à réduire et {} à suivre.\n",
        feedback.total, feedback.useful, feedback.noise, feedback.follow
    ));
    markdown
}

fn format_term_list(terms: &[String]) -> String {
    if terms.is_empty() {
        "aucun".into()
    } else {
        terms
            .iter()
            .map(|term| markdown_safe(term))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn markdown_safe(value: &str) -> String {
    value
        .replace(['\r', '\n'], " ")
        .replace('|', "\\|")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn write_profile_snapshot_file(path: &Path, contents: &[u8]) -> EngineResult<()> {
    use std::io::Write;
    let stamp = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
    let temporary = path.with_extension(format!("{stamp}.tmp"));
    let result = (|| -> EngineResult<()> {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

fn feed_row_from(row: &rusqlite::Row) -> rusqlite::Result<FeedRow> {
    Ok(FeedRow {
        id: row.get(0)?,
        name: row.get(1)?,
        site_url: row.get(2)?,
        feed_url: row.get(3)?,
        language: row.get(4)?,
        source_type: row.get(5)?,
        trust_level: row.get(6)?,
        status: row.get(7)?,
        enabled: row.get::<_, i64>(8)? != 0,
        consecutive_failures: row.get(9)?,
        next_fetch_at: row.get(10)?,
        etag: row.get(11)?,
        last_modified: row.get(12)?,
        last_fetched_at: row.get(13)?,
        last_error: row.get(14)?,
        last_verified_at: row.get(15)?,
        themes: Vec::new(),
    })
}

/// RFC3339 timestamp `secs` in the future (negative = past) from now, UTC.
struct OffsetDateTimePlus;

impl OffsetDateTimePlus {
    fn from_now_secs(secs: i64) -> String {
        let dt = time::OffsetDateTime::now_utc() + time::Duration::seconds(secs);
        dt.format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| now_rfc3339())
    }
}

#[cfg(test)]
mod interest_tests {
    use super::{InterestAnswer, Store};

    #[test]
    fn replaces_and_roundtrips_personal_interest_answers() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_theme("ai", "IA", None, &[], &[], None)
            .unwrap();
        let answers = vec![InterestAnswer {
            question_id: "ai-agents".into(),
            theme_id: "ai".into(),
            keywords: vec!["AI agents".into(), "agent framework".into()],
            rating: 3,
        }];

        store.replace_interest_answers(&answers).unwrap();
        assert_eq!(store.interest_answers().unwrap(), answers);

        store.replace_interest_answers(&[]).unwrap();
        assert!(store.interest_answers().unwrap().is_empty());
    }

    #[test]
    fn rejects_out_of_range_interest_ratings() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_theme("ai", "IA", None, &[], &[], None)
            .unwrap();
        let answer = InterestAnswer {
            question_id: "ai-agents".into(),
            theme_id: "ai".into(),
            keywords: vec!["agents".into()],
            rating: 4,
        };
        assert!(store.replace_interest_answers(&[answer]).is_err());
    }
}
