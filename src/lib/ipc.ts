import { invoke as tauriInvoke, type InvokeArgs } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

// ---- Erreurs ----

const GENERIC_ERROR = "Une erreur est survenue";

/** Extrait un message lisible d'une erreur Tauri (chaîne), JS ou objet. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e.trim() || GENERIC_ERROR;
  if (e instanceof Error) return e.message || GENERIC_ERROR;
  if (e && typeof e === "object") {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m.trim()) return m;
    try {
      return JSON.stringify(e);
    } catch {
      return GENERIC_ERROR;
    }
  }
  return GENERIC_ERROR;
}

/** invoke() avec normalisation centrale des erreurs (toujours une Error). */
async function invoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    throw new Error(errorMessage(e));
  }
}

/** Ouvre un lien externe (http/https uniquement) dans le navigateur système. */
export async function openExternal(url: string): Promise<void> {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw new Error("Lien invalide");
  }
  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
    throw new Error("Seuls les liens http(s) peuvent être ouverts");
  }
  await openUrl(parsed.toString());
}

// ---- Types mirroring the engine ----

export interface EngineConfig {
  config_version: number;
  engine: {
    send_backfill: boolean;
    fetch_interval_minutes: number;
    max_article_age_hours: number;
    retention_days: number;
    dedup_window_hours: number;
    language: string;
    ollama_enabled: boolean;
    ollama_url: string;
    ollama_model: string;
    ollama_timeout_seconds: number;
  };
  discord: {
    guild_id: string | null;
    test_webhook_url?: string | null;
  };
  accepted_catalog_version: string;
}

export interface ThemeRow {
  id: string;
  name: string;
  description: string | null;
  keywords: string[];
  critical_keywords: string[];
  color_hex: string | null;
  preference: string | null;
}

export interface FeedRow {
  id: string;
  name: string;
  site_url: string | null;
  feed_url: string;
  language: string | null;
  source_type: string | null;
  trust_level: number | null;
  status: string;
  enabled: boolean;
  consecutive_failures: number;
  next_fetch_at: string | null;
  etag: string | null;
  last_modified: string | null;
  last_fetched_at: string | null;
  last_error: string | null;
  last_verified_at: string | null;
  themes: string[];
}

export type PingMinImportance = "off" | "high" | "critical";

export interface ChannelRow {
  id: string;
  guild_id: string;
  name: string;
  theme_id: string | null;
  category_id: string | null;
  mode: string;
  template: string;
  min_score: number;
  max_articles_per_cycle: number;
  max_article_age_hours: number;
  digest_hour: number | null;
  ping_role_id: string | null;
  ping_user_id: string | null;
  ping_min_importance: PingMinImportance;
  enabled: boolean;
  last_digest_at: string | null;
}

export interface DeliveryRow {
  id: number;
  channel_id: string;
  article_title: string;
  article_url: string;
  message_id: string | null;
  sent_at: string;
  status: string;
  error: string | null;
  score: number | null;
  importance: string | null;
  feedback: string | null;
}

export interface InterestAnswer {
  question_id: string;
  theme_id: string;
  keywords: string[];
  rating: number;
}

export interface WatchPreferences {
  focus_types: string[];
  keywords: string[];
  excluded_keywords: string[];
  volume: "essential" | "balanced" | "complete" | string;
  notes: string;
  active_theme_ids?: string[];
}

export interface ProfileRevision {
  id: number;
  created_at: string;
}

export interface ProfileDocuments {
  profile_markdown: string;
  keywords_markdown: string;
}

export interface CycleReport {
  feeds_fetched: number;
  feeds_not_modified: number;
  feeds_failed: [string, string][];
  articles_seen: number;
  articles_duplicate_url: number;
  articles_duplicate_title: number;
  articles_filtered_irrelevant: number;
  articles_sponsored: number;
  articles_low_value?: number;
  articles_no_summary?: number;
  stories_merged_into_sent?: number;
  sent: {
    channel_id: string;
    channel_name: string;
    title: string;
    url: string;
    message_id: string | null;
    score: number;
    importance: string;
  }[];
  skipped_already_delivered: number;
  dry_run_payloads: unknown[];
  interrupted_deliveries: number;
  purged_deliveries: number;
  purged_seen: number;
}

export interface DiscordStatus {
  configured: boolean;
  username: string | null;
  persisted: boolean;
  source: "env" | "keychain" | "session" | null;
}

