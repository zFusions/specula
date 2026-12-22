mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::mock::{Handler, MockResponse, MockServer};
use specula_engine::catalog::FeedDef;
use specula_engine::fetcher::{FetchResult, HttpClient};
use specula_engine::parser::parse_feed;
use specula_engine::pipeline::{run_cycle, CycleOptions};
use specula_engine::store::{ChannelRow, Store};
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;

fn recent_rfc2822() -> String {
    (OffsetDateTime::now_utc() - time::Duration::hours(1))
        .format(&Rfc2822)
        .unwrap()
}

fn feed_def(id: &str, name: &str, url: &str) -> FeedDef {
    FeedDef {
        id: id.into(),
        name: name.into(),
        feed_url: url.into(),
        site_url: Some("https://ex.com".into()),
        language: Some("en".into()),
        themes: vec!["ai".into()],
        source_type: Some("media".into()),
        trust_level: Some(2),
        avg_publish_frequency_hours: Some(8.0),
        last_verified_at: Some("2026-11-17".into()),
        ..Default::default()
    }
}

fn rss(items: &[(&str, &str, &str)]) -> String {
    rss_desc(
        &items
            .iter()
            .map(|(t, l, d)| (*t, *l, *d, EXCERPT))
            .collect::<Vec<_>>(),
    )
}

/// A complete sentence: without AI, items with no usable excerpt are skipped.
const EXCERPT: &str =
    "The company released a new model with better reasoning and lower prices for developers.";

fn rss_desc(items: &[(&str, &str, &str, &str)]) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>Test</title><link>https://ex.com</link>"#,
    );
    for (title, link, date, desc) in items {
        s.push_str(&format!(
            r#"<item><title>{title}</title><link>{link}</link><pubDate>{date}</pubDate><description>{desc}</description></item>"#
        ));
    }
    s.push_str("</channel></rss>");
    s
}

fn setup_store() -> Store {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_feed(&feed_def("feed1", "Feed One", "FEED_URL"))
        .unwrap();
    store
        .upsert_theme(
            "ai",
            "AI",
            Some("Modèles et agents IA"),
            &["model".to_string()],
            &["cve".to_string()],
            Some("#38BDF8"),
        )
        .unwrap();
    store
        .upsert_channel(&ChannelRow {
            id: "ch1".into(),
            guild_id: "g1".into(),
            name: "ai-news".into(),
            theme_id: Some("ai".into()),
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
        })
        .unwrap();
    store
}

fn opts() -> CycleOptions {
    CycleOptions {
        dry_run: true,
        send_backfill: false,
        ..CycleOptions::default()
    }
}

#[test]
fn first_fetch_marks_seen_without_sending() {
    let store = setup_store();
    let feed_url = {
        // Patch feed_url to point at the mock server.
        let server = MockServer::respond_all(MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&[
                (
                    "Article A",
                    "https://ex.com/a",
                    "Mon, 17 Nov 2026 10:00:00 +0000",
                ),
                (
                    "Article B",
                    "https://ex.com/b?utm_source=x",
                    "Mon, 17 Nov 2026 11:00:00 +0000",
                ),
            ])
            .into_bytes(),
        });
        let url = format!("{}/feed", server.addr);
        // keep server alive for the test
        std::mem::forget(server);
        url
    };
    update_feed_url(&store, "feed1", &feed_url);

    let http = HttpClient::new(true).unwrap();
    let report = run_cycle(&store, &http, None, &opts(), None);

    assert_eq!(report.articles_seen, 2);
    assert_eq!(
        report.dry_run_payloads.len(),
        0,
        "anti-flood: no sends on first fetch"
    );
    assert_eq!(report.feeds_fetched, 1);
}

