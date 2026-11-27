use specula_engine::opml::{parse_opml, render_opml, OpmlFeed};

#[test]
fn parses_nested_opml_outlines_and_preserves_groups() {
    let source = r#"<?xml version="1.0"?><opml version="2.0"><body>
      <outline text="Technology"><outline text="Rust Blog" xmlUrl="https://blog.rust-lang.org/feed.xml" htmlUrl="https://blog.rust-lang.org/"/></outline>
    </body></opml>"#;

    let feeds = parse_opml(source).expect("valid OPML must parse");
    assert_eq!(feeds.len(), 1);
    assert_eq!(feeds[0].name, "Rust Blog");
    assert_eq!(feeds[0].feed_url, "https://blog.rust-lang.org/feed.xml");
    assert_eq!(feeds[0].groups, vec!["Technology"]);
}

#[test]
fn rejects_non_https_and_duplicate_urls_without_partial_result() {
    let source = r#"<opml><body>
      <outline text="Unsafe" xmlUrl="http://127.0.0.1/feed"/>
      <outline text="Same" xmlUrl="https://example.com/feed"/>
      <outline text="Same again" xmlUrl="https://example.com/feed"/>
    </body></opml>"#;

    let err = parse_opml(source).expect_err("unsafe import must fail as a whole");
    assert!(err.to_string().contains("https"));
}

#[test]
fn exports_only_feed_metadata_as_opml() {
    let text = render_opml(&[OpmlFeed {
        name: "Example & News".into(),
        feed_url: "https://example.com/feed.xml".into(),
        site_url: Some("https://example.com".into()),
        groups: vec!["AI".into()],
    }]);

    assert!(text.contains("xmlUrl=\"https://example.com/feed.xml\""));
    assert!(text.contains("Example &amp; News"));
    assert!(!text.contains("discord"));
}
