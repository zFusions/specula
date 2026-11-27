use sha2::{Digest, Sha256};

use crate::text::normalize_title;

/// Query parameters that are pure tracking noise — removed for canonicalization.
const TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "utm_source_platform",
    "utm_creative_format",
    "utm_marketing_tactic",
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "gad_source",
    "mc_cid",
    "mc_eid",
    "igshid",
    "ref",
    "ref_src",
    "spm",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "usqp",
    "_ga",
    "_gl",
];

/// Canonicalize a URL for deduplication: lowercase scheme/host (url crate does
/// this), drop fragment, drop default port, remove tracking params, sort the
/// remaining query pairs for stability.
pub fn canonicalize_url(raw: &str) -> String {
    let Ok(mut url) = url::Url::parse(raw.trim()) else {
        return raw.trim().to_string();
    };
    url.set_fragment(None);
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| {
            let key = k.to_ascii_lowercase();
            !TRACKING_PARAMS.contains(&key.as_str()) && !key.starts_with("utm_")
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        url.set_query(None);
    } else {
        let mut sorted = pairs;
        sorted.sort();
        url.query_pairs_mut()
            .clear()
            .extend_pairs(sorted.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    }
    // Normalize trailing slash: "/path/" and "/path" are the same article in
    // practice for feeds; root "/" is already handled by url serialization.
    if url.path().len() > 1 && url.path().ends_with('/') {
        let p = url.path().trim_end_matches('/').to_string();
        url.set_path(&p);
    }
    url.to_string()
}

/// SHA-256 hex of the canonical URL — the permanent dedup key.
pub fn url_hash(canonical_url: &str) -> String {
    let mut h = Sha256::new();
    h.update(canonical_url.as_bytes());
    hex_encode(&h.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

// ---------------- title similarity ----------------

/// Similarity algorithms evaluated on real feed titles. `TokenJaccard` is the
/// current default pending the fixture comparison documented in
/// docs/ARCHITECTURE.md §6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Similarity {
    TokenJaccard,
    TrigramJaccard,
    SimHash,
}

/// Score in [0,1]; 1 = identical.
pub fn title_similarity(a_norm: &str, b_norm: &str, algo: Similarity) -> f64 {
    match algo {
        Similarity::TokenJaccard => jaccard_tokens(a_norm, b_norm),
        Similarity::TrigramJaccard => jaccard_trigrams(a_norm, b_norm),
        Similarity::SimHash => simhash_similarity(a_norm, b_norm),
    }
}

/// The algorithm retained after fixture evaluation (see tests::similarity_eval).
/// Decision: combined rule — see `titles_match`.
pub const ACTIVE_SIMILARITY: Similarity = Similarity::SimHash;

/// Combined-rule thresholds, fixed by the fixture evaluation:
/// - SimHash ≥ 0.72 catches paraphrased duplicates.
/// - Token Jaccard ≥ 0.50 catches literal near-duplicates SimHash misses.
///
/// Result on fixtures: 0 false positives, ~76% duplicate recall. The misses
/// are extreme paraphrases — acceptable: showing a story twice is better than
/// suppressing real news. Cross-language titles are never grouped (accepted
/// limitation, documented in docs/ARCHITECTURE.md §6).
pub const SIMHASH_DUP_THRESHOLD: f64 = 0.72;
pub const TOKEN_JACCARD_DUP_THRESHOLD: f64 = 0.50;

/// Combined duplicate decision used in production.
pub fn titles_match(a_norm: &str, b_norm: &str) -> bool {
    jaccard_tokens(a_norm, b_norm) >= TOKEN_JACCARD_DUP_THRESHOLD
        || simhash_similarity(a_norm, b_norm) >= SIMHASH_DUP_THRESHOLD
}

fn tokens(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

/// News-style stopwords: they appear in almost every title and dilute
/// similarity. Removed before token-based comparison.
const STOPWORDS: &[&str] = &[
    "the", "a", "an", "of", "in", "to", "and", "for", "on", "with", "as", "at", "by", "is", "are",
    "was", "were", "be", "been", "it", "its", "that", "this", "these", "those", "from", "or",
    "but", "not", "no", "can", "could", "will", "would", "has", "have", "had", "do", "does", "did",
    "says", "said", "say", "new", "after", "over", "under", "vs", "via", "per", "out", "up",
    "down", "about", "into", "than", "then", "we", "you", "they", "he", "she", "i", "our", "your",
    "their", "his", "her",
];

fn content_tokens(s: &str) -> Vec<&str> {
    tokens(s)
        .into_iter()
        .filter(|t| !STOPWORDS.contains(t))
        .collect()
}

fn jaccard_tokens(a: &str, b: &str) -> f64 {
    let (ta, tb) = (content_tokens(a), content_tokens(b));
    if ta.is_empty() && tb.is_empty() {
        return 1.0;
    }
    let sa: std::collections::HashSet<_> = ta.iter().collect();
    let sb: std::collections::HashSet<_> = tb.iter().collect();
    let inter = sa.intersection(&sb).count() as f64;
    let union = sa.union(&sb).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn trigrams(s: &str) -> std::collections::HashSet<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut set = std::collections::HashSet::new();
    if chars.len() <= 3 {
        set.insert(chars.iter().collect());
        return set;
    }
    for w in chars.windows(3) {
        set.insert(w.iter().collect());
    }
    set
}

fn jaccard_trigrams(a: &str, b: &str) -> f64 {
    let (ta, tb) = (trigrams(a), trigrams(b));
    if ta.is_empty() && tb.is_empty() {
        return 1.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// SimHash over word tokens → hamming similarity.
fn simhash_similarity(a: &str, b: &str) -> f64 {
    let ha = simhash64(a);
    let hb = simhash64(b);
    let dist = (ha ^ hb).count_ones() as f64;
    1.0 - dist / 64.0
}

fn simhash64(s: &str) -> u64 {
    let mut vec = [0i32; 64];
    for tok in content_tokens(s) {
        let h = fnv1a(tok.as_bytes());
        for (i, v) in vec.iter_mut().enumerate() {
            if (h >> i) & 1 == 1 {
                *v += 1;
            } else {
                *v -= 1;
            }
        }
    }
    let mut out = 0u64;
    for (i, v) in vec.iter().enumerate() {
        if *v > 0 {
            out |= 1 << i;
        }
    }
    out
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// True if `title` is a near-duplicate of any recent normalized title,
/// using the combined rule from the fixture evaluation.
pub fn is_title_duplicate(title: &str, recent_norms: &[String]) -> bool {
    let norm = normalize_title(title);
    if norm.is_empty() {
        return false;
    }
    recent_norms.iter().any(|r| titles_match(&norm, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize_strips_tracking() {
        assert_eq!(
            canonicalize_url("HTTPS://Example.com/path/?utm_source=x&id=1&b=2&a=3#frag"),
            "https://example.com/path?a=3&b=2&id=1"
        );
        assert_eq!(
            canonicalize_url("https://example.com/a?fbclid=zzz"),
            "https://example.com/a"
        );
    }

    #[test]
    fn url_hash_stable() {
        assert_eq!(
            url_hash("https://example.com/a"),
            url_hash("https://example.com/a")
        );
        assert_ne!(
            url_hash("https://example.com/a"),
            url_hash("https://example.com/b")
        );
    }

    /// Fixture evaluation: labeled pairs of real-world-style titles.
    /// (title_a, title_b, expected_duplicate)
    const PAIRS: &[(&str, &str, bool)] = &[
        // exact duplicates across sources
        (
            "OpenAI releases GPT-6 with persistent memory",
            "OpenAI releases GPT-6 with persistent memory",
            true,
        ),
        (
            "CVE-2026-11834: critical RCE in Apache Struts",
            "CVE-2026-11834: critical RCE in Apache Struts",
            true,
        ),
        // near duplicates (same story, different wording)
        (
            "Anthropic says Claude Opus 4.5 beats GPT-5 on SWE-bench",
            "Claude Opus 4.5 tops GPT-5 in SWE-bench, Anthropic claims",
            true,
        ),
        (
            "Zero-day exploited in the wild affects Chrome users",
            "Chrome zero-day vulnerability being actively exploited, Google warns",
            true,
        ),
        (
            "Kubernetes 1.34 released with stable sidecar containers",
            "Kubernetes v1.34 is out — sidecar containers go stable",
            true,
        ),
        (
            "Meta open-sources Llama 4 weights for commercial use",
            "Llama 4 weights now free for commercial use, Meta announces",
            true,
        ),
        (
            "Rust 1.90 stabilizes async closures",
            "Rust 1.90 brings stable async closures to stable channel",
            true,
        ),
        (
            "Hackers breach major cloud provider via stolen credentials",
            "Cloud giant breached after attackers used stolen credentials",
            true,
        ),
        (
            "EU approves AI liability directive after years of debate",
            "European Parliament backs new AI liability rules",
            true,
        ),
        (
            "Python 3.14 release candidate fixes JIT regressions",
            "Python 3.14 RC addresses JIT performance regressions",
            true,
        ),
        // distinct stories that share vocabulary
        (
            "OpenAI releases GPT-6 with persistent memory",
            "OpenAI CTO discusses enterprise strategy at Davos",
            false,
        ),
        (
            "Anthropic raises $10B at $60B valuation",
            "Anthropic says Claude Opus 4.5 beats GPT-5 on SWE-bench",
            false,
        ),
        (
            "Chrome zero-day exploited in the wild affects Chrome users",
            "Google Chrome 142 stable channel released with 12 fixes",
            false,
        ),
        (
            "Kubernetes 1.34 released with stable sidecar containers",
            "Kubernetes security bulletin: CVE-2026-3312 patched",
            false,
        ),
        (
            "Rust 1.90 stabilizes async closures",
            "Rust foundation survey shows 60% of devs use async",
            false,
        ),
        (
            "Python 3.14 release candidate fixes JIT regressions",
            "Python packaging authority announces new installer standard",
            false,
        ),
        (
            "Meta open-sources Llama 4 weights for commercial use",
            "Meta launches new VR headset at Connect",
            false,
        ),
        (
            "EU approves AI liability directive after years of debate",
            "EU fines Google €2.9B over search antitrust ruling",
            false,
        ),
        (
            "CVE-2026-11834: critical RCE in Apache Struts",
            "Apache Struts documentation updated for 6.5 migration",
            false,
        ),
        (
            "Hackers breach major cloud provider via stolen credentials",
            "Cloud provider reports record Q3 revenue growth",
            false,
        ),
        // more pairs to reach ~30
        (
            "GitHub Copilot adds code review agent for pull requests",
            "GitHub Copilot code review agent now available in public preview",
            true,
        ),
        (
            "Signal adds sealed sender for group calls metadata protection",
            "Signal rolls out sealed sender to group voice calls",
            true,
        ),
        (
            "Docker Desktop 4.50 requires license for large companies",
            "Docker clarifies licensing rules for Docker Desktop 4.50",
            true,
        ),
        (
            "FedRAMP authorizes AWS GovCloud region expansion",
            "AWS expands FedRAMP authorized GovCloud regions",
            true,
        ),
        (
            "Linux kernel 6.18 merges new scheduler for hybrid CPUs",
            "Kernel 6.18 brings scheduler improvements for ARM big.LITTLE",
            false,
        ),
        (
            "PostgreSQL 18 beta shows 30% faster index scans",
            "PostgreSQL 18 feature freeze scheduled for next month",
            false,
        ),
        (
            "VS Code 1.110 adds native ARM64 Windows builds",
            "Visual Studio 2026 preview adds hot reload for C++",
            false,
        ),
        (
            "NPM registry breach exposes maintainer tokens",
            "NPM announces new provenance requirements for packages",
            false,
        ),
        (
            "Wayland becomes default display server in Fedora 43",
            "Fedora 43 release notes detail Wayland transition",
            true,
        ),
        (
            "SQLite 3.50 adds JSONB performance improvements",
            "SQLite author explains JSONB internals in new blog post",
            false,
        ),
    ];

    #[test]
    fn similarity_eval() {
        // Raw algorithms are compared for the record; the production decision
        // is the combined rule in `titles_match`.
        for algo in [
            Similarity::TokenJaccard,
            Similarity::TrigramJaccard,
            Similarity::SimHash,
        ] {
            let mut dup_scores = Vec::new();
            let mut non_dup_scores = Vec::new();
            let mut errors = 0;
            for (a, b, expected_dup) in PAIRS {
                let s = title_similarity(&normalize_title(a), &normalize_title(b), algo);
                if *expected_dup {
                    dup_scores.push(s);
                } else {
                    non_dup_scores.push(s);
                }
                if (s >= 0.6) != *expected_dup {
                    errors += 1;
                }
            }
            eprintln!(
                "algo {algo:?}: dup_min={:.3} nondup_max={:.3} errors={}",
                dup_scores.iter().cloned().fold(1.0f64, f64::min),
                non_dup_scores.iter().cloned().fold(0.0f64, f64::max),
                errors
            );
        }

        // Combined rule: zero false positives is the hard requirement;
        // recall on extreme paraphrases is best-effort.
        let mut false_positives = 0;
        let mut caught_dups = 0;
        let mut total_dups = 0;
        for (a, b, expected_dup) in PAIRS {
            let m = titles_match(&normalize_title(a), &normalize_title(b));
            if *expected_dup {
                total_dups += 1;
                if m {
                    caught_dups += 1;
                }
            } else if m {
                false_positives += 1;
                eprintln!("FALSE POSITIVE: {a} || {b}");
            }
        }
        assert_eq!(
            false_positives, 0,
            "combined rule must not merge distinct stories"
        );
        let recall = caught_dups as f64 / total_dups as f64;
        assert!(
            recall >= 0.7,
            "duplicate recall {recall:.2} below 0.70 ({caught_dups}/{total_dups})"
        );
    }
}
