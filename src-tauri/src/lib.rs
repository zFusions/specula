//! Specula desktop shell: Tauri commands over `specula-engine`, a background
//! scheduler thread, tray icon and OS autostart. All heavy work (cycles,
//! Discord calls) runs on `spawn_blocking` — the engine is synchronous.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use specula_engine::catalog;
use specula_engine::config::{self, EngineConfig};
use specula_engine::discord::DiscordClient;
use specula_engine::fetcher::HttpClient;
use specula_engine::pipeline::{self, CycleOptions, CycleReport};
use specula_engine::store::{ChannelRow, Store};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

const KEYRING_SERVICE: &str = "specula";
const KEYRING_USER: &str = "discord-bot-token";
const SCHEDULER_TICK_SECS: u64 = 30;
const STATE_SCHEDULER_ENABLED: &str = "scheduler_enabled";
const STATE_LAST_CYCLE: &str = "last_cycle_at";

/// Embedded V1 catalog — `catalog-seed/` compiled into the binary.
const SEED_FILES: &[(&str, &str)] = &[
    (
        "themes.yaml",
        include_str!("../../catalog-seed/themes.yaml"),
    ),
    ("ai.yaml", include_str!("../../catalog-seed/ai.yaml")),
    (
        "cybersecurity.yaml",
        include_str!("../../catalog-seed/cybersecurity.yaml"),
    ),
    (
        "development.yaml",
        include_str!("../../catalog-seed/development.yaml"),
    ),
    (
        "open_source.yaml",
        include_str!("../../catalog-seed/open_source.yaml"),
    ),
];

pub struct AppState {
    pub store: Arc<Store>,
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    /// Session-only token fallback when the OS keychain is unavailable (§4.5).
    pub token_cache: Arc<Mutex<Option<String>>>,
    /// Prevents overlapping cycles (manual + scheduler).
    pub cycle_running: Arc<AtomicBool>,
    pub scheduler_enabled: Arc<AtomicBool>,
    pub scheduler_last_run: Arc<Mutex<Option<String>>>,
}

// ---------- helpers ----------

fn load_config(state: &AppState) -> EngineConfig {
    EngineConfig::load(&state.config_path).unwrap_or_default()
}

fn refresh_profile_snapshot(state: &AppState) {
    if let Err(error) = state.store.write_profile_snapshot(&state.data_dir) {
        tracing::warn!(error = %error, "could not refresh local profile files");
    }
}

fn http_client() -> Result<HttpClient, String> {
    HttpClient::new(false).map_err(|e| e.to_string())
}

fn cycle_options(cfg: &EngineConfig, data_dir: &std::path::Path) -> CycleOptions {
    CycleOptions {
        send_backfill: cfg.engine.send_backfill,
        dry_run: false,
        max_article_age_hours: cfg.engine.max_article_age_hours,
        dedup_window_hours: cfg.engine.dedup_window_hours,
        retention_days: cfg.engine.retention_days,
        ollama: Some(specula_engine::ollama::OllamaConfig {
            url: cfg.engine.ollama_url.clone(),
            model: cfg.engine.ollama_model.clone(),
            language: if cfg.engine.language.is_empty() {
                "fr".into()
            } else {
                cfg.engine.language.clone()
            },
            timeout_seconds: cfg.engine.ollama_timeout_seconds,
            local_model_dir: Some(data_dir.to_path_buf()),
        }),
    }
}

/// Discord token resolution order: env → keychain → session cache (§4.5).
fn discord_token(state: &AppState) -> Option<String> {
    resolve_discord_token(&state.token_cache)
}

