//! Verified facts about vulnerabilities, used to rank alerts and to ground
//! the "Pourquoi c'est grave" line in data instead of adjectives:
//! - CVE ids and CVSS scores quoted by the article itself;
//! - CISA Known Exploited Vulnerabilities catalog (exploited in the wild,
//!   ransomware use), public JSON, no key;
//! - FIRST EPSS (probability of exploitation in the next 30 days), public
//!   API, no key.
//!
//! Every lookup is best effort: a network failure only means fewer facts.

use std::collections::HashMap;

use crate::fetcher::HttpClient;

const KEV_URL: &str =
    "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";
const EPSS_URL: &str = "https://api.first.org/data/v1/epss";
const MAX_KEV_BYTES: u64 = 24 * 1024 * 1024;
const MAX_EPSS_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CveFacts {
    /// Lowercase id, `cve-2026-1234`.
    pub id: String,
    pub cvss: Option<f32>,
    pub kev: bool,
    pub kev_ransomware: bool,
    /// EPSS probability 0..1.
    pub epss: Option<f64>,
}

impl CveFacts {
    pub fn display_id(&self) -> String {
        self.id.to_uppercase()
    }
}

/// Facts for one article.
#[derive(Debug, Clone, Default)]
pub struct ThreatFacts {
    pub cves: Vec<CveFacts>,
}

impl ThreatFacts {
    pub fn is_empty(&self) -> bool {
        self.cves.is_empty()
    }
    pub fn exploited(&self) -> bool {
        self.cves.iter().any(|c| c.kev)
    }
    pub fn max_cvss(&self) -> Option<f32> {
        self.cves
            .iter()
            .filter_map(|c| c.cvss)
            .fold(None, |acc, v| Some(acc.map_or(v, |a: f32| a.max(v))))
    }
    pub fn max_epss(&self) -> Option<f64> {
        self.cves
            .iter()
            .filter_map(|c| c.epss)
            .fold(None, |acc, v| Some(acc.map_or(v, |a: f64| a.max(v))))
    }

