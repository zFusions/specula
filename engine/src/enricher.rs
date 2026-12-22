use std::collections::HashMap;

use crate::fetcher::{decode_text, HttpClient, MAX_PAGE_BYTES};

/// Fetch the `og:image` of an article page. Returns None on any failure —
/// enrichment is best-effort and must never break a cycle.
pub fn fetch_og_image(http: &HttpClient, page_url: &str) -> Option<String> {
    let bytes = http.fetch_bytes(page_url, MAX_PAGE_BYTES).ok()?;
    let text = decode_text(&bytes, None);
    // Only scan the <head> region — og:image lives there.
    let head_end = text
        .find("</head>")
        .or_else(|| text.find("<body"))
        .unwrap_or(text.len().min(64 * 1024));
    let head = &text[..head_end.min(text.len())];
    find_og_image(head)
        .or_else(|| find_twitter_image(head))
        .or_else(|| find_content_image(&text[head_end.min(text.len())..], page_url))
}

/// URL fragments that mark an <img> as chrome, not content: logos, icons,
/// avatars, sprites, tracking pixels, placeholders.
const NON_CONTENT_IMG_PATTERNS: &[&str] = &[
    "logo",
    "icon",
    "avatar",
    "sprite",
    "banner",
    "pixel",
    "favicon",
    "blank",
    "spacer",
    "tracking",
    "badge",
    "gravatar",
    "placeholder",
    ".svg",
    "data:image",
    "javascript:",
];

/// Fallback for pages without og:image (e.g. simonwillison.net, schneier.com):
/// the first plausible content <img> in the body. Relative URLs are resolved
/// against the page URL. Best-effort — returns None when nothing qualifies.
fn find_content_image(body: &str, page_url: &str) -> Option<String> {
    let base = url::Url::parse(page_url).ok()?;
    for tag_start in body.match_indices("<img").map(|(i, _)| i) {
        // `<img` is a prefix of `<image` (SVG) — require a tag boundary.
        let after = body.as_bytes().get(tag_start + 4).copied();
        if !matches!(
            after,
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'/') | Some(b'>')
        ) {
            continue;
        }
        let rest = &body[tag_start..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        let Some(src) = extract_attr(tag, "src") else {
            continue;
        };
        let src = decode_entities_attr(&src);
        if src.is_empty() || src.starts_with('#') {
            continue;
        }
        let Ok(resolved) = base.join(&src) else {
            continue;
        };
        if !matches!(resolved.scheme(), "http" | "https") {
            continue;
        }
        let url_str = resolved.to_string();
        let lower = url_str.to_lowercase();
        if NON_CONTENT_IMG_PATTERNS.iter().any(|p| lower.contains(p)) {
            continue;
        }
        // Skip obvious tracking pixels declared with tiny dimensions.
        if let Some(w) = extract_attr(tag, "width") {
            if w.trim().parse::<u32>().map(|n| n <= 4).unwrap_or(false) {
                continue;
            }
        }
        return Some(url_str);
    }
    None
}

fn find_og_image(head: &str) -> Option<String> {
    find_meta_content(head, "og:image")
        .or_else(|| find_meta_content(head, "og:image:url"))
        .or_else(|| find_meta_content(head, "og:image:secure_url"))
}

fn find_twitter_image(head: &str) -> Option<String> {
    find_meta_content(head, "twitter:image")
        .or_else(|| find_meta_content(head, "twitter:image:src"))
}

/// Find `<meta ... property|name="X" ... content="Y">` in any attribute order.
fn find_meta_content(head: &str, key: &str) -> Option<String> {
    for tag in head.match_indices("<meta").map(|(i, _)| i) {
        let rest = &head[tag..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag_text = &rest[..end];
        if !tag_is_meta_for(tag_text, key) {
            continue;
        }
        if let Some(content) = extract_attr(tag_text, "content") {
            let url = decode_entities_attr(&content);
            if url.starts_with("http") {
                return Some(url);
            }
        }
    }
    None
}

fn tag_is_meta_for(tag: &str, key: &str) -> bool {
    let prop = extract_attr(tag, "property")
        .or_else(|| extract_attr(tag, "name"))
        .unwrap_or_default();
    prop.eq_ignore_ascii_case(key)
}

/// Extract `attr="value"` or `attr='value'` or `attr=value` from a tag.
fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // find attr name boundary — `get` skips indices that fall inside
        // a multi-byte UTF-8 char instead of panicking on the slice.
        if tag
            .get(i..)
            .map(|rest| rest.starts_with(attr))
            .unwrap_or(false)
            && (i == 0 || bytes[i - 1].is_ascii_whitespace())
        {
            let after = i + attr.len();
            let mut j = after;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let start = j + 1;
                    let end = tag[start..].find(quote as char).map(|e| start + e)?;
                    return Some(tag[start..end].to_string());
                }
            }
        }
        i += 1;
    }
    None
}

