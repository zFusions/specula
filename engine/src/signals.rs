//! Facts read from an article's title and excerpt, without any model:
//! how many people a breach affects, which kind of data leaked, whether a
//! flaw is already exploited, ransomware, phishing or malware campaigns.
//!
//! They serve three purposes:
//! - rank the event ("4.4 million payment cards" is not a moderate risk);
//! - give the AI trusted facts to build on;
//! - write a factual French "Pourquoi c'est grave ?" when no AI answers.
//!
//! Every sentence produced here is built only from what the text states.

use crate::text::{clean_text, normalize_title};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    PaymentCard,
    Health,
    Identity,
    Credentials,
    Financial,
}

impl DataKind {
    fn label_fr(self) -> &'static str {
        match self {
            DataKind::PaymentCard => "cartes bancaires",
            DataKind::Health => "données de santé",
            DataKind::Identity => "pièces d'identité ou numéros d'identification",
            DataKind::Credentials => "identifiants de connexion",
            DataKind::Financial => "données bancaires ou fiscales",
        }
    }
    fn risk_fr(self) -> &'static str {
        match self {
            DataKind::PaymentCard => "fraude à la carte bancaire",
            DataKind::Health => "chantage et hameçonnage ciblé",
            DataKind::Identity => "usurpation d'identité",
            DataKind::Credentials => "prise de contrôle de comptes",
            DataKind::Financial => "fraude financière",
        }
    }
}

/// Signal strength the pipeline can turn into an importance level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    High,
    Critical,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArticleSignals {
    /// Largest number of people/records/accounts the text says are affected.
    pub affected: Option<u64>,
    /// French noun for what `affected` counts ("personnes", "comptes"...).
    pub affected_unit: Option<&'static str>,
    pub data_kinds: Vec<DataKind>,
    /// The title says attackers already exploit a flaw.
    pub exploited: bool,
    pub zero_day: bool,
    pub ransomware: bool,
    pub breach: bool,
    pub phishing: bool,
    pub malware: bool,
}

/// Word stems of a sentence that describes the damage.
const DAMAGE: &[&str] = &[
    "affect",
    "impact",
    "breach",
    "stole",
    "expos",
    "leak",
    "compromis",
    "victim",
    "touch",
    "volé",
];

const UNITS: &[(&str, &str)] = &[
    ("people", "personnes"),
    ("persons", "personnes"),
    ("individuals", "personnes"),
    ("victims", "victimes"),
    ("customers", "clients"),
    ("clients", "clients"),
    ("users", "utilisateurs"),
    ("accounts", "comptes"),
    ("records", "enregistrements"),
    ("patients", "patients"),
    ("employees", "employés"),
    ("members", "membres"),
    ("students", "élèves et étudiants"),
    ("subscribers", "abonnés"),
    ("passengers", "voyageurs"),
    ("citizens", "citoyens"),
    ("taxpayers", "contribuables"),
    ("personnes", "personnes"),
    ("comptes", "comptes"),
    ("clients", "clients"),
    ("utilisateurs", "utilisateurs"),
];

