//! Specula desktop shell: Tauri commands over `specula-engine`, a background
//! scheduler thread, tray icon and OS autostart. All heavy work (cycles,
//! Discord calls, DB, keychain, fichiers) runs on `spawn_blocking` - the
//! engine is synchronous and must never block the main (UI) thread.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use specula_engine::catalog;
use specula_engine::config::{self, EngineConfig};
use specula_engine::discord::DiscordClient;
use specula_engine::fetcher::HttpClient;
use specula_engine::pipeline::{self, CycleOptions, CycleReport};
use specula_engine::store::{
    InterestAnswer, ProfileDocuments, ProfileRevision, Store, WatchPreferences,
};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

const KEYRING_SERVICE: &str = "specula";
const KEYRING_USER: &str = "discord-bot-token";
const TOKEN_ENV_VAR: &str = "SPECULA_DISCORD_TOKEN";
const SCHEDULER_TICK_SECS: u64 = 30;
const STATE_SCHEDULER_ENABLED: &str = "scheduler_enabled";
const STATE_LAST_CYCLE: &str = "last_cycle_at";
/// Argument passé par l'entrée d'autostart : l'app démarre cachée dans le tray.
const HIDDEN_ARG: &str = "--hidden";

/// Embedded V1 catalog - `catalog-seed/` compiled into the binary.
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

/// État partagé. Tous les champs sont des `Arc`/chemins : le clone est peu
/// coûteux et permet de passer l'état aux threads (`spawn_blocking`, scheduler).
#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Store>,
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    /// Session-only token fallback when the OS keychain is unavailable (§4.5).
    pub token_cache: Arc<Mutex<Option<String>>>,
    /// Nom du bot validé (évite un appel réseau à chaque `discord_status`).
    pub username_cache: Arc<Mutex<Option<String>>>,
    /// Prevents overlapping cycles (manual + scheduler + tray).
    pub cycle_running: Arc<AtomicBool>,
    pub scheduler_enabled: Arc<AtomicBool>,
    pub scheduler_last_run: Arc<Mutex<Option<String>>>,
    /// Dernière erreur de lecture de config.toml, exposée à l'UI.
    pub config_error: Arc<Mutex<Option<String>>>,
}

// ---------- helpers ----------

/// Verrou tolérant à l'empoisonnement : un panic dans un thread ne doit pas
/// rendre l'état inutilisable pour le reste de la session.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Exécute un travail bloquant hors du thread principal.
async fn blocking<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("tâche interrompue : {e}"))?
}

fn now_stamp() -> String {
    specula_engine::timeutil::now_rfc3339().replace(':', "-")
}

/// Lit config.toml. Si le fichier existe mais est illisible, il est déplacé
/// vers `config.toml.broken-<horodatage>` (jamais écrasé silencieusement),
/// l'erreur est journalisée et exposée à l'UI, puis les valeurs par défaut
/// sont utilisées. Si la sauvegarde échoue, renvoie une erreur : l'appelant
/// ne doit alors rien écrire.
fn load_config_at(path: &Path, err_slot: &Mutex<Option<String>>) -> Result<EngineConfig, String> {
    match EngineConfig::load(path) {
        Ok(cfg) => Ok(cfg),
        Err(e) => {
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "config.toml".into());
            let backup = path.with_file_name(format!("{file_name}.broken-{}", now_stamp()));
            match std::fs::rename(path, &backup) {
                Ok(()) => {
                    let msg = format!(
                        "Configuration illisible ({e}). Le fichier a été sauvegardé dans {} et les valeurs par défaut sont utilisées.",
                        backup.display()
                    );
                    tracing::warn!(backup = %backup.display(), error = %e, "config.toml illisible, sauvegardé");
                    *lock(err_slot) = Some(msg);
                    Ok(EngineConfig::default())
                }
                Err(re) => {
                    let msg = format!(
                        "Configuration illisible ({e}) et sauvegarde impossible ({re}). Aucune écriture ne sera faite : corrige ou déplace {} manuellement.",
                        path.display()
                    );
                    tracing::error!(error = %e, backup_error = %re, "config.toml illisible et non sauvegardable");
                    *lock(err_slot) = Some(msg.clone());
                    Err(msg)
                }
            }
        }
    }
}

