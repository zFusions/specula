import { useEffect, useState } from "react";
import { api, errorMessage, type FeedRow, type ThemeRow } from "../lib/ipc";
import { useT } from "../i18n";
import { useToast } from "../lib/toast";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Toggle } from "../components/ui/Toggle";
import { Field } from "../components/ui/Field";

type FilterMode = "all" | "errors" | "disabled";

export default function Feeds() {
  const { t } = useT();
  const toast = useToast();
  const [feeds, setFeeds] = useState<FeedRow[]>([]);
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState("");
  const [mode, setMode] = useState<FilterMode>("all");

  const refresh = () =>
    Promise.all([api.listFeeds(), api.listThemes()])
      .then(([f, th]) => {
        setFeeds(f);
        setThemes(th);
      })
      .catch((e) => toast.push(errorMessage(e), "danger"))
      .finally(() => setLoading(false));

  useEffect(() => {
    refresh();
  }, []);

  const themeName = (id: string) => themes.find((th) => th.id === id)?.name ?? id;

  const toggle = async (f: FeedRow) => {
    try {
      await api.setFeedEnabled(f.id, !f.enabled);
      setFeeds((fs) => fs.map((x) => (x.id === f.id ? { ...x, enabled: !f.enabled } : x)));
    } catch (e) {
      toast.push(errorMessage(e), "danger");
    }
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
                  <td className="cell-dim">{f.trust_level ?? "-"}</td>
                  <td className="cell-muted">
                    {f.last_fetched_at?.slice(0, 16).replace("T", " ") ?? "-"}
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