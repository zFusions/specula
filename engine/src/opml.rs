//! Safe, local OPML interchange for RSS/Atom subscriptions.

use std::collections::HashSet;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::error::{EngineError, EngineResult};

const MAX_OPML_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpmlFeed {
    pub name: String,
    pub feed_url: String,
    pub site_url: Option<String>,
    /// Parent OPML outline labels, outermost first.
    pub groups: Vec<String>,
}

/// Parses OPML without resolving or fetching any remote address.
pub fn parse_opml(input: &str) -> EngineResult<Vec<OpmlFeed>> {
    if input.len() > MAX_OPML_BYTES {
        return Err(EngineError::Other("OPML file exceeds 2 MiB limit".into()));
    }
    let mut reader = Reader::from_str(input);
    reader.config_mut().trim_text(true);
    let mut groups = Vec::<String>::new();
    let mut feeds = Vec::new();
    let mut urls = HashSet::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == b"outline" => {
                let mut title = None;
                let mut feed_url = None;
                let mut site_url = None;
                for attr in e.attributes().with_checks(false) {
                    let attr = attr.map_err(|err| {
                        EngineError::Other(format!("invalid OPML attribute: {err}"))
                    })?;
                    let key = attr.key.as_ref();
                    let value = attr
                        .decoded_and_normalized_value(
                            quick_xml::XmlVersion::Implicit1_0,
                            reader.decoder(),
                        )
                        .map_err(|err| EngineError::Other(format!("invalid OPML value: {err}")))?
                        .into_owned();
                    match key {
                        b"text" | b"title" => title = Some(value),
                        b"xmlUrl" | b"xmlurl" => feed_url = Some(value),
                        b"htmlUrl" | b"htmlurl" => site_url = Some(value),
                        _ => {}
                    }
                }
                if let Some(feed_url) = feed_url {
                    validate_https(&feed_url)?;
                    if !urls.insert(feed_url.clone()) {
                        return Err(EngineError::Other(format!(
                            "duplicate OPML feed URL: {feed_url}"
                        )));
                    }
                    if let Some(site) = site_url.as_deref() {
                        validate_https(site)?;
                    }
                    feeds.push(OpmlFeed {
                        name: title.unwrap_or_else(|| feed_url.clone()),
                        feed_url,
                        site_url,
                        groups: groups.clone(),
                    });
                } else if matches!(e, quick_xml::events::BytesStart { .. }) {
                    if let Some(label) = title {
                        groups.push(label);
                    }
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == b"outline" => {
                groups.pop();
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(EngineError::Other(format!("invalid OPML: {err}"))),
            _ => {}
        }
    }
    if feeds.is_empty() {
        return Err(EngineError::Other("OPML contains no RSS/Atom feed".into()));
    }
    Ok(feeds)
}

pub fn render_opml(feeds: &[OpmlFeed]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\"><head><title>Specula feeds</title></head><body>\n");
    for feed in feeds {
        out.push_str("  <outline text=\"");
        out.push_str(&escape(&feed.name));
        out.push_str("\" type=\"rss\" xmlUrl=\"");
        out.push_str(&escape(&feed.feed_url));
        out.push('\"');
        if let Some(site) = &feed.site_url {
            out.push_str(" htmlUrl=\"");
            out.push_str(&escape(site));
            out.push('\"');
        }
        out.push_str("/>\n");
    }
    out.push_str("</body></opml>\n");
    out
}

fn validate_https(value: &str) -> EngineResult<()> {
    let url = url::Url::parse(value)
        .map_err(|err| EngineError::Other(format!("invalid OPML URL {value:?}: {err}")))?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err(EngineError::Other(format!(
            "OPML URLs must use https: {value}"
        )));
    }
    Ok(())
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('\"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
