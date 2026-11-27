use crate::error::{EngineError, EngineResult};
use crate::text::clean_text;

/// Normalized article, common denominator across RSS/Atom/JSON Feed.
#[derive(Debug, Clone)]
pub struct Article {
    pub title: String,
    /// Canonical link (first "alternate" link, fallback first link).
    pub url: String,
    /// RFC 3339 UTC publication date, if the feed provides one.
    pub published: Option<String>,
    /// Clean plain-text excerpt (HTML stripped, entities decoded).
    pub summary: Option<String>,
    /// og:image or media thumbnail, if present in the feed.
    pub image: Option<String>,
    pub author: Option<String>,
}

/// Parse feed bytes into articles. `bytes` must be UTF-8 (decode first with
/// `fetcher::decode_text` when the charset is not UTF-8).
pub fn parse_feed(url: &str, bytes: &[u8]) -> EngineResult<Vec<Article>> {
    let feed = feed_rs::parser::parse(bytes).map_err(|e| EngineError::Parse {
        url: url.to_string(),
        reason: e.to_string(),
    })?;

    let mut articles = Vec::with_capacity(feed.entries.len());
    for entry in &feed.entries {
        let Some(title) = entry
            .title
            .as_ref()
            .map(|t| t.content.trim())
            .filter(|t| !t.is_empty())
        else {
            continue; // entries without a title are unusable
        };
        let Some(link) = pick_link(&entry.links) else {
            continue;
        };
        // Untrusted feed content: only http(s) links may be stored. Anything
        // else (javascript:, data:, file:, vbscript:) is dropped so it can
        // never reach a rendered href or a fetcher call downstream.
        if !is_http_url(link) {
            continue;
        }
        let published = entry
            .published
            .clone()
            .or_else(|| entry.updated.clone())
            .map(|dt| dt.timestamp().to_string());
        let raw_summary = entry
            .summary
            .as_ref()
            .map(|t| t.content.as_str())
            .or(entry.content.as_ref().and_then(|c| c.body.as_deref()));
        let summary = raw_summary
            .map(|s| clean_text(&s.chars().take(4000).collect::<String>()))
            .filter(|s| !s.is_empty());
        let image = entry.media.iter().find_map(|m| {
            m.thumbnails
                .first()
                .map(|t| t.image.uri.clone())
                .or_else(|| {
                    m.content.iter().find_map(|c| {
                        let is_image = c
                            .content_type
                            .as_ref()
                            .map(|ct| ct.essence().to_string().starts_with("image/"))
                            .unwrap_or(false);
                        if is_image {
                            c.url.as_ref().map(|u| u.to_string())
                        } else {
                            None
                        }
                    })
                })
        });
        let author = entry
            .authors
            .first()
            .and_then(|a| a.name.as_deref())
            .map(clean_text);

        articles.push(Article {
            title: clean_text(title),
            url: link.to_string(),
            published,
            summary,
            image,
            author,
        });
    }
    Ok(articles)
}

/// True only for absolute http(s) URLs. Relative or exotic-scheme links are
/// rejected — feed content is untrusted.
fn is_http_url(raw: &str) -> bool {
    url::Url::parse(raw.trim())
        .map(|u| matches!(u.scheme(), "http" | "https"))
        .unwrap_or(false)
}

fn pick_link(links: &[feed_rs::model::Link]) -> Option<&str> {
    links
        .iter()
        .find(|l| l.rel.as_deref() == Some("alternate") || l.rel.is_none())
        .or_else(|| links.first())
        .map(|l| l.href.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel>
<title>Test Feed</title><link>https://example.com</link>
<item><title>First &amp; post</title>
<link>https://example.com/1?utm_source=rss&amp;id=42</link>
<pubDate>Mon, 17 Nov 2026 10:00:00 +0000</pubDate>
<description><![CDATA[<p>Hello <b>world</b></p>]]></description>
</item>
<item><title>Second post</title>
<link>https://example.com/2</link>
<pubDate>Mon, 17 Nov 2026 11:00:00 +0000</pubDate>
</item>
</channel></rss>"#;

    #[test]
    fn parses_rss_items() {
        let articles = parse_feed("https://x/feed", RSS.as_bytes()).unwrap();
        assert_eq!(articles.len(), 2);
        assert_eq!(articles[0].title, "First & post");
        assert_eq!(
            articles[0].url,
            "https://example.com/1?utm_source=rss&id=42"
        );
        assert_eq!(articles[0].summary.as_deref(), Some("Hello world"));
        assert!(articles[0]
            .published
            .as_ref()
            .unwrap()
            .contains("2026-11-17"));
    }

    #[test]
    fn parses_atom() {
        let atom = r#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<title>Atom</title><link href="https://ex.com"/>
<entry><title>Entry one</title>
<link rel="alternate" href="https://ex.com/e1"/>
<updated>2026-11-17T12:00:00Z</updated>
<summary>Atom summary</summary></entry>
</feed>"#;
        let articles = parse_feed("https://x/atom", atom.as_bytes()).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].url, "https://ex.com/e1");
        assert_eq!(articles[0].summary.as_deref(), Some("Atom summary"));
    }

    #[test]
    fn parses_json_feed() {
        let json = r#"{
  "version": "https://jsonfeed.org/version/1.1",
  "title": "JSON Feed",
  "items": [
    {"id": "1", "title": "JSON item", "url": "https://ex.com/j1",
     "date_published": "2026-11-17T09:00:00Z", "summary": "json summary",
     "image": "https://ex.com/img.png"}
  ]
}"#;
        let articles = parse_feed("https://x/json", json.as_bytes()).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].url, "https://ex.com/j1");
    }

    #[test]
    fn malformed_feed_errors() {
        assert!(parse_feed("https://x/bad", b"<rss><channel><item>").is_err());
    }

    #[test]
    fn skips_items_without_title_or_link() {
        let rss = r#"<rss version="2.0"><channel>
<item><description>no title</description></item>
<item><title>no link</title></item>
<item><title>ok</title><link>https://ex.com/ok</link></item>
</channel></rss>"#;
        let articles = parse_feed("https://x", rss.as_bytes()).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].title, "ok");
    }
}