#[test]
fn second_cycle_sends_new_articles() {
    let store = setup_store();
    let counter = Arc::new(AtomicUsize::new(0));
    let c = counter.clone();
    let recent = recent_rfc2822();
    let handler: Handler = Arc::new(move |_req| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        let items: Vec<(&str, &str, &str)> = if n == 0 {
            vec![(
                "Old model article",
                "https://ex.com/old",
                "Mon, 17 Nov 2026 09:00:00 +0000",
            )]
        } else {
            vec![
                (
                    "Old model article",
                    "https://ex.com/old",
                    "Mon, 17 Nov 2026 09:00:00 +0000",
                ),
                ("Brand new model", "https://ex.com/new", recent.as_str()),
            ]
        };
        MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&items).into_bytes(),
        }
    });
    let server = MockServer::start(handler);
    let feed_url = format!("{}/feed", server.addr);
    update_feed_url(&store, "feed1", &feed_url);

    let http = HttpClient::new(true).unwrap();
    let r1 = run_cycle(&store, &http, None, &opts(), None);
    assert_eq!(r1.articles_seen, 1);
    assert_eq!(r1.dry_run_payloads.len(), 0);

    let r2 = run_cycle(&store, &http, None, &opts(), None);
    assert_eq!(r2.articles_duplicate_url, 1, "old article is a URL dup");
    assert_eq!(
        r2.dry_run_payloads.len(),
        1,
        "new article produces a payload: {r2:?}"
    );
}

#[test]
fn sponsored_titles_are_seen_but_never_delivered() {
    let store = setup_store();
    let counter = Arc::new(AtomicUsize::new(0));
    let c = counter.clone();
    let recent = recent_rfc2822();
    let handler: Handler = Arc::new(move |_req| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        let items: Vec<(&str, &str, &str)> = if n == 0 {
            vec![(
                "Seed article",
                "https://ex.com/seed",
                "Mon, 17 Nov 2026 09:00:00 +0000",
            )]
        } else {
            vec![
                (
                    "Sponsored: Using ARTEX to pentest your own infrastructure",
                    "https://ex.com/sponsored",
                    recent.as_str(),
                ),
                (
                    "New model security research",
                    "https://ex.com/real",
                    recent.as_str(),
                ),
            ]
        };
        MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&items).into_bytes(),
        }
    });
    let server = MockServer::start(handler);
    update_feed_url(&store, "feed1", &format!("{}/feed", server.addr));

    let http = HttpClient::new(true).unwrap();
    run_cycle(&store, &http, None, &opts(), None);
    let r2 = run_cycle(&store, &http, None, &opts(), None);

    assert_eq!(r2.articles_sponsored, 1);
    assert_eq!(r2.dry_run_payloads.len(), 1, "only the real article ships");
    let payload = r2.dry_run_payloads[0].to_string();
    assert!(payload.contains("New model security research"));
    assert!(!payload.contains("ARTEX"));
}

#[test]
fn failing_feed_does_not_break_cycle() {
    let store = setup_store();
    // Second feed that will 500.
    store
        .upsert_feed(&feed_def("feed-bad", "Bad Feed", "BAD_URL"))
        .unwrap();

    let handler: Handler = Arc::new(|req| {
        if req.path == "/bad" {
            MockResponse::text(500, "boom")
        } else {
            MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/rss+xml".into())],
                body: rss(&[(
                    "Good",
                    "https://ex.com/g",
                    "Mon, 17 Nov 2026 10:00:00 +0000",
                )])
                .into_bytes(),
            }
        }
    });
    let server = MockServer::start(handler);
    update_feed_url(&store, "feed1", &format!("{}/good", server.addr));
    update_feed_url(&store, "feed-bad", &format!("{}/bad", server.addr));

    let http = HttpClient::new(true).unwrap();
    let report = run_cycle(&store, &http, None, &opts(), None);

    assert_eq!(report.feeds_fetched, 1);
    assert_eq!(report.feeds_failed.len(), 1);
    assert_eq!(report.feeds_failed[0].0, "feed-bad");
    assert_eq!(report.articles_seen, 1);

    // Failure recorded with backoff
    let feeds = store.all_feeds().unwrap();
    let bad = feeds.iter().find(|f| f.id == "feed-bad").unwrap();
    assert_eq!(bad.consecutive_failures, 1);
    assert!(bad.next_fetch_at.is_some());
}

