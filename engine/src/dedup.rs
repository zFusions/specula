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
    // Short titles ("Introducing OpenAI for Chile" / "… for Germany") share
    // half their words without being the same story: ask for 3 shared words.
    if shared_tokens(a_norm, b_norm) < 3 {
        return false;
    }
    let jaccard = jaccard_tokens(a_norm, b_norm);
    // SimHash on a dozen words is noisy: two unrelated titles land within
    // 0.72 about once in 10 000 pairs, and a cycle compares hundreds of
    // thousands. It only counts when the titles also share real words.
    jaccard >= TOKEN_JACCARD_DUP_THRESHOLD
        || (jaccard >= SIMHASH_MIN_JACCARD
            && simhash_similarity(a_norm, b_norm) >= SIMHASH_DUP_THRESHOLD)
}

/// Minimum word overlap for a SimHash match to count (see `titles_match`).
pub const SIMHASH_MIN_JACCARD: f64 = 0.34;

fn tokens(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

/// News-style stopwords: they appear in almost every title and dilute
/// similarity. Removed before token-based comparison.
const STOPWORDS: &[&str] = &[
    "the",
    "a",
    "an",
    "of",
    "in",
    "to",
    "and",
    "for",
    "on",
    "with",
    "as",
    "at",
    "by",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "it",
    "its",
    "that",
    "this",
    "these",
    "those",
    "from",
    "or",
    "but",
    "not",
    "no",
    "can",
    "could",
    "will",
    "would",
    "has",
    "have",
    "had",
    "do",
    "does",
    "did",
    "says",
    "said",
    "say",
    "new",
    "after",
    "over",
    "under",
    "vs",
    "via",
    "per",
    "out",
    "up",
    "down",
    "about",
    "into",
    "than",
    "then",
    "we",
    "you",
    "they",
    "he",
    "she",
    "i",
    "our",
    "your",
    "their",
    "his",
    "her", // English
    "le",
    "la",
    "les",
    "un",
    "une",
    "des",
    "du",
    "de",
    "d",
    "l",
    "et",
    "ou",
    "en",
    "dans",
    "sur",
    "pour",
    "par",
    "avec",
    "au",
    "aux",
    "ce",
    "cette",
    "ces",
    "est",
    "sont",
    "qui",
    "que",
    "se",
    "sa",
    "son",
    "ses",
    "plus",
    "nouveau",
    "nouvelle", // French
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre", // dates say "when", not "what"
];

/// Words that say what a title is about: no stopwords, no bare numbers
/// (dates and versions are compared separately, see `numbers_conflict`).
fn content_tokens(s: &str) -> Vec<&str> {
    tokens(s)
        .into_iter()
        .filter(|t| !STOPWORDS.contains(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

fn shared_tokens(a: &str, b: &str) -> usize {
    let sa: std::collections::HashSet<_> = content_tokens(a).into_iter().collect();
    content_tokens(b)
        .into_iter()
        .filter(|t| sa.contains(t))
        .collect::<std::collections::HashSet<_>>()
        .len()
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

/// True when two raw titles cover the same story. Adds to `titles_match` the
/// case where the wording differs completely but both titles name the same
/// precise thing: a versioned product or an identifier ("GPT-6.3", "CVE-2026-1234",
/// "iOS26") plus at least two other shared words. "OpenAI launches GPT-6.3 Astra
/// with audio" and "[AINews] GPT-6.3 Astra: OpenAI's birthday gift, native audio"
/// are one story; "GPT-5 jailbreak" and "OpenAI cuts GPT-5 prices" are not.
pub fn same_story(title_a: &str, title_b: &str) -> bool {
    let (na, nb) = (normalize_title(title_a), normalize_title(title_b));
    if na.is_empty() || nb.is_empty() || numbers_conflict(title_a, title_b) {
        return false;
    }
    if titles_match(&na, &nb) {
        return true;
    }
    let (aa, ab) = (anchors(title_a), anchors(title_b));
    let shared_anchors: Vec<&String> = aa.iter().filter(|x| ab.contains(x)).collect();
    if shared_anchors.is_empty() {
        return false;
    }
    // Words inside the anchors ("gpt", "6", "3") must not count twice.
    let anchor_words: std::collections::HashSet<String> = shared_anchors
        .iter()
        .flat_map(|a| {
            normalize_title(a)
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect();
    let words = |n: &str| -> std::collections::HashSet<String> {
        content_tokens(n)
            .into_iter()
            .filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
            .filter(|w| !anchor_words.contains(*w))
            .map(String::from)
            .collect()
    };
    let (wa, wb) = (words(&na), words(&nb));
    let shared = wa.intersection(&wb).count();
    // "Introducing GPT-6.3 Astra" has only two other words: one shared is enough.
    shared >= 2 || (shared == 1 && wa.len().min(wb.len()) <= 2)
}

/// Merge keys for one story: CVE ids (title + excerpt) and named products or
/// organisations from the title ("FortiWeb", "NemesIIS", "MetLife", "ASA").
/// Titles alone miss most re-tellings of the same event: four outlets wrote
/// four different headlines about one FortiWeb CVE.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoryKeys {
    pub cves: Vec<String>,
    pub entities: Vec<String>,
    /// The title is about an incident or a flaw (exploit, breach, attack…).
    pub incident: bool,
}

impl StoryKeys {
    pub fn from_article(title: &str, summary: Option<&str>) -> Self {
        let mut cves = extract_cves(title);
        for c in extract_cves(summary.unwrap_or("")) {
            if !cves.contains(&c) {
                cves.push(c);
            }
        }
        Self {
            cves,
            entities: title_entities(title),
            incident: is_incident_title(title),
        }
    }

    /// Flat, stored form: `cve:cve-2026-1234`, `ent:fortiweb`, `inc`.
    pub fn to_vec(&self) -> Vec<String> {
        let mut out: Vec<String> = self.cves.iter().map(|c| format!("cve:{c}")).collect();
        out.extend(self.entities.iter().map(|e| format!("ent:{e}")));
        if self.incident {
            out.push("inc".into());
        }
        out
    }

    pub fn from_vec(keys: &[String]) -> Self {
        let mut k = Self::default();
        for key in keys {
            if let Some(c) = key.strip_prefix("cve:") {
                k.cves.push(c.to_string());
            } else if let Some(e) = key.strip_prefix("ent:") {
                k.entities.push(e.to_string());
            } else if key == "inc" {
                k.incident = true;
            }
        }
        k
    }

    /// Union, so a cluster remembers every source's identifiers.
    pub fn absorb(&mut self, other: &StoryKeys) {
        for c in &other.cves {
            if !self.cves.contains(c) {
                self.cves.push(c.clone());
            }
        }
        for e in &other.entities {
            if !self.entities.contains(e) {
                self.entities.push(e.clone());
            }
        }
        self.incident |= other.incident;
    }
}

/// Big names that appear in a large share of all tech news: sharing one of
/// them says nothing about being the same story.
const COMMON_ENTITIES: &[&str] = &[
    "cisa",
    "fbi",
    "nsa",
    "ncsc",
    "anssi",
    "cert",
    "cve",
    "cvss",
    "rce",
    "kev",
    "api",
    "ai",
    "ia",
    "llm",
    "usa",
    "us",
    "uk",
    "eu",
    "ue",
    "vpn",
    "ceo",
    "it",
    "os",
    "pc",
    "id",
    "iot",
    "gpu",
    "cpu",
    "google",
    "microsoft",
    "apple",
    "amazon",
    "aws",
    "meta",
    "openai",
    "anthropic",
    "nvidia",
    "github",
    "linux",
    "windows",
    "android",
    "ios",
    "chrome",
    "chatgpt",
    "claude",
    "gemini",
    "x",
    "cisco",
    "intel",
    "amd",
    "ibm",
    "oracle",
    "samsung",
    "tesla",
    "spacex",
    "deepmind",
    "copilot",
    "the",
    "a",
    "an",
    "new",
    "how",
    "why",
    "what",
    "this",
    "after",
    "hackers",
    "researchers",
];

/// Incident and flaw vocabulary (EN + FR), matched on normalized words.
const INCIDENT_TERMS: &[&str] = &[
    "exploit",
    "exploits",
    "exploited",
    "exploiting",
    "exploitation",
    "flaw",
    "flaws",
    "vulnerability",
    "vulnerabilities",
    "bug",
    "zero",
    "0day",
    "rce",
    "breach",
    "breaches",
    "breached",
    "hack",
    "hacked",
    "hackers",
    "attack",
    "attacks",
    "attacked",
    "ransomware",
    "backdoor",
    "backdoors",
    "leak",
    "leaked",
    "compromise",
    "compromised",
    "malware",
    "worm",
    "patch",
    "patched",
    "patches",
    "cve",
    "faille",
    "failles",
    "attaque",
    "piratage",
    "piraté",
    "fuite",
    "vulnérabilité",
    "rançongiciel",
    "intrusion",
];

/// CVE ids, lowercase, deduplicated, in order of appearance.
pub fn extract_cves(text: &str) -> Vec<String> {
    let upper = text.to_uppercase();
    let bytes = upper.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while let Some(pos) = upper[i..].find("CVE") {
        let start = i + pos;
        let mut j = start + 3;
        // Accept "CVE-2026-1234", "CVE 2026-1234", "CVE‑2026‑1234" (U+2011).
        let rest = &upper[j..];
        let rest = rest.replace(['\u{2011}', '\u{2010}'], "-");
        let rb = rest.as_bytes();
        let mut k = 0;
        if k < rb.len() && (rb[k] == b'-' || rb[k] == b' ') {
            k += 1;
        }
        let y0 = k;
        while k < rb.len() && rb[k].is_ascii_digit() {
            k += 1;
        }
        let year_ok = k - y0 == 4;
        let sep_ok = k < rb.len() && rb[k] == b'-';
        if year_ok && sep_ok {
            let n0 = k + 1;
            let mut n1 = n0;
            while n1 < rb.len() && rb[n1].is_ascii_digit() {
                n1 += 1;
            }
            if n1 - n0 >= 4 {
                let id = format!("cve-{}-{}", &rest[y0..k], &rest[n0..n1]);
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        j = (start + 3).min(bytes.len());
        i = j;
    }
    out
}

/// Distinctive names in a title: words with an inner capital ("FortiWeb",
/// "NemesIIS", "MetLife"), acronyms of 3+ letters ("ASA", "FTD"), and, in
/// sentence-case titles, capitalised words after the first one ("Redsys",
/// "Titanium"). Title Case headlines capitalise every word, so there only
/// the first two forms count.
pub fn title_entities(title: &str) -> Vec<String> {
    let cleaned = crate::text::clean_text(title);
    let words: Vec<&str> = cleaned
        .split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    ',' | ':'
                        | ';'
                        | '('
                        | ')'
                        | '"'
                        | '\''
                        | '«'
                        | '»'
                        | '“'
                        | '”'
                        | '‘'
                        | '’'
                        | '!'
                        | '?'
                )
        })
        .filter(|w| !w.is_empty())
        .collect();
    let alpha_words: Vec<&&str> = words
        .iter()
        .filter(|w| w.chars().next().is_some_and(|c| c.is_alphabetic()))
        .collect();
    let capitalised = alpha_words
        .iter()
        .filter(|w| w.chars().next().is_some_and(char::is_uppercase))
        .count();
    let title_case = !alpha_words.is_empty() && capitalised * 10 >= alpha_words.len() * 6;

    let mut out: Vec<String> = Vec::new();
    for (idx, raw) in words.iter().enumerate() {
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if w.chars().count() < 3 || !w.chars().next().is_some_and(char::is_alphabetic) {
            continue;
        }
        let letters: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
        let inner_capital =
            w.chars().skip(1).any(char::is_uppercase) && w.chars().any(char::is_lowercase);
        let acronym = letters.len() >= 3 && letters.iter().all(|c| c.is_uppercase());
        let proper = !title_case
            && idx > 0
            && w.chars().next().is_some_and(char::is_uppercase)
            && w.chars().skip(1).all(|c| !c.is_uppercase());
        if !(inner_capital || acronym || proper) {
            continue;
        }
        let key = w.to_lowercase();
        if COMMON_ENTITIES.contains(&key.as_str()) || STOPWORDS.contains(&key.as_str()) {
            continue;
        }
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

fn is_incident_title(title: &str) -> bool {
    let norm = normalize_title(title);
    norm.split_whitespace().any(|w| INCIDENT_TERMS.contains(&w))
}

/// Same story across sources, using titles and merge keys:
/// 1. near-identical titles (`same_story`);
/// 2. a shared CVE id;
/// 3. two shared distinctive names ("Gemini Titanium");
/// 4. one shared distinctive name when both titles are about an incident
///    ("FortiWeb … flaw" / "FortiWeb … under attack");
/// 5. a shared multi-word name ("Gemini Titanium");
/// 6. three shared names of any kind ("OpenAI, Anthropic and Meta").
///
/// Rules 3-5 never merge titles whose numbers conflict (two releases).
pub fn same_story_keys(title_a: &str, a: &StoryKeys, title_b: &str, b: &StoryKeys) -> bool {
    if same_story(title_a, title_b) {
        return true;
    }
    if a.cves.iter().any(|c| b.cves.contains(c)) {
        return true;
    }
    if numbers_conflict(title_a, title_b) {
        return false;
    }
    let shared = a.entities.iter().filter(|e| b.entities.contains(e)).count();
    if shared >= 2 {
        return true;
    }
    if shared >= 1 && a.incident && b.incident {
        return true;
    }
    // "Konami Data Breach May Affect 2.2 Million" / "Konami breach impacts up
    // to 2.24 million": same victim first, same toll.
    let (fa, fb) = (figures(title_a), figures(title_b));
    if a.incident
        && b.incident
        && normalize_title(title_a).split(' ').next() == normalize_title(title_b).split(' ').next()
        && fa.iter().any(|x| fb.iter().any(|y| close(x, y)))
    {
        return true;
    }
    // A multi-word name both titles spell out ("Gemini Titanium", "Trend
    // Micro"), as long as one of its words is distinctive.
    let (na, nb) = (normalize_title(title_a), normalize_title(title_b));
    let bigrams = |n: &str| -> std::collections::HashSet<(String, String)> {
        let w: Vec<&str> = n.split_whitespace().collect();
        w.windows(2)
            .map(|p| (p[0].to_string(), p[1].to_string()))
            .collect()
    };
    let (ba, bb) = (bigrams(&na), bigrams(&nb));
    let distinctive = |w: &str| a.entities.iter().chain(b.entities.iter()).any(|e| e == w);
    if ba.intersection(&bb).any(|(x, y)| {
        (distinctive(x) || distinctive(y))
            && !STOPWORDS.contains(&x.as_str())
            && !STOPWORDS.contains(&y.as_str())
    }) {
        return true;
    }
    // Common names were filtered out of `entities`; count them here too.
    let common = |t: &str| -> std::collections::HashSet<String> {
        normalize_title(t)
            .split_whitespace()
            .filter(|w| COMMON_ENTITIES.contains(w) && w.len() >= 4)
            .map(String::from)
            .collect()
    };
    let shared_common = common(title_a).intersection(&common(title_b)).count();
    shared + shared_common >= 3
}

/// "Node.js 26.15.0" vs "Node.js 24.1.0", or the same weekly column on two
/// dates: both titles carry numbers and neither set contains the other, so
/// they are two releases/editions, not one story told twice.
fn numbers_conflict(a: &str, b: &str) -> bool {
    let (x, y) = (figures(a), figures(b));
    let known = |n: &Figure, other: &[Figure]| other.iter().any(|o| o.0 == n.0 || close(n, o));
    !x.is_empty()
        && !y.is_empty()
        && !x.iter().all(|n| known(n, &y))
        && !y.iter().all(|n| known(n, &x))
}

/// A number of a title, with its value when it counts millions.
type Figure = (String, Option<f64>);

fn figures(title: &str) -> Vec<Figure> {
    let lower = title.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let counted = words
            .get(i + 1)
            .is_some_and(|n| n.starts_with("million") || n.starts_with("billion"));
        for n in w.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            let n = n.trim_matches('.');
            if n.starts_with(|c: char| c.is_ascii_digit()) {
                out.push((n.to_string(), n.parse().ok().filter(|_| counted)));
            }
        }
    }
    out
}

/// Outlets round the same count differently ("2.2 Million" / "2.24 million");
/// versions and dates stay exact.
fn close(a: &Figure, b: &Figure) -> bool {
    matches!((a.1, b.1), (Some(p), Some(q)) if (p - q).abs() <= 0.05 * p.max(q))
}

/// Both titles name the same product by a precise code name ("GPT-Ada",
/// "GPT-6.3"). Only for stories of one cycle: a week later the same product
/// name is a new story.
pub fn same_product(title_a: &str, title_b: &str) -> bool {
    let names = |t: &str| -> Vec<String> {
        crate::text::clean_text(t)
            .replace(['\u{2010}', '\u{2011}'], "-")
            .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '.'))
            .filter(|w| {
                w.split_once('-').is_some_and(|(head, tail)| {
                    head != "CVE"
                        && head.len() >= 3
                        && head.chars().all(|c| c.is_ascii_uppercase())
                        && tail.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())
                })
            })
            .map(|w| w.trim_end_matches('.').to_lowercase())
            .collect()
    };
    let b = names(title_b);
    names(title_a).iter().any(|n| b.contains(n))
}

/// Precise identifiers in a raw title: tokens mixing letters and digits
/// ("gpt-6.3", "cve-2026-1234", "llama-4"), minus ordinals, multipliers and
/// sizes ("11th", "3x", "70b", "10gb") that many unrelated titles share.
fn anchors(title: &str) -> Vec<String> {
    // OpenAI writes "GPT‑6.3" with a non-breaking hyphen (U+2011).
    let lower =
        clean_text_lower(title).replace(['\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}'], "-");
    let mut out = Vec::new();
    for raw in lower.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '.')) {
        let tok = raw.trim_matches(|c: char| c == '-' || c == '.');
        let has_letter = tok.chars().any(|c| c.is_alphabetic());
        let has_digit = tok.chars().any(|c| c.is_ascii_digit());
        if tok.len() < 3 || !has_letter || !has_digit || is_quantity(tok) {
            continue;
        }
        if !out.iter().any(|o: &String| o == tok) {
            out.push(tok.to_string());
        }
    }
    out
}

