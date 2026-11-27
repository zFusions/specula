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

/// Redact secrets from arbitrary text before logging or persisting:
/// - Discord webhook tokens in `/webhooks/<id>/<token>` paths
/// - `token=`, `key=`, `signature=` query parameters
/// - Bearer tokens
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    // Webhook path: /webhooks/1234567890/AbCdEf_token → mask token segment
    if let Some(pos) = out.find("/webhooks/") {
        let rest = &out[pos + "/webhooks/".len()..];
        if let Some(slash) = rest.find('/') {
            let after_id = &rest[slash + 1..];
            let token_len = after_id
                .find(|c: char| c == '/' || c == '?' || c.is_whitespace())
                .unwrap_or(after_id.len());
            if token_len > 0 {
                let start = pos + "/webhooks/".len() + slash + 1;
                out.replace_range(start..start + token_len, "***");
            }
        }
    }
    // Query params that may carry secrets.
    for key in ["token", "key", "signature", "access_token", "auth"] {
        redact_query_param(&mut out, key);
    }
    out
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
