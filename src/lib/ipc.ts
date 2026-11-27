import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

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
  keywords: string[];
  critical_keywords: string[];
  color_hex: string | null;
  preference: "like" | "pass" | null;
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

export interface ImportReport {
  imported: number;
  skipped_existing: number;
  classified: number;
  unclassified: number;
}

export interface FeedHealthSummary {
  total: number;
  active: number;
  degraded: number;
  dead: number;
  never_fetched: number;
  disabled: number;
}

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
  ping_user_id?: string | null;
  ping_min_importance?: string;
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
  feedback: "useful" | "noise" | "follow" | null;
}

export interface FeedbackMetrics { total: number; useful: number; noise: number; follow: number }

export interface InterestAnswer { question_id: string; theme_id: string; keywords: string[]; rating: number }
export interface WatchPreferences {
  focus_types: string[];
  keywords: string[];
  excluded_keywords: string[];
  volume: "essential" | "balanced" | "complete";
  notes?: string;
}
export interface ProfileRevision { id: number; created_at: string }
export interface ProfileDocuments { profile_markdown: string; keywords_markdown: string }

export interface CycleReport {
  feeds_fetched: number;
  feeds_not_modified: number;
  feeds_failed: [string, string][];
  articles_seen: number;
  articles_duplicate_url: number;
  articles_duplicate_title: number;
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
  avatar_url: string | null;
  bot: boolean | null;
  persisted: boolean;
  guild_id: string | null;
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
  appInfo: () => invoke<{
    version: string;
    data_dir: string;
    profile_json: string;
    profile_markdown: string;
  }>("app_info"),
  importCatalog: () =>
    invoke<{ feeds: number; themes: number }>("import_catalog"),
  importOpmlText: (text: string) => invoke<ImportReport>("import_opml_text", { text }),
  exportOpml: () => invoke<string>("export_opml"),
  feedHealth: () => invoke<FeedHealthSummary>("feed_health"),
  listThemes: () => invoke<ThemeRow[]>("list_themes"),
  listInterestAnswers: () => invoke<InterestAnswer[]>("list_interest_answers"),
  saveInterestAnswers: (answers: InterestAnswer[]) =>
    invoke<void>("save_interest_answers", { answers }),
  saveProfile: (answers: InterestAnswer[], preferences: WatchPreferences) =>
    invoke<void>("save_profile", { answers, preferences }),
  getWatchPreferences: () => invoke<WatchPreferences>("get_watch_preferences"),
  saveWatchPreferences: (preferences: WatchPreferences) =>
    invoke<void>("save_watch_preferences", { preferences }),
  profileRevisions: () => invoke<ProfileRevision[]>("profile_revisions"),
  restoreProfileRevision: (id: number) =>
    invoke<WatchPreferences>("restore_profile_revision", { id }),
  generateProfileDocuments: () => invoke<ProfileDocuments>("generate_profile_documents"),
  readProfileDocuments: () => invoke<ProfileDocuments>("profile_documents"),
  setThemePreference: (themeId: string, preference: "like" | "pass" | "") =>
    invoke<void>("set_theme_preference", { themeId, preference }),
  listFeeds: () => invoke<FeedRow[]>("list_feeds"),
  setFeedEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_feed_enabled", { id, enabled }),
  listChannels: () => invoke<ChannelRow[]>("list_channels"),
  upsertChannel: (channel: ChannelRow) =>
    invoke<void>("upsert_channel", { channel }),
  deleteChannel: (id: string) => invoke<void>("delete_channel", { id }),
  listDeliveries: (limit?: number) =>
    invoke<DeliveryRow[]>("list_deliveries", { limit: limit ?? 200 }),
  setArticleFeedback: (articleUrl: string, feedback: "useful" | "noise" | "follow" | "") =>
    invoke<void>("set_article_feedback", { articleUrl, feedback }),
  feedbackMetrics: () => invoke<FeedbackMetrics>("feedback_metrics"),
  discordSetToken: (token: string) =>
    invoke<{
      username: string;
      avatar_url: string;
      id: string;
      bot: boolean;
      persisted: boolean;
    }>("discord_set_token", { token }),
  discordClearToken: () => invoke<void>("discord_clear_token"),
  discordStatus: () => invoke<DiscordStatus>("discord_status"),
  discordSetGuild: (guildId: string) =>
    invoke<void>("discord_set_guild", { guildId }),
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
};

export function onCycleFinished(cb: (report: CycleReport) => void): Promise<UnlistenFn> {
  return listen<CycleReport>("cycle-finished", (e) => cb(e.payload));
}

/** Coarse cycle stage updates emitted by the engine (`fetch i/n`, `analyse`,
 * `envoi i/n`, `digest`, `termine`). */
export function onCycleProgress(cb: (msg: string) => void): Promise<UnlistenFn> {
  return listen<string>("cycle-progress", (e) => cb(e.payload));
}
