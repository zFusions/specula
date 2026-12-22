use specula_engine::ollama::{LlmApi, OllamaClient, OllamaConfig};
use specula_engine::store::{InterestAnswer, ProfileDocuments, Store, WatchPreferences};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    // Usage: cargo run --example llm_chat -- <data dir containing specula.db>
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: llm_chat <data dir>");
        std::process::exit(2);
    };

    let db = dir.join("specula.db");
    let store = Store::open(&db).expect("open db");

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
    ]
    .into_iter()
    .map(|(qid, theme, rating, kws)| InterestAnswer {
        question_id: qid.into(),
        theme_id: theme.into(),
        keywords: kws.into_iter().map(str::to_string).collect(),
        rating,
    })
    .collect();

    let prefs = WatchPreferences {
        focus_types: vec!["incidents".into(), "releases".into()],
        keywords: vec!["kubernetes".into(), "zero-day".into()],
        excluded_keywords: vec!["crypto".into(), "NFT".into()],
        volume: "balanced".into(),
        notes: "Agents IA et failles critiques.".into(),
        active_theme_ids: vec!["cybersecurity".into(), "ai".into()],
    };

    let fallback = store
        .fallback_profile_documents()
        .unwrap_or(ProfileDocuments {
            profile_markdown: "# Profil\n".into(),
            keywords_markdown: "# Mots-clés\n".into(),
        });

    let model = std::env::var("SPECULA_OLLAMA_MODEL").unwrap_or_else(|_| "qwen3:0.6b".into());
    let client = OllamaClient::new(OllamaConfig {
        url: "http://localhost:11434".into(),
        model,
        language: "fr".into(),
        api: LlmApi::Ollama,
        api_key: None,
        timeout_secs: 180,
        max_calls: 5,
        provider: "ollama".into(),
        min_interval_ms: 0,
        reasoning_effort: None,
        unavailable_reason: None,
    })
    .unwrap();

    let t = Instant::now();
    match client.generate_profile_documents(&answers, &prefs, fallback) {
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
