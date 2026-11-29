use serde::Serialize;
use serde_json::{json, Value};

use crate::ollama::ArticleDigest;
use crate::scorer::{Importance, ScoredArticle};
use crate::store::FeedRow;
use crate::text::{clean_text, truncate_chars};

// Discord limits (https://discord.com/developers/docs/resources/message)
pub const MAX_EMBED_TITLE: usize = 256;
pub const MAX_EMBED_DESCRIPTION: usize = 4096;
pub const MAX_EMBED_TOTAL: usize = 6000;
pub const MAX_EMBED_FIELDS: usize = 25;
pub const MAX_FIELD_NAME: usize = 256;
pub const MAX_FIELD_VALUE: usize = 1024;
pub const MAX_FOOTER: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    Compact,
    Standard,
    Detailed,
}

impl Template {
    pub fn parse(s: &str) -> Self {
        match s {
            "compact" => Template::Compact,
            "detailed" => Template::Detailed,
            _ => Template::Standard,
        }
    }
}

/// Everything needed to render one Discord message payload.
pub struct RenderContext<'a> {
    pub feed: &'a FeedRow,
    pub theme_name: Option<&'a str>,
    pub theme_color_hex: Option<&'a str>,
    pub template: Template,
    /// Number of independent sources relaying this story (consensus, M4).
    pub source_count: usize,
    /// Names of the other feeds relaying this story (empty when unique).
    pub related_names: &'a [String],
}

#[derive(Debug, Serialize)]
pub struct DiscordPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    pub embeds: Vec<Embed>,
    pub allowed_mentions: AllowedMentions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<ComponentRow>>,
}

#[derive(Debug, Serialize)]
pub struct ComponentRow {
    #[serde(rename = "type")]
    pub kind: u8,
    pub components: Vec<ButtonComponent>,
}

#[derive(Debug, Serialize)]
pub struct ButtonComponent {
    #[serde(rename = "type")]
    pub kind: u8,
    pub style: u8,
    pub label: String,
    pub emoji: ButtonEmoji,
    pub custom_id: String,
}

#[derive(Debug, Serialize)]
pub struct ButtonEmoji {
    pub name: String,
}

/// 👍 / 👎 feedback buttons attached to article embeds. The clicks are
/// answered by the hosted interactions worker — see `worker/`.
fn feedback_components() -> Vec<ComponentRow> {
    vec![ComponentRow {
        kind: 1,
        components: vec![
            ButtonComponent {
                kind: 2,
                style: 2,
                label: "Pertinent".into(),
                emoji: ButtonEmoji {
                    name: "👍".into()
                },
                custom_id: "specula:up".into(),
            },
            ButtonComponent {
                kind: 2,
                style: 2,
                label: "Non pertinent".into(),
                emoji: ButtonEmoji {
                    name: "👎".into()
                },
                custom_id: "specula:down".into(),
            },
        ],
    }]
}

#[derive(Debug, Serialize)]
pub struct AllowedMentions {
    pub parse: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct Embed {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub color: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<Footer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<ImageRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EmbedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Footer {
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct ImageRef {
    pub url: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Serialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "is_false")]
    pub inline: bool,
}

/// Build a Discord message payload for a scored article.
/// `allowed_mentions.parse` is always empty — feed content can never ping.
/// Role pings (M4) are added by the caller via `with_role_ping`, which sets
/// `content` to an app-generated `<@&id>` and `roles: [id]`.
pub fn build_payload(scored: &ScoredArticle, ctx: &RenderContext) -> DiscordPayload {
    let embed = build_embed(scored, ctx, None);
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
        components: Some(feedback_components()),
    }
}

/// Build a payload whose embed carries a structured digest (§4.10):
/// title (possibly translated), summary, key points, **Pourquoi c'est
/// important**. `digest` may be LLM-generated or extractive — same layout.
pub fn build_payload_with_digest(
    scored: &ScoredArticle,
    ctx: &RenderContext,
    digest: Option<&ArticleDigest>,
) -> DiscordPayload {
    let embed = build_embed(scored, ctx, digest);
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
        components: Some(feedback_components()),
    }
}