    /// One trusted line for the model prompt.
    pub fn prompt_line(&self) -> String {
        self.cves
            .iter()
            .take(4)
            .map(|c| {
                let mut parts = vec![c.display_id()];
                if let Some(s) = c.cvss {
                    parts.push(format!("CVSS {s:.1}"));
                }
                if c.kev {
                    parts.push("listed in CISA KEV (exploited in the wild)".into());
                }
                if c.kev_ransomware {
                    parts.push("used by ransomware".into());
                }
                if let Some(e) = c.epss {
                    parts.push(format!("EPSS {:.0}%", e * 100.0));
                }
                parts.join(", ")
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Compact line for the embed: "`CVE-2026-1` · CVSS 9.8 · Exploitée (CISA KEV) · EPSS 94 %".
    pub fn embed_line(&self) -> Option<String> {
        let c = self.cves.first()?;
        let mut parts = vec![format!("`{}`", c.display_id())];
        if let Some(s) = self.max_cvss() {
            parts.push(format!("CVSS {s:.1}"));
        }
        if self.exploited() {
            parts.push("Exploitée (CISA KEV)".into());
        }
        if self.cves.iter().any(|c| c.kev_ransomware) {
            parts.push("Ransomware".into());
        }
        if let Some(e) = self.max_epss() {
            if e >= 0.01 {
                parts.push(format!("EPSS {:.0} %", e * 100.0));
            }
        }
        if self.cves.len() > 1 {
            parts.push(format!("+{} CVE", self.cves.len() - 1));
        }
        Some(parts.join(" · "))
    }

    /// Deterministic "why it matters" when no model is available: only
    /// verified facts, never adjectives.
    pub fn fallback_why(&self) -> String {
        let mut out = Vec::new();
        if self.exploited() {
            out.push("Faille déjà exploitée dans la nature (catalogue CISA KEV)".to_string());
        }
        if let Some(s) = self.max_cvss() {
            if s >= 9.0 {
                out.push(format!("gravité critique (CVSS {s:.1})"));
            } else if s >= 7.0 {
                out.push(format!("gravité élevée (CVSS {s:.1})"));
            }
        }
        if self.cves.iter().any(|c| c.kev_ransomware) {
            out.push("utilisée par des groupes de ransomware".into());
        }
        if out.is_empty() {
            return String::new();
        }
        let mut s = out.join(", ");
        s.push_str(" : à corriger en priorité sur les systèmes exposés.");
        let mut chars = s.chars();
        match chars.next() {
            Some(f) => f.to_uppercase().chain(chars).collect(),
            None => s,
        }
    }
}

/// Per-cycle cache: the KEV catalog is downloaded at most once, EPSS is
/// asked once per CVE.
pub struct IntelCache<'a> {
    http: Option<&'a HttpClient>,
    kev: Option<HashMap<String, bool>>,
    kev_failed: bool,
    epss: HashMap<String, Option<f64>>,
}

impl<'a> IntelCache<'a> {
    /// `http = None` disables network lookups (tests, dry runs offline).
    pub fn new(http: Option<&'a HttpClient>) -> Self {
        Self {
            http,
            kev: None,
            kev_failed: false,
            epss: HashMap::new(),
        }
    }

    /// Facts for the CVEs an article mentions. `text` is title + excerpt,
    /// used to read a quoted CVSS score.
    pub fn facts_for(&mut self, cves: &[String], text: &str) -> ThreatFacts {
        if cves.is_empty() {
            return ThreatFacts::default();
        }
        let cvss = parse_cvss(text);
        self.ensure_kev();
        let missing: Vec<String> = cves
            .iter()
            .filter(|c| !self.epss.contains_key(*c))
            .cloned()
            .collect();
        self.fetch_epss(&missing);
        let mut out = ThreatFacts::default();
        for id in cves.iter().take(6) {
            let (kev, ransomware) = match self.kev.as_ref().and_then(|k| k.get(id)) {
                Some(r) => (true, *r),
                None => (false, false),
            };
            out.cves.push(CveFacts {
                id: id.clone(),
                // A single quoted score applies to the main (first) CVE.
                cvss: if out.cves.is_empty() { cvss } else { None },
                kev,
                kev_ransomware: ransomware,
                epss: self.epss.get(id).copied().flatten(),
            });
        }
        out
    }

    fn ensure_kev(&mut self) {
        if self.kev.is_some() || self.kev_failed {
            return;
        }
        let Some(http) = self.http else {
            self.kev_failed = true;
            return;
        };
        match http.fetch_bytes(KEV_URL, MAX_KEV_BYTES) {
            Ok(bytes) => match parse_kev(&bytes) {
                Some(map) => self.kev = Some(map),
                None => self.kev_failed = true,
            },
            Err(e) => {
                tracing::info!(error = %e, "CISA KEV unavailable this cycle");
                self.kev_failed = true;
            }
        }
    }

    fn fetch_epss(&mut self, cves: &[String]) {
        if cves.is_empty() {
            return;
        }
        for c in cves {
            self.epss.insert(c.clone(), None);
        }
        let Some(http) = self.http else { return };
        let list = cves
            .iter()
            .take(30)
            .map(|c| c.to_uppercase())
            .collect::<Vec<_>>()
            .join(",");
        let url = format!("{EPSS_URL}?cve={list}");
        let Ok(bytes) = http.fetch_bytes(&url, MAX_EPSS_BYTES) else {
            return;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return;
        };
        for row in v["data"].as_array().into_iter().flatten() {
            let id = row["cve"].as_str().unwrap_or_default().to_lowercase();
            let epss = row["epss"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .or_else(|| row["epss"].as_f64());
            if !id.is_empty() {
                self.epss.insert(id, epss.map(|e| e.clamp(0.0, 1.0)));
            }
        }
    }
}

/// `{"vulnerabilities":[{"cveID":"CVE-…","knownRansomwareCampaignUse":"Known"}]}`
/// -> id -> ransomware.
fn parse_kev(bytes: &[u8]) -> Option<HashMap<String, bool>> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let arr = v["vulnerabilities"].as_array()?;
    Some(
        arr.iter()
            .filter_map(|row| {
                let id = row["cveID"].as_str()?.to_lowercase();
                let ransomware = row["knownRansomwareCampaignUse"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("known"));
                Some((id, ransomware))
            })
            .collect(),
    )
}

/// First CVSS score quoted in the text: "CVSS score: 9.8", "CVSS 9.8/10",
/// "CVSS v3.1 score of 9.4", "score CVSS de 9,8". A CVSS version ("CVSS 4.0
/// score of 9.3") is skipped when another number follows.
pub fn parse_cvss(text: &str) -> Option<f32> {
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find("cvss") {
        let start = from + pos + 4;
        let scores: Vec<f32> = lower[start..]
            .split(|c: char| c.is_whitespace() || matches!(c, ':' | '(' | ')' | '=' | '/' | ';'))
            .filter(|t| !t.is_empty())
            .take(6)
            .filter_map(|t| {
                let num = t.trim_end_matches(['.', ',']).replace(',', ".");
                let v: f32 = num.parse().ok()?;
                ((0.0..=10.0).contains(&v) && (num.contains('.') || v == 10.0)).then_some(v)
            })
            .collect();
        let version = |v: &f32| [2.0, 3.0, 3.1, 4.0].contains(v);
        if let Some(v) = scores.iter().find(|v| !version(v)).or(scores.first()) {
            return Some(*v);
        }
        from = start;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cvss_scores() {
        assert_eq!(
            parse_cvss("tracked as CVE-2026-1 (CVSS score: 9.8), refers"),
            Some(9.8)
        );
        assert_eq!(
            parse_cvss("Tracked as CVE-2026-131524 (CVSS score: 10.0)"),
            Some(10.0)
        );
        assert_eq!(parse_cvss("a CVSS v3.1 score of 9.4"), Some(9.4));
        assert_eq!(
            parse_cvss("Discloses Actively Exploited CVSS 10.0 VPN RCE"),
            Some(10.0)
        );
        assert_eq!(parse_cvss("no score here"), None);
        assert_eq!(parse_cvss("CVSS 4.0 score of 9.3"), Some(9.3));
        assert_eq!(parse_cvss("CVSS 3.1: 9.8"), Some(9.8));
        assert_eq!(parse_cvss("score CVSS de 9,8, corrigée"), Some(9.8));
        assert_eq!(parse_cvss("rated CVSS 9.8/10"), Some(9.8));
        assert_eq!(parse_cvss("CVSS 3.1 base score 9.8"), Some(9.8));
    }

    #[test]
    fn parses_kev_json() {
        let json = br#"{"vulnerabilities":[{"cveID":"CVE-2026-123903","knownRansomwareCampaignUse":"Unknown"},{"cveID":"CVE-2026-142748","knownRansomwareCampaignUse":"Known"}]}"#;
        let map = parse_kev(json).unwrap();
        assert_eq!(map.get("cve-2026-123903"), Some(&false));
        assert_eq!(map.get("cve-2026-142748"), Some(&true));
    }

    #[test]
    fn fallback_why_uses_facts_only() {
        let f = ThreatFacts {
            cves: vec![CveFacts {
                id: "cve-2026-142383".into(),
                cvss: Some(9.8),
                kev: true,
                kev_ransomware: false,
                epss: Some(0.94),
            }],
        };
        let why = f.fallback_why();
        assert!(why.starts_with("Faille déjà exploitée"), "{why}");
        assert!(why.contains("CVSS 9.8"));
        let line = f.embed_line().unwrap();
        assert!(line.contains("`CVE-2026-142383`"));
        assert!(line.contains("EPSS 94 %"));
        assert!(ThreatFacts::default().fallback_why().is_empty());
    }

    #[test]
    fn offline_cache_still_returns_quoted_facts() {
        let mut cache = IntelCache::new(None);
        let f = cache.facts_for(&["cve-2026-1".into()], "CVSS score: 9.1");
        assert_eq!(f.cves[0].cvss, Some(9.1));
        assert!(!f.exploited());
    }
}