impl ArticleSignals {
    pub fn from_article(title: &str, summary: Option<&str>) -> Self {
        let title_n = format!(" {} ", normalize_title(title));
        let body = clean_text(summary.unwrap_or(""));
        let all_n = format!(" {} {} ", normalize_title(title), normalize_title(&body));
        let has = |hay: &str, words: &[&str]| words.iter().any(|w| hay.contains(&format!(" {w} ")));

        // A published PoC or a contest demo is not an attack in progress.
        let demo = has(
            &title_n,
            &[
                "poc",
                "proof of concept",
                "researcher",
                "researchers",
                "pwn2own",
            ],
        );
        let mut s = ArticleSignals {
            exploited: !demo
                && has(
                    &title_n,
                    &[
                        "exploit",
                        "exploits",
                        "exploited",
                        "exploiting",
                        "exploitation",
                        "in the wild",
                        "under attack",
                        "under active attack",
                        "actively attacked",
                        "weaponized",
                        "weaponize",
                        "exploitée",
                        "exploitées",
                        "exploité",
                        "exploitent",
                    ],
                ),
            zero_day: has(&all_n, &["zero day", "zeroday", "0 day", "0day"]),
            ransomware: has(&title_n, &["ransomware", "rançongiciel", "extortion"]),
            breach: has(
                &title_n,
                &[
                    "breach",
                    "breaches",
                    "breached",
                    "data leak",
                    "data theft",
                    "stolen data",
                    "fuite de données",
                    "vol de données",
                ],
            ),
            phishing: has(
                &title_n,
                &["phishing", "smishing", "vishing", "hameçonnage"],
            ),
            malware: has(
                &title_n,
                &[
                    "malware",
                    "trojan",
                    "rat",
                    "backdoor",
                    "botnet",
                    "infostealer",
                    "stealer",
                    "spyware",
                    "worm",
                    "loader",
                ],
            ),
            ..Default::default()
        };

        let kinds: &[(DataKind, &[&str])] = &[
            (
                DataKind::PaymentCard,
                &[
                    "payment card",
                    "credit card",
                    "debit card",
                    "card data",
                    "cartes bancaires",
                    "carte bancaire",
                ],
            ),
            (
                DataKind::Health,
                &[
                    "health information",
                    "health data",
                    "health insurance",
                    "medical",
                    "patients",
                    "données de santé",
                ],
            ),
            (
                DataKind::Identity,
                &[
                    "social security",
                    "ssn",
                    "ssns",
                    "kyc",
                    "passport",
                    "passports",
                    "driver s license",
                    "drivers license",
                    "id cards",
                    "national id",
                    "pièces d identité",
                ],
            ),
            (
                DataKind::Credentials,
                &["password", "passwords", "credentials", "mots de passe"],
            ),
            (
                DataKind::Financial,
                &[
                    "bank account",
                    "bank accounts",
                    "financial information",
                    "tax records",
                    "tax information",
                    "payroll",
                    "iban",
                ],
            ),
        ];
        for (kind, words) in kinds {
            if has(&all_n, words) && !s.data_kinds.contains(kind) {
                s.data_kinds.push(*kind);
            }
        }

        // Counts only from the title or from sentences about the damage: "the
        // carrier has 80 million subscribers" says nothing about victims.
        let mut counts = vec![largest_count(&clean_text(title), s.breach)];
        for sentence in crate::text::split_sentences(&body) {
            let n = normalize_title(&sentence);
            if DAMAGE.iter().any(|w| n.contains(w)) {
                counts.push(largest_count(&sentence, false));
            }
        }
        if let Some((n, unit)) = counts.into_iter().flatten().max_by_key(|(n, _)| *n) {
            s.affected = Some(n);
            s.affected_unit = Some(unit);
        }
        s
    }

    /// Importance the facts justify on their own (None = no opinion).
    pub fn severity(&self) -> Option<Severity> {
        if self.exploited && self.zero_day {
            return Some(Severity::Critical);
        }
        if self.exploited {
            return Some(Severity::High);
        }
        let n = self.affected.unwrap_or(0);
        let sensitive = self.data_kinds.iter().any(|k| {
            matches!(
                k,
                DataKind::PaymentCard | DataKind::Health | DataKind::Identity
            )
        });
        if self.breach || self.ransomware {
            // Identity papers cannot be reset like a password: serious at any size.
            if self.data_kinds.contains(&DataKind::Identity) && n < 50_000_000 {
                return Some(Severity::High);
            }
            if n >= 50_000_000 {
                return Some(Severity::Critical);
            }
            if n >= 1_000_000 || (sensitive && n >= 100_000) {
                return Some(Severity::High);
            }
        }
        if self.ransomware {
            return Some(Severity::High);
        }
        None
    }

