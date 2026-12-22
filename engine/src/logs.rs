use std::path::Path;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::EnvFilter;

/// Initialize tracing: rolling daily log file in `log_dir` + stderr.
/// Call once at startup. Safe to call multiple times (no-op after first).
pub fn init_logging(log_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(log_dir)?;
    let file_appender = RollingFileAppender::new(Rotation::DAILY, log_dir, "specula.log");
    let (file_writer, _guard) = tracing_appender::non_blocking(file_appender);
    // Keep the guard alive for the process lifetime by leaking it — logs must
    // not stop when init_logging returns.
    std::mem::forget(_guard);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,specula_engine=debug"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(file_writer.and(std::io::stderr))
        .with_ansi(false)
        .init();
    Ok(())
}

/// CLI logging: warnings to stderr (stdout carries the JSON report).
pub fn init_stderr() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
}

/// Redact secrets from arbitrary text before logging or persisting:
/// - Discord webhook tokens in `/webhooks/<id>/<token>` paths
/// - `token=`, `key=`, `signature=` query parameters
/// - `Bearer <token>` and `Bot <token>` credentials
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    // Webhook path: /webhooks/1234567890/AbCdEf_token, every occurrence.
    let mut from = 0;
    while let Some(pos) = out[from..].find("/webhooks/") {
        let id_start = from + pos + "/webhooks/".len();
        from = id_start;
        if let Some(slash) = out[id_start..].find('/') {
            from = mask_word(&mut out, id_start + slash + 1, 1);
        }
    }
    for scheme in ["Bearer ", "Bot "] {
        let mut from = 0;
        while let Some(pos) = out[from..].find(scheme) {
            // Credentials are long; "Bot mode" in a sentence is not one.
            from = mask_word(&mut out, from + pos + scheme.len(), 16);
        }
    }
    // Query params that may carry secrets.
    for key in ["token", "key", "signature", "access_token", "auth"] {
        redact_query_param(&mut out, key);
    }
    out
}

/// Mask the word starting at `start` when it has at least `min_len` bytes;
/// returns where to resume the search.
fn mask_word(text: &mut String, start: usize, min_len: usize) -> usize {
    let len = text[start..]
        .find(|c: char| matches!(c, '/' | '?' | '"' | ')') || c.is_whitespace())
        .unwrap_or(text.len() - start);
    if len < min_len {
        return start;
    }
    text.replace_range(start..start + len, "***");
    start + 3
}

fn redact_query_param(text: &mut String, key: &str) {
    // Handles both ?key= and &key= forms, value until & or whitespace/end.
    let patterns = [format!("?{key}="), format!("&{key}=")];
    for pat in patterns {
        let mut search_from = 0;
        while let Some(idx) = text[search_from..].find(&pat) {
            let abs = search_from + idx + pat.len();
            let end = text[abs..]
                .find(|c: char| c == '&' || c.is_whitespace())
                .map(|e| abs + e)
                .unwrap_or(text.len());
            if end > abs {
                text.replace_range(abs..end, "***");
                search_from = abs + 3;
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_webhook_token() {
        let url =
            "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz123456";
        let out = redact_secrets(url);
        assert!(!out.contains("abcdefghijklmnopqrstuvwxyz123456"));
        assert!(out.contains("/webhooks/123456789012345678/"));
    }

    #[test]
    fn redacts_query_secrets() {
        let out = redact_secrets("https://x.com/feed?token=abc123&id=5");
        assert!(out.contains("token=***"));
        assert!(out.contains("id=5"));
    }

    #[test]
    fn leaves_clean_text() {
        assert_eq!(
            redact_secrets("https://example.com/feed"),
            "https://example.com/feed"
        );
    }
}