#[test]
fn old_articles_filtered_by_max_age() {
    let store = setup_store();
    let recent = recent_rfc2822();
    let server = MockServer::respond_all(MockResponse {
        status: 200,
        headers: vec![("Content-Type".into(), "application/rss+xml".into())],
        body: rss_desc(&[
            (
                "Ancient firmware advisory",
                "https://ex.com/ancient",
                "Mon, 01 Sep 2025 10:00:00 +0000",
                "model safety bulletin",
            ),
            (
                "Recent model Y benchmark leak",
                "https://ex.com/recent",
                recent.as_str(),
                EXCERPT,
            ),
        ])
        .into_bytes(),
    });
    update_feed_url(&store, "feed1", &format!("{}/feed", server.addr));
    // Simulate that the feed was already fetched once (skip anti-flood).
    store.state_set("dummy", "x").unwrap();
    // mark last_fetched_at via a successful mark
    store.mark_feed_success("feed1", None, None, false).unwrap();

    let http = HttpClient::new(true).unwrap();
    let report = run_cycle(&store, &http, None, &opts(), None);

    assert_eq!(report.articles_seen, 2);
    assert_eq!(
        report.dry_run_payloads.len(),
        1,
        "only the recent article survives the 48h age filter: {report:?}"
    );
}

#[test]
fn same_story_from_two_feeds_is_sent_once() {
    let store = setup_store();
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let handler: Handler = Arc::new(move |req| {
        // Two fetches per cycle (feed1, feed2): the first cycle is baseline.
        let second_cycle = c.fetch_add(1, Ordering::SeqCst) >= 2;
        let date = recent_rfc2822();
        let item: (String, String) = match (second_cycle, req.path.as_str()) {
            (false, p) => (
                format!("Baseline model post {p}"),
                format!("https://ex.com/old{p}"),
            ),
            (true, "/feed1") => (
                "OpenAI launches GPT-6.3 Astra model with native audio".into(),
                "https://ex.com/astra".into(),
            ),
            // Same story, other outlet, wording rewritten.
            (true, _) => (
                "GPT-6.3 Astra: OpenAI's new model is 3x cheaper with native audio".into(),
                "https://other.com/ainews-astra".into(),
            ),
        };
        MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&[(item.0.as_str(), item.1.as_str(), date.as_str())]).into_bytes(),
        }
    });
    let server = MockServer::start(handler);
    update_feed_url(&store, "feed1", &format!("{}/feed1", server.addr));
    store
        .upsert_feed(&feed_def(
            "feed2",
            "Feed Two",
            &format!("{}/feed2", server.addr),
        ))
        .unwrap();

    let http = HttpClient::new(true).unwrap();
    let _ = run_cycle(&store, &http, None, &opts(), None); // first fetch: baseline only
    let r2 = run_cycle(&store, &http, None, &opts(), None);

    assert_eq!(r2.articles_duplicate_title, 1, "{r2:?}");
    assert_eq!(r2.dry_run_payloads.len(), 1, "{r2:?}");
}

fn update_feed_url(store: &Store, id: &str, url: &str) {
    store.upsert_feed(&feed_def(id, "Feed", url)).unwrap();
}

#[test]
fn parses_mock_feed_directly() {
    let articles = parse_feed(
        "https://x",
        rss(&[("A", "https://ex.com/a", "Mon, 17 Nov 2026 10:00:00 +0000")]).as_bytes(),
    )
    .unwrap();
    assert_eq!(articles.len(), 1);
}

#[test]
fn etag_304_skips_parse() {
    let counter = Arc::new(AtomicUsize::new(0));
    let c = counter.clone();
    let handler: Handler = Arc::new(move |req| {
        if req.header("if-none-match") == Some("\"v1\"") {
            MockResponse::text(304, "")
        } else {
            let _ = c.fetch_add(1, Ordering::SeqCst);
            MockResponse {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), "application/rss+xml".into()),
                    ("ETag".into(), "\"v1\"".into()),
                ],
                body: rss(&[("A", "https://ex.com/a", "Mon, 17 Nov 2026 10:00:00 +0000")])
                    .into_bytes(),
            }
        }
    });
    let server = MockServer::start(handler);
    let http = HttpClient::new(true).unwrap();
    let url = format!("{}/feed", server.addr);

    let r1 = http.fetch_feed(&url, None, None).unwrap();
    assert!(matches!(r1, FetchResult::Body(_)));
    let etag = match &r1 {
        FetchResult::Body(b) => b.etag.clone(),
        _ => None,
    };

    let r2 = http.fetch_feed(&url, etag.as_deref(), None).unwrap();
    assert!(matches!(r2, FetchResult::NotModified));
}