    /// Trusted facts line for the model prompt.
    pub fn prompt_line(&self) -> String {
        let mut parts = Vec::new();
        if let (Some(n), Some(u)) = (self.affected, self.affected_unit) {
            parts.push(format!("{} {u} affected", n));
        }
        if !self.data_kinds.is_empty() {
            parts.push(format!(
                "data: {}",
                self.data_kinds
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if self.exploited {
            parts.push("title says the flaw is already exploited".into());
        }
        if self.zero_day {
            parts.push("zero-day".into());
        }
        if self.ransomware {
            parts.push("ransomware".into());
        }
        parts.join("; ")
    }

    /// Deterministic French "why it matters", built from the facts only.
    /// Empty when the text gives nothing solid.
    pub fn why_fr(&self) -> String {
        if self.exploited {
            return if self.zero_day {
                "Faille zero-day déjà exploitée par des attaquants : les systèmes concernés sont exposés tant que le correctif ou les mesures de contournement ne sont pas appliqués.".into()
            } else {
                "Des attaquants exploitent déjà cette faille : les systèmes non corrigés sont exposés dès maintenant, le correctif est à appliquer en priorité.".into()
            };
        }
        if self.breach || (self.ransomware && self.affected.is_some()) {
            // The title says "breach", the text gives no detail: advise, do
            // not claim that data leaked.
            if self.affected.is_none() && self.data_kinds.is_empty() {
                return "Intrusion signalée : prudence avec tout message qui se réclame de l'organisation touchée.".into();
            }
            let who = match (self.affected, self.affected_unit) {
                (Some(n), Some(u)) => format!(" de {}", count_of_fr(n, u)),
                _ => String::new(),
            };
            let labels: Vec<&str> = self.data_kinds.iter().map(|k| k.label_fr()).collect();
            let what = if labels.is_empty() {
                String::new()
            } else {
                format!(" ({})", labels.join(", "))
            };
            let mut risks: Vec<&str> = self.data_kinds.iter().map(|k| k.risk_fr()).collect();
            if !risks.iter().any(|r| r.contains("hameçonnage")) {
                risks.push("hameçonnage ciblé");
            }
            return format!(
                "Des données{who} sont exposées{what}. Risques pour les personnes concernées : {}.",
                join_fr(&risks)
            );
        }
        if self.ransomware {
            return "Attaque par rançongiciel : interruption d'activité possible et risque de publication des données volées.".into();
        }
        if self.phishing {
            return "Campagne d'hameçonnage en cours : vigilance sur les messages, liens et pièces jointes reçus.".into();
        }
        if self.malware {
            return "Logiciel malveillant actif : les indicateurs de compromission publiés permettent de vérifier ses systèmes.".into();
        }
        String::new()
    }
}

/// "A, B et C".
fn join_fr(items: &[&str]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].to_string(),
        n => format!("{} et {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// 4_400_000 -> "4,4 millions", 390_000 -> "390 000", 1_000_000 -> "1 million".
pub fn format_count_fr(n: u64) -> String {
    if n >= 1_000_000_000 {
        return magnitude_fr(n as f64 / 1e9, "milliard");
    }
    if n >= 1_000_000 {
        return magnitude_fr(n as f64 / 1e6, "million");
    }
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// "4,4 millions de personnes", "2 millions d'utilisateurs", "390 000 employés".
fn count_of_fr(n: u64, unit: &str) -> String {
    let link = match unit.chars().next() {
        _ if n < 1_000_000 => " ",
        Some('a' | 'e' | 'é' | 'u') => " d'",
        _ => " de ",
    };
    format!("{}{link}{unit}", format_count_fr(n))
}

fn magnitude_fr(v: f64, word: &str) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    let num = if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as u64)
    } else {
        format!("{rounded}").replace('.', ",")
    };
    let plural = if rounded >= 2.0 { "s" } else { "" };
    format!("{num} {word}{plural}")
}

/// Largest "N million people" / "390,000 employees" style count in the text.
/// `bare_ok`: accept "Impacts 8.5 Million" with no noun (breach titles).
fn largest_count(text: &str, bare_ok: bool) -> Option<(u64, &'static str)> {
    let lower = text.to_lowercase().replace(['\u{a0}', '\u{202f}'], " ");
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ':' | ';' | '"' | '“' | '”'))
        .filter(|w| !w.is_empty())
        .collect();
    let mut best: Option<(u64, &'static str)> = None;
    for i in 0..words.len() {
        if words[i].starts_with(['$', '€', '£']) {
            continue; // money, not people
        }
        let raw = words[i].trim_matches(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','));
        if raw.is_empty() || !raw.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let mut j = i + 1;
        let (base, multiplier) = {
            let next = words
                .get(j)
                .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()));
            let mult = match next {
                Some("million" | "millions" | "mn") => Some(1e6),
                Some("billion" | "billions" | "milliard" | "milliards") => Some(1e9),
                Some("thousand") => Some(1e3),
                _ => None,
            };
            if mult.is_some() {
                j += 1;
            }
            // "4.4" with a multiplier is a decimal; "390,000" without one
            // uses thousands separators.
            let value = if mult.is_some() {
                raw.replace(',', ".").parse::<f64>().ok()
            } else {
                raw.replace([',', ' '], "").parse::<f64>().ok()
            };
            (value, mult.unwrap_or(1.0))
        };
        let Some(base) = base else { continue };
        let n = (base * multiplier).round();
        if !(1000.0..1e11).contains(&n) {
            continue;
        }
        // A unit noun within the next four words ("4.4 million people",
        // "2.24 million accounts dating", "1 million customer accounts").
        let unit = words
            .iter()
            .skip(j)
            .take(4)
            .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()))
            .find_map(|w| UNITS.iter().find(|(en, _)| *en == w).map(|(_, fr)| *fr));
        let unit = match unit {
            Some(u) => u,
            None if bare_ok && multiplier > 1.0 => "personnes ou comptes",
            None => continue,
        };
        // Years ("since 2003") are never counts: they have no unit after.
        if best.is_none_or(|(b, _)| n as u64 > b) {
            best = Some((n as u64, unit));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_breach_counts_and_kinds() {
        let s = ArticleSignals::from_article(
            "Guitar Center Data Breach Hits Nearly 4.4 Million People",
            Some("Guitar Center told Oregon regulators that nearly 4.4 million people were affected by an incident that exposed payment card data."),
        );
        assert_eq!(s.affected, Some(4_400_000));
        assert_eq!(s.affected_unit, Some("personnes"));
        assert!(s.breach);
        assert!(s.data_kinds.contains(&DataKind::PaymentCard));
        assert_eq!(s.severity(), Some(Severity::High));
        let why = s.why_fr();
        assert!(why.contains("4,4 millions de personnes"), "{why}");
        assert!(why.contains("fraude à la carte bancaire"), "{why}");
    }

    #[test]
    fn thousands_separators_and_units() {
        let s = ArticleSignals::from_article(
            "Deloitte data breach exposed info of nearly 390,000 employees",
            None,
        );
        assert_eq!(s.affected, Some(390_000));
        assert_eq!(s.affected_unit, Some("employés"));
        assert_eq!(format_count_fr(390_000), "390\u{202f}000");
        // Big breach without sensitive kind: high from the count.
        let s = ArticleSignals::from_article(
            "British Tax Agency Data Breach Impacts 8.5 Million",
            Some("HM Revenue and Customs was hacked in 2023 via an Oracle WebLogic vulnerability it was aware of but did not patch."),
        );
        assert_eq!(s.affected, Some(8_500_000));
        assert!(s.data_kinds.is_empty(), "{:?}", s.data_kinds);
        assert_eq!(s.severity(), Some(Severity::High));
    }

    #[test]
    fn money_and_customer_base_are_not_victims() {
        let s = ArticleSignals::from_article(
            "Attorney General Secures $1.1 Million from Evolve Bank After Data Breach",
            Some("The bank serves 80 million customers."),
        );
        assert_eq!(s.affected, None);
        assert_eq!(s.severity(), None);
    }

    #[test]
    fn a_poc_is_not_an_attack() {
        let s = ArticleSignals::from_article("Researchers release PoC exploit for Vim flaw", None);
        assert!(!s.exploited);
    }

    #[test]
    fn years_are_not_counts() {
        let s = ArticleSignals::from_article(
            "Konami breach impacts up to 2.24 million accounts dating back to 2003",
            None,
        );
        assert_eq!(s.affected, Some(2_240_000));
        assert_eq!(s.affected_unit, Some("comptes"));
    }

    #[test]
    fn exploitation_from_title() {
        let s = ArticleSignals::from_article(
            "Hackers Exploit Two Acronis Backup Plugin Flaws Threatening Linux Hosting Servers",
            None,
        );
        assert!(s.exploited);
        assert_eq!(s.severity(), Some(Severity::High));
        assert!(s.why_fr().starts_with("Des attaquants exploitent déjà"));
    }

    #[test]
    fn campaigns_and_nothing() {
        let s = ArticleSignals::from_article(
            "Suspected Silver Fox Hackers Target Belarus With ValleyRAT in Telegram Phishing Attacks",
            None,
        );
        assert!(s.phishing);
        assert_eq!(s.severity(), None);
        assert!(s.why_fr().starts_with("Campagne d'hameçonnage"));
        let none = ArticleSignals::from_article("OpenAI unveils GPT-Ada", Some("A new model."));
        assert!(none.why_fr().is_empty());
        assert_eq!(none.severity(), None);
    }

    #[test]
    fn french_magnitudes() {
        assert_eq!(format_count_fr(1_000_000), "1 million");
        assert_eq!(format_count_fr(2_450_000), "2,45 millions");
        assert_eq!(format_count_fr(8_500_000), "8,5 millions");
    }
}
