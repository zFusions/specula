import { useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type DiscordStatus,
  type Guild,
  type GuildChannel,
  type Role,
} from "../lib/ipc";
import { fmt, useT } from "../i18n";
import { useToast } from "../lib/toast";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Field, SelectField } from "../components/ui/Field";
import { ChannelsSection, isSnowflake } from "./ChannelsSection";

export default function Discord() {
  const { t } = useT();
  const toast = useToast();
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
  const [channelsRefresh, setChannelsRefresh] = useState(0);

  const refreshStatus = () =>
    api
      .discordStatus()
      .then(setStatus)
      .catch((e) => toast.push(errorMessage(e), "danger"));

  useEffect(() => {
    refreshStatus();
    // Serveur mémorisé lors d'une session précédente.
    api
      .getConfig()
      .then((cfg) => {
        const saved = cfg.discord.guild_id;
        if (saved && isSnowflake(saved)) setGuildId((g) => g || saved);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!status?.configured) return;
    api
      .discordListGuilds()
      .then(setGuilds)
      .catch((e) => {
        setGuilds([]);
        toast.push(errorMessage(e), "danger");
      });
  }, [status?.configured, toast]);

  useEffect(() => {
    setChannels([]);
    setRoles([]);
    if (!isSnowflake(guildId) || !status?.configured) return;
    api
      .discordListGuildChannels(guildId)
      .then(setChannels)
      .catch((e) => toast.push(errorMessage(e), "danger"));
    api
      .discordListRoles(guildId)
      .then(setRoles)
      .catch((e) => toast.push(errorMessage(e), "danger"));
  }, [guildId, status?.configured, toast]);

  const selectGuild = async (id: string) => {
    setGuildId(id);
    try {
      await api.setGuildId(id || null);
    } catch (e) {
      toast.push(`${t.discord.guildSaveError} : ${errorMessage(e)}`, "warn");
    }
  };

  const fromEnv = status?.source === "env";

  const saveToken = async () => {
    setBusy(true);
    setErr(null);
    setMsg(null);
    try {
      const r = await api.discordSetToken(token);
      setMsg(
        `${t.discord.connectedAs} ${r.username} - ${
          r.persisted ? t.discord.persisted : t.discord.sessionOnly
        }`
      );
      setToken("");
      await refreshStatus();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const clearToken = async () => {
    setErr(null);
    setMsg(null);
    try {
      await api.discordClearToken();
      setGuilds([]);
      setGuildId("");
      toast.push(t.discord.cleared, "ok");
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      await refreshStatus();
    }
  };

  const provision = async () => {
    setProvisioning(true);
    setErr(null);
    try {
      const created = await api.provisionGuild(guildId);
      setMsg(`${t.discord.provisioned} : ${created.length}`);
      setChannelsRefresh((n) => n + 1);
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setProvisioning(false);
    }
  };

  const textChannels = channels.filter((c) => c.type === 0 || c.type === 5);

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
              autoComplete="off"
              disabled={fromEnv}
              value={token}
              onChange={(e) => setToken(e.target.value)}
              placeholder={t.discord.tokenPlaceholder}
            />
            <Button variant="primary" onClick={saveToken} disabled={busy || fromEnv || !token.trim()}>
              {busy ? <Spinner /> : t.discord.validate}
            </Button>
          </div>
        </div>
        {status?.configured && (
          <div className="status-line">
            <span className="flex items-center gap-2">
              <Badge tone="ok">{status.username ?? "bot"}</Badge>
              <span className="text-text-dim">
                {fromEnv
                  ? "SPECULA_DISCORD_TOKEN"
                  : status.persisted
                    ? t.discord.persisted
                    : t.discord.sessionOnly}
              </span>
            </span>
            {!fromEnv ? (
              <Button variant="danger" onClick={clearToken}>
                {t.discord.clear}
              </Button>
            ) : null}
          </div>
        )}
        {fromEnv ? <p className="text-sm text-text-dim">{t.discord.envToken}</p> : null}
        {msg && <p className="text-sm text-ok">{msg}</p>}
        {err && <p className="text-sm text-danger">{err}</p>}
      </Card>

      {status?.configured && (
        <Card className="space-y-4">
          <div className="space-y-1">
            <label>{t.discord.guild}</label>
            <SelectField
              value={guildId}
              onChange={(v) => void selectGuild(v)}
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
                  {fmt(t.discord.textChannelsCount, {
                    c: textChannels.length,
                    r: roles.length,
                  })}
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

      <ChannelsSection
        active={Boolean(status?.configured)}
        guildId={guildId}
        refreshKey={channelsRefresh}
      />
    </div>
  );
}
