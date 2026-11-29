mod common;

use std::sync::Arc;

use common::mock::{Handler, MockResponse, MockServer};
use specula_engine::discord::DiscordClient;
use specula_engine::feedback;
use specula_engine::store::{ChannelRow, Store};

fn channel() -> ChannelRow {
    ChannelRow {
        id: "chan1".into(),
        guild_id: "g1".into(),
        name: "ia".into(),
        theme_id: None,
        category_id: None,
        mode: "realtime".into(),
        template: "standard".into(),
        min_score: 0.0,
        max_articles_per_cycle: 10,
        max_article_age_hours: 48.0,
        digest_hour: None,
        ping_role_id: None,
        ping_user_id: None,
        ping_min_importance: "critical".into(),
        enabled: true,
        last_digest_at: None,
    }
}

fn deliver(store: &Store, channel_id: &str, url: &str, message_id: &str) {
    let hash = specula_engine::dedup::url_hash(&specula_engine::dedup::canonicalize_url(url));
    let id = store
        .delivery_begin(
            &hash,
            channel_id,
            "Un article",
            url,
            Some(0.8),
            Some("high"),
        )
        .unwrap()
        .unwrap();
    store.delivery_confirm(id, message_id).unwrap();
}

#[test]
fn collects_reactions_and_reply_comments() {
    let store = Store::open_in_memory().unwrap();
    store.upsert_channel(&channel()).unwrap();
    deliver(&store, "chan1", "https://ex.com/good", "m1");
    deliver(&store, "chan1", "https://ex.com/bad", "m3");

    let messages = r#"[
        {"id":"m3","content":"","reactions":[{"emoji":{"name":"👎"},"count":1}]},
        {"id":"reply1","content":"<@999> c'est nul, encore un podcast business","message_reference":{"message_id":"m1"}},
        {"id":"m1","content":"","reactions":[{"emoji":{"name":"👍"},"count":1}]}
    ]"#;
    let handler: Handler = Arc::new(move |req| {
        if req.path.contains("/reactions/%F0%9F%91%8D") {
            MockResponse::json(200, r#"[{"id":"u1","bot":false}]"#)
        } else if req.path.contains("/reactions/%F0%9F%91%8E") {
            MockResponse::json(200, r#"[{"id":"u1","bot":false},{"id":"bot1","bot":true}]"#)
        } else if req.method == "GET" && req.path.starts_with("/channels/chan1/messages") {
            MockResponse::json(200, messages)
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    let updated = feedback::collect(&store, &client, &[channel()]);
    assert_eq!(updated, 2);

    let deliveries = store.deliveries_for_channel("chan1", 10).unwrap();
    let good = deliveries
        .iter()
        .find(|d| d.article_url == "https://ex.com/good")
        .unwrap();
    let bad = deliveries
        .iter()
        .find(|d| d.article_url == "https://ex.com/bad")
        .unwrap();
    assert_eq!(good.feedback.as_deref(), Some("useful"));
    assert_eq!(bad.feedback.as_deref(), Some("noise"));

    // The reply comment is attached to the 👍 article and mention-stripped.
    let notes = store.recent_feedback_notes(10).unwrap();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("c'est nul, encore un podcast business"));
    assert!(!notes[0].contains("<@999>"));
    assert!(notes[0].contains("Un article"));
}

#[test]
fn drains_feedback_queue_channel() {
    let store = Store::open_in_memory().unwrap();
    deliver(&store, "chan1", "https://ex.com/queued", "m9");

    let handler: Handler = Arc::new(|req| {
        if req.method == "GET" && req.path.starts_with("/guilds/g1/channels") {
            MockResponse::json(
                200,
                r#"[{"id":"q1","type":0,"name":"specula-feedback"},{"id":"c1","type":0,"name":"ia"}]"#,
            )
        } else if req.method == "GET" && req.path.starts_with("/channels/q1/messages") {
            MockResponse::json(
                200,
                r#"[
                    {"id":"qmsg1","content":"{\"u\":\"https://ex.com/queued\",\"v\":\"noise\",\"c\":\"podcast business\"}"},
                    {"id":"qmsg2","content":"pas du json"},
                    {"id":"qmsg3","content":"{\"u\":\"https://ex.com/other\",\"v\":\"useful\",\"c\":\"\"}"}
                ]"#,
            )
        } else if req.method == "DELETE" {
            MockResponse::text(204, "")
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    assert_eq!(feedback::collect_queue(&store, &client, "g1"), 2);

    let deliveries = store.deliveries_for_channel("chan1", 10).unwrap();
    let queued = deliveries
        .iter()
        .find(|d| d.article_url == "https://ex.com/queued")
        .unwrap();
    assert_eq!(queued.feedback.as_deref(), Some("noise"));

    let notes = store.recent_feedback_notes(10).unwrap();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("podcast business"));

    // Both JSON queue messages were deleted; the non-JSON one was left alone.
    let deletes: Vec<_> = server
        .requests()
        .iter()
        .filter(|r| r.method == "DELETE")
        .map(|r| r.path.clone())
        .collect();
    assert_eq!(deletes.len(), 2);
    assert!(deletes.iter().any(|p| p.contains("qmsg1")));
    assert!(deletes.iter().any(|p| p.contains("qmsg3")));
}

#[test]
fn ignores_messages_without_feedback() {
    let store = Store::open_in_memory().unwrap();
    store.upsert_channel(&channel()).unwrap();
    deliver(&store, "chan1", "https://ex.com/a", "m1");

    let handler: Handler = Arc::new(|req| {
        if req.method == "GET" && req.path.starts_with("/channels/chan1/messages") {
            MockResponse::json(
                200,
                r#"[{"id":"m1","content":"","reactions":[{"emoji":{"name":"🔥"},"count":2}]}]"#,
            )
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let server = MockServer::start(handler);
    let client = DiscordClient::for_testing("tok", &server.addr).unwrap();

    assert_eq!(feedback::collect(&store, &client, &[channel()]), 0);
    assert!(store.recent_feedback_notes(10).unwrap().is_empty());
}