#[test]
fn preview_consumes_nothing() {
    let store = setup_store();
    let recent = recent_rfc2822();
    let handler: Handler = Arc::new(move |_req| MockResponse {
        status: 200,
        headers: vec![("Content-Type".into(), "application/rss+xml".into())],
        body: rss(&[("Brand new model", "https://ex.com/new", recent.as_str())]).into_bytes(),
    });
    let server = MockServer::start(handler);
    update_feed_url(&store, "feed1", &format!("{}/feed", server.addr));
    let http = HttpClient::new(true).unwrap();
    let preview = CycleOptions {
        preview: true,
        ..opts()
    };
    let p1 = run_cycle(&store, &http, None, &preview, None);
    let p2 = run_cycle(&store, &http, None, &preview, None);
    assert_eq!(p1.articles_seen, 1);
    assert_eq!(p2.articles_duplicate_url, 0, "preview must not record URLs");
    let feed = store
        .all_feeds()
        .unwrap()
        .into_iter()
        .find(|f| f.id == "feed1")
        .unwrap();
    assert!(
        feed.last_fetched_at.is_none(),
        "preview must not touch feed state"
    );
}

#[test]
fn podcasts_are_not_delivered() {
    let store = setup_store();
    let counter = Arc::new(AtomicUsize::new(0));
    let c = counter.clone();
    let recent = recent_rfc2822();
    let handler: Handler = Arc::new(move |_req| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        let items: Vec<(&str, &str, &str)> = if n == 0 {
            vec![("Baseline", "https://ex.com/b", recent.as_str())]
        } else {
            vec![
                (
                    "Risky Business #812 -- model security news",
                    "https://ex.com/p",
                    recent.as_str(),
                ),
                (
                    "Brand new model ships",
                    "https://ex.com/new",
                    recent.as_str(),
                ),
            ]
        };
        MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&items).into_bytes(),
        }
    });
    let server = MockServer::start(handler);
    update_feed_url(&store, "feed1", &format!("{}/feed", server.addr));
    let http = HttpClient::new(true).unwrap();
    let _ = run_cycle(&store, &http, None, &opts(), None);
    let r2 = run_cycle(&store, &http, None, &opts(), None);
    assert_eq!(r2.articles_low_value, 1, "{r2:?}");
    assert_eq!(r2.dry_run_payloads.len(), 1, "{r2:?}");
}

/// Discord down for one cycle must not lose the article.
#[test]
fn failed_send_is_retried_next_cycle() {
    let store = setup_store();
    let recent = recent_rfc2822();
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let feeds: Handler = Arc::new(move |_req| {
        let first = h.fetch_add(1, Ordering::SeqCst) == 0;
        let item = if first {
            ("Baseline model", "https://ex.com/b", recent.as_str())
        } else {
            (
                "Brand new model ships",
                "https://ex.com/new",
                recent.as_str(),
            )
        };
        MockResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/rss+xml".into())],
            body: rss(&[item]).into_bytes(),
        }
    });
    let feeds = MockServer::start(feeds);
    update_feed_url(&store, "feed1", &format!("{}/feed", feeds.addr));
    let posts = Arc::new(AtomicUsize::new(0));
    let p = posts.clone();
    let discord = MockServer::start(Arc::new(move |req| {
        if req.method != "POST" {
            return MockResponse::json(200, "[]");
        }
        match p.fetch_add(1, Ordering::SeqCst) {
            0 => MockResponse::json(500, "{}"),
            _ => MockResponse::json(200, r#"{"id":"1","channel_id":"c"}"#),
        }
    }));
    let dc = specula_engine::discord::DiscordClient::for_testing("tok", &discord.addr).unwrap();
    let http = HttpClient::new(true).unwrap();
    let live = CycleOptions {
        dry_run: false,
        ..opts()
    };
    let _ = run_cycle(&store, &http, Some(&dc), &live, None);
    let r2 = run_cycle(&store, &http, Some(&dc), &live, None);
    assert_eq!(r2.sent.len(), 0, "{r2:?}");
    assert_eq!(r2.feeds_failed.len(), 1, "{r2:?}");
    let r3 = run_cycle(&store, &http, Some(&dc), &live, None);
    assert_eq!(r3.sent.len(), 1, "{r3:?}");
    let r4 = run_cycle(&store, &http, Some(&dc), &live, None);
    assert_eq!(r4.sent.len(), 0, "{r4:?}");
}