fn clean_text_lower(s: &str) -> String {
    crate::text::clean_text(s).to_lowercase()
}

/// "11th", "3x", "70b", "10gb", "2nd" — numbers with a unit suffix.
fn is_quantity(tok: &str) -> bool {
    let digits_end = tok.find(|c: char| !c.is_ascii_digit()).unwrap_or(tok.len());
    if digits_end == 0 {
        return false;
    }
    matches!(
        &tok[digits_end..],
        "st" | "nd"
            | "rd"
            | "th"
            | "x"
            | "k"
            | "m"
            | "b"
            | "kb"
            | "mb"
            | "gb"
            | "tb"
            | "h"
            | "s"
            | "ms"
            | "d"
            | "y"
            | "yo"
            | "pm"
            | "am"
            | "e"
            | "er"
            | "eme"
            | "ème"
    )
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
    fn same_story_catches_reworded_launches() {
        assert!(same_story(
            "OpenAI launches GPT-6.3 Astra with direct audio-video processing and a day-long persistent mode",
            "[AINews] GPT-6.3 Astra: OpenAI's 11th Birthday gift is smarter, 3x cheaper cost per task, native audio/video, persistent mode"
        ));
        assert!(same_story(
            "Introducing GPT\u{2011}6.3 Astra",
            "OpenAI launches GPT-6.3 Astra with native audio"
        ));
        assert!(!same_story(
            "Introducing OpenAI for Chile",
            "Introducing OpenAI for Germany"
        ));
        assert!(same_story(
            "CVE-2026-11834: critical RCE in Apache Struts",
            "Apache Struts flaw CVE-2026-11834 exploited, patch now"
        ));
    }

    #[test]
    fn same_story_keeps_distinct_stories_apart() {
        assert!(!same_story(
            "GPT-5 jailbreak found by researchers",
            "OpenAI cuts GPT-5 API prices"
        ));
        assert!(!same_story(
            "Llama-4 70B beats rivals on coding benchmarks",
            "Mistral releases a 70B model with 3x cheaper inference"
        ));
        assert!(!same_story(
            "Adding GraphQL support to Datasette",
            "OpenAI launches GPT-6.3 Astra"
        ));
        assert!(!same_story("Node.js 26.15.0 (LTS)", "Node.js 24.1.0 (LTS)"));
        assert!(!same_story(
            "Multiples vulnérabilités dans Microsoft Azure (09 décembre 2026)",
            "Multiples vulnérabilités dans Google Chrome (09 décembre 2026)"
        ));
    }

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

        // Production rule (`same_story`): zero false positives is the hard
        // requirement — a merged cyber advisory is a missed alert. Recall on
        // free paraphrases is best-effort; on real feeds (4 800 titles) the
        // old looser SimHash rule merged hundreds of unrelated stories.
        let mut false_positives = 0;
        let mut caught_dups = 0;
        let mut total_dups = 0;
        for (a, b, expected_dup) in PAIRS {
            let m = same_story(a, b);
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
        eprintln!("same_story recall {recall:.2} ({caught_dups}/{total_dups})");
        assert!(
            recall >= 0.4,
            "duplicate recall {recall:.2} below 0.40 ({caught_dups}/{total_dups})"
        );
    }

    #[test]
    fn story_keys_merge_real_week() {
        let k = |t: &str, s: &str| StoryKeys::from_article(t, Some(s));
        let fw_a = (
            "Recently Patched FortiWeb Vulnerability Comes Under Attack",
            "Hackers are exploiting CVE-2026-142383 to plant FortiWeb admin accounts.",
        );
        let fw_b = ("Hackers exploit critical FortiWeb flaw to create rogue admin accounts", "Hackers are exploiting a critical Fortinet FortiWeb authentication bypass vulnerability.");
        let fw_c = ("Hackers Exploit Critical FortiWeb Flaw to Plant Admin Backdoors that Survive Patching", "The vulnerability, tracked as CVE-2026-142383 (CVSS score: 9.8), refers to a path traversal flaw.");
        for (a, b) in [(fw_a, fw_b), (fw_a, fw_c), (fw_b, fw_c)] {
            assert!(
                same_story_keys(a.0, &k(a.0, a.1), b.0, &k(b.0, b.1)),
                "{} / {}",
                a.0,
                b.0
            );
        }
        let cisco_a =
            "Cisco Discloses Actively Exploited CVSS 10.0 VPN RCE Flaw in ASA and FTD Firewalls";
        let cisco_b = "Cisco warns of max severity ASA, FTD firewall flaw exploited in attacks";
        assert!(same_story_keys(
            cisco_a,
            &k(cisco_a, ""),
            cisco_b,
            &k(cisco_b, "")
        ));
        let met_a = "Insurance giants MetLife and Mutual of Omaha reveal breaches";
        let met_b = "Insurance giant MetLife discloses breach of groups benefits portals";
        assert!(same_story_keys(met_a, &k(met_a, ""), met_b, &k(met_b, "")));
        let tm_a = "Trend Micro discloses data breach after NemesIIS attacks";
        let tm_b =
            "Japanese cybersecurity giant Trend Micro breached through NemesIIS vulnerability";
        assert!(same_story_keys(tm_a, &k(tm_a, ""), tm_b, &k(tm_b, "")));
        let gt_a = "Advancing frontier cyber defense with Gemini Titanium";
        let gt_b = "Google Deepmind bringt Gemini Titanium: Neues Cybersecurity-Modell findet über 100 Zero-Days in 48 Stunden";
        assert!(same_story_keys(gt_a, &k(gt_a, ""), gt_b, &k(gt_b, "")));
        let ru_a = "IA et désinformation : OpenAI, Anthropic et Meta ont mis au jour une opération russe de recrutement à l'étranger";
        let ru_b =
            "Russia used Anthropic, OpenAI, and Meta tools to recruit foreigners for Putin's war";
        assert!(same_story_keys(ru_a, &k(ru_a, ""), ru_b, &k(ru_b, "")));
    }

    #[test]
    fn story_keys_keep_distinct_stories_apart() {
        let k = |t: &str| StoryKeys::from_article(t, None);
        let pairs = [
            ("Hackers breach Redsys payment gateway, 500,000 credit cards exposed", "Luxury watchmaker OMEGA discloses data breach impacting customers"),
            ("US Justice Department confirms cyberattack amid AI hacking wave", "Hostelworld data breach exposes guest bookings, contact details"),
            ("OpenAI thinks AI agents need to get simpler", "Companies are using more AI, but the leaders are pulling further ahead, OpenAI says"),
            ("Node.js 26.15.0 released", "Node.js 24.1.0 released"),
        ];
        for (a, b) in pairs {
            assert!(!same_story_keys(a, &k(a), b, &k(b)), "{a} / {b}");
        }
    }

    #[test]
    fn rounded_figures_and_code_names_merge() {
        let (a, b) = (
            "Konami Data Breach May Affect 2.2 Million Records",
            "Konami breach impacts up to 2.24 million accounts dating back to 2003",
        );
        assert!(!numbers_conflict(a, b));
        assert!(same_story_keys(
            a,
            &StoryKeys::from_article(a, None),
            b,
            &StoryKeys::from_article(b, None)
        ));
        assert!(numbers_conflict("Node.js 26.15.0", "Node.js 24.1.0"));
        assert!(numbers_conflict("GPT-6.3 is out", "GPT-6.4 is out"));
        assert!(same_product(
            "OpenAI wants partners for GPT-Ada, a powerful unreleased AI model",
            "OpenAI dévoile GPT-Ada et entrouvre les portes de ses laboratoires"
        ));
        assert!(!same_product("GPT-6.3 is out", "GPT-6.4 is out"));
    }

    #[test]
    fn extracts_cves() {
        assert_eq!(
            extract_cves(
                "tracked as CVE-2026-142383 (CVSS 9.8) and cve-2025-1234, again CVE-2026-142383"
            ),
            vec!["cve-2026-142383", "cve-2025-1234"]
        );
        assert!(extract_cves("CVE program funding").is_empty());
    }
}