/// Lecture seule : en cas d'erreur, valeurs par défaut (l'erreur reste exposée).
fn load_config(state: &AppState) -> EngineConfig {
    load_config_at(&state.config_path, &state.config_error).unwrap_or_default()
}

fn http_client() -> Result<HttpClient, String> {
    HttpClient::new(false).map_err(|e| e.to_string())
}

fn cycle_options(cfg: &EngineConfig) -> CycleOptions {
    CycleOptions {
        send_backfill: cfg.engine.send_backfill,
        dry_run: false,
        max_article_age_hours: cfg.engine.max_article_age_hours,
        dedup_window_hours: cfg.engine.dedup_window_hours,
        retention_days: cfg.engine.retention_days,
        ollama: cfg
            .engine
            .ollama_enabled
            .then(|| specula_engine::ollama::OllamaConfig::from_engine(&cfg.engine)),
        preview: false,
        threat_intel: true,
        require_image: cfg.engine.require_image,
    }
}

/// Client Ollama local (liste des modèles, état) quel que soit le
/// fournisseur choisi pour les résumés.
fn local_ollama_config(
    url: String,
    model: String,
    language: String,
) -> specula_engine::ollama::OllamaConfig {
    specula_engine::ollama::OllamaConfig {
        url,
        model,
        language,
        api: specula_engine::ollama::LlmApi::Ollama,
        api_key: None,
        timeout_secs: 10,
        max_calls: 1,
        provider: "ollama".into(),
        min_interval_ms: 0,
        reasoning_effort: None,
        unavailable_reason: None,
    }
}