fn discord_client(state: &AppState) -> Result<Option<DiscordClient>, String> {
    match discord_token(state) {
        Some(t) => DiscordClient::new(&t).map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// One full cycle. Shared by the manual command, the scheduler and the tray.
fn run_cycle_core_with(
    state: &AppState,
    dry_run: bool,
    app: Option<&tauri::AppHandle>,
) -> Result<CycleReport, String> {
    if state.cycle_running.swap(true, Ordering::SeqCst) {
        return Err("a cycle is already running".into());
    }
    let result = (|| {
        let cfg = load_config(state);
        let http = http_client()?;
        let discord = discord_client(state)?;
        let mut opts = cycle_options(&cfg, &state.data_dir);
        opts.dry_run = dry_run || discord.is_none();
        // Coarse stage updates → "cycle-progress" events so the UI can show
        // the cycle is alive instead of an unexplained long spinner.
        let progress = |msg: &str| {
            if let Some(a) = app {
                let _ = a.emit("cycle-progress", msg);
            }
        };
        let report = pipeline::run_cycle(
            &state.store,
            &http,
            discord.as_ref(),
            &opts,
            Some(&progress),
        );
        let _ = state
            .store
            .state_set(STATE_LAST_CYCLE, &specula_engine::timeutil::now_rfc3339());
        *state.scheduler_last_run.lock().unwrap() = Some(specula_engine::timeutil::now_rfc3339());
        Ok(report)
    })();
    state.cycle_running.store(false, Ordering::SeqCst);
    result
}

fn discord_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    cleaned
        .trim_matches('-')
        .chars()
        .take(90)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

// ---------- commands ----------

#[derive(Serialize)]
struct DiscordStatus {
    configured: bool,
    username: Option<String>,
    avatar_url: Option<String>,
    bot: Option<bool>,
    persisted: bool,
    /// Guild locked in config — restored instantly on screen open.
    guild_id: Option<String>,
}

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> Result<EngineConfig, String> {
    Ok(load_config(&state))
}

#[tauri::command]
fn save_config(state: tauri::State<'_, AppState>, cfg: EngineConfig) -> Result<(), String> {
    cfg.save(&state.config_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": state.data_dir.to_string_lossy(),
        "db_path": config::default_db_path().to_string_lossy(),
        "profile_json": state.data_dir.join("specula-profile.json").to_string_lossy(),
        "profile_markdown": state.data_dir.join("specula-profile.md").to_string_lossy(),
    })
}

#[tauri::command]
async fn import_catalog(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cat = catalog::load_seed_sources(SEED_FILES).map_err(|e| e.to_string())?;
        let n = catalog::import_catalog(&store, &cat).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({ "feeds": n, "themes": cat.themes.len() }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Import subscriptions selected by the user in the WebView. Parsing and
/// classification are local; this command never fetches a feed.
#[tauri::command]
async fn import_opml_text(
    state: tauri::State<'_, AppState>,
    text: String,
) -> Result<specula_engine::discoverer::ImportReport, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let feeds = specula_engine::opml::parse_opml(&text).map_err(|e| e.to_string())?;
        specula_engine::discoverer::import_opml(&store, &feeds).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn export_opml(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let feeds = state.store.all_feeds().map_err(|e| e.to_string())?;
    let exported = feeds
        .into_iter()
        .filter(|feed| feed.enabled)
        .map(|feed| specula_engine::opml::OpmlFeed {
            name: feed.name,
            feed_url: feed.feed_url,
            site_url: feed.site_url,
            groups: feed.themes,
        })
        .collect::<Vec<_>>();
    Ok(specula_engine::opml::render_opml(&exported))
}

#[tauri::command]
fn feed_health(
    state: tauri::State<'_, AppState>,
) -> Result<specula_engine::store::FeedHealthSummary, String> {
    state.store.feed_health_summary().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_themes(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::ThemeRow>, String> {
    state.store.themes().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_theme_preference(
    state: tauri::State<'_, AppState>,
    theme_id: String,
    preference: String,
) -> Result<(), String> {
    state
        .store
        .set_theme_preference(&theme_id, &preference)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(())
}

#[tauri::command]
fn list_interest_answers(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::InterestAnswer>, String> {
    state.store.interest_answers().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_interest_answers(
    state: tauri::State<'_, AppState>,
    answers: Vec<specula_engine::store::InterestAnswer>,
) -> Result<(), String> {
    state
        .store
        .replace_interest_answers(&answers)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(())
}

#[tauri::command]
fn save_profile(
    state: tauri::State<'_, AppState>,
    answers: Vec<specula_engine::store::InterestAnswer>,
    preferences: specula_engine::store::WatchPreferences,
) -> Result<(), String> {
    state
        .store
        .replace_interest_answers(&answers)
        .map_err(|e| e.to_string())?;
    state
        .store
        .save_watch_preferences(&preferences)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(())
}

#[tauri::command]
fn get_watch_preferences(
    state: tauri::State<'_, AppState>,
) -> Result<specula_engine::store::WatchPreferences, String> {
    state.store.watch_preferences().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_watch_preferences(
    state: tauri::State<'_, AppState>,
    preferences: specula_engine::store::WatchPreferences,
) -> Result<(), String> {
    state
        .store
        .save_watch_preferences(&preferences)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(())
}

#[tauri::command]
fn profile_revisions(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::ProfileRevision>, String> {
    state.store.profile_revisions().map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_profile_revision(
    state: tauri::State<'_, AppState>,
    id: i64,
) -> Result<specula_engine::store::WatchPreferences, String> {
    let preferences = state
        .store
        .restore_profile_revision(id)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(preferences)
}

#[tauri::command]
fn set_article_feedback(
    state: tauri::State<'_, AppState>,
    article_url: String,
    feedback: String,
) -> Result<(), String> {
    state
        .store
        .set_article_feedback(&article_url, &feedback)
        .map_err(|e| e.to_string())?;
    refresh_profile_snapshot(&state);
    Ok(())
}

#[tauri::command]
fn feedback_metrics(
    state: tauri::State<'_, AppState>,
) -> Result<specula_engine::store::FeedbackMetrics, String> {
    state.store.feedback_metrics().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_feeds(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::FeedRow>, String> {
    state.store.all_feeds().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_feed_enabled(
    state: tauri::State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .store
        .set_feed_enabled(&id, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_channels(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::ChannelRow>, String> {
    let mut channels = state.store.channels(false).map_err(|e| e.to_string())?;
    // Deduplicate by id — UI can show duplicates if refresh is called multiple times
    let mut seen = std::collections::HashSet::new();
    channels.retain(|c| seen.insert(c.id.clone()));
    Ok(channels)
}

#[tauri::command]
fn upsert_channel(
    state: tauri::State<'_, AppState>,
    channel: specula_engine::store::ChannelRow,
) -> Result<(), String> {
    state
        .store
        .upsert_channel(&channel)
        .map_err(|e| e.to_string())
}

/// Delete a channel row AND the Discord channel it points to. The Discord
/// side runs first: if it fails for a reason other than "already gone",
/// the local row is kept so the user can retry instead of losing track of
/// a salon that still exists on Discord.
#[tauri::command]
async fn delete_channel(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let store = state.store.clone();
    let token = discord_token(&state);
    tauri::async_runtime::spawn_blocking(move || {
        // Only snowflake ids are real Discord channels — `local-*` rows and
        // webhooks-only setups have nothing to delete upstream.
        let is_discord_id = !id.is_empty() && id.chars().all(|c| c.is_ascii_digit());
        if is_discord_id {
            if let Some(t) = token {
                let client = DiscordClient::new(&t).map_err(|e| e.to_string())?;
                match client.delete_channel(&id) {
                    Ok(()) => {}
                    Err(specula_engine::EngineError::Discord { status: 404, .. }) => {}
                    Err(e) => return Err(format!("discord: {e}")),
                }
            }
        }
        store.delete_channel(&id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_deliveries(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<specula_engine::store::DeliveryRow>, String> {
    state
        .store
        .recent_deliveries(limit.unwrap_or(200))
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct TokenResult {
    username: String,
    avatar_url: String,
    id: String,
    bot: bool,
    /// false = session-only (no OS keychain available, §4.5).
    persisted: bool,
}

/// Token resolution usable from a 'static closure (env → keychain → cache).
fn resolve_discord_token(token_cache: &Arc<Mutex<Option<String>>>) -> Option<String> {
    if let Ok(t) = std::env::var("SPECULA_DISCORD_TOKEN") {
        if !t.trim().is_empty() {
            return Some(t.trim().to_string());
        }
    }
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        if let Ok(t) = entry.get_password() {
            if !t.trim().is_empty() {
                return Some(t);
            }
        }
    }
    token_cache.lock().unwrap().clone()
}

#[tauri::command]
async fn discord_set_token(
    state: tauri::State<'_, AppState>,
    token: String,
) -> Result<TokenResult, String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("empty token".into());
    }
    let token_cache = state.token_cache.clone();
    let config_path = state.config_path.clone();
    // Blocking HTTP + keychain must not run on the async executor.
    tauri::async_runtime::spawn_blocking(move || {
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        // Validate against Discord before storing anything.
        let user = client.validate_token().map_err(|e| e.to_string())?;
        let username = user["username"].as_str().unwrap_or("unknown").to_string();
        let avatar_url = DiscordClient::avatar_url_for(&user);
        let id = user["id"].as_str().unwrap_or_default().to_string();
        let bot = user["bot"].as_bool().unwrap_or(false);

        let persisted = match keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
            Ok(entry) => entry.set_password(&token).is_ok(),
            Err(_) => false,
        };
        // Cache the profile so discord_status never needs the API again.
        if let Ok(mut cfg) = EngineConfig::load(&config_path) {
            cfg.discord.bot_username = Some(username.clone());
            cfg.discord.bot_avatar_url = Some(avatar_url.clone());
            cfg.discord.bot = Some(bot);
            let _ = cfg.save(&config_path);
        }
        *token_cache.lock().unwrap() = Some(token);
        Ok(TokenResult {
            username,
            avatar_url,
            id,
            bot,
            persisted,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn discord_clear_token(state: tauri::State<'_, AppState>) -> Result<(), String> {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_credential();
    }
    if let Ok(mut cfg) = EngineConfig::load(&state.config_path) {
        cfg.discord.bot_username = None;
        cfg.discord.bot_avatar_url = None;
        cfg.discord.bot = None;
        let _ = cfg.save(&state.config_path);
    }
    *state.token_cache.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
fn discord_status(state: tauri::State<'_, AppState>) -> Result<DiscordStatus, String> {
    // No HTTP here on purpose: profile + guild come from config/keychain so
    // the screen renders instantly. A validate_token call used to queue
    // behind running cycles (shared rate-limit gate) and made the whole
    // Discord page look reset for ~30 s on every visit.
    let cfg = load_config(&state);
    let persisted = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .and_then(|e| e.get_password())
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false);
    let token = resolve_discord_token(&state.token_cache);
    Ok(DiscordStatus {
        configured: token.is_some(),
        username: cfg.discord.bot_username.clone(),
        avatar_url: cfg.discord.bot_avatar_url.clone(),
        bot: cfg.discord.bot,
        persisted,
        guild_id: cfg.discord.guild_id.clone(),
    })
}

/// Lock (or clear, with an empty id) the guild Specula posts to. Persisted
/// in config.toml so the Discord screen restores it instantly.
#[tauri::command]
fn discord_set_guild(state: tauri::State<'_, AppState>, guild_id: String) -> Result<(), String> {
    let mut cfg = load_config(&state);
    let trimmed = guild_id.trim();
    cfg.discord.guild_id = if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    };
    cfg.save(&state.config_path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn discord_list_guilds(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    discord_list_blocking(state, |c| c.list_guilds()).await
}

#[tauri::command]
async fn discord_list_guild_channels(
    state: tauri::State<'_, AppState>,
    guild_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    discord_list_blocking(state, move |c| c.list_guild_channels(&guild_id)).await
}

#[tauri::command]
async fn discord_list_roles(
    state: tauri::State<'_, AppState>,
    guild_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    discord_list_blocking(state, move |c| c.list_roles(&guild_id)).await
}

/// Discord list calls are blocking HTTP — run them off the async executor.
async fn discord_list_blocking<F>(
    state: tauri::State<'_, AppState>,
    f: F,
) -> Result<Vec<serde_json::Value>, String>
where
    F: FnOnce(&DiscordClient) -> specula_engine::EngineResult<Vec<serde_json::Value>>
        + Send
        + 'static,
{
    let token = discord_token(&state).ok_or("no Discord token configured")?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        f(&client).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Create the "Specula" category + one channel per theme, idempotently, and
/// register them as realtime channels in the DB.
#[tauri::command]
async fn provision_guild(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    guild_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let store = state.store.clone();
    let token = discord_token(&state).ok_or("no Discord token configured")?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        let category = client
            .ensure_category(&guild_id, "Specula")
            .map_err(|e| e.to_string())?;
        let themes = store.themes().map_err(|e| e.to_string())?;
        // Pair each theme with its channel name up front so the batch call
        // stays aligned — one channel list fetch for the whole provision.
        let wanted: Vec<(&specula_engine::store::ThemeRow, String)> = themes
            .iter()
            .filter_map(|theme| {
                let name = discord_name(&theme.name);
                (!name.is_empty()).then_some((theme, name))
            })
            .collect();
        let mut names: Vec<String> = wanted.iter().map(|(_, n)| n.clone()).collect();
        names.push("tops-de-la-semaine".into());
        names.push("tops-du-jour".into());
        let channels = client
            .ensure_channels(&guild_id, &category, &names)
            .map_err(|e| e.to_string())?;
        let mut created = Vec::new();
        for ((channel_id, _), (theme, _)) in channels.iter().zip(wanted.iter()) {
            // A recreated Discord channel gets a new id — drop any stale row
            // for the same (guild, name) or UNIQUE(guild_id, name) rejects us.
            store
                .delete_channel_named(&guild_id, &theme.name)
                .map_err(|e| e.to_string())?;
            store
                .upsert_channel(&ChannelRow {
                    id: channel_id.clone(),
                    guild_id: guild_id.clone(),
                    name: theme.name.clone(),
                    theme_id: Some(theme.id.clone()),
                    category_id: Some(category.clone()),
                    mode: "realtime".into(),
                    template: "standard".into(),
                    // Quality floor: only the best-scored articles per cycle.
                    min_score: 0.68,
                    max_articles_per_cycle: 6,
                    max_article_age_hours: 48.0,
                    digest_hour: None,
                    ping_role_id: None,
                    ping_user_id: None,
                    ping_min_importance: "critical".into(),
                    enabled: true,
                    last_digest_at: None,
                })
                .map_err(|e| e.to_string())?;
            created.push(serde_json::json!({
                "id": channel_id,
                "name": theme.name,
                "theme_id": theme.id,
            }));
        }

        // Weekly "best of" channel: top articles of the week, all themes,
        // sent Monday ~13:00 local (digest_hour is UTC).
        let (top_id, _) = channels
            .get(wanted.len())
            .expect("weekly channel aligned with names");
        let top_name = "tops-de-la-semaine";
        store
            .delete_channel_named(&guild_id, top_name)
            .map_err(|e| e.to_string())?;
        store
            .upsert_channel(&ChannelRow {
                id: top_id.clone(),
                guild_id: guild_id.clone(),
                name: top_name.into(),
                theme_id: None,
                category_id: Some(category.clone()),
                mode: "weekly".into(),
                template: "standard".into(),
                min_score: 0.0,
                max_articles_per_cycle: 10,
                max_article_age_hours: 168.0,
                digest_hour: Some(12),
                ping_role_id: None,
                ping_user_id: None,
                ping_min_importance: "critical".into(),
                enabled: true,
                last_digest_at: None,
            })
            .map_err(|e| e.to_string())?;
        created.push(serde_json::json!({
            "id": top_id,
            "name": top_name,
            "theme_id": serde_json::Value::Null,
        }));

        // Daily "best of" channel: everything delivered in the last 24 h,
        // sent every day ~13:00 local (digest_hour is UTC).
        let (day_id, _) = channels
            .get(wanted.len() + 1)
            .expect("daily channel aligned with names");
        let day_name = "tops-du-jour";
        store
            .delete_channel_named(&guild_id, day_name)
            .map_err(|e| e.to_string())?;
        store
            .upsert_channel(&ChannelRow {
                id: day_id.clone(),
                guild_id: guild_id.clone(),
                name: day_name.into(),
                theme_id: None,
                category_id: Some(category.clone()),
                mode: "daily".into(),
                template: "standard".into(),
                min_score: 0.0,
                max_articles_per_cycle: 15,
                max_article_age_hours: 48.0,
                digest_hour: Some(12),
                ping_role_id: None,
                ping_user_id: None,
                ping_min_importance: "critical".into(),
                enabled: true,
                last_digest_at: None,
            })
            .map_err(|e| e.to_string())?;
        created.push(serde_json::json!({
            "id": day_id,
            "name": day_name,
            "theme_id": serde_json::Value::Null,
        }));
        let _ = app.emit("channels-changed", ());
        Ok(created)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_cycle(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    dry_run: Option<bool>,
) -> Result<CycleReport, String> {
    // Clone what's needed — State cannot cross spawn_blocking.
    let shared_state = AppStateRef {
        store: state.store.clone(),
        config_path: state.config_path.clone(),
        data_dir: state.data_dir.clone(),
        token_cache: state.token_cache.clone(),
        cycle_running: state.cycle_running.clone(),
        scheduler_last_run: state.scheduler_last_run.clone(),
    };
    let app_for_cycle = app.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        run_cycle_core_ref(
            &shared_state,
            dry_run.unwrap_or(false),
            Some(&app_for_cycle),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("cycle-finished", &report);
    Ok(report)
}

/// 'static view of AppState for blocking work (commands and scheduler share it).
pub struct AppStateRef {
    pub store: Arc<Store>,
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    pub token_cache: Arc<Mutex<Option<String>>>,
    pub cycle_running: Arc<AtomicBool>,
    pub scheduler_last_run: Arc<Mutex<Option<String>>>,
}

impl AppStateRef {
    fn as_state(&self) -> AppState {
        // Scheduler-enabled flag isn't needed inside a cycle.
        AppState {
            store: self.store.clone(),
            config_path: self.config_path.clone(),
            data_dir: self.data_dir.clone(),
            token_cache: self.token_cache.clone(),
            cycle_running: self.cycle_running.clone(),
            scheduler_enabled: Arc::new(AtomicBool::new(true)),
            scheduler_last_run: self.scheduler_last_run.clone(),
        }
    }
}

fn run_cycle_core_ref(
    state: &AppStateRef,
    dry_run: bool,
    app: Option<&tauri::AppHandle>,
) -> Result<CycleReport, String> {
    run_cycle_core_with(&state.as_state(), dry_run, app)
}

#[tauri::command]
fn scheduler_status(state: tauri::State<'_, AppState>) -> serde_json::Value {
    let cfg = load_config(&state);
    serde_json::json!({
        "enabled": state.scheduler_enabled.load(Ordering::SeqCst),
        "interval_minutes": cfg.engine.fetch_interval_minutes,
        "last_cycle_at": state.scheduler_last_run.lock().unwrap().clone(),
        "ollama": {
            "enabled": cfg.engine.ollama_enabled,
            "model": cfg.engine.ollama_model,
            "url": cfg.engine.ollama_url,
        },
        "language": cfg.engine.language,
    })
}

#[tauri::command]
fn set_scheduler_enabled(state: tauri::State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.scheduler_enabled.store(enabled, Ordering::SeqCst);
    state
        .store
        .state_set(
            STATE_SCHEDULER_ENABLED,
            if enabled { "true" } else { "false" },
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ollama_list_models(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    let cfg = load_config(&state);
    let url = cfg.engine.ollama_url.clone();
    let timeout = cfg.engine.ollama_timeout_seconds;
    tauri::async_runtime::spawn_blocking(move || {
        let client =
            specula_engine::ollama::OllamaClient::new(specula_engine::ollama::OllamaConfig {
                url,
                model: String::new(),
                language: String::new(),
                timeout_seconds: timeout,
                local_model_dir: None,
            })
            .map_err(|e| e.to_string())?;
        client.list_models().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ollama_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let cfg = load_config(&state);
    let model = cfg.engine.ollama_model.clone();
    let url = cfg.engine.ollama_url.clone();
    let lang = cfg.engine.language.clone();
    let timeout = cfg.engine.ollama_timeout_seconds;
    let local_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client =
            specula_engine::ollama::OllamaClient::new(specula_engine::ollama::OllamaConfig {
                url,
                model: model.clone(),
                language: lang,
                timeout_seconds: timeout,
                local_model_dir: Some(local_dir),
            })
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "enabled": true,
            "available": client.is_available(),
            "model": model,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Read the last generated profile documents from disk — no AI call.
#[tauri::command]
fn profile_documents(
    state: tauri::State<'_, AppState>,
) -> Result<specula_engine::ollama::ProfileDocuments, String> {
    let read = |name: &str| -> Result<String, String> {
        let path = state.data_dir.join(name);
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if text.trim().is_empty() {
            return Err(format!("{name} is empty"));
        }
        Ok(text)
    };
    Ok(specula_engine::ollama::ProfileDocuments {
        profile_markdown: read("specula-profile.md")?,
        keywords_markdown: read("specula-keywords.md")?,
    })
}

#[tauri::command]
async fn generate_profile_documents(
    state: tauri::State<'_, AppState>,
) -> Result<specula_engine::ollama::ProfileDocuments, String> {
    let cfg = load_config(&state);
    let url = cfg.engine.ollama_url.clone();
    let model = cfg.engine.ollama_model.clone();
    let language = cfg.engine.language.clone();
    let timeout = cfg.engine.ollama_timeout_seconds;
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let answers = store.interest_answers().map_err(|e| e.to_string())?;
        let preferences = store.watch_preferences().map_err(|e| e.to_string())?;
        let client =
            specula_engine::ollama::OllamaClient::new(specula_engine::ollama::OllamaConfig {
                url,
                model,
                language,
                timeout_seconds: timeout,
                local_model_dir: Some(data_dir.clone()),
            })
            .map_err(|e| e.to_string())?;
        let documents = client
            .generate_profile_documents(&answers, &preferences)
            .map_err(|e| e.to_string())?;
        store
            .write_profile_documents(
                &data_dir,
                &documents.profile_markdown,
                &documents.keywords_markdown,
            )
            .map_err(|e| e.to_string())?;
        Ok(documents)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn export_diagnostics(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let mut bundle = String::new();
    bundle.push_str(&format!(
        "# Specula diagnostics {}\n\n",
        specula_engine::timeutil::now_rfc3339()
    ));
    bundle.push_str(&format!("version: {}\n", env!("CARGO_PKG_VERSION")));
    bundle.push_str(&format!("data_dir: {}\n\n", state.data_dir.display()));

    // Config re-serialized through serde — `test_webhook_url` is skip_serializing,
    // so the secret can never leak into the bundle.
    let cfg = load_config(&state);
    if let Ok(text) = toml::to_string_pretty(&cfg) {
        bundle.push_str("## config.toml (sanitized)\n```toml\n");
        bundle.push_str(&text);
        bundle.push_str("```\n\n");
    }

    // Recent log files, capped.
    if let Ok(entries) = std::fs::read_dir(&state.data_dir) {
        let mut logs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("specula.log"))
                    .unwrap_or(false)
            })
            .collect();
        logs.sort();
        for path in logs.iter().rev().take(3) {
            if let Ok(text) = std::fs::read_to_string(path) {
                let tail: String = text
                    .chars()
                    .rev()
                    .take(200_000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                bundle.push_str(&format!("## {}\n```\n{}\n```\n\n", path.display(), tail));
            }
        }
    }

    let stamp = specula_engine::timeutil::now_rfc3339().replace(':', "-");
    let out = state.data_dir.join(format!("diagnostics-{stamp}.txt"));
    std::fs::write(&out, bundle).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().to_string())
}

#[tauri::command]
fn autostart_set(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn autostart_status(app: tauri::AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

// ---------- scheduler + tray ----------

fn scheduler_loop(app: tauri::AppHandle, state_ref: AppStateRef) {
    loop {
        std::thread::sleep(Duration::from_secs(SCHEDULER_TICK_SECS));
        let store = &state_ref.store;
        let enabled = store
            .state_get(STATE_SCHEDULER_ENABLED)
            .ok()
            .flatten()
            .map(|v| v != "false")
            .unwrap_or(true);
        if !enabled {
            continue;
        }
        let cfg = EngineConfig::load(&state_ref.config_path).unwrap_or_default();
        let interval = Duration::from_secs(cfg.engine.fetch_interval_minutes.max(5) * 60);
        let last = store.state_get(STATE_LAST_CYCLE).ok().flatten();
        let due = match last
            .as_deref()
            .and_then(|t| specula_engine::timeutil::parse_rfc3339(t).ok())
        {
            Some(t) => {
                let elapsed = time::OffsetDateTime::now_utc() - t;
                elapsed.whole_seconds() as u64 >= interval.as_secs()
            }
            None => true,
        };
        if !due {
            continue;
        }
        match run_cycle_core_ref(&state_ref, false, Some(&app)) {
            Ok(report) => {
                tracing::info!(
                    sent = report.sent.len(),
                    failed = report.feeds_failed.len(),
                    "scheduled cycle done"
                );
                let _ = app.emit("cycle-finished", &report);
            }
            Err(e) => tracing::warn!(error = %e, "scheduled cycle failed"),
        }
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = config::data_dir();
    let _ = specula_engine::logs::init_logging(&data_dir.join("logs"));

    // En dev, pas de single-instance (sinon vieille WebView sans Vite).
    #[cfg(not(debug_assertions))]
    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app)
        }));
    #[cfg(debug_assertions)]
    let builder = tauri::Builder::default();

    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .on_page_load(|window, _payload| {
            #[cfg(debug_assertions)]
            if window.label() == "main" {
                // Si la WebView a ouvert dist/ (protocole custom), bascule sur Vite.
                let _ = window.eval(
                    r#"(function(){
  var origin = "http://127.0.0.1:1420";
  var onVite = location.host === "127.0.0.1:1420" || location.host === "localhost:1420";
  if (onVite) {
    if (!sessionStorage.getItem("specula-live")) {
      sessionStorage.setItem("specula-live", "1");
      location.replace(origin + "/?live=" + Date.now());
    }
    return;
  }
  location.replace(origin + "/?live=" + Date.now());
})()"#,
                );
            }
        })
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_decorations(false);
                if let Some(icon) = app.default_window_icon() {
                    let _ = w.set_icon(icon.clone());
                }
                #[cfg(debug_assertions)]
                let _ = w.set_title("Specula — DEV");
            }

            let data_dir = config::data_dir();
            std::fs::create_dir_all(&data_dir).ok();

            // First run: create default config + DB + import embedded catalog.
            let config_path = config::default_config_path();
            if !config_path.exists() {
                let _ = EngineConfig::default().save(&config_path);
            }
            let db_path = config::default_db_path();
            let store = match Store::open(&db_path) {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(error = %e, "cannot open database");
                    return Err(e.into());
                }
            };
            if let Ok(cat) = catalog::load_seed_sources(SEED_FILES) {
                let _ = catalog::import_catalog(&store, &cat);
            }
            if let Err(error) = store.write_profile_snapshot(&data_dir) {
                tracing::warn!(error = %error, "could not initialize local profile files");
            }

            let enabled = store
                .state_get(STATE_SCHEDULER_ENABLED)
                .ok()
                .flatten()
                .map(|v| v != "false")
                .unwrap_or(true);
            let last_run = store.state_get(STATE_LAST_CYCLE).ok().flatten();

            let state = AppState {
                store: Arc::new(store),
                config_path,
                data_dir: data_dir.clone(),
                token_cache: Arc::new(Mutex::new(None)),
                cycle_running: Arc::new(AtomicBool::new(false)),
                scheduler_enabled: Arc::new(AtomicBool::new(enabled)),
                scheduler_last_run: Arc::new(Mutex::new(last_run)),
            };

            // Scheduler thread (needs 'static handles, not tauri::State).
            let state_ref = AppStateRef {
                store: state.store.clone(),
                config_path: state.config_path.clone(),
                data_dir: state.data_dir.clone(),
                token_cache: state.token_cache.clone(),
                cycle_running: state.cycle_running.clone(),
                scheduler_last_run: state.scheduler_last_run.clone(),
            };
            let app_handle = app.handle().clone();
            std::thread::spawn(move || scheduler_loop(app_handle, state_ref));

            app.manage(state);

            // Tray icon + menu.
            use tauri::menu::{Menu, MenuItem};
            let open = MenuItem::with_id(app, "open", "Ouvrir Specula", true, None::<&str>)?;
            let cycle = MenuItem::with_id(app, "cycle", "Cycle maintenant", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &cycle, &quit])?;
            let mut tray = tauri::tray::TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("Specula — veille Discord");
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, event| match event.id.as_ref() {
                "open" => show_main_window(app),
                "cycle" => {
                    show_main_window(app);
                    let state = app.state::<AppState>();
                    let shared = AppStateRef {
                        store: state.store.clone(),
                        config_path: state.config_path.clone(),
                        data_dir: state.data_dir.clone(),
                        token_cache: state.token_cache.clone(),
                        cycle_running: state.cycle_running.clone(),
                        scheduler_last_run: state.scheduler_last_run.clone(),
                    };
                    let handle = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        match run_cycle_core_ref(&shared, false, Some(&handle)) {
                            Ok(report) => {
                                let _ = handle.emit("cycle-finished", &report);
                            }
                            Err(e) => tracing::warn!(error = %e, "tray cycle failed"),
                        }
                    });
                }
                "quit" => app.exit(0),
                _ => {}
            })
            .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            app_info,
            import_catalog,
            import_opml_text,
            export_opml,
            feed_health,
            list_themes,
            set_theme_preference,
            list_interest_answers,
            save_interest_answers,
            save_profile,
            get_watch_preferences,
            save_watch_preferences,
            profile_revisions,
            restore_profile_revision,
            set_article_feedback,
            feedback_metrics,
            list_feeds,
            set_feed_enabled,
            list_channels,
            upsert_channel,
            delete_channel,
            list_deliveries,
            discord_set_token,
            discord_clear_token,
            discord_status,
            discord_set_guild,
            discord_list_guilds,
            discord_list_guild_channels,
            discord_list_roles,
            provision_guild,
            run_cycle,
            scheduler_status,
            set_scheduler_enabled,
            ollama_status,
            ollama_list_models,
            generate_profile_documents,
            profile_documents,
            export_diagnostics,
            autostart_set,
            autostart_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Specula");
}
