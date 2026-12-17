import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type ChannelRow,
  type GuildChannel,
  type PingMinImportance,
  type Role,
  type ThemeRow,
} from "../lib/ipc";
import { fmt, useT } from "../i18n";
import { useToast } from "../lib/toast";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Field, SelectField } from "../components/ui/Field";

/** Discord snowflake : 17 à 20 chiffres (même règle que côté Rust). */
export const isSnowflake = (value: string) => /^\d{17,20}$/.test(value);

/** Type Discord 0 = salon texte, 5 = salon d'annonces. */
const isTextChannel = (c: GuildChannel) => c.type === 0 || c.type === 5;

const emptyChannel = (guildId: string): ChannelRow => ({
  id: "",
  guild_id: guildId,
  name: "",
  theme_id: null,
  category_id: null,
  mode: "realtime",
  template: "standard",
  min_score: 0,
  max_articles_per_cycle: 10,
  max_article_age_hours: 48,
  digest_hour: null,
  ping_role_id: null,
  ping_user_id: null,
  ping_min_importance: "critical",
  enabled: true,
  last_digest_at: null,
});

type Props = {
  active?: boolean;
  /** Serveur sélectionné dans l'écran Discord (requis pour un nouveau salon). */
  guildId?: string;
  /** Incrémenté par le parent pour forcer un rechargement (ex. après provisioning). */
  refreshKey?: number;
};

type Editing = {
  row: ChannelRow;
  /** Id d'origine (vide pour un nouveau salon). */
  originalId: string;
};

