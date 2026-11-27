import { useEffect, useRef, useState } from "react";
import { RefreshCw } from "lucide-react";
import { api, type DiscordStatus, type Guild, type GuildChannel, type Role } from "../lib/ipc";
import { useT } from "../i18n";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Field, SelectField } from "../components/ui/Field";
import { ChannelsSection } from "./ChannelsSection";

const GUILDS_CACHE_KEY = "specula.discord.guilds.v1";

function readGuildCache(): Guild[] {
  try {
    const raw = localStorage.getItem(GUILDS_CACHE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as { list?: Guild[] };
    return Array.isArray(parsed.list) ? parsed.list : [];
  } catch {
    return [];
  }
}

export default function Discord() {
  const { t } = useT();
  const [status, setStatus] = useState<DiscordStatus | null>(null);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const [guilds, setGuilds] = useState<Guild[]>(readGuildCache);
  const [guildsError, setGuildsError] = useState<string | null>(null);
  // guildId = locked server (persisted in config). pendingGuild = picked but
  // not yet confirmed — the user must say "oui" before it locks.
  const [guildId, setGuildId] = useState("");
  const [pendingGuild, setPendingGuild] = useState("");
  const [channels, setChannels] = useState<GuildChannel[]>([]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [provisioning, setProvisioning] = useState(false);
  const appliedGuild = useRef(false);

  const refreshStatus = () =>
    api
      .discordStatus()
      .then((s) => {
        setStatus(s);
        // Restore the locked guild once, as soon as status resolves — no
        // need to wait for the (rate-limited) guild list API.
        if (!appliedGuild.current) {
          appliedGuild.current = true;
          if (s.guild_id) setGuildId(s.guild_id);
        }
      })
      .catch(() => {});

  const loadGuilds = () => {
    setGuildsError(null);
    api
      .discordListGuilds()
      .then((list) => {
        setGuilds(list);
        try {
          localStorage.setItem(GUILDS_CACHE_KEY, JSON.stringify({ list }));
        } catch {}
      })
      .catch((e) => {
        setGuildsError(String(e));
      });
  };

  useEffect(() => {
    refreshStatus();
  }, []);

  useEffect(() => {
    if (status?.configured) loadGuilds();
  }, [status?.configured]);

  useEffect(() => {
    if (!guildId) {
      setChannels([]);
      setRoles([]);
      return;
    }
    let cancelled = false;
    // Sequential on purpose: parallel calls trip Discord's per-token rate limit.
    (async () => {
      try {
        const ch = await api.discordListGuildChannels(guildId);
        if (!cancelled) setChannels(ch);
      } catch {
        if (!cancelled) setChannels([]);
      }
      try {
        const rl = await api.discordListRoles(guildId);
        if (!cancelled) setRoles(rl);
      } catch {
        if (!cancelled) setRoles([]);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [guildId]);

  const saveToken = async () => {
    setBusy(true);
    setErr(null);
    setMsg(null);
    try {
      const r = await api.discordSetToken(token);
      setMsg(`${t.discord.connectedAs} ${r.username}`);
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
    setPendingGuild("");
    await refreshStatus();
  };

  const confirmGuild = async () => {
    if (!pendingGuild) return;
    setErr(null);
    try {
      await api.discordSetGuild(pendingGuild);
      setGuildId(pendingGuild);
      setPendingGuild("");
    } catch (e) {
      setErr(String(e));
    }
  };

  const changeGuild = async () => {
    await api.discordSetGuild("");
    setGuildId("");
    setPendingGuild("");
    setChannels([]);
    setRoles([]);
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
  const lockedGuild = guilds.find((g) => g.id === guildId);
  const pendingGuildObj = guilds.find((g) => g.id === pendingGuild);

  return (
    <div className="page discord-page">
      <header>
        <h1 className="page-title">{t.discord.title}</h1>
        <p className="page-sub">{t.discord.subtitle}</p>
      </header>

      <Card className="space-y-4">
        {status?.configured ? (
          <div className="bot-card">
            {status.avatar_url ? (
              <img
                src={status.avatar_url}
                alt=""
                className="bot-card__avatar"
              />
            ) : null}
            <div className="bot-card__id">
              <span className="bot-card__name">
                {status.username ?? "Bot Discord"}
                {status.bot ? <span className="bot-card__tag">APP</span> : null}
              </span>
              <span className="bot-card__sub">
                {status.bot ? "Bot Discord" : "Compte Discord"} ·{" "}
                {guilds.length > 0
                  ? `${guilds.length} serveur${guilds.length > 1 ? "x" : ""}`
                  : t.discord.persisted}
              </span>
            </div>
            <Button variant="danger" size="sm" onClick={clearToken}>
              {t.discord.clear}
            </Button>
          </div>
        ) : null}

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
        {msg && <p className="text-sm text-ok">{msg}</p>}
        {err && <p className="text-sm text-danger">{err}</p>}
      </Card>

      {status?.configured && (
        <Card className="space-y-4">
          {guildId ? (
            <div className="guild-locked">
              <div className="guild-locked__info">
                <span className="guild-locked__label">{t.discord.guild}</span>
                <span className="guild-locked__name">
                  {lockedGuild?.name ?? guildId}
                </span>
                <Badge tone="ok">{t.discord.guildLocked}</Badge>
              </div>
              <Button variant="ghost" size="sm" onClick={changeGuild}>
                {t.discord.changeGuild}
              </Button>
            </div>
          ) : (
            <div className="space-y-1">
              <div className="flex items-end gap-2">
                <div className="flex-1 space-y-1">
                  <label>{t.discord.guild}</label>
                  <SelectField
                    value={pendingGuild}
                    onChange={setPendingGuild}
                    placeholder={t.discord.selectGuild}
                    options={[
                      { value: "", label: t.discord.selectGuild },
                      ...guilds.map((g) => ({ value: g.id, label: g.name })),
                    ]}
                  />
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={loadGuilds}
                  title={t.discord.refreshGuilds}
                >
                  <RefreshCw size={15} />
                </Button>
              </div>
              {guildsError ? (
                <p className="text-sm text-danger">
                  {t.discord.guildsError} — {guildsError}
                </p>
              ) : null}
            </div>
          )}

          {pendingGuild && !guildId && (
            <div className="guild-confirm">
              <p className="guild-confirm__text">
                {t.discord.confirmGuild}{" "}
                <strong>{pendingGuildObj?.name ?? pendingGuild}</strong> ?
              </p>
              <div className="flex gap-2">
                <Button variant="primary" size="sm" onClick={confirmGuild}>
                  {t.common.yes}
                </Button>
                <Button variant="ghost" size="sm" onClick={() => setPendingGuild("")}>
                  {t.common.no}
                </Button>
              </div>
            </div>
          )}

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