/// Add an application-generated role ping (critical articles only, M4).
/// The `<@&id>` string is built by us, never taken from feed content.
pub fn with_role_ping(payload: DiscordPayload, role_id: &str) -> DiscordPayload {
    with_mentions(payload, Some(role_id), None)
}

/// Add application-generated mention pings for high-importance articles.
/// `role_id` produces `<@&id>` + `allowed_mentions.roles`, `user_id`
/// produces `<@id>` + `allowed_mentions.users`. Both may be set — the
/// strings are built by us, never taken from feed content.
pub fn with_mentions(
    mut payload: DiscordPayload,
    role_id: Option<&str>,
    user_id: Option<&str>,
) -> DiscordPayload {
    let mut mentions = Vec::new();
    if let Some(r) = role_id.filter(|s| !s.trim().is_empty()) {
        mentions.push(format!("<@&{r}>"));
        payload.allowed_mentions.roles = Some(vec![r.to_string()]);
    }
    if let Some(u) = user_id.filter(|s| !s.trim().is_empty()) {
        mentions.push(format!("<@{u}>"));
        payload.allowed_mentions.users = Some(vec![u.to_string()]);
    }
    if !mentions.is_empty() {
        payload.content = Some(mentions.join(" "));
    }
    payload
}

fn build_embed(
    scored: &ScoredArticle,
    ctx: &RenderContext,
    digest: Option<&ArticleDigest>,
) -> Embed {
    let a = &scored.article;
    let color = theme_color(ctx.theme_color_hex, &scored.importance);

    let mut description = match digest {
        Some(d) => digest_description(d),
        None => a.summary.as_deref().map(clean_text).unwrap_or_default(),
    };
    // Reserve room for fields/footer inside the 6000-char embed budget.
    let overhead = estimate_overhead(scored, ctx);
    let desc_budget = MAX_EMBED_DESCRIPTION.min(MAX_EMBED_TOTAL.saturating_sub(overhead));
    description = truncate_preserving_codeblocks(&description, desc_budget);

    let footer_text = format!(
        "{} · {}",
        ctx.feed.name,
        a.published
            .as_deref()
            .map(|t| t.get(..10).unwrap_or(t).to_string())
            .unwrap_or_else(|| "no date".to_string())
    );

    let mut fields = Vec::new();
    match ctx.template {
        Template::Compact => {}
        Template::Standard | Template::Detailed => {
            fields.push(EmbedField {
                name: "Importance".into(),
                value: importance_label(&scored.importance).into(),
                inline: true,
            });
            fields.push(EmbedField {
                name: "Score".into(),
                value: format!(
                    "Pertinence {:.0}% · Priorité {:.0}%",
                    scored.score * 100.0,
                    scored.priority_score * 100.0
                ),
                inline: true,
            });
            if !ctx.related_names.is_empty() {
                fields.push(EmbedField {
                    name: "Confirmé par".into(),
                    value: truncate_chars(&ctx.related_names.join(", "), MAX_FIELD_VALUE, "…"),
                    inline: true,
                });
            }
        }
    }
    if ctx.template == Template::Detailed {
        if let Some(src) = a.author.as_deref() {
            fields.push(EmbedField {
                name: "Auteur".into(),
                value: truncate_chars(src, MAX_FIELD_VALUE, "…"),
                inline: true,
            });
        }
    }
    fields.truncate(MAX_EMBED_FIELDS);

    Embed {
        title: truncate_chars(
            &clean_text(digest.map(|d| d.title.as_str()).unwrap_or(&a.title)),
            MAX_EMBED_TITLE,
            "…",
        ),
        url: Some(a.url.clone()),
        description: if description.is_empty() {
            None
        } else {
            Some(description)
        },
        color,
        footer: Some(Footer {
            text: truncate_chars(&footer_text, MAX_FOOTER, "…"),
        }),
        image: a.image.as_ref().map(|u| ImageRef { url: u.clone() }),
        thumbnail: None,
        fields,
        timestamp: a.published.clone(),
    }
}

/// Structured embed body (§4.10): summary, bullet points, "why it matters".
fn digest_description(d: &ArticleDigest) -> String {
    let mut out = clean_text(&d.tldr);
    if !d.key_points.is_empty() {
        out.push_str("\n\n");
        for p in &d.key_points {
            out.push_str(&format!("• {}\n", clean_text(p)));
        }
    }
    if !d.why_it_matters.is_empty() {
        out.push_str(&format!(
            "\n**Pourquoi c'est important** {}",
            clean_text(&d.why_it_matters)
        ));
    }
    out
}

