use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::error::{EngineError, EngineResult};

/// Current time as ISO 8601 UTC (`2026-11-17T21:00:00Z`). All timestamps in the
/// database and scheduler state use this format — never `datetime('now')`.
pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

pub fn parse_rfc3339(s: &str) -> EngineResult<OffsetDateTime> {
    OffsetDateTime::parse(s, &Rfc3339)
        .map_err(|e| EngineError::Config(format!("invalid RFC3339 timestamp {s:?}: {e}")))
}

/// Returns true if `ts` is strictly older than `max_age_hours` relative to `now`.
/// Unparseable timestamps are treated as too old (safer for freshness filters).
pub fn older_than_hours(ts: &str, max_age_hours: f64) -> bool {
    match parse_rfc3339(ts) {
        Ok(t) => {
            let age = OffsetDateTime::now_utc() - t;
            age.whole_hours() as f64 + age.subsec_nanoseconds() as f64 / 3.6e12 > max_age_hours
        }
        Err(_) => true,
    }
}

/// RFC 2822 / IMF-fixdate → RFC3339, for `Last-Modified` response headers.
pub fn http_date_to_rfc3339(value: &str) -> Option<String> {
    let t = httpdate::parse_http_date(value).ok()?;
    let dt = OffsetDateTime::from(t);
    dt.format(&Rfc3339).ok()
}