export function ChannelsSection({ active = true, guildId = "", refreshKey = 0 }: Props) {
  const { t } = useT();
  const toast = useToast();
  const [channels, setChannels] = useState<ChannelRow[]>([]);
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [guildChannels, setGuildChannels] = useState<GuildChannel[]>([]);
  const [editing, setEditing] = useState<Editing | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const refresh = useCallback(() => {
    Promise.all([api.listChannels(), api.listThemes()])
      .then(([ch, th]) => {
        setChannels(ch);
        setThemes(th);
      })
      .catch((e) => toast.push(errorMessage(e), "danger"))
      .finally(() => setLoading(false));
  }, [toast]);

  useEffect(() => {
    if (!active) return;
    refresh();
  }, [active, refreshKey, refresh]);

  const editGuild = editing?.row.guild_id ?? "";
  useEffect(() => {
    setRoles([]);
    setGuildChannels([]);
    if (!isSnowflake(editGuild)) return;
    api
      .discordListRoles(editGuild)
      .then(setRoles)
      .catch((e) => toast.push(errorMessage(e), "danger"));
    api
      .discordListGuildChannels(editGuild)
      .then((list) => setGuildChannels(list.filter(isTextChannel)))
      .catch((e) => toast.push(errorMessage(e), "danger"));
  }, [editGuild, toast]);

  const themeName = (id: string | null) =>
    themes.find((th) => th.id === id)?.name ?? t.channels.allThemes;

  const setRow = (patch: Partial<ChannelRow>) =>
    setEditing((e) => (e ? { ...e, row: { ...e.row, ...patch } } : e));

  const save = async () => {
    if (!editing) return;
    const ch: ChannelRow = {
      ...editing.row,
      name: editing.row.name.trim(),
      ping_user_id: editing.row.ping_user_id?.trim() || null,
    };
    if (!isSnowflake(ch.id) || !isSnowflake(ch.guild_id)) {
      toast.push(t.channels.channelRequired, "warn");
      return;
    }
    if (ch.ping_user_id && !isSnowflake(ch.ping_user_id)) {
      toast.push(t.channels.pingUserInvalid, "warn");
      return;
    }
    setSaving(true);
    try {
      await api.upsertChannel(ch);
      // Ancien salon local (id non Discord) rattaché à un vrai salon :
      // on retire l'ancienne ligne pour éviter un doublon.
      if (editing.originalId && editing.originalId !== ch.id) {
        await api.deleteChannel(editing.originalId);
      }
      toast.push(t.channels.saved, "ok");
      setEditing(null);
      refresh();
    } catch (e) {
      toast.push(errorMessage(e), "danger");
    } finally {
      setSaving(false);
    }
  };

  const remove = async (c: ChannelRow) => {
    if (!window.confirm(fmt(t.channels.confirmDelete, { name: c.name }))) return;
    try {
      await api.deleteChannel(c.id);
      toast.push(t.channels.deleted, "ok");
      refresh();
    } catch (e) {
      toast.push(errorMessage(e), "danger");
    }
  };

  if (!active) return null;

  const row = editing?.row;
  // Un salon existant déjà lié à Discord garde son id ; sinon on choisit.
  const needsChannelPick = Boolean(editing) && !(editing!.originalId && isSnowflake(editing!.originalId));
  const usedIds = new Set(channels.map((c) => c.id));
  const pickable = guildChannels.filter((c) => !usedIds.has(c.id) || c.id === row?.id);

  return (
    <section className="channels-section" aria-labelledby="channels-heading">
      <div className="panel-head channels-section-head">
        <div>
          <h2 id="channels-heading" className="section-title card-title">
            {t.channels.title}
          </h2>
          <p className="meta">{t.channels.subtitle}</p>
        </div>
        <Button
          variant="primary"
          disabled={!isSnowflake(guildId)}
          title={isSnowflake(guildId) ? undefined : t.channels.needGuild}
          onClick={() => setEditing({ row: emptyChannel(guildId), originalId: "" })}
        >
          {t.channels.new}
        </Button>
      </div>
      {!isSnowflake(guildId) ? <p className="meta">{t.channels.needGuild}</p> : null}

      {editing && row && (
        <Card className="grid grid-cols-2 gap-4 md:grid-cols-3">
          <div className="space-y-1">
            <label>{t.channels.discordChannel}</label>
            {needsChannelPick ? (
              <SelectField
                value={isSnowflake(row.id) ? row.id : ""}
                onChange={(v) => {
                  const picked = guildChannels.find((c) => c.id === v);
                  setRow(
                    picked
                      ? {
                          id: picked.id,
                          name: picked.name,
                          category_id: picked.parent_id ?? null,
                        }
                      : { id: "" }
                  );
                }}
                options={[
                  { value: "", label: t.channels.selectChannel },
                  ...pickable.map((c) => ({ value: c.id, label: `#${c.name}` })),
                ]}
              />
            ) : (
              <p className="text-sm">#{row.name}</p>
            )}
          </div>
          <div className="space-y-1">
            <label>{t.channels.theme}</label>
            <SelectField
              value={row.theme_id ?? ""}
              onChange={(v) => setRow({ theme_id: v || null })}
              options={[
                { value: "", label: t.channels.allThemes },
                ...themes.map((th) => ({ value: th.id, label: th.name })),
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.mode}</label>
            <SelectField
              value={row.mode}
              onChange={(v) => setRow({ mode: v })}
              options={[
                { value: "realtime", label: t.channels.modeRealtime },
                { value: "daily", label: t.channels.modeDaily },
                { value: "weekly", label: t.channels.modeWeekly },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.template}</label>
            <SelectField
              value={row.template}
              onChange={(v) => setRow({ template: v })}
              options={[
                { value: "compact", label: t.channels.templateCompact },
                { value: "standard", label: t.channels.templateStandard },
                { value: "detailed", label: t.channels.templateDetailed },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.minScore}</label>
            <Field
              type="number"
              step="0.05"
              min="0"
              max="1"
              value={row.min_score}
              onChange={(e) =>
                setRow({
                  min_score: Math.min(1, Math.max(0, parseFloat(e.target.value) || 0)),
                })
              }
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.maxPerCycle}</label>
            <Field
              type="number"
              min="1"
              max="50"
              value={row.max_articles_per_cycle}
              onChange={(e) =>
                setRow({
                  max_articles_per_cycle: Math.min(
                    50,
                    Math.max(1, parseInt(e.target.value) || 10)
                  ),
                })
              }
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.maxAge}</label>
            <Field
              type="number"
              min="1"
              value={row.max_article_age_hours}
              onChange={(e) =>
                setRow({ max_article_age_hours: parseFloat(e.target.value) || 48 })
              }
            />
          </div>
          {row.mode !== "realtime" && (
            <div className="space-y-1">
              <label>{t.channels.digestHour}</label>
              <Field
                type="number"
                min="0"
                max="23"
                value={row.digest_hour ?? ""}
                onChange={(e) =>
                  setRow({
                    digest_hour:
                      e.target.value === ""
                        ? null
                        : Math.min(23, Math.max(0, parseInt(e.target.value) || 0)),
                  })
                }
              />
            </div>
          )}
          <div className="space-y-1">
            <label>{t.channels.pingMin}</label>
            <SelectField
              value={row.ping_min_importance}
              onChange={(v) => setRow({ ping_min_importance: v as PingMinImportance })}
              options={[
                { value: "off", label: t.channels.pingOff },
                { value: "high", label: t.channels.pingHigh },
                { value: "critical", label: t.channels.pingCritical },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.pingRole}</label>
            <SelectField
              value={row.ping_role_id ?? ""}
              onChange={(v) => setRow({ ping_role_id: v || null })}
              options={[
                { value: "", label: t.common.none },
                ...roles
                  .filter((r) => !r.managed && r.name !== "@everyone")
                  .map((r) => ({ value: r.id, label: r.name })),
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.pingUser}</label>
            <Field
              inputMode="numeric"
              value={row.ping_user_id ?? ""}
              placeholder={t.channels.pingUserPlaceholder}
              onChange={(e) =>
                setRow({ ping_user_id: e.target.value.replace(/\D/g, "").slice(0, 20) || null })
              }
            />
          </div>
          <div className="col-span-2 flex items-end gap-2 md:col-span-3">
            <Button
              variant="primary"
              onClick={save}
              disabled={saving || !isSnowflake(row.id)}
              title={isSnowflake(row.id) ? undefined : t.channels.channelRequired}
            >
              {saving ? <Spinner /> : t.common.save}
            </Button>
            <Button variant="ghost" onClick={() => setEditing(null)}>
              {t.common.cancel}
            </Button>
          </div>
        </Card>
      )}

      <Card className="overflow-x-auto p-0">
        {loading ? (
          <div className="p-6">
            <Spinner />
          </div>
        ) : channels.length === 0 ? (
          <p className="text-center text-sm text-text-dim py-8">
            {t.common.none}
          </p>
        ) : (
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-line text-left text-xs uppercase text-text-faint">
                <th className="px-4 py-3">{t.channels.name}</th>
                <th className="px-4 py-3">{t.channels.theme}</th>
                <th className="px-4 py-3">{t.channels.mode}</th>
                <th className="px-4 py-3">{t.channels.template}</th>
                <th className="px-4 py-3">{t.common.enabled}</th>
                <th className="px-4 py-3"></th>
              </tr>
            </thead>
            <tbody>
              {channels.map((c) => (
                <tr key={c.id} className="border-b border-line last:border-0">
                  <td className="px-4 py-2.5 font-medium">{c.name}</td>
                  <td className="px-4 py-2.5 text-text-dim">
                    {themeName(c.theme_id)}
                  </td>
                  <td className="px-4 py-2.5">
                    <Badge tone={c.mode === "realtime" ? "accent" : "neutral"}>
                      {c.mode === "realtime"
                        ? t.channels.modeRealtime
                        : c.mode === "daily"
                          ? t.channels.modeDaily
                          : c.mode === "weekly"
                            ? t.channels.modeWeekly
                            : c.mode}
                    </Badge>
                  </td>
                  <td className="px-4 py-2.5 text-text-faint">{c.template}</td>
                  <td className="px-4 py-2.5">
                    <Badge tone={c.enabled ? "ok" : "neutral"}>
                      {c.enabled ? t.common.enabled : t.common.disabled}
                    </Badge>
                  </td>
                  <td className="px-4 py-2.5 text-right">
                    <Button
                      variant="ghost"
                      className="mr-2"
                      onClick={() =>
                        setEditing({
                          row: { ...c, guild_id: isSnowflake(c.guild_id) ? c.guild_id : guildId },
                          originalId: c.id,
                        })
                      }
                    >
                      {t.common.edit}
                    </Button>
                    <Button variant="danger" onClick={() => remove(c)}>
                      {t.common.delete}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </section>
  );
}
