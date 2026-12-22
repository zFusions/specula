use specula_engine::discoverer::{classify_imported_feed, import_opml};
use specula_engine::opml::OpmlFeed;
use specula_engine::store::{Store, ThemeRow};

fn ai_theme() -> ThemeRow {
    ThemeRow {
        id: "ai".into(),
        name: "Intelligence artificielle".into(),
        description: None,
        keywords: vec!["ai".into(), "llm".into(), "machine learning".into()],
        critical_keywords: vec![],
        color_hex: None,
        preference: None,
    }
}

#[test]
fn classifies_feed_from_name_url_and_opml_group() {
    let feed = OpmlFeed {
        name: "LLM Weekly".into(),
        feed_url: "https://llmweekly.example/feed".into(),
        site_url: None,
        groups: vec!["Artificial Intelligence".into()],
    };
    assert_eq!(
        classify_imported_feed(&feed, &[ai_theme()]),
        Some("ai".into())
    );
}

#[test]
fn leaves_ambiguous_feed_unclassified() {
    let feed = OpmlFeed {
        name: "General News".into(),
        feed_url: "https://news.example/feed".into(),
        site_url: None,
        groups: vec!["Reading".into()],
    };
    assert_eq!(classify_imported_feed(&feed, &[ai_theme()]), None);
}

#[test]
fn import_creates_new_feed_once_and_never_rewrites_existing_one() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_theme("ai", "AI", None, &["ai".into()], &[], None)
        .unwrap();
    let feed = OpmlFeed {
        name: "AI Signal".into(),
        feed_url: "https://signal.example/feed".into(),
        site_url: None,
        groups: vec!["AI".into()],
    };
    let first = import_opml(&store, std::slice::from_ref(&feed)).unwrap();
    let second = import_opml(&store, std::slice::from_ref(&feed)).unwrap();
    assert_eq!(first.imported, 1);
    assert_eq!(second.imported, 0);
    assert_eq!(second.skipped_existing, 1);
    assert_eq!(store.all_feeds().unwrap().len(), 1);
}

#[test]
fn dropped_catalog_feeds_are_disabled_but_user_imports_stay() {
    let store = Store::open_in_memory().unwrap();
    for id in ["import-ai", "import-0123456789abcdef", "kept"] {
        store
            .upsert_feed(&specula_engine::catalog::FeedDef {
                id: id.into(),
                name: id.into(),
                feed_url: format!("https://ex.com/{id}"),
                ..Default::default()
            })
            .unwrap();
    }
    assert_eq!(store.disable_catalog_feeds_except(&["kept"]).unwrap(), 1);
    let feeds = store.all_feeds().unwrap();
    let off: Vec<_> = feeds.iter().filter(|f| !f.enabled).collect();
    assert_eq!(off.len(), 1);
    assert_eq!(off[0].id, "import-ai");
}