/// Build the payload for a daily/weekly digest message: a single embed that
/// lists the period's top articles as markdown links (§4.10).
pub fn build_digest_payload(
    theme_name: &str,
    theme_color_hex: Option<&str>,
    channel_name: &str,
    period_label: &str,
    items: &[crate::store::RecentArticle],
) -> DiscordPayload {
    let mut lines: Vec<String> = Vec::new();
    for it in items.iter().take(15) {
        let imp = it.importance.as_deref().unwrap_or("normal");
        let marker = match imp {
            "critical" => "🔴 ",
            "high" => "🟠 ",
            _ => "",
        };
        let src = if it.source_name.is_empty() {
            String::new()
        } else {
            format!(" · {}", it.source_name)
        };
        // first_seen_at is RFC3339 — keep DD/MM for a compact digest line.
        let date = it
            .first_seen_at
            .get(8..10)
            .zip(it.first_seen_at.get(5..7))
            .map(|(d, m)| format!("{d}/{m}"))
            .unwrap_or_default();
        lines.push(format!(
            "{marker}[{}]({}){src} · {date}",
            clean_text(&it.title),
            it.url
        ));
    }
    let mut description = lines.join("\n");
    if description.chars().count() > MAX_EMBED_DESCRIPTION - 100 {
        description = truncate_preserving_codeblocks(&description, MAX_EMBED_DESCRIPTION - 100);
    }
    let embed = Embed {
        title: truncate_chars(
            &format!("📡 Digest {theme_name} · {period_label}"),
            MAX_EMBED_TITLE,
            "…",
        ),
        url: None,
        description: if description.is_empty() {
            None
        } else {
            Some(description)
        },
        color: theme_color(theme_color_hex, &Importance::Normal),
        footer: Some(Footer {
            text: truncate_chars(&format!("Specula · {channel_name}"), MAX_FOOTER, "…"),
        }),
        image: None,
        thumbnail: None,
        fields: vec![EmbedField {
            name: "Articles".into(),
            value: items.len().min(15).to_string(),
            inline: true,
        }],
        timestamp: Some(crate::timeutil::now_rfc3339()),
    };
    DiscordPayload {
        content: None,
        embeds: vec![embed],
        allowed_mentions: AllowedMentions {
            parse: vec![],
            roles: None,
            users: None,
        },
        components: None,
    }
}

fn importance_label(i: &Importance) -> &'static str {
    match i {
        Importance::Normal => "Normale",
        Importance::High => "Élevée",
        Importance::Critical => "Critique",
    }
}

/// Theme color if provided, else semantic color per importance.
fn theme_color(theme_hex: Option<&str>, importance: &Importance) -> u32 {
    if let Some(hex) = theme_hex {
        if let Some(c) = parse_hex_color(hex) {
            return c;
        }
    }
    match importance {
        // Specula brand accent (#0047ff in src/styles/tokens.css).
        Importance::Normal => 0x0047FF,
        Importance::High => 0x1A58FF,
        Importance::Critical => 0xE74C3C, // semantic red, kept for alerts
    }
}

pub fn parse_hex_color(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 || h.len() == 8 {
        u32::from_str_radix(h.get(..6).unwrap_or(h), 16).ok()
    } else {
        None
    }
}

fn estimate_overhead(scored: &ScoredArticle, ctx: &RenderContext) -> usize {
    // Conservative estimate of non-description embed content.
    let mut n =
        scored.article.title.chars().count() + scored.article.url.len() + ctx.feed.name.len() + 64;
    match ctx.template {
        Template::Compact => {}
        _ => n += 120,
    }
    if ctx.template == Template::Detailed {
        n += 200;
    }
    n.min(MAX_EMBED_TOTAL / 2)
}

