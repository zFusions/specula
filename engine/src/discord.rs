use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use crate::error::{EngineError, EngineResult};
use crate::fetcher::HttpClient;
use crate::renderer::payload_json;
use crate::renderer::DiscordPayload;

const DISCORD_API: &str = "https://discord.com/api/v10";
const MAX_RETRIES: u32 = 8;
const MAX_RATE_LIMIT_WAIT: Duration = Duration::from_secs(60);

/// Process-wide gate: every Tauri command builds its own DiscordClient, so a
/// per-client lock can't serialize calls. Discord rate limits are per-token —
/// one global lock keeps concurrent UI calls from stampeding the API.
static SEND_GATE: Mutex<()> = Mutex::new(());

/// Discord REST client. Channel creation is idempotent: `ensure_*` methods
/// list existing channels first and only create what's missing.
pub struct DiscordClient {
    http: HttpClient,
    base_url: String,
    token: String,
    /// Webhook target: every channel message goes to this webhook instead
    /// of the bot API (single-channel hosted mode).
    webhook: Option<String>,
}

#[derive(Debug)]
pub struct SentMessage {
    pub id: String,
    pub channel_id: String,
}

impl DiscordClient {
    pub fn new(token: &str) -> EngineResult<Self> {
        Self::with_options(token, DISCORD_API, false)
    }

    /// `allow_private_http` is for tests against a local mock only.
    pub fn for_testing(token: &str, base_url: &str) -> EngineResult<Self> {
        Self::with_options(token, base_url, true)
    }

    fn with_options(token: &str, base_url: &str, allow_private: bool) -> EngineResult<Self> {
        Ok(Self {
            http: HttpClient::new(allow_private)?,
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
            webhook: None,
        })
    }

    /// Validate the token: GET /users/@me. Returns the full user object
    /// (id, username, avatar, bot flag…) so callers can display a profile.
    pub fn validate_token(&self) -> EngineResult<serde_json::Value> {
        self.request("GET", "/users/@me", None)
    }

    /// CDN avatar URL for a `/users/@me` payload — custom avatar when set,
    /// otherwise the default embed avatar for the account's index.
    pub fn avatar_url_for(user: &serde_json::Value) -> String {
        let id = user["id"].as_str().unwrap_or("0");
        if let Some(hash) = user["avatar"].as_str() {
            if !hash.is_empty() {
                let ext = if hash.starts_with("a_") { "gif" } else { "png" };
                return format!("https://cdn.discordapp.com/avatars/{id}/{hash}.{ext}?size=128");
            }
        }
        // Default avatar: new usernames use (id >> 22) % 6, legacy discriminator % 5.
        let index = if user["discriminator"].as_str() == Some("0") {
            id.parse::<u64>().map(|n| (n >> 22) % 6).unwrap_or(0)
        } else {
            user["discriminator"]
                .as_str()
                .and_then(|d| d.parse::<u64>().ok())
                .map(|d| d % 5)
                .unwrap_or(0)
        };
        format!("https://cdn.discordapp.com/embed/avatars/{index}.png")
    }

    /// List guilds the bot can see.
    pub fn list_guilds(&self) -> EngineResult<Vec<Value>> {
        let v = self.request("GET", "/users/@me/guilds", None)?;
        Ok(serde_json::from_value(v).unwrap_or_default())
    }

    /// List roles of a guild (for ping_role_id selection in the UI).
    pub fn list_roles(&self, guild_id: &str) -> EngineResult<Vec<Value>> {
        let v = self.request("GET", &format!("/guilds/{guild_id}/roles"), None)?;
        Ok(serde_json::from_value(v).unwrap_or_default())
    }

    /// List channels of a guild.
    pub fn list_guild_channels(&self, guild_id: &str) -> EngineResult<Vec<Value>> {
        let v = self.request("GET", &format!("/guilds/{guild_id}/channels"), None)?;
        Ok(serde_json::from_value(v).unwrap_or_default())
    }

