use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, EngineResult};

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    pub config_version: u32,
    #[serde(default)]
    pub engine: EngineSection,
    #[serde(default)]
    pub discord: DiscordSection,
    /// Highest catalog_version accepted (rollback protection, used at M5).
    #[serde(default)]
    pub accepted_catalog_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSection {
    /// Send articles older than the first-fetch window on first fetch.
    /// Default false: first fetch marks everything seen without sending.
    #[serde(default)]
    pub send_backfill: bool,
    /// Minutes between watch cycles (scheduler, M3).
    #[serde(default = "default_interval")]
    pub fetch_interval_minutes: u64,
    /// Global default max article age for realtime channels (hours).
    #[serde(default = "default_max_age")]
    pub max_article_age_hours: f64,
    /// Days before deliveries/seen_articles are purged.
    #[serde(default = "default_retention")]
    pub retention_days: i64,
    /// Title-similarity dedup window in hours.
    #[serde(default = "default_dedup_window")]
    pub dedup_window_hours: i64,
    /// Content/UI language for digests ("fr", "en", ...). Empty = "fr".
    #[serde(default)]
    pub language: String,
    /// Enable the AI digest (French summary, "why it matters", relevance
    /// check). Provider chosen by `llm_provider`.
    #[serde(default, alias = "llm_enabled")]
    pub ollama_enabled: bool,
    /// "ollama" (local server, desktop default), "github-models" (GitHub
    /// Actions: authenticated with GITHUB_TOKEN, `models: read`), or
    /// "openai-compatible" (any HTTPS /chat/completions endpoint, key in
    /// SPECULA_LLM_API_KEY).
    #[serde(default = "default_llm_provider")]
    pub llm_provider: String,
    /// Model for github-models / openai-compatible (ignored by Ollama,
    /// which uses `ollama_model`).
    #[serde(default)]
    pub llm_model: String,
    /// HTTPS endpoint for "openai-compatible".
    #[serde(default)]
    pub llm_endpoint: String,
    /// Cap on AI calls per cycle (free tiers count requests per day).
    #[serde(default = "default_llm_max_calls")]
    pub llm_max_calls_per_cycle: usize,
    /// Ollama base URL.
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    /// Ollama model tag — must stay ≤ 1200 Mo (§4.9).
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    /// Per-article LLM timeout in seconds.
    #[serde(default = "default_ollama_timeout")]
    pub ollama_timeout_seconds: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscordSection {
    #[serde(default)]
    pub guild_id: Option<String>,
    /// Webhook fallback for testing before guild setup (never logged).
    #[serde(default, skip_serializing)]
    pub test_webhook_url: Option<String>,
}

fn default_interval() -> u64 {
    60
}
fn default_max_age() -> f64 {
    48.0
}
fn default_retention() -> i64 {
    90
}
fn default_dedup_window() -> i64 {
    168
}
fn default_ollama_url() -> String {
    "http://localhost:11434".into()
}
fn default_ollama_model() -> String {
    "qwen3:0.6b".into()
}
fn default_ollama_timeout() -> u64 {
    60
}
fn default_llm_provider() -> String {
    "ollama".into()
}
fn default_llm_max_calls() -> usize {
    12
}

impl Default for EngineSection {
    fn default() -> Self {
        Self {
            send_backfill: false,
            fetch_interval_minutes: default_interval(),
            max_article_age_hours: default_max_age(),
            retention_days: default_retention(),
            dedup_window_hours: default_dedup_window(),
            language: String::new(),
            ollama_enabled: false,
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
            ollama_timeout_seconds: default_ollama_timeout(),
            llm_provider: default_llm_provider(),
            llm_model: String::new(),
            llm_endpoint: String::new(),
            llm_max_calls_per_cycle: default_llm_max_calls(),
        }
    }
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            config_version: CONFIG_VERSION,
            engine: EngineSection::default(),
            discord: DiscordSection::default(),
            accepted_catalog_version: String::new(),
        }
    }
}

impl EngineConfig {
    pub fn load(path: &Path) -> EngineResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&text)
            .map_err(|e| EngineError::Config(format!("{}: {e}", path.display())))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> EngineResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| EngineError::Config(e.to_string()))?;
        // Atomic replace: a crash mid-write must never leave a truncated
        // config that the next start would silently replace by defaults.
        let tmp = path.with_extension("toml.tmp");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    fn validate(&self) -> EngineResult<()> {
        if self.config_version > CONFIG_VERSION {
            return Err(EngineError::Config(format!(
                "config_version {} is newer than supported {}",
                self.config_version, CONFIG_VERSION
            )));
        }
        match self.engine.llm_provider.as_str() {
            "ollama" | "github-models" | "openai-compatible" => {}
            other => {
                return Err(EngineError::Config(format!(
                    "llm_provider inconnu {other:?} (ollama, github-models, openai-compatible)"
                )))
            }
        }
        Ok(())
    }
}

/// Platform data directory for DB, config, logs.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Specula")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support/Specula"))
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| PathBuf::from(h).join(".local/share"))
                    .unwrap_or_else(|| PathBuf::from("."))
            })
            .join("specula")
    }
}

pub fn default_config_path() -> PathBuf {
    data_dir().join("config.toml")
}

pub fn default_db_path() -> PathBuf {
    data_dir().join("specula.db")
}
