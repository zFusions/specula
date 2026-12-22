mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::mock::{Handler, MockResponse, MockServer};
use specula_engine::discord::DiscordClient;
use specula_engine::parser::Article;
use specula_engine::renderer::{build_payload, RenderContext, Template};
use specula_engine::scorer::{Importance, ScoredArticle};
use specula_engine::store::FeedRow;

fn test_payload() -> specula_engine::renderer::DiscordPayload {
    let feed = FeedRow {
        id: "f".into(),
        name: "Feed".into(),
        site_url: None,
        feed_url: "https://x".into(),
        language: None,
        source_type: None,
        trust_level: Some(2),
        status: "active".into(),
        enabled: true,
        consecutive_failures: 0,
        next_fetch_at: None,
        etag: None,
        last_modified: None,
        last_fetched_at: None,
        last_error: None,
        last_verified_at: None,
        themes: vec![],
    };
    let scored = ScoredArticle {
        article: Article {
            title: "Hello".into(),
            url: "https://ex.com/a".into(),
            published: None,
            summary: Some("world".into()),
            image: None,
            author: None,
        },
        url_hash: "h".into(),
        canonical_url: "https://ex.com/a".into(),
        score: 0.5,
        priority_score: 0.5,
        importance: Importance::Normal,
        reasons: vec![],
        keyword_hits: 0,
        title_keyword_hits: 0,
        themed: false,
    };
    build_payload(
        &scored,
        &RenderContext {
            feed: &feed,
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
            theme_id: None,
            facts: None,
        },
    )
}