    /// Find or create a category (type 4). Idempotent by name. When several
    /// same-named categories exist (leftovers from older provisioning bugs),
    /// pick the one already holding the most text channels so every run
    /// converges on a single category instead of bouncing between them.
    pub fn ensure_category(&self, guild_id: &str, name: &str) -> EngineResult<String> {
        let channels = self.list_guild_channels(guild_id)?;
        let wanted = discord_channel_name(name);
        let best = channels
            .iter()
            .filter(|c| {
                c["type"].as_i64() == Some(4)
                    && c["name"]
                        .as_str()
                        .unwrap_or("")
                        .eq_ignore_ascii_case(&wanted)
            })
            .max_by_key(|cat| {
                let id = cat["id"].as_str().unwrap_or("");
                channels
                    .iter()
                    .filter(|c| {
                        c["type"].as_i64() == Some(0) && c["parent_id"].as_str() == Some(id)
                    })
                    .count()
            })
            .and_then(|c| c["id"].as_str().map(str::to_string));
        if let Some(id) = best {
            return Ok(id);
        }
        let body = json!({ "name": name, "type": 4 });
        let v = self.request("POST", &format!("/guilds/{guild_id}/channels"), Some(&body))?;
        Ok(v["id"].as_str().unwrap_or_default().to_string())
    }

    /// Find or create a text channel (type 0) under a category. Idempotent:
    /// reuses a same-named Specula channel even when it sits under a
    /// duplicate category, moving it into place instead of recreating it.
    pub fn ensure_channel(
        &self,
        guild_id: &str,
        category_id: &str,
        name: &str,
    ) -> EngineResult<String> {
        Ok(self
            .ensure_channels(guild_id, category_id, &[name.to_string()])?
            .remove(0)
            .0)
    }

    /// Batch variant of [`ensure_channel`]: lists guild channels ONCE, then
    /// creates only the missing ones. Returns `(channel_id, requested_name)`
    /// aligned with `names`. Provisioning N themes costs ~N+2 API calls
    /// instead of ~2N+1 — matters because every call is rate-limit gated.
    ///
    /// Dedup is guild-wide, not parent-scoped: Specula channels left under
    /// duplicate "Specula" categories are moved into `category_id` rather
    /// than recreated, and empty duplicates are deleted.
    pub fn ensure_channels(
        &self,
        guild_id: &str,
        category_id: &str,
        names: &[String],
    ) -> EngineResult<Vec<(String, String)>> {
        let mut channels = self.list_guild_channels(guild_id)?;
        // Names of every category sharing the target's name ("Specula") —
        // duplicates included, so orphaned Specula channels are recognized
        // as ours and consolidated instead of duplicated.
        let target_cat = channels
            .iter()
            .find(|c| c["id"].as_str() == Some(category_id) && c["type"].as_i64() == Some(4))
            .and_then(|c| c["name"].as_str())
            .map(discord_channel_name)
            .unwrap_or_else(|| "specula".into());
        let specula_parents: std::collections::HashSet<String> = channels
            .iter()
            .filter(|p| {
                p["type"].as_i64() == Some(4)
                    && discord_channel_name(p["name"].as_str().unwrap_or(""))
                        .eq_ignore_ascii_case(&target_cat)
            })
            .filter_map(|p| p["id"].as_str().map(str::to_string))
            .collect();

        let mut out = Vec::with_capacity(names.len());
        for name in names {
            let wanted = discord_channel_name(name);
            let matches: Vec<usize> = channels
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    let is_text = c["type"].as_i64() == Some(0);
                    let parent = c["parent_id"].as_str().unwrap_or("");
                    let cname = discord_channel_name(c["name"].as_str().unwrap_or(""));
                    (is_text && specula_parents.contains(parent) && cname == wanted).then_some(i)
                })
                .collect();

            // Prefer a channel already under the target category; otherwise
            // take the first Specula match and move it into place.
            let chosen = matches
                .iter()
                .copied()
                .find(|&i| channels[i]["parent_id"].as_str() == Some(category_id))
                .or_else(|| matches.first().copied());

