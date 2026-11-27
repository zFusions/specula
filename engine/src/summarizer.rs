//! Reserved interface for the optional AI summarization feature (post-V1).
//!
//! Per the product spec §9: a future version may let the user plug in their own
//! API key (provider of their choice) for enriched summaries. The key stays in
//! the local keychain and is only sent to the chosen provider. This trait
//! defines the seam now so V2 does not require a refactor — it is intentionally
//! unimplemented in V1.

/// Produces an enriched summary for an article. Implementations must never
/// receive or persist feed content beyond what the caller passes, and must
/// respect the provider's data policy chosen by the user.
#[allow(dead_code)]
pub trait Summarizer {
    /// Return a short enriched summary, or `None` to fall back to the feed
    /// excerpt. Implementations should be cheap to call per article and must
    /// handle provider errors gracefully (never panic, never block a cycle
    /// indefinitely — enforce an internal timeout).
    fn summarize(&self, title: &str, excerpt: Option<&str>, url: &str) -> Option<String>;
}
