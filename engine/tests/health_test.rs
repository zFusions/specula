use specula_engine::catalog::FeedDef;
use specula_engine::store::Store;

fn feed(id: &str) -> FeedDef {
    FeedDef {
        id: id.into(),
        name: id.into(),
        feed_url: format!("https://{id}.example/feed"),
        site_url: None,
        language: None,
        themes: vec!["ai".into()],
        subthemes: vec![],
        source_type: Some("media".into()),
        trust_level: Some(1),
        avg_publish_frequency_hours: None,
        status: None,
        last_verified_at: None,
    }
}

#[test]
fn health_summary_counts_status_and_never_fetched() {
    let store = Store::open_in_memory().unwrap();
    store.upsert_feed(&feed("healthy")).unwrap();
    store.upsert_feed(&feed("broken")).unwrap();
    for _ in 0..3 {
        store.mark_feed_failure("broken", "timeout").unwrap();
    }
    let health = store.feed_health_summary().unwrap();
    assert_eq!(health.total, 2);
    assert_eq!(health.degraded, 1);
    assert_eq!(health.never_fetched, 2);
}