/// Discord snowflake : 17 à 20 chiffres.
fn is_snowflake(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

fn check_snowflake(value: &str, label: &str) -> Result<(), String> {
    if is_snowflake(value) {
        Ok(())
    } else {
        Err(format!(
            "Identifiant Discord invalide pour {label} : 17 à 20 chiffres attendus."
        ))
    }
}

fn check_opt_snowflake(value: &Option<String>, label: &str) -> Result<(), String> {
    match value.as_deref() {
        None | Some("") => Ok(()),
        Some(v) => check_snowflake(v, label),
    }
}

/// Lit le token dans l'environnement (prioritaire).
fn env_token() -> Option<String> {
    std::env::var(TOKEN_ENV_VAR)
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn keychain_token() -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .and_then(|e| e.get_password())
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// Discord token resolution order: env -> keychain -> session cache (§4.5).
/// Renvoie aussi la source ("env" | "keychain" | "session"). Bloquant
/// (keychain) : à appeler hors du thread principal.
fn discord_token_with_source(state: &AppState) -> Option<(String, &'static str)> {
    if let Some(t) = env_token() {
        return Some((t, "env"));
    }
    if let Some(t) = keychain_token() {
        return Some((t, "keychain"));
    }
    lock(&state.token_cache)
        .clone()
        .filter(|t| !t.trim().is_empty())
        .map(|t| (t, "session"))
}

fn discord_token(state: &AppState) -> Option<String> {
    discord_token_with_source(state).map(|(t, _)| t)
}

fn require_token(state: &AppState) -> Result<String, String> {
    discord_token(state).ok_or_else(|| "Aucun token Discord configuré.".to_string())
}

fn discord_client(state: &AppState) -> Result<Option<DiscordClient>, String> {
    match discord_token(state) {
        Some(t) => DiscordClient::new(&t).map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Remet `cycle_running` à false quand il est détruit, y compris pendant un
/// panic (unwinding) : un cycle planté ne bloque plus les suivants.
struct CycleGuard {
    flag: Arc<AtomicBool>,
}

impl CycleGuard {
    fn acquire(flag: &Arc<AtomicBool>) -> Option<Self> {
        if flag.swap(true, Ordering::SeqCst) {
            None
        } else {
            Some(Self { flag: flag.clone() })
        }
    }
}

impl Drop for CycleGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

/// One full cycle. Shared by the manual command, the scheduler and the tray.
/// En aperçu (`dry_run`), rien n'est enregistré côté shell (ni
/// `last_cycle_at`, ni horodatage du planificateur).
fn run_cycle_core(state: &AppState, dry_run: bool) -> Result<CycleReport, String> {
    let _guard = CycleGuard::acquire(&state.cycle_running)
        .ok_or_else(|| "Un cycle est déjà en cours.".to_string())?;
    let cfg = load_config(state);
    let http = http_client()?;
    let discord = discord_client(state)?;
    if !dry_run && discord.is_none() {
        return Err("Aucun token Discord configuré : configure le bot ou lance un aperçu.".into());
    }
    let mut opts = cycle_options(&cfg);
    opts.dry_run = dry_run || discord.is_none();
    // Un aperçu ne doit rien consommer (ni URL vues, ni état des flux).
    opts.preview = opts.dry_run;
    let report = pipeline::run_cycle(&state.store, &http, discord.as_ref(), &opts, None);
    if !opts.dry_run {
        let now = specula_engine::timeutil::now_rfc3339();
        if let Err(e) = state.store.state_set(STATE_LAST_CYCLE, &now) {
            tracing::warn!(error = %e, "cannot persist last_cycle_at");
        }
        *lock(&state.scheduler_last_run) = Some(now);
    }
    Ok(report)
}

fn discord_display_name(user: &serde_json::Value) -> String {
    if let Some(name) = user.get("global_name").and_then(|v| v.as_str()) {
        if !name.is_empty() {
            return name.to_string();
        }
    }
    user.get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("bot")
        .to_string()
}

fn validate_channel(c: &specula_engine::store::ChannelRow) -> Result<(), String> {
    check_snowflake(&c.id, "le salon")?;
    check_snowflake(&c.guild_id, "le serveur")?;
    check_opt_snowflake(&c.category_id, "la catégorie")?;
    check_opt_snowflake(&c.ping_role_id, "le rôle à mentionner")?;
    check_opt_snowflake(&c.ping_user_id, "l'utilisateur à mentionner")?;
    let name = c.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err("Nom de salon invalide (1 à 100 caractères).".into());
    }
    if !matches!(c.mode.as_str(), "realtime" | "daily" | "weekly") {
        return Err("Mode de salon invalide.".into());
    }
    if !matches!(c.template.as_str(), "compact" | "standard" | "detailed") {
        return Err("Modèle de message invalide.".into());
    }
    if !matches!(c.ping_min_importance.as_str(), "off" | "high" | "critical") {
        return Err("Seuil de mention invalide (off, high ou critical).".into());
    }
    if !c.min_score.is_finite() || !(0.0..=1.0).contains(&c.min_score) {
        return Err("Score minimum invalide (0 à 1).".into());
    }
    if !(1..=50).contains(&c.max_articles_per_cycle) {
        return Err("Nombre d'articles par cycle invalide (1 à 50).".into());
    }
    if !c.max_article_age_hours.is_finite() || c.max_article_age_hours <= 0.0 {
        return Err("Âge maximum des articles invalide.".into());
    }
    if let Some(h) = c.digest_hour {
        if !(0..=23).contains(&h) {
            return Err("Heure du résumé invalide (0 à 23).".into());
        }
    }
    Ok(())
}

fn validate_config(cfg: &EngineConfig) -> Result<(), String> {
    // Same rules as on load: a value refused there would discard the file.
    cfg.validate().map_err(|e| e.to_string())?;
    check_opt_snowflake(&cfg.discord.guild_id, "le serveur")?;
    let url = cfg.engine.ollama_url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("L'URL Ollama doit commencer par http:// ou https://.".into());
    }
    if cfg.engine.fetch_interval_minutes < 5 {
        return Err("L'intervalle doit être d'au moins 5 minutes.".into());
    }
    Ok(())
}

// ---------- commands ----------

#[derive(Serialize)]
struct DiscordStatus {
    configured: bool,
    username: Option<String>,
    persisted: bool,
    /// "env" | "keychain" | "session" | null
    source: Option<&'static str>,
}

#[tauri::command]
async fn get_config(state: tauri::State<'_, AppState>) -> Result<EngineConfig, String> {
    let st = state.inner().clone();
    blocking(move || Ok(load_config(&st))).await
}

#[tauri::command]
async fn save_config(
    state: tauri::State<'_, AppState>,
    mut cfg: EngineConfig,
) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || {
        validate_config(&cfg)?;
        // Refuse d'écrire si le fichier existant est illisible et n'a pas pu
        // être sauvegardé.
        let current = load_config_at(&st.config_path, &st.config_error)?;
        // `test_webhook_url` n'est jamais envoyé à l'UI (skip_serializing) :
        // on le conserve au lieu de l'effacer à chaque enregistrement.
        cfg.discord.test_webhook_url = current.discord.test_webhook_url;
        cfg.save(&st.config_path).map_err(|e| e.to_string())?;
        *lock(&st.config_error) = None;
        Ok(())
    })
    .await
}

