import { useEffect, useRef, useState } from "react";
import { api, type FeedHealthSummary, type FeedRow, type ThemeRow } from "../lib/ipc";
import { useT } from "../i18n";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Toggle } from "../components/ui/Toggle";
import { Field } from "../components/ui/Field";

type FilterMode = "all" | "errors" | "disabled";

export default function Feeds() {
  const { t } = useT();
  const [feeds, setFeeds] = useState<FeedRow[]>([]);
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState("");
  const [mode, setMode] = useState<FilterMode>("all");
  const [health, setHealth] = useState<FeedHealthSummary | null>(null);
  const [transfer, setTransfer] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const refresh = () =>
    Promise.all([api.listFeeds(), api.listThemes(), api.feedHealth()])
      .then(([f, th, summary]) => {
        setFeeds(f);
        setThemes(th);
        setHealth(summary);
      })
      .finally(() => setLoading(false));

  useEffect(() => {
    refresh();
  }, []);

  const themeName = (id: string) => themes.find((th) => th.id === id)?.name ?? id;

  const toggle = async (f: FeedRow) => {
    await api.setFeedEnabled(f.id, !f.enabled);
    setFeeds((fs) => fs.map((x) => (x.id === f.id ? { ...x, enabled: !f.enabled } : x)));
  };

  const importFile = async (file?: File) => {
    if (!file) return;
    try {
      const report = await api.importOpmlText(await file.text());
      setTransfer(`${report.imported} flux importé(s), ${report.classified} classé(s), ${report.skipped_existing} déjà présent(s).`);
      await refresh();
    } catch (error) {
      setTransfer(`Import refusé : ${String(error)}`);
    } finally {
      if (inputRef.current) inputRef.current.value = "";
    }
  };

  const exportFeeds = async () => {
    const xml = await api.exportOpml();
    const url = URL.createObjectURL(new Blob([xml], { type: "text/x-opml+xml" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = "specula-feeds.opml";
    link.click();
    URL.revokeObjectURL(url);
  };

  const shown = feeds.filter((f) => {
    if (mode === "errors" && !(f.last_error || f.status === "dead")) return false;
    if (mode === "disabled" && f.enabled) return false;
    if (
      filter &&
      !f.name.toLowerCase().includes(filter.toLowerCase()) &&
      !f.id.includes(filter)
    ) {
      return false;
    }
    return true;
  });

  const errCount = feeds.filter((f) => f.last_error || f.status === "dead").length;
  const offCount = feeds.filter((f) => !f.enabled).length;

  return (
    <div className="page">
      <header>
        <h1 className="page-title">{t.feeds.title}</h1>
        <p className="page-sub">{t.feeds.subtitle}</p>
        <p className="page-help">{t.feeds.help}</p>
      </header>
      <div className="toolbar-row">
        <Field
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Rechercher un flux…"
          className="field-grow"
        />
        <div className="chip-filters" role="tablist">
          <button
            type="button"
            className={`chip-filter${mode === "all" ? " is-active" : ""}`}
            onClick={() => setMode("all")}
          >
            {t.feedsFilter.all}
            <span className="chip-filter__n">{feeds.length}</span>
          </button>
          <button
            type="button"
            className={`chip-filter${mode === "errors" ? " is-active" : ""}`}
            onClick={() => setMode("errors")}
          >
            {t.feedsFilter.errors}
            <span className="chip-filter__n">{errCount}</span>
          </button>
          <button
            type="button"
            className={`chip-filter${mode === "disabled" ? " is-active" : ""}`}
            onClick={() => setMode("disabled")}
          >
            {t.feedsFilter.disabled}
            <span className="chip-filter__n">{offCount}</span>
          </button>
        </div>
      </div>
      <Card className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="section-title" style={{ margin: 0 }}>Migration et santé</h2>
            <p className="meta" style={{ margin: "4px 0 0" }}>
              {health ? `${health.active} actifs · ${health.degraded} dégradés · ${health.dead} indisponibles · ${health.never_fetched} à initialiser` : "Chargement de la santé…"}
            </p>
          </div>
          <div className="flex gap-2">
            <button type="button" className="btn btn--ghost" onClick={() => inputRef.current?.click()}>Importer OPML</button>
            <button type="button" className="btn btn--ghost" onClick={exportFeeds}>Exporter OPML</button>
            <input ref={inputRef} type="file" accept=".opml,.xml,text/xml,application/xml" hidden onChange={(e) => importFile(e.target.files?.[0])} />
          </div>
        </div>
        <p className="meta" style={{ margin: 0 }}>Importe tes abonnements depuis Feedly, Inoreader ou tout lecteur RSS compatible : Specula les classe localement et ne modifie jamais tes flux existants.</p>
        {transfer ? <p className="note-ok" style={{ margin: 0 }}>{transfer}</p> : null}
      </Card>
      <Card className="data-table-scroll p-0" padded={false}>
        {loading ? (
          <div className="panel-pad">
            <Spinner />
          </div>
        ) : shown.length === 0 ? (
          <p className="empty">{t.common.none}</p>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>{t.common.enabled}</th>
                <th>{t.feeds.sourceColumn}</th>
                <th>{t.feeds.themesColumn}</th>
                <th>{t.feeds.status}</th>
                <th>{t.feeds.trust}</th>
                <th>{t.feeds.lastFetch}</th>
                <th>{t.feeds.error}</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((f) => (
                <tr key={f.id}>
                  <td>
                    <Toggle
                      layout="control"
                      checked={f.enabled}
                      onChange={() => toggle(f)}
                      label={t.common.enabled}
                    />
                  </td>
                  <td>
                    <div className="cell-strong">{f.name}</div>
                    <div className="cell-muted">{f.feed_url}</div>
                  </td>
                  <td>
                    <ul className="feed-theme-tags">
                      {f.themes.map((id) => (
                        <li key={id}>{themeName(id)}</li>
                      ))}
                    </ul>
                  </td>
                  <td>
                    <Badge
                      tone={
                        f.status === "active"
                          ? "ok"
                          : f.status === "dead"
                            ? "danger"
                            : "warn"
                      }
                    >
                      {f.status}
                    </Badge>
                  </td>
                  <td className="cell-dim">{f.trust_level ?? "—"}</td>
                  <td className="cell-muted">
                    {f.last_fetched_at?.slice(0, 16).replace("T", " ") ?? "—"}
                  </td>
                  <td className="cell-danger">{f.last_error ?? ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </div>
  );
}
