import { useEffect, useState } from "react";
import {
  api,
  type ChannelRow,
  type Guild,
  type Role,
  type ThemeRow,
} from "../lib/ipc";
import { useT } from "../i18n";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Field, SelectField } from "../components/ui/Field";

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
};

export function ChannelsSection({ active = true }: Props) {
  const { t } = useT();
  const [channels, setChannels] = useState<ChannelRow[]>([]);
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [guilds, setGuilds] = useState<Guild[]>([]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [editing, setEditing] = useState<ChannelRow | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [loading, setLoading] = useState(true);

  const refresh = () => {
    Promise.all([api.listChannels(), api.listThemes()])
      .then(([ch, th]) => {
        setChannels(ch);
        setThemes(th);
      })
      .finally(() => setLoading(false));
  };

  useEffect(() => {
    if (!active) return;
    refresh();
    api.discordListGuilds().then(setGuilds).catch(() => {});
  }, [active]);

  useEffect(() => {
    if (editing?.guild_id) {
      api
        .discordListRoles(editing.guild_id)
        .then(setRoles)
        .catch(() => setRoles([]));
    }
  }, [editing?.guild_id]);

  const themeName = (id: string | null) =>
    themes.find((th) => th.id === id)?.name ?? t.channels.allThemes;

  const save = async () => {
    if (!editing) return;
    const ch = { ...editing };
    if (!ch.id) ch.id = `local-${Date.now()}`;
    await api.upsertChannel(ch);
    setEditing(null);
    refresh();
  };

  const remove = async (id: string) => {
    setDeleting(true);
    try {
      await api.deleteChannel(id);
      setConfirming(null);
      refresh();
    } catch (e) {
      // Discord-side failure keeps the row — surface it via the confirm UI.
      window.alert(String(e));
    } finally {
      setDeleting(false);
    }
  };

  if (!active) return null;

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
          onClick={() => {
            setRoles([]);
            setEditing(emptyChannel(guilds[0]?.id ?? ""));
          }}
        >
          {t.channels.new}
        </Button>
      </div>

      {editing && (
        <Card className="grid grid-cols-2 gap-4 md:grid-cols-3">
          <div className="space-y-1">
            <label>{t.channels.name}</label>
            <Field
              value={editing.name}
              onChange={(e) => setEditing({ ...editing, name: e.target.value })}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.theme}</label>
            <SelectField
              value={editing.theme_id ?? ""}
              onChange={(v) =>
                setEditing({ ...editing, theme_id: v || null })
              }
              options={[
                { value: "", label: t.channels.allThemes },
                ...themes.map((th) => ({ value: th.id, label: th.name })),
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.mode}</label>
            <SelectField
              value={editing.mode}
              onChange={(v) => setEditing({ ...editing, mode: v })}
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
              value={editing.template}
              onChange={(v) => setEditing({ ...editing, template: v })}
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
              value={editing.min_score}
              onChange={(e) =>
                setEditing({
                  ...editing,
                  min_score: parseFloat(e.target.value) || 0,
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
              value={editing.max_articles_per_cycle}
              onChange={(e) =>
                setEditing({
                  ...editing,
                  max_articles_per_cycle: parseInt(e.target.value) || 10,
                })
              }
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.maxAge}</label>
            <Field
              type="number"
              min="1"
              value={editing.max_article_age_hours}
              onChange={(e) =>
                setEditing({
                  ...editing,
                  max_article_age_hours: parseFloat(e.target.value) || 48,
                })
              }
            />
          </div>
          {editing.mode !== "realtime" && (
            <div className="space-y-1">
              <label>{t.channels.digestHour}</label>
              <Field
                type="number"
                min="0"
                max="23"
                value={editing.digest_hour ?? ""}
                onChange={(e) =>
                  setEditing({
                    ...editing,
                    digest_hour:
                      e.target.value === "" ? null : parseInt(e.target.value),
                  })
                }
              />
            </div>
          )}
          <div className="space-y-1">
            <label>{t.channels.pingWhen}</label>
            <SelectField
              value={editing.ping_min_importance ?? "critical"}
              onChange={(v) =>
                setEditing({ ...editing, ping_min_importance: v })
              }
              options={[
                { value: "critical", label: t.channels.pingWhenCritical },
                { value: "high", label: t.channels.pingWhenHigh },
                { value: "off", label: t.channels.pingWhenOff },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label>{t.channels.pingRole}</label>
            <SelectField
              value={editing.ping_role_id ?? ""}
              onChange={(v) =>
                setEditing({ ...editing, ping_role_id: v || null })
              }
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
              placeholder={t.channels.pingUserHint}
              value={editing.ping_user_id ?? ""}
              onChange={(e) =>
                setEditing({
                  ...editing,
                  ping_user_id: e.target.value.trim() || null,
                })
              }
            />
          </div>
          <div className="col-span-2 flex items-end gap-2 md:col-span-3">
            <Button variant="primary" onClick={save}>
              {t.common.save}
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
                      {c.mode}
                    </Badge>
                  </td>
                  <td className="px-4 py-2.5 text-text-faint">{c.template}</td>
                  <td className="px-4 py-2.5">
                    <Badge tone={c.enabled ? "ok" : "neutral"}>
                      {c.enabled ? t.common.enabled : t.common.disabled}
                    </Badge>
                  </td>
                  <td className="px-4 py-2.5 text-right">
                    {confirming === c.id ? (
                      <span className="inline-flex items-center gap-2">
                        <span className="text-xs text-text-dim">
                          {t.channels.confirmDelete}
                        </span>
                        <Button
                          variant="danger"
                          disabled={deleting}
                          onClick={() => remove(c.id)}
                        >
                          {deleting ? <Spinner /> : t.common.yes}
                        </Button>
                        <Button
                          variant="ghost"
                          disabled={deleting}
                          onClick={() => setConfirming(null)}
                        >
                          {t.common.no}
                        </Button>
                      </span>
                    ) : (
                      <>
                        <Button
                          variant="ghost"
                          className="mr-2"
                          onClick={() => setEditing({ ...c })}
                        >
                          {t.common.edit}
                        </Button>
                        <Button
                          variant="danger"
                          onClick={() => setConfirming(c.id)}
                        >
                          {t.common.delete}
                        </Button>
                      </>
                    )}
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