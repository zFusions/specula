use specula_engine::ollama::{OllamaClient, OllamaConfig};
use specula_engine::store::{InterestAnswer, WatchPreferences};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\zFusions\AppData\Roaming\Specula"));

    let answers: Vec<InterestAnswer> = [
        (
            "cyber-cve",
            "cybersecurity",
            3,
            vec!["CVE", "zero-day", "vulnerability", "faille de sécurité"],
        ),
        (
            "ai-agents",
            "ai",
            3,
            vec![
                "AI agent",
                "agent framework",
                "autonomous agent",
                "tool use",
            ],
        ),
        (
            "ai-performance",
            "ai",
            2,
            vec!["model benchmark", "inference speed", "latency"],
        ),
        (
            "cyber-incidents",
            "cybersecurity",
            2,
            vec!["ransomware", "cyberattack", "data breach"],
        ),
        (
            "language-ecosystem",
            "development",
            2,
            vec!["programming language", "language release", "runtime update"],
        ),
        (
            "frameworks-libraries",
            "development",
            2,
            vec!["framework release", "library release", "framework update"],
        ),
        (
            "open-source-projects",
            "development",
            2,
            vec!["open source project", "major open source release"],
        ),
        (
            "industry-products",
            "development",
            0,
            vec!["technology product launch", "tech industry"],
        ),
        (
            "privacy",
            "cybersecurity",
            1,
            vec!["privacy", "surveillance", "data leak"],
        ),
    ]
    .iter()
    .map(|(qid, theme, rating, kws)| InterestAnswer {
        question_id: qid.to_string(),
        theme_id: theme.to_string(),
        keywords: kws.iter().map(|s| s.to_string()).collect(),
        rating: *rating,
    })
    .collect();

    let prefs = WatchPreferences {
        focus_types: vec!["incidents".into(), "releases".into()],
        keywords: vec!["agent IA autonome".into(), "CVE-2024".into(), "zero-day".into()],
        excluded_keywords: vec!["crypto".into(), "NFT".into(), "jeu vidéo".into(), "marketing".into()],
        volume: "balanced".into(),
        notes: "Je suis passionné par les agents IA autonomes et les failles critiques. Pas fan de crypto ou gaming.".into(),
    };

    let client = OllamaClient::new(OllamaConfig {
        url: "http://localhost:11434".into(),
        model: "unused".into(),
        language: "fr".into(),
        timeout_seconds: 120,
        local_model_dir: Some(dir),
    })
    .unwrap();

    let t = Instant::now();
    match client.generate_profile_documents(&answers, &prefs) {
        Ok(docs) => {
            println!(
                "=== PROFILE ({} s) ===\n{}",
                t.elapsed().as_secs(),
                docs.profile_markdown
            );
            println!("=== KEYWORDS ===\n{}", docs.keywords_markdown);
        }
        Err(e) => println!("ERR in {:?}: {e}", t.elapsed()),
    }
}
