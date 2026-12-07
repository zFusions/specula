import { useEffect, useState } from "react";
import { api, type DiscordStatus, type Guild, type GuildChannel, type Role } from "../lib/ipc";
import { useT } from "../i18n";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Field, SelectField } from "../components/ui/Field";
import { ChannelsSection } from "./ChannelsSection";

export default function Discord() {
  const { t } = useT();
  const [status, setStatus] = useState<DiscordStatus | null>(null);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const [guilds, setGuilds] = useState<Guild[]>([]);
  const [guildId, setGuildId] = useState("");
  const [channels, setChannels] = useState<GuildChannel[]>([]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [provisioning, setProvisioning] = useState(false);

  const refreshStatus = () => api.discordStatus().then(setStatus).catch(() => {});

  useEffect(() => {
    refreshStatus();
  }, []);

  useEffect(() => {
    if (!status?.configured) return;
    api.discordListGuilds().then(setGuilds).catch(() => setGuilds([]));
  }, [status?.configured]);

  useEffect(() => {
    if (!guildId) return;
    api.discordListGuildChannels(guildId).then(setChannels).catch(() => {});
    api.discordListRoles(guildId).then(setRoles).catch(() => {});
  }, [guildId]);

  const saveToken = async () => {
    setBusy(true);
    setErr(null);
    setMsg(null);
    try {
      const r = await api.discordSetToken(token);
      setMsg(
        `${t.discord.connectedAs} ${r.username} — ${
          r.persisted ? t.discord.persisted : t.discord.sessionOnly
        }`
      );
      setToken("");
      await refreshStatus();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  const clearToken = async () => {
    await api.discordClearToken();
    setGuilds([]);
    setGuildId("");
    await refreshStatus();
  };

  const provision = async () => {
    setProvisioning(true);
    setErr(null);
    try {
      const created = await api.provisionGuild(guildId);
      setMsg(`${t.discord.provisioned}: ${created.length}`);
    } catch (e) {
      setErr(String(e));
    } finally {
      setProvisioning(false);
    }
  };

  const textChannels = channels.filter((c) => c.type === 0);

  return (
    <div className="page page-narrow discord-page">
      <header>
        <h1 className="page-title">{t.discord.title}</h1>
        <p className="page-sub">{t.discord.subtitle}</p>
      </header>

      <Card className="space-y-4">
        <div className="space-y-1">
          <label>{t.discord.tokenLabel}</label>
          <div className="flex gap-2">
            <Field
              type="password"
              value={token}
              onChange={(e) => setToken(e.target.value)}
              placeholder={t.discord.tokenPlaceholder}
            />
            <Button variant="primary" onClick={saveToken} disabled={busy || !token.trim()}>
              {busy ? <Spinner /> : t.discord.validate}
            </Button>
          </div>
        </div>
        {status?.configured && (
          <div className="status-line">
            <span className="flex items-center gap-2">
              <Badge tone="ok">{status.username ?? "bot"}</Badge>
              <span className="text-text-dim">
                {status.persisted ? t.discord.persisted : t.discord.sessionOnly}
              </span>
            </span>
            <Button variant="danger" onClick={clearToken}>
              {t.discord.clear}
            </Button>
          </div>
        )}
        {msg && <p className="text-sm text-ok">{msg}</p>}
        {err && <p className="text-sm text-danger">{err}</p>}
      </Card>

      {status?.configured && (
        <Card className="space-y-4">
          <div className="space-y-1">
            <label>{t.discord.guild}</label>
            <SelectField
              value={guildId}
              onChange={setGuildId}
              placeholder={t.discord.selectGuild}
              options={[
                { value: "", label: t.discord.selectGuild },
                ...guilds.map((g) => ({ value: g.id, label: g.name })),
              ]}
            />
          </div>

          {guildId && (
            <>
              <div className="flex items-center justify-between">
                <p className="text-sm text-text-dim">
                  {textChannels.length} salons texte · {roles.length} rôles
                </p>
                <Button variant="primary" onClick={provision} disabled={provisioning}>
                  {provisioning ? <Spinner /> : t.discord.provision}
                </Button>
              </div>
              {roles.length > 0 && (
                <div>
                  <p className="mb-2 text-sm font-semibold text-text-dim">{t.discord.roles}</p>
                  <div className="flex flex-wrap gap-1.5">
                    {roles
                      .filter((r) => !r.managed && r.name !== "@everyone")
                      .slice(0, 12)
                      .map((r) => (
                        <Badge key={r.id}>{r.name}</Badge>
                      ))}
                  </div>
                </div>
              )}
            </>
          )}
        </Card>
      )}

      {!status?.configured && (
        <Card>
          <p className="text-sm text-text-dim">{t.discord.noToken}</p>
        </Card>
      )}

      <ChannelsSection active={Boolean(status?.configured)} />
    </div>
  );
}