/// Mémorise le serveur Discord choisi dans config.discord.guild_id.
#[tauri::command]
async fn set_guild_id(
    state: tauri::State<'_, AppState>,
    guild_id: Option<String>,
) -> Result<(), String> {
    let guild_id = guild_id.filter(|g| !g.is_empty());
    check_opt_snowflake(&guild_id, "le serveur")?;
    let st = state.inner().clone();
    blocking(move || {
        let mut cfg = load_config_at(&st.config_path, &st.config_error)?;
        cfg.discord.guild_id = guild_id;
        cfg.save(&st.config_path).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": state.data_dir.to_string_lossy(),
        "db_path": config::default_db_path().to_string_lossy(),
        "config_error": lock(&state.config_error).clone(),
    })
}

#[tauri::command]
async fn import_catalog(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let store = state.store.clone();
    blocking(move || {
        let cat = catalog::load_seed_sources(SEED_FILES).map_err(|e| e.to_string())?;
        let n = catalog::import_catalog(&store, &cat).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({ "feeds": n, "themes": cat.themes.len() }))
    })
    .await
}

#[tauri::command]
async fn list_themes(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::ThemeRow>, String> {
    let store = state.store.clone();
    blocking(move || store.themes().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn list_feeds(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::FeedRow>, String> {
    let store = state.store.clone();
    blocking(move || store.all_feeds().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn set_feed_enabled(
    state: tauri::State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let store = state.store.clone();
    blocking(move || {
        store
            .set_feed_enabled(&id, enabled)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn list_channels(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<specula_engine::store::ChannelRow>, String> {
    let store = state.store.clone();
    blocking(move || store.channels(false).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn upsert_channel(
    state: tauri::State<'_, AppState>,
    mut channel: specula_engine::store::ChannelRow,
) -> Result<(), String> {
    // Normalise les champs optionnels vides avant validation.
    for field in [
        &mut channel.category_id,
        &mut channel.ping_role_id,
        &mut channel.ping_user_id,
    ] {
        if field.as_deref().is_some_and(|v| v.trim().is_empty()) {
            *field = None;
        }
    }
    channel.name = channel.name.trim().to_string();
    validate_channel(&channel)?;
    let store = state.store.clone();
    blocking(move || store.upsert_channel(&channel).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn delete_channel(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    // Pas de validation snowflake ici : il faut pouvoir supprimer les anciens
    // salons locaux (`local-...`) créés par les versions précédentes.
    if id.is_empty() || id.len() > 64 {
        return Err("Identifiant de salon invalide.".into());
    }
    let store = state.store.clone();
    blocking(move || store.delete_channel(&id).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn list_deliveries(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<specula_engine::store::DeliveryRow>, String> {
    let store = state.store.clone();
    let limit = limit.unwrap_or(200).clamp(1, 1000);
    blocking(move || store.recent_deliveries(limit).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn list_interest_answers(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<InterestAnswer>, String> {
    let store = state.store.clone();
    blocking(move || store.interest_answers().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn get_watch_preferences(
    state: tauri::State<'_, AppState>,
) -> Result<WatchPreferences, String> {
    let store = state.store.clone();
    blocking(move || store.watch_preferences().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn save_watch_preferences(
    state: tauri::State<'_, AppState>,
    preferences: WatchPreferences,
) -> Result<(), String> {
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    blocking(move || {
        store
            .save_watch_preferences(&preferences)
            .map_err(|e| e.to_string())?;
        let _ = store.write_profile_snapshot(&data_dir);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn save_profile(
    state: tauri::State<'_, AppState>,
    answers: Vec<InterestAnswer>,
    mut preferences: WatchPreferences,
) -> Result<(), String> {
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    blocking(move || {
        store
            .replace_interest_answers(&answers)
            .map_err(|e| e.to_string())?;
        if preferences.active_theme_ids.is_empty() {
            preferences.active_theme_ids = specula_engine::store::derive_active_theme_ids(&answers);
        }
        store
            .save_watch_preferences(&preferences)
            .map_err(|e| e.to_string())?;
        let _ = store.write_profile_snapshot(&data_dir);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn profile_revisions(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ProfileRevision>, String> {
    let store = state.store.clone();
    blocking(move || store.profile_revisions().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn restore_profile_revision(
    state: tauri::State<'_, AppState>,
    id: i64,
) -> Result<WatchPreferences, String> {
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    blocking(move || {
        let preferences = store
            .restore_profile_revision(id)
            .map_err(|e| e.to_string())?;
        let _ = store.write_profile_snapshot(&data_dir);
        Ok(preferences)
    })
    .await
}

#[tauri::command]
async fn read_profile_documents(
    state: tauri::State<'_, AppState>,
) -> Result<ProfileDocuments, String> {
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    blocking(move || {
        store
            .read_profile_documents(&data_dir)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn generate_profile_documents(
    state: tauri::State<'_, AppState>,
) -> Result<ProfileDocuments, String> {
    let store = state.store.clone();
    let data_dir = state.data_dir.clone();
    let cfg = load_config(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let fallback = store
            .fallback_profile_documents()
            .map_err(|e| e.to_string())?;
        let docs = if cfg.engine.ollama_enabled {
            let client = specula_engine::ollama::OllamaClient::new(
                specula_engine::ollama::OllamaConfig::from_engine(&cfg.engine),
            )
            .map_err(|e| e.to_string())?;
            let answers = store.interest_answers().map_err(|e| e.to_string())?;
            let preferences = store.watch_preferences().map_err(|e| e.to_string())?;
            client
                .generate_profile_documents(&answers, &preferences, fallback)
                .map_err(|e| e.to_string())?
        } else {
            fallback
        };
        store
            .write_profile_documents(&data_dir, &docs.profile_markdown, &docs.keywords_markdown)
            .map_err(|e| e.to_string())?;
        Ok(docs)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct TokenResult {
    username: String,
    /// false = session-only (no OS keychain available, §4.5).
    persisted: bool,
}

#[tauri::command]
async fn discord_set_token(
    state: tauri::State<'_, AppState>,
    token: String,
) -> Result<TokenResult, String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("Token vide.".into());
    }
    if token.len() > 200 || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Format de token invalide.".into());
    }
    let st = state.inner().clone();
    blocking(move || {
        if env_token().is_some() {
            return Err(format!(
                "Un token est fourni par la variable d'environnement {TOKEN_ENV_VAR} et reste prioritaire : retire-la pour utiliser un autre token."
            ));
        }
        // Validate against Discord before storing anything.
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        let user = client.validate_token().map_err(|e| e.to_string())?;
        let username = discord_display_name(&user);

        let persisted = match keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
            Ok(entry) => entry.set_password(&token).is_ok(),
            Err(_) => false,
        };
        *lock(&st.token_cache) = Some(token);
        *lock(&st.username_cache) = Some(username.clone());
        Ok(TokenResult {
            username,
            persisted,
        })
    })
    .await
}

#[tauri::command]
async fn discord_clear_token(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
            let _ = entry.delete_credential();
        }
        *lock(&st.token_cache) = None;
        *lock(&st.username_cache) = None;
        if env_token().is_some() {
            return Err(format!(
                "Le token vient de la variable d'environnement {TOKEN_ENV_VAR} : Specula ne peut pas l'effacer. Retire cette variable puis relance l'application."
            ));
        }
        if keychain_token().is_some() {
            return Err("Impossible de supprimer le token du trousseau système.".into());
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn discord_status(state: tauri::State<'_, AppState>) -> Result<DiscordStatus, String> {
    let st = state.inner().clone();
    blocking(move || {
        let persisted = keychain_token().is_some();
        let Some((token, source)) = discord_token_with_source(&st) else {
            return Ok(DiscordStatus {
                configured: false,
                username: None,
                persisted,
                source: None,
            });
        };
        let cached = lock(&st.username_cache).clone();
        let username = match cached {
            Some(name) => Some(name),
            None => {
                let name = DiscordClient::new(&token)
                    .ok()
                    .and_then(|c| c.validate_token().ok())
                    .map(|user| discord_display_name(&user));
                if let Some(n) = &name {
                    *lock(&st.username_cache) = Some(n.clone());
                }
                name
            }
        };
        Ok(DiscordStatus {
            configured: true,
            username,
            persisted,
            source: Some(source),
        })
    })
    .await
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
    check_snowflake(&guild_id, "le serveur")?;
    discord_list_blocking(state, move |c| c.list_guild_channels(&guild_id)).await
}

#[tauri::command]
async fn discord_list_roles(
    state: tauri::State<'_, AppState>,
    guild_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    check_snowflake(&guild_id, "le serveur")?;
    discord_list_blocking(state, move |c| c.list_roles(&guild_id)).await
}

/// Discord list calls are blocking HTTP - run them off the async executor.
async fn discord_list_blocking<F>(
    state: tauri::State<'_, AppState>,
    f: F,
) -> Result<Vec<serde_json::Value>, String>
where
    F: FnOnce(&DiscordClient) -> specula_engine::EngineResult<Vec<serde_json::Value>>
        + Send
        + 'static,
{
    let st = state.inner().clone();
    blocking(move || {
        let token = require_token(&st)?;
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        f(&client).map_err(|e| e.to_string())
    })
    .await
}

/// Create the "Specula" category + one channel per theme, idempotently, and
/// register them as realtime channels in the DB.
#[tauri::command]
async fn provision_guild(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    guild_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    check_snowflake(&guild_id, "le serveur")?;
    let st = state.inner().clone();
    blocking(move || {
        let token = require_token(&st)?;
        let client = DiscordClient::new(&token).map_err(|e| e.to_string())?;
        specula_engine::provision::provision_guild(&client, &st.store, &guild_id)
            .map_err(|e| e.to_string())?;
        let created: Vec<serde_json::Value> = st
            .store
            .channels(false)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|c| c.guild_id == guild_id)
            .map(|c| {
                serde_json::json!({
                    "id": c.id,
                    "name": c.name,
                    "theme_id": c.theme_id,
                })
            })
            .collect();
        let _ = app.emit("channels-changed", ());
        Ok(created)
    })
    .await
}

#[tauri::command]
async fn run_cycle(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    dry_run: Option<bool>,
) -> Result<CycleReport, String> {
    let st = state.inner().clone();
    let dry_run = dry_run.unwrap_or(false);
    let report = blocking(move || run_cycle_core(&st, dry_run)).await?;
    // Un aperçu est affiché par l'appelant : pas d'événement global (évite
    // le double toast et ne simule pas un vrai cycle).
    if !dry_run {
        let _ = app.emit("cycle-finished", &report);
    }
    Ok(report)
}

#[tauri::command]
async fn scheduler_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let st = state.inner().clone();
    blocking(move || {
        let cfg = load_config(&st);
        Ok(serde_json::json!({
            "enabled": st.scheduler_enabled.load(Ordering::SeqCst),
            "interval_minutes": cfg.engine.fetch_interval_minutes,
            "last_cycle_at": lock(&st.scheduler_last_run).clone(),
            "ollama": {
                "enabled": cfg.engine.ollama_enabled,
                "model": cfg.engine.ollama_model,
                "url": cfg.engine.ollama_url,
            },
            "language": cfg.engine.language,
        }))
    })
    .await
}

#[tauri::command]
async fn set_scheduler_enabled(
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || {
        st.store
            .state_set(
                STATE_SCHEDULER_ENABLED,
                if enabled { "true" } else { "false" },
            )
            .map_err(|e| e.to_string())?;
        st.scheduler_enabled.store(enabled, Ordering::SeqCst);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn ollama_list_models(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    let cfg = load_config(&state);
    let url = cfg.engine.ollama_url.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client = specula_engine::ollama::OllamaClient::new(local_ollama_config(
            url,
            String::new(),
            String::new(),
        ))
        .map_err(|e| e.to_string())?;
        client.list_models().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ollama_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let cfg = load_config(&state);
    if !cfg.engine.ollama_enabled {
        return Ok(serde_json::json!({ "enabled": false, "available": false }));
    }
    let model = cfg.engine.ollama_model.clone();
    let url = cfg.engine.ollama_url.clone();
    let lang = cfg.engine.language.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client = specula_engine::ollama::OllamaClient::new(local_ollama_config(
            url,
            model.clone(),
            lang,
        ))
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

/// Masque les secrets connus (token Discord courant) puis applique le
/// filtrage générique du moteur (webhooks, paramètres token/key...).
fn redact_for_export(text: &str, token: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(t) = token.filter(|t| t.len() >= 8) {
        out = out.replace(t, "***");
    }
    specula_engine::logs::redact_secrets(&out)
}

fn collect_log_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("specula.log"))
                    .unwrap_or(false)
        })
        .collect()
}

#[tauri::command]
async fn export_diagnostics(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let st = state.inner().clone();
    blocking(move || {
        let token = discord_token(&st);
        let mut bundle = String::new();
        bundle.push_str(&format!(
            "# Specula diagnostics {}\n\n",
            specula_engine::timeutil::now_rfc3339()
        ));
        bundle.push_str(&format!("version: {}\n", env!("CARGO_PKG_VERSION")));
        bundle.push_str(&format!("data_dir: {}\n", st.data_dir.display()));
        if let Some(err) = lock(&st.config_error).clone() {
            bundle.push_str(&format!(
                "config_error: {}\n",
                redact_for_export(&err, token.as_deref())
            ));
        }
        bundle.push('\n');

        // Config re-serialized through serde - `test_webhook_url` is
        // skip_serializing, so the secret can never leak into the bundle.
        let cfg = load_config(&st);
        if let Ok(text) = toml::to_string_pretty(&cfg) {
            bundle.push_str("## config.toml (sanitized)\n```toml\n");
            bundle.push_str(&redact_for_export(&text, token.as_deref()));
            bundle.push_str("```\n\n");
        }

        // Recent log files (logs/ = emplacement actuel, data_dir = ancien), capped.
        let mut logs = collect_log_files(&st.data_dir.join("logs"));
        logs.extend(collect_log_files(&st.data_dir));
        logs.sort_by_key(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        for path in logs.iter().rev().take(3) {
            if let Ok(bytes) = std::fs::read(path) {
                let text = String::from_utf8_lossy(&bytes);
                let total = text.chars().count();
                let tail: String = text.chars().skip(total.saturating_sub(200_000)).collect();
                bundle.push_str(&format!(
                    "## {}\n```\n{}\n```\n\n",
                    path.display(),
                    redact_for_export(&tail, token.as_deref())
                ));
            }
        }

        let out = st.data_dir.join(format!("diagnostics-{}.txt", now_stamp()));
        std::fs::write(&out, bundle).map_err(|e| e.to_string())?;
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

#[tauri::command]
async fn autostart_set(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    blocking(move || {
        let manager = app.autolaunch();
        if enabled {
            manager.enable().map_err(|e| e.to_string())
        } else {
            manager.disable().map_err(|e| e.to_string())
        }
    })
    .await
}

#[tauri::command]
async fn autostart_status(app: tauri::AppHandle) -> Result<bool, String> {
    blocking(move || Ok(app.autolaunch().is_enabled().unwrap_or(false))).await
}

// ---------- scheduler + tray ----------

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic sans message".into()
    }
}

fn scheduler_loop(app: tauri::AppHandle, state: AppState) {
    let mut warned_no_token = false;
    loop {
        std::thread::sleep(Duration::from_secs(SCHEDULER_TICK_SECS));
        if !state.scheduler_enabled.load(Ordering::SeqCst) {
            continue;
        }
        // Pas de token : aucun cycle (ni envoi, ni aperçu). On attend.
        if discord_token(&state).is_none() {
            if !warned_no_token {
                tracing::info!("scheduler en attente : aucun token Discord configuré");
                warned_no_token = true;
            }
            continue;
        }
        warned_no_token = false;
        let cfg = load_config(&state);
        let interval = Duration::from_secs(cfg.engine.fetch_interval_minutes.max(5) * 60);
        let last = state.store.state_get(STATE_LAST_CYCLE).ok().flatten();
        let due = match last
            .as_deref()
            .and_then(|t| specula_engine::timeutil::parse_rfc3339(t).ok())
        {
            Some(t) => {
                let elapsed = time::OffsetDateTime::now_utc() - t;
                elapsed.whole_seconds().max(0) as u64 >= interval.as_secs()
            }
            None => true,
        };
        if !due {
            continue;
        }
        match std::panic::catch_unwind(AssertUnwindSafe(|| run_cycle_core(&state, false))) {
            Ok(Ok(report)) => {
                tracing::info!(
                    sent = report.sent.len(),
                    failed = report.feeds_failed.len(),
                    "scheduled cycle done"
                );
                let _ = app.emit("cycle-finished", &report);
            }
            Ok(Err(e)) => tracing::warn!(error = %e, "scheduled cycle failed"),
            Err(payload) => {
                tracing::error!(panic = %panic_message(payload.as_ref()), "scheduled cycle panicked");
            }
        }
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = config::data_dir();
    let _ = specula_engine::logs::init_logging(&data_dir.join("logs"));
    let start_hidden = std::env::args().any(|a| a == HIDDEN_ARG);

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
            Some(vec![HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_opener::init())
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
            #[cfg(not(debug_assertions))]
            let _ = window;
        })
        // Fermer la fenêtre la cache dans le tray : le planificateur continue.
        // Seul le menu "Quitter" du tray arrête l'application.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_decorations(false);
                if let Some(icon) = app.default_window_icon() {
                    let _ = w.set_icon(icon.clone());
                }
                #[cfg(debug_assertions)]
                let _ = w.set_title("Specula - DEV");
                // La fenêtre est créée invisible (tauri.conf.json) : on ne
                // l'affiche que si l'app n'a pas été lancée par l'autostart.
                if !start_hidden {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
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
                username_cache: Arc::new(Mutex::new(None)),
                cycle_running: Arc::new(AtomicBool::new(false)),
                scheduler_enabled: Arc::new(AtomicBool::new(enabled)),
                scheduler_last_run: Arc::new(Mutex::new(last_run)),
                config_error: Arc::new(Mutex::new(None)),
            };
            // Détecte tout de suite un config.toml illisible (sauvegarde +
            // message exposé à l'UI via app_info).
            let _ = load_config(&state);

            // Scheduler thread (needs 'static handles, not tauri::State).
            let scheduler_state = state.clone();
            let app_handle = app.handle().clone();
            std::thread::spawn(move || scheduler_loop(app_handle, scheduler_state));

            app.manage(state);

            // Tray icon + menu.
            use tauri::menu::{Menu, MenuItem};
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            let open = MenuItem::with_id(app, "open", "Ouvrir Specula", true, None::<&str>)?;
            let cycle = MenuItem::with_id(app, "cycle", "Cycle maintenant", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &cycle, &quit])?;
            let mut tray = tauri::tray::TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("Specula - veille Discord");
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, event| match event.id.as_ref() {
                "open" => show_main_window(app),
                "cycle" => {
                    show_main_window(app);
                    let shared = app.state::<AppState>().inner().clone();
                    let handle = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        match run_cycle_core(&shared, false) {
                            Ok(report) => {
                                let _ = handle.emit("cycle-finished", &report);
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "tray cycle failed");
                                let _ = handle.emit("cycle-error", e);
                            }
                        }
                    });
                }
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main_window(tray.app_handle());
                }
            })
            .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            set_guild_id,
            app_info,
            import_catalog,
            list_themes,
            list_feeds,
            set_feed_enabled,
            list_channels,
            upsert_channel,
            delete_channel,
            list_deliveries,
            discord_set_token,
            discord_clear_token,
            discord_status,
            discord_list_guilds,
            discord_list_guild_channels,
            discord_list_roles,
            provision_guild,
            run_cycle,
            scheduler_status,
            set_scheduler_enabled,
            ollama_status,
            ollama_list_models,
            export_diagnostics,
            autostart_set,
            autostart_status,
            list_interest_answers,
            get_watch_preferences,
            save_watch_preferences,
            save_profile,
            profile_revisions,
            restore_profile_revision,
            read_profile_documents,
            generate_profile_documents,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Specula");
}