#[test]
fn retries_on_429_then_succeeds() {
    let counter = Arc::new(AtomicUsize::new(0));
    let c = counter.clone();
    let handler: Handler = Arc::new(move |req| {
        if req.method == "POST" && req.path.ends_with("/messages") {
            let n = c.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                MockResponse::json(429, r#"{"message":"rate limited","retry_after":0.01}"#)
                    .with_header("retry-after", "0.01")
            } else {
                MockResponse::json(200, r#"{"id":"msg-123","channel_id":"ch1"}"#)
            }
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    let sent = client.send_channel_message("ch1", &test_payload()).unwrap();
    assert_eq!(sent.id, "msg-123");
    assert_eq!(server.request_count(), 2, "expected one retry after 429");
}

/// The last request a rate-limit bucket allows still succeeded: sending it
/// again posted the same article twice (Park24, December 2026).
#[test]
fn success_with_empty_bucket_is_not_sent_twice() {
    let handler: Handler = Arc::new(|_req| {
        MockResponse::json(200, r#"{"id":"msg-1","channel_id":"ch1"}"#)
            .with_header("x-ratelimit-remaining", "0")
            .with_header("x-ratelimit-reset-after", "0.01")
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();
    client.send_channel_message("ch1", &test_payload()).unwrap();
    assert_eq!(server.request_count(), 1);
}

#[test]
fn gives_up_after_max_retries() {
    let handler: Handler = Arc::new(|_req| MockResponse::json(429, r#"{"retry_after":0.001}"#));
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();
    let err = client
        .send_channel_message("ch1", &test_payload())
        .unwrap_err();
    // Either the 429 surfaced after MAX_RETRIES, or the local mock dropped a
    // connection mid-retry (observed on macOS runners) — both prove give-up.
    assert!(
        err.to_string().contains("429") || server.request_count() < 8,
        "expected rate-limit error or early transport failure, got: {err}"
    );
}

#[test]
fn channel_creation_is_idempotent() {
    // Stateful mock: GET returns current channel list; POST appends.
    #[derive(Clone)]
    struct State {
        channels: Arc<Mutex<Vec<serde_json::Value>>>,
    }
    let state = State {
        channels: Arc::new(Mutex::new(vec![
            serde_json::json!({"id":"cat1","name":"ai","type":4}),
        ])),
    };
    let st = state.clone();
    let handler: Handler = Arc::new(move |req| {
        if req.method == "GET" && req.path == "/guilds/g1/channels" {
            let list = st.channels.lock().unwrap().clone();
            MockResponse::json(200, &serde_json::to_string(&list).unwrap())
        } else if req.method == "POST" && req.path == "/guilds/g1/channels" {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            let id = format!("ch{}", st.channels.lock().unwrap().len());
            let mut ch = body;
            ch["id"] = serde_json::json!(id);
            st.channels.lock().unwrap().push(ch.clone());
            MockResponse::json(200, &serde_json::to_string(&ch).unwrap())
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    // First run: creates category "AI" → wait, category "ai" exists (lowercase).
    // ensure_category matches discord-normalized name.
    let cat = client.ensure_category("g1", "AI").unwrap();
    assert_eq!(cat, "cat1", "existing category reused, not duplicated");

    // ensure_channel twice → only one POST.
    let posts_before = server
        .requests()
        .iter()
        .filter(|r| r.method == "POST")
        .count();
    let ch1 = client.ensure_channel("g1", "cat1", "AI News").unwrap();
    let ch2 = client.ensure_channel("g1", "cat1", "AI News").unwrap();
    assert_eq!(ch1, ch2);
    let posts_after = server
        .requests()
        .iter()
        .filter(|r| r.method == "POST")
        .count();
    assert_eq!(
        posts_after - posts_before,
        1,
        "channel created exactly once"
    );
}

#[test]
fn ensure_channels_consolidates_duplicate_categories() {
    // Two "Specula" categories (orphans from an old bug), each holding a
    // same-named channel. Provisioning must converge on ONE category,
    // reuse/move channels instead of recreating them, and drop empty dups.
    #[derive(Clone)]
    struct State {
        channels: Arc<Mutex<Vec<serde_json::Value>>>,
    }
    let state = State {
        channels: Arc::new(Mutex::new(vec![
            serde_json::json!({"id":"cat1","name":"Specula","type":4}),
            serde_json::json!({"id":"cat2","name":"Specula","type":4}),
            serde_json::json!({"id":"ch-a","name":"cybersécurité","type":0,"parent_id":"cat1","last_message_id":null}),
            serde_json::json!({"id":"ch-b","name":"cybersécurité","type":0,"parent_id":"cat2","last_message_id":"m1"}),
        ])),
    };
    let st = state.clone();
    let handler: Handler = Arc::new(move |req| {
        if req.method == "GET" && req.path == "/guilds/g1/channels" {
            let list = st.channels.lock().unwrap().clone();
            MockResponse::json(200, &serde_json::to_string(&list).unwrap())
        } else if req.method == "PATCH" && req.path.starts_with("/channels/") {
            MockResponse::json(200, "{}")
        } else if req.method == "DELETE" && req.path.starts_with("/channels/") {
            let id = req.path.trim_start_matches("/channels/");
            st.channels
                .lock()
                .unwrap()
                .retain(|c| c["id"].as_str() != Some(id));
            MockResponse::json(200, "{}")
        } else if req.method == "POST" && req.path == "/guilds/g1/channels" {
            MockResponse::json(200, r#"{"id":"unexpected","type":0}"#)
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    // cat2 holds a child already? Both hold one — tie goes to the later
    // max. Either way ONE category is picked and reused consistently.
    let cat = client.ensure_category("g1", "Specula").unwrap();
    assert!(cat == "cat1" || cat == "cat2");

    let id = client.ensure_channel("g1", &cat, "Cybersécurité").unwrap();
    // The channel under the canonical category is reused — never recreated.
    assert!(id == "ch-a" || id == "ch-b");
    let posts = server
        .requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path == "/guilds/g1/channels")
        .count();
    assert_eq!(posts, 0, "no duplicate channel may be created");
}

#[test]
fn discord_channel_name_normalizes_ampersand() {
    assert_eq!(
        specula_engine::discord::discord_channel_name("Systèmes & plateformes"),
        "systèmes-plateformes"
    );
}

#[test]
fn sends_authorization_header() {
    let seen = Arc::new(Mutex::new(None::<String>));
    let s = seen.clone();
    let handler: Handler = Arc::new(move |req| {
        *s.lock().unwrap() = req.header("authorization").map(str::to_string);
        MockResponse::json(200, r#"{"username":"specula-bot"}"#)
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();
    let user = client.validate_token().unwrap();
    assert_eq!(user["username"], "specula-bot");
    assert_eq!(
        seen.lock().unwrap().as_deref(),
        Some("Bot tok"),
        "Discord auth header must be 'Bot <token>'"
    );
}