export interface AppInfo {
  version: string;
  data_dir: string;
  db_path: string;
  config_error: string | null;
}

export interface Guild {
  id: string;
  name: string;
  icon?: string | null;
}

export interface GuildChannel {
  id: string;
  name: string;
  type: number;
  parent_id?: string | null;
}

export interface Role {
  id: string;
  name: string;
  color?: number;
  managed?: boolean;
  position?: number;
}

// ---- Commands ----

export const api = {
  getConfig: () => invoke<EngineConfig>("get_config"),
  saveConfig: (cfg: EngineConfig) => invoke<void>("save_config", { cfg }),
  setGuildId: (guildId: string | null) => invoke<void>("set_guild_id", { guildId }),
  appInfo: () => invoke<AppInfo>("app_info"),
  importCatalog: () =>
    invoke<{ feeds: number; themes: number }>("import_catalog"),
  listThemes: () => invoke<ThemeRow[]>("list_themes"),
  listFeeds: () => invoke<FeedRow[]>("list_feeds"),
  setFeedEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_feed_enabled", { id, enabled }),
  listChannels: () => invoke<ChannelRow[]>("list_channels"),
  upsertChannel: (channel: ChannelRow) =>
    invoke<void>("upsert_channel", { channel }),
  deleteChannel: (id: string) => invoke<void>("delete_channel", { id }),
  listDeliveries: (limit?: number) =>
    invoke<DeliveryRow[]>("list_deliveries", { limit: limit ?? 200 }),
  discordSetToken: (token: string) =>
    invoke<{ username: string; persisted: boolean }>("discord_set_token", { token }),
  discordClearToken: () => invoke<void>("discord_clear_token"),
  discordStatus: () => invoke<DiscordStatus>("discord_status"),
  discordListGuilds: () => invoke<Guild[]>("discord_list_guilds"),
  discordListGuildChannels: (guildId: string) =>
    invoke<GuildChannel[]>("discord_list_guild_channels", { guildId }),
  discordListRoles: (guildId: string) =>
    invoke<Role[]>("discord_list_roles", { guildId }),
  provisionGuild: (guildId: string) =>
    invoke<{ id: string; name: string; theme_id: string }[]>("provision_guild", {
      guildId,
    }),
  runCycle: (dryRun?: boolean) =>
    invoke<CycleReport>("run_cycle", { dryRun: dryRun ?? false }),
  schedulerStatus: () =>
    invoke<{
      enabled: boolean;
      interval_minutes: number;
      last_cycle_at: string | null;
      ollama: { enabled: boolean; model: string; url: string };
      language: string;
    }>("scheduler_status"),
  setSchedulerEnabled: (enabled: boolean) =>
    invoke<void>("set_scheduler_enabled", { enabled }),
  ollamaStatus: () =>
    invoke<{ enabled: boolean; available: boolean; model?: string }>("ollama_status"),
  ollamaListModels: () => invoke<string[]>("ollama_list_models"),
  exportDiagnostics: () => invoke<string>("export_diagnostics"),
  autostartSet: (enabled: boolean) => invoke<void>("autostart_set", { enabled }),
  autostartStatus: () => invoke<boolean>("autostart_status"),
  listInterestAnswers: () => invoke<InterestAnswer[]>("list_interest_answers"),
  getWatchPreferences: () => invoke<WatchPreferences>("get_watch_preferences"),
  saveWatchPreferences: (preferences: WatchPreferences) =>
    invoke<void>("save_watch_preferences", { preferences }),
  saveProfile: (answers: InterestAnswer[], preferences: WatchPreferences) =>
    invoke<void>("save_profile", { answers, preferences }),
  profileRevisions: () => invoke<ProfileRevision[]>("profile_revisions"),
  restoreProfileRevision: (id: number) =>
    invoke<WatchPreferences>("restore_profile_revision", { id }),
  readProfileDocuments: () => invoke<ProfileDocuments>("read_profile_documents"),
  generateProfileDocuments: () => invoke<ProfileDocuments>("generate_profile_documents"),
};

export function onCycleFinished(cb: (report: CycleReport) => void): Promise<UnlistenFn> {
  return listen<CycleReport>("cycle-finished", (e) => cb(e.payload));
}

export function onCycleError(cb: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>("cycle-error", (e) => cb(errorMessage(e.payload)));
}
