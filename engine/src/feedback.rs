//! Discord feedback ingestion: reactions and replies on Specula embeds are
//! turned into `article_feedback` rows that steer theme scoring and the LLM
//! relevance judge. Runs at the start of each cycle — no persistent
//! connection needed, plain REST reads.
//!
//! Reader convention: 👍 = pertinent, 👎 = non pertinent, and replying to
//! the embed attaches a comment (a reply alone counts as 'noise' + comment).

use std::collections::HashMap;

use serde_json::Value;

use crate::discord::DiscordClient;
use crate::store::{ChannelRow, DeliveryRow, Store};

const EMOJI_USEFUL: &str = "%F0%9F%91%8D"; // 👍
const EMOJI_NOISE: &str = "%F0%9F%91%8E"; // 👎
const SCAN_LIMIT: u32 = 50;

/// Name of the queue channel the interactions worker posts into.
pub const QUEUE_CHANNEL_NAME: &str = "specula-feedback";

/// Drain the `#specula-feedback` queue channel: the interactions worker
/// posts one JSON message per button click (`{"u":url,"v":verdict,"c":comment}`),
/// we import each into `article_feedback` then delete the queue message.
/// Returns the number of items imported. Never fails the cycle.
pub fn collect_queue(store: &Store, discord: &DiscordClient, guild_id: &str) -> usize {
    let channels = match discord.list_guild_channels(guild_id) {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let Some(queue_id) = channels.iter().find_map(|c| {
        let is_text = c["type"].as_i64() == Some(0);
        let name = c["name"].as_str().unwrap_or("");
        (is_text && name.eq_ignore_ascii_case(QUEUE_CHANNEL_NAME))
            .then(|| c["id"].as_str().unwrap_or_default().to_string())
    }) else {
        return 0;
    };
    let messages = match discord.list_channel_messages(&queue_id, SCAN_LIMIT) {
        Ok(m) => m,
        Err(_) => return 0,
    };
    let mut imported = 0usize;
    for m in &messages {
        let Some(mid) = m["id"].as_str() else {
            continue;
        };
        let content = m["content"].as_str().unwrap_or("");
        let Ok(item) = serde_json::from_str::<serde_json::Value>(content) else {
            continue;
        };
        let (Some(url), Some(verdict)) = (
            item["u"].as_str().filter(|u| u.starts_with("http")),
            item["v"].as_str(),
        ) else {
            continue;
        };
        let comment = item["c"]
            .as_str()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| c.chars().take(400).collect::<String>());
        if store
            .record_article_feedback(url, Some(verdict), comment.as_deref())
            .is_ok()
        {
            imported += 1;
        }
        // Drain the queue item whether or not the import succeeded — a
        // malformed/duplicate entry must not be retried forever.
        let _ = discord.delete_message(&queue_id, mid);
    }
    imported
}

/// Scan recent deliveries for reader reactions/replies and record them.
/// Returns the number of articles updated. Discord read errors are swallowed
/// per channel — feedback must never break a cycle.
pub fn collect(store: &Store, discord: &DiscordClient, channels: &[ChannelRow]) -> usize {
    channels
        .iter()
        .map(|c| collect_channel(store, discord, c))
        .sum()
}

fn collect_channel(store: &Store, discord: &DiscordClient, channel: &ChannelRow) -> usize {
    let deliveries = match store.deliveries_for_channel(&channel.id, SCAN_LIMIT as usize) {
        Ok(d) => d,
        Err(_) => return 0,
    };
    let by_message: HashMap<&str, &DeliveryRow> = deliveries
        .iter()
        .filter_map(|d| d.message_id.as_deref().map(|m| (m, d)))
        .collect();
    if by_message.is_empty() {
        return 0;
    }
    let messages = match discord.list_channel_messages(&channel.id, SCAN_LIMIT) {
        Ok(m) => m,
        Err(_) => return 0,
    };
    // Index reply texts by the message they reference.
    let mut replies: HashMap<String, Vec<String>> = HashMap::new();
    for m in &messages {
        if let Some(target) = m["message_reference"]["message_id"].as_str() {
            if let Some(text) = clean_reply(m["content"].as_str().unwrap_or("")) {
                replies.entry(target.to_string()).or_default().push(text);
            }
        }
    }
    let mut updated = 0usize;
    for m in &messages {
        let Some(mid) = m["id"].as_str() else {
            continue;
        };
        let Some(delivery) = by_message.get(mid) else {
            continue;
        };
        // 👍 wins over 👎 when both are present.
        let feedback = if has_reaction(m, "👍")
            && !discord
                .reaction_users(&channel.id, mid, EMOJI_USEFUL)
                .unwrap_or_default()
                .is_empty()
        {
            Some("useful")
        } else if has_reaction(m, "👎")
            && !discord
                .reaction_users(&channel.id, mid, EMOJI_NOISE)
                .unwrap_or_default()
                .is_empty()
        {
            Some("noise")
        } else {
            None
        };
        let comment = replies.get(mid).map(|v| v.join(" | "));
        if feedback.is_none() && comment.is_none() {
            continue;
        }
        if store
            .record_article_feedback(&delivery.article_url, feedback, comment.as_deref())
            .is_ok()
        {
            updated += 1;
        }
    }
    updated
}

/// True when the message's embedded `reactions` summary lists `emoji_name`
/// with at least one reaction — avoids a REST call per message.
fn has_reaction(message: &Value, emoji_name: &str) -> bool {
    message["reactions"]
        .as_array()
        .map(|rs| {
            rs.iter().any(|r| {
                r["emoji"]["name"].as_str() == Some(emoji_name)
                    && r["count"].as_u64().unwrap_or(0) > 0
            })
        })
        .unwrap_or(false)
}

/// Strip Discord mention/channel tokens (`<@123>`, `<#456>`, ...) and
/// collapse whitespace. Returns None for empty results.
fn clean_reply(content: &str) -> Option<String> {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        match rest[lt..].find('>') {
            Some(gt) => rest = &rest[lt + gt + 1..],
            None => {
                out.push_str(&rest[lt..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.chars().take(400).collect())
    }
}