/// Heuristic: URLs like `arxiv-logo-twitter-square.png` or `/icon-192.png`
/// are site branding, not article imagery.
fn looks_like_logo(url: &str) -> bool {
    let u = url.to_lowercase();
    [
        "logo",
        "icon",
        "avatar",
        "banner",
        "sprite",
        "pixel",
        "favicon",
        // Site-wide share images: the same picture on every post says
        // nothing about the story (CISA flag, default social cards).
        "default-og",
        "og-default",
        "default_social",
        "social-share-default",
        "/sites/default/files/images/cisa",
        "cisa_og",
        "placeholder",
        "/wp-includes/",
        "share-default",
    ]
    .iter()
    .any(|p| u.contains(p))
}

fn decode_entities_attr(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .trim()
        .to_string()
}

/// Per-cycle cache of og:image lookups, keyed by canonical URL.
pub struct Enricher<'a> {
    http: &'a HttpClient,
    cache: HashMap<String, Option<String>>,
}

impl<'a> Enricher<'a> {
    pub fn new(http: &'a HttpClient) -> Self {
        Self {
            http,
            cache: HashMap::new(),
        }
    }

    /// Best image for an article: feed-provided media first, else og:image.
    /// Feed images that look like site logos/icons are skipped — they make
    /// poor embed banners compared to a real og:image.
    pub fn image_for(&mut self, canonical_url: &str, feed_image: Option<&str>) -> Option<String> {
        if let Some(img) = feed_image {
            if !looks_like_logo(img) {
                return Some(img.to_string());
            }
        }
        if let Some(cached) = self.cache.get(canonical_url) {
            return cached.clone();
        }
        let result = fetch_og_image(self.http, canonical_url).filter(|img| !looks_like_logo(img));
        self.cache.insert(canonical_url.to_string(), result.clone());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_site_images_are_rejected() {
        assert!(looks_like_logo(
            "https://databreaches.net/wp-includes/images/rss.png"
        ));
        assert!(!looks_like_logo(
            "https://www.securityweek.com/wp-content/uploads/2026/12/Konami.jpeg"
        ));
    }

    #[test]
    fn extracts_og_image_any_order() {
        let html = r#"<html><head>
<meta content="https://cdn.ex.com/img.png" property="og:image">
<meta name="description" content="x">
</head><body></body></html>"#;
        assert_eq!(
            find_og_image(html).as_deref(),
            Some("https://cdn.ex.com/img.png")
        );
    }

    #[test]
    fn extracts_single_quoted() {
        let html = "<meta property='og:image' content='https://x/i.jpg'>";
        assert_eq!(find_og_image(html).as_deref(), Some("https://x/i.jpg"));
    }

    #[test]
    fn decodes_amp_entity() {
        let html = r#"<meta property="og:image" content="https://x/i.png?a=1&amp;b=2">"#;
        assert_eq!(
            find_og_image(html).as_deref(),
            Some("https://x/i.png?a=1&b=2")
        );
    }

    #[test]
    fn no_match_returns_none() {
        assert_eq!(find_og_image("<html><head></head></html>"), None);
    }

    #[test]
    fn content_image_resolves_relative_and_skips_chrome() {
        let body = r#"
            <img src="/static/logo.png" alt="logo">
            <img src="/pixel-track.gif" width="1">
            <img src="/photos/squid-hero.jpg" alt="giant squid">
        "#;
        let page = "https://blog.example.com/post/123";
        assert_eq!(
            find_content_image(body, page).as_deref(),
            Some("https://blog.example.com/photos/squid-hero.jpg")
        );
    }

    #[test]
    fn content_image_skips_svg_and_data() {
        let body = r#"
            <img src="data:image/gif;base64,R0lGOD">
            <img src="/img/diagram.svg">
            <img src="https://cdn.example.com/pic.png">
        "#;
        assert_eq!(
            find_content_image(body, "https://x.com/a").as_deref(),
            Some("https://cdn.example.com/pic.png")
        );
    }
}