/// Truncate to `max_chars` without breaking a fenced code block.
/// Two-pass: if the kept text ends inside an unclosed ``` fence, the keep
/// length is reduced so the closing fence + ellipsis still fit the budget.
pub fn truncate_preserving_codeblocks(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let suffix = "…";
    let fence_close = "\n```";
    let keep_plain = max_chars.saturating_sub(suffix.chars().count());
    let head: String = text.chars().take(keep_plain).collect();
    if head.matches("```").count().is_multiple_of(2) {
        let mut out = head;
        out.push_str(suffix);
        return out;
    }
    let keep_fenced =
        max_chars.saturating_sub(suffix.chars().count() + fence_close.chars().count());
    let head: String = text.chars().take(keep_fenced).collect();
    format!("{head}{fence_close}{suffix}")
}

/// Serialize payload to the JSON body sent to Discord.
pub fn payload_json(payload: &DiscordPayload) -> Value {
    serde_json::to_value(payload).unwrap_or_else(|_| json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Article;
    use crate::scorer::{Importance, ScoredArticle};
    use crate::store::FeedRow;

    fn scored(summary: Option<&str>) -> ScoredArticle {
        ScoredArticle {
            article: Article {
                title: "T".into(),
                url: "https://ex.com/a".into(),
                published: Some("2026-11-17T10:00:00Z".into()),
                summary: summary.map(str::to_string),
                image: None,
                author: None,
            },
            url_hash: "h".into(),
            canonical_url: "https://ex.com/a".into(),
            score: 0.8,
            priority_score: 0.8,
            importance: Importance::Normal,
            reasons: vec![],
            keyword_hits: 0,
            themed: false,
        }
    }

    fn feed() -> FeedRow {
        FeedRow {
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
        }
    }

    #[test]
    fn payload_has_no_mentions() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
        };
        let p = build_payload(&scored(Some("hello")), &ctx);
        assert!(p.allowed_mentions.parse.is_empty());
        assert!(p.content.is_none());
        let v = payload_json(&p);
        assert_eq!(v["allowed_mentions"]["parse"], json!([]));
    }

    #[test]
    fn role_ping_only_via_explicit_call() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
        };
        let p = with_role_ping(build_payload(&scored(None), &ctx), "12345");
        assert_eq!(p.content.as_deref(), Some("<@&12345>"));
        assert_eq!(
            p.allowed_mentions.roles.as_deref(),
            Some(&["12345".to_string()][..])
        );
    }

    #[test]
    fn mentions_combine_role_and_user() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: None,
            template: Template::Standard,
            source_count: 1,
            related_names: &[],
        };
        let p = with_mentions(
            build_payload(&scored(None), &ctx),
            Some("999"),
            Some("12345"),
        );
        assert_eq!(p.content.as_deref(), Some("<@&999> <@12345>"));
        assert_eq!(
            p.allowed_mentions.roles.as_deref(),
            Some(&["999".to_string()][..])
        );
        assert_eq!(
            p.allowed_mentions.users.as_deref(),
            Some(&["12345".to_string()][..])
        );
    }

    #[test]
    fn truncation_closes_open_fence() {
        let long = format!("intro\n```rust\n{}\n```\noutro", "x".repeat(5000));
        // Force cut inside the code block.
        let cut_at = long.find("```rust").unwrap() + 20;
        let text = format!("{}{}", &long[..cut_at], &long[cut_at..]);
        let out = truncate_preserving_codeblocks(&text, cut_at + 10);
        assert_eq!(
            out.matches("```").count() % 2,
            0,
            "unbalanced fences: {out}"
        );
        assert!(out.chars().count() <= cut_at + 10 + 4);
    }

    #[test]
    fn embed_within_limits() {
        let ctx = RenderContext {
            feed: &feed(),
            theme_name: None,
            theme_color_hex: Some("#FF5733"),
            template: Template::Detailed,
            source_count: 3,
            related_names: &[],
        };
        let s = scored(Some(&"word ".repeat(2000)));
        let p = build_payload(&s, &ctx);
        let e = &p.embeds[0];
        assert!(e.title.chars().count() <= MAX_EMBED_TITLE);
        if let Some(d) = &e.description {
            assert!(d.chars().count() <= MAX_EMBED_DESCRIPTION);
        }
        assert!(e.fields.len() <= MAX_EMBED_FIELDS);
    }

    #[test]
    fn hex_color_parsed() {
        assert_eq!(parse_hex_color("#FF5733"), Some(0xFF5733));
        assert_eq!(parse_hex_color("bad"), None);
    }
}
