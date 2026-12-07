import { useEffect, useState } from "react";
import { SPECULA_OLLAMA_MODEL } from "../constants/ollama";
import { api, type EngineConfig } from "../lib/ipc";
import { useT } from "../i18n";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Spinner } from "../components/ui/Spinner";
import { Toggle } from "../components/ui/Toggle";
import { Field } from "../components/ui/Field";

export default function Settings() {
  const { t } = useT();
  const [cfg, setCfg] = useState<EngineConfig | null>(null);
  const [saved, setSaved] = useState(false);
  const [schedEnabled, setSchedEnabled] = useState(true);
  const [autoStart, setAutoStart] = useState(false);
  const [ollama, setOllama] = useState<{
    enabled: boolean;
    available: boolean;
    model?: string;
  } | null>(null);
  const [diagPath, setDiagPath] = useState<string | null>(null);

  useEffect(() => {
    api.getConfig().then((c) => {
      setCfg({
        ...c,
        engine: { ...c.engine, ollama_model: SPECULA_OLLAMA_MODEL },
      });
    }).catch(() => {});
    api.schedulerStatus().then((s) => setSchedEnabled(s.enabled)).catch(() => {});
    api.autostartStatus().then(setAutoStart).catch(() => {});
    api.ollamaStatus().then(setOllama).catch(() => {});
  }, []);

  if (!cfg) {
    return (
      <div className="page page-narrow">
        <Spinner />
      </div>
    );
  }

  const set = <K extends keyof EngineConfig["engine"]>(
    k: K,
    v: EngineConfig["engine"][K]
  ) => setCfg({ ...cfg, engine: { ...cfg.engine, [k]: v } });

  const save = async () => {
    const payload: EngineConfig = {
      ...cfg,
      engine: {
        ...cfg.engine,
        ollama_model: SPECULA_OLLAMA_MODEL,
      },
    };
    await api.saveConfig(payload);
    setCfg(payload);
    await api.setSchedulerEnabled(schedEnabled);
    await api.autostartSet(autoStart);
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
    api.ollamaStatus().then(setOllama).catch(() => {});
  };

  return (
    <div className="page page-narrow settings-page">
      <header>
        <h1 className="page-title">{t.settings.title}</h1>
        <p className="page-sub">{t.settings.subtitle}</p>
      </header>

      <Card>
        <h2 className="section-title card-title">{t.settings.sectionEngine}</h2>
        <div className="form-grid">
          <div className="field-block">
            <label htmlFor="cfg-interval">{t.settings.interval}</label>
            <Field
              id="cfg-interval"
              type="number"
              min="5"
              value={cfg.engine.fetch_interval_minutes}
              onChange={(e) =>
                set("fetch_interval_minutes", parseInt(e.target.value) || 60)
              }
            />
          </div>
          <div className="field-block">
            <label htmlFor="cfg-retention">{t.settings.retention}</label>
            <Field
              id="cfg-retention"
              type="number"
              min="1"
              value={cfg.engine.retention_days}
              onChange={(e) => set("retention_days", parseInt(e.target.value) || 90)}
            />
          </div>
          <div className="field-block">
            <label htmlFor="cfg-maxage">{t.settings.maxAge}</label>
            <Field
              id="cfg-maxage"
              type="number"
              min="1"
              step="0.5"
              value={cfg.engine.max_article_age_hours}
              onChange={(e) =>
                set("max_article_age_hours", parseFloat(e.target.value) || 48)
              }
            />
          </div>
          <div className="field-block">
            <label htmlFor="cfg-lang">{t.settings.language}</label>
            <Field
              id="cfg-lang"
              value={cfg.engine.language}
              onChange={(e) => set("language", e.target.value)}
              placeholder="fr"
            />
          </div>
        </div>
        <div className="setting-group setting-group--spaced">
          <Toggle
            checked={cfg.engine.send_backfill}
            onChange={(v) => set("send_backfill", v)}
            label={t.settings.sendBackfill}
          />
        </div>
      </Card>

      <Card>
        <h2 className="section-title card-title">{t.settings.sectionAi}</h2>
        <div className="setting-group">
          <Toggle
            checked={cfg.engine.ollama_enabled}
            onChange={(v) => set("ollama_enabled", v)}
            label={t.settings.ollamaEnabled}
          />
        </div>
        {cfg.engine.ollama_enabled && (
          <div className="form-grid form-grid--spaced">
            <div className="field-block">
              <span className="setting-row__label">{t.settings.ollamaModel}</span>
              <p className="ollama-model-fixed" id="cfg-ollama-model">
                <code>{SPECULA_OLLAMA_MODEL}</code>
                <span className="meta"> — {t.settings.ollamaModelFixed}</span>
              </p>
            </div>
            <div className="field-block">
              <label htmlFor="cfg-ollama-url">{t.settings.ollamaUrl}</label>
              <Field
                id="cfg-ollama-url"
                value={cfg.engine.ollama_url}
                onChange={(e) => set("ollama_url", e.target.value)}
                placeholder="http://localhost:11434"
              />
            </div>
          </div>
        )}
        <p className="field-hint">{t.settings.ollamaHint}</p>
        {ollama?.enabled && (
          <p
            className={
              ollama.available
                ? "status-pill status-pill--ok"
                : "status-pill status-pill--warn"
            }
          >
            {ollama.available
              ? `Ollama OK — ${ollama.model ?? SPECULA_OLLAMA_MODEL}`
              : t.settings.ollamaOffline}
          </p>
        )}
      </Card>

      <Card>
        <h2 className="section-title card-title">{t.settings.sectionApp}</h2>
        <div className="setting-group">
          <Toggle
            checked={schedEnabled}
            onChange={setSchedEnabled}
            label={t.settings.schedulerEnabled}
          />
          <Toggle
            checked={autoStart}
            onChange={setAutoStart}
            label={t.settings.autostart}
          />
        </div>
        <div className="setting-row setting-row--action">
          <div className="setting-row__copy">
            <span className="setting-row__label">{t.settings.exportDiag}</span>
            <span className="setting-row__hint">
              Fichier local pour le dépannage
            </span>
          </div>
          <Button
            variant="ghost"
            size="sm"
            onClick={async () => setDiagPath(await api.exportDiagnostics())}
          >
            Exporter
          </Button>
        </div>
        {diagPath ? <p className="diag-path">{diagPath}</p> : null}
      </Card>

      <footer className="save-bar">
        <Button variant="primary" onClick={save}>
          {t.common.save}
        </Button>
        {saved ? <span className="note-ok">Enregistré</span> : null}
      </footer>
    </div>
  );
}