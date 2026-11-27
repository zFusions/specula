use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("database error: {0}")]
    Store(#[from] rusqlite::Error),

    #[error("config error: {0}")]
    Config(String),

    #[error("catalog error: {0}")]
    Catalog(String),

    #[error("feed parse error for {url}: {reason}")]
    Parse { url: String, reason: String },

    #[error("blocked URL {url}: {reason}")]
    BlockedUrl { url: String, reason: String },

    #[error("Discord API error {status}: {body}")]
    Discord { status: u16, body: String },

    #[error("HTTP {status} for {url}")]
    FetchStatus { status: u16, url: String },

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("{0}")]
    Other(String),
}

pub type EngineResult<T> = Result<T, EngineError>;