            let id = match chosen {
                Some(i) => {
                    let id = channels[i]["id"].as_str().unwrap_or_default().to_string();
                    if channels[i]["parent_id"].as_str() != Some(category_id) {
                        self.move_channel(&id, category_id)?;
                        channels[i]["parent_id"] = json!(category_id);
                    }
                    // Empty duplicates under other Specula categories are
                    // deleted; ones with messages are left for manual
                    // cleanup (deleting history is not our call).
                    for &j in matches.iter().filter(|&&j| j != i) {
                        let dup_id = channels[j]["id"].as_str().unwrap_or_default().to_string();
                        if channels[j]["last_message_id"].is_null() {
                            if let Err(e) = self.delete_channel(&dup_id) {
                                tracing::warn!(channel = %dup_id, error = %e, "dup channel cleanup failed");
                            }
                        }
                    }
                    id
                }
                None => {
                    let body = json!({
                        "name": wanted,
                        "type": 0,
                        "parent_id": category_id,
                    });
                    let v =
                        self.request("POST", &format!("/guilds/{guild_id}/channels"), Some(&body))?;
                    let id = v["id"].as_str().unwrap_or_default().to_string();
                    // Keep the snapshot fresh so duplicate names in `names`
                    // resolve to the channel we just created.
                    channels.push(v);
                    id
                }
            };
            out.push((id, name.clone()));
        }
        Ok(out)
    }

    /// Move a channel under another category (PATCH parent_id).
    fn move_channel(&self, channel_id: &str, category_id: &str) -> EngineResult<()> {
        let body = json!({ "parent_id": category_id });
        self.request("PATCH", &format!("/channels/{channel_id}"), Some(&body))?;
        Ok(())
    }

    /// Delete a channel message (204 on success). Used to drain the
    /// specula-feedback queue after its items are imported.
    pub fn delete_message(&self, channel_id: &str, message_id: &str) -> EngineResult<()> {
        self.request(
            "DELETE",
            &format!("/channels/{channel_id}/messages/{message_id}"),
            None,
        )?;
        Ok(())
    }

    /// Delete a channel (204 No Content on success). Used when the user
    /// removes a Specula channel — the salon disappears from Discord too.
    pub fn delete_channel(&self, channel_id: &str) -> EngineResult<()> {
        self.request("DELETE", &format!("/channels/{channel_id}"), None)?;
        Ok(())
    }

    /// Send an embed payload to a guild channel.
    pub fn send_channel_message(
        &self,
        channel_id: &str,
        payload: &DiscordPayload,
    ) -> EngineResult<SentMessage> {
        let body = payload_json(payload);
        if let Some(hook) = &self.webhook {
            let url = webhook_wait_url(hook);
            let v = self.request_url("POST", &url, Some(&body), false)?;
            return Ok(SentMessage {
                id: v["id"].as_str().unwrap_or_default().to_string(),
                channel_id: channel_id.to_string(),
            });
        }
        let path = format!("/channels/{channel_id}/messages");
        let v = self.request("POST", &path, Some(&body))?;
        Ok(SentMessage {
            id: v["id"].as_str().unwrap_or_default().to_string(),
            channel_id: channel_id.to_string(),
        })
    }

    /// Recent channel messages (newest first) as raw Discord objects.
    pub fn list_channel_messages(&self, channel_id: &str, limit: u32) -> EngineResult<Vec<Value>> {
        let v = self.request(
            "GET",
            &format!("/channels/{channel_id}/messages?limit={limit}"),
            None,
        )?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    /// Non-bot user ids who reacted with `emoji` (URL-encoded unicode, e.g.
    /// "%F0%9F%91%8D" for 👍) on a message.
    pub fn reaction_users(
        &self,
        channel_id: &str,
        message_id: &str,
        emoji: &str,
    ) -> EngineResult<Vec<String>> {
        let v = self.request(
            "GET",
            &format!("/channels/{channel_id}/messages/{message_id}/reactions/{emoji}?limit=100"),
            None,
        )?;
        Ok(v.as_array()
            .map(|users| {
                users
                    .iter()
                    .filter(|u| u["bot"].as_bool() != Some(true))
                    .filter_map(|u| u["id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Webhook-only client for testing before a guild exists: no token needed.
    /// `allow_private` permits http://127.0.0.1 mock servers — dev/test only.
    pub fn for_webhook(allow_private: bool) -> EngineResult<Self> {
        Ok(Self {
            http: HttpClient::new(allow_private)?,
            base_url: DISCORD_API.to_string(),
            token: String::new(),
            webhook: None,
        })
    }

    /// Delivery client bound to one webhook: `send_channel_message` and
    /// `edit_channel_message` ignore the channel id and use the webhook, so
    /// the pipeline keeps its delivery bookkeeping (dedup, retries, merges).
    /// Only https://discord.com/api/webhooks/… URLs are accepted, unless
    /// `allow_private` (local mock tests).
    pub fn for_webhook_target(webhook_url: &str, allow_private: bool) -> EngineResult<Self> {
        if !allow_private && !is_discord_webhook_url(webhook_url) {
            return Err(EngineError::Config(
                "URL de webhook invalide (attendu https://discord.com/api/webhooks/...)".into(),
            ));
        }
        let mut c = Self::for_webhook(allow_private)?;
        c.webhook = Some(webhook_url.trim_end_matches('/').to_string());
        Ok(c)
    }

    pub fn is_webhook(&self) -> bool {
        self.webhook.is_some()
    }

    /// Replace the content of a message the app posted earlier (used to add
    /// "Aussi couvert par" when another outlet covers the same story).
    pub fn edit_channel_message(
        &self,
        channel_id: &str,
        message_id: &str,
        body: &Value,
    ) -> EngineResult<()> {
        match &self.webhook {
            Some(hook) => {
                let base = hook.split('?').next().unwrap_or(hook);
                if !message_id.chars().all(|c| c.is_ascii_digit()) {
                    return Err(EngineError::Config("message id invalide".into()));
                }
                let url = format!("{base}/messages/{message_id}");
                self.request_url("PATCH", &url, Some(body), false)?;
            }
            None => {
                self.request(
                    "PATCH",
                    &format!("/channels/{channel_id}/messages/{message_id}"),
                    Some(body),
                )?;
            }
        }
        Ok(())
    }

    /// Send a pre-built JSON payload (Value) to a webhook. Used by the CLI
    /// for webhook-only delivery before guild channels exist.
    pub fn send_webhook_value(&self, webhook_url: &str, body: &Value) -> EngineResult<SentMessage> {
        let _guard = SEND_GATE.lock().unwrap_or_else(|e| e.into_inner());
        // Webhook endpoints carry their own secret in the URL — no bot auth.
        // wait=true makes Discord return the created message (id for deliveries).
        let url = webhook_wait_url(webhook_url);
        let resp = self.http.post_json_raw(&url, body, None)?;
        handle_response(resp, &url).map(|v| SentMessage {
            id: v["id"].as_str().unwrap_or_default().to_string(),
            channel_id: "webhook".to_string(),
        })
    }

    /// Send to a webhook URL (full URL, used for testing before a guild exists).
    /// The URL contains a secret token — never log it.
    pub fn send_webhook(
        &self,
        webhook_url: &str,
        payload: &DiscordPayload,
    ) -> EngineResult<SentMessage> {
        let body = payload_json(payload);
        let _guard = SEND_GATE.lock().unwrap_or_else(|e| e.into_inner());
        let url = webhook_wait_url(webhook_url);
        let resp = self.http.post_json_raw(&url, &body, None)?;
        handle_response(resp, &url).map(|v| SentMessage {
            id: v["id"].as_str().unwrap_or_default().to_string(),
            channel_id: "webhook".to_string(),
        })
    }

    // ---------- internals ----------

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> EngineResult<Value> {
        if self.webhook.is_some() {
            return Err(EngineError::Other(
                "operation not available in webhook mode".into(),
            ));
        }
        // Production API: every id in the path must be a snowflake, so a
        // crafted id ("../", "?") can never reach another endpoint with the
        // bot token.
        if self.base_url == DISCORD_API {
            validate_api_path(path)?;
        }
        let url = format!("{}{path}", self.base_url);
        self.request_url(method, &url, body, true)
    }

    fn request_url(
        &self,
        method: &str,
        url: &str,
        body: Option<&Value>,
        bot_auth: bool,
    ) -> EngineResult<Value> {
        let url = url.to_string();
        let _guard = SEND_GATE.lock().unwrap_or_else(|e| e.into_inner());
        for attempt in 0..MAX_RETRIES {
            let token = if bot_auth {
                Some(self.token.as_str())
            } else {
                None
            };
            let resp = self.http.request_json(method, &url, body, token)?;
            match classify(resp, &url, attempt)? {
                Ok(v) => return Ok(v),
                Err(wait) => {
                    std::thread::sleep(wait);
                    continue;
                }
            }
        }
        Err(EngineError::Discord {
            status: 429,
            body: "rate limit retries exhausted".to_string(),
        })
    }
}

/// Ids in API paths are snowflakes (17-20 digits). `@me` is allowed.
fn validate_api_path(path: &str) -> EngineResult<()> {
    let path = path.split('?').next().unwrap_or(path);
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    for (i, seg) in segs.iter().enumerate() {
        if *seg == ".." || seg.contains('%') && i > 0 && segs[i - 1] != "reactions" {
            return Err(EngineError::Config(format!(
                "chemin Discord invalide: {path}"
            )));
        }
        if i == 0 {
            continue;
        }
        let prev = segs[i - 1];
        if matches!(
            prev,
            "channels" | "guilds" | "messages" | "roles" | "users" | "members"
        ) && *seg != "@me"
            && !is_snowflake(seg)
        {
            return Err(EngineError::Config(format!(
                "identifiant Discord invalide: {seg}"
            )));
        }
    }
    Ok(())
}

/// 17-20 ASCII digits.
pub fn is_snowflake(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit())
}

fn is_discord_webhook_url(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    u.scheme() == "https"
        && matches!(
            u.host_str(),
            Some("discord.com" | "discordapp.com" | "ptb.discord.com" | "canary.discord.com")
        )
        && u.path().starts_with("/api/webhooks/")
}

/// Discord channel names: lowercase, spaces → dashes, limited charset.
pub fn discord_channel_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_hyphen = false;
    for c in name.chars() {
        let mapped = if c.is_ascii_alphanumeric() {
            Some(c.to_ascii_lowercase())
        } else if c.is_alphanumeric() {
            c.to_lowercase().next()
        } else if c.is_whitespace() || c == '_' || c == '-' || c == '&' || c == '/' || c == '.' {
            Some('-')
        } else {
            None
        };
        let Some(ch) = mapped else {
            continue;
        };
        if ch == '-' {
            if !last_hyphen && !out.is_empty() {
                out.push('-');
                last_hyphen = true;
            }
        } else {
            out.push(ch);
            last_hyphen = false;
        }
    }
    out.trim_matches('-').to_string()
}

/// Outcome of one HTTP attempt: Ok(Value) success, Err(Duration) = wait & retry.
fn classify(
    resp: reqwest::blocking::Response,
    url: &str,
    attempt: u32,
) -> EngineResult<Result<Value, Duration>> {
    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<f64>().ok());
    let rate_remaining = resp
        .headers()
        .get("x-ratelimit-remaining")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok());
    let rate_reset_after = resp
        .headers()
        .get("x-ratelimit-reset-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<f64>().ok());
    let body_text = resp.text().unwrap_or_default();

    if status == 429 {
        if attempt + 1 >= MAX_RETRIES {
            return Err(EngineError::Discord {
                status,
                body: body_text,
            });
        }
        // Discord sends retry_after in the JSON body (seconds, float) or
        // Retry-After / X-RateLimit-Reset-After headers.
        let wait_secs = serde_json::from_str::<Value>(&body_text)
            .ok()
            .and_then(|v| v["retry_after"].as_f64())
            .or(retry_after)
            .or(rate_reset_after)
            .unwrap_or(1.0);
        let wait = Duration::from_secs_f64(wait_secs).min(MAX_RATE_LIMIT_WAIT);
        tracing::warn!(url, wait_secs, "discord rate limited, retrying");
        return Ok(Err(wait));
    }

    // Proactive backoff: remaining == 0 → wait until reset.
    if rate_remaining == Some(0) {
        if let Some(reset) = rate_reset_after {
            if reset > 0.0 && attempt + 1 < MAX_RETRIES {
                let wait = Duration::from_secs_f64(reset).min(MAX_RATE_LIMIT_WAIT);
                tracing::debug!(url, "discord rate limit bucket empty, waiting");
                return Ok(Err(wait));
            }
        }
    }

    if !(200..300).contains(&status) {
        return Err(EngineError::Discord {
            status,
            body: body_text,
        });
    }
    // 204/empty bodies (DELETE) carry no JSON.
    if body_text.trim().is_empty() {
        return Ok(Ok(Value::Null));
    }
    let v: Value = serde_json::from_str(&body_text).map_err(|e| EngineError::Discord {
        status,
        body: format!("invalid JSON: {e}"),
    })?;
    Ok(Ok(v))
}

/// Append `wait=true` so Discord returns the created message (id for deliveries).
fn webhook_wait_url(url: &str) -> String {
    let sep = if url.contains('?') { "&" } else { "?" };
    format!("{url}{sep}wait=true")
}

fn handle_response(resp: reqwest::blocking::Response, _url: &str) -> EngineResult<Value> {
    let status = resp.status().as_u16();
    let text = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(EngineError::Discord { status, body: text });
    }
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!({"id": "0"})))
}
