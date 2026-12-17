import { useEffect, useMemo, useState } from "react";
import { api, errorMessage, type FeedRow, type ThemeRow } from "../lib/ipc";
import { useT } from "../i18n";
import { useToast } from "../lib/toast";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Spinner } from "../components/ui/Spinner";
import { THEME_BLURBS, ThemeIcon } from "../components/ThemeIcon";

export default function Themes() {
  const { t } = useT();
  const toast = useToast();
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [feeds, setFeeds] = useState<FeedRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [activeThemes, setActiveThemes] = useState<Set<string>>(new Set());
  const [prefsBusy, setPrefsBusy] = useState(false);

  const refresh = () => {
    Promise.all([api.listThemes(), api.listFeeds()])
      .then(([th, fe]) => {
        setThemes(th);
        setFeeds(fe);
      })
      .catch((e) => toast.push(errorMessage(e), "danger"))
      .finally(() => setLoading(false));
  };

  useEffect(refresh, []);

  useEffect(() => {
    api
      .getWatchPreferences()
      .then((prefs) => {
        if (prefs.active_theme_ids?.length) {
          setActiveThemes(new Set(prefs.active_theme_ids));
        } else {
          setActiveThemes(new Set(themes.map((theme) => theme.id)));
        }
      })
      .catch((e) => toast.push(errorMessage(e), "danger"));
  }, [themes, toast]);

  const toggleThemeWatch = async (themeId: string) => {
    setPrefsBusy(true);
    try {
      const prefs = await api.getWatchPreferences();
      const next = new Set(
        prefs.active_theme_ids?.length
          ? prefs.active_theme_ids
          : themes.map((theme) => theme.id),
      );
      if (next.has(themeId)) next.delete(themeId);
      else next.add(themeId);
      // Une liste vide signifierait "tous les thèmes" côté moteur : on refuse.
      if (next.size === 0) {
        toast.push(t.themes.keepOne, "warn");
        return;
      }
      const active_theme_ids = [...next].sort();
      await api.saveWatchPreferences({ ...prefs, active_theme_ids });
      setActiveThemes(new Set(active_theme_ids));
    } catch (e) {
      toast.push(errorMessage(e), "danger");
    } finally {
      setPrefsBusy(false);
    }
  };

  const importCatalog = async () => {
    setImporting(true);
    try {
      await api.importCatalog();
      toast.push(t.themes.importDone, "ok");
      refresh();
    } catch (e) {
      toast.push(errorMessage(e), "danger");
    } finally {
      setImporting(false);
    }
  };

  const feedCount = (themeId: string) =>
    feeds.filter((f) => f.themes.includes(themeId)).length;

  const totalLinkedFeeds = useMemo(
    () => feeds.filter((f) => f.themes.length > 0).length,
    [feeds]
  );

  return (
    <div className="page themes-page">
      <header className="themes-mast">
        <div>
          <h1 className="page-title">{t.themes.title}</h1>
          <p className="page-sub">{t.themes.subtitle}</p>
          <p className="page-help">{t.themes.help}</p>
          {!loading && themes.length > 0 ? (
            <p className="themes-mast__meta">
              {themes.length} thèmes, {totalLinkedFeeds} flux
            </p>
          ) : null}
        </div>
        <div className="mast-actions">
          <Button variant="primary" onClick={importCatalog} disabled={importing}>
            {importing ? <Spinner /> : t.themes.importCatalog}
          </Button>
        </div>
      </header>

      {loading ? (
        <div className="themes-loading" role="status">
          <Spinner />
        </div>
      ) : themes.length === 0 ? (
        <Card>
          <p className="empty">{t.themes.noThemes}</p>
        </Card>
      ) : (
        <div className="theme-grid">
          {themes.map((theme) => {
            const count = feedCount(theme.id);
            const blurb = THEME_BLURBS[theme.id];
            const keywords = theme.critical_keywords.slice(0, 4);
            const onDiscord = activeThemes.has(theme.id);
            return (
              <article key={theme.id} className={`theme-tile${onDiscord ? " theme-tile--active" : ""}`}>
                <div className="theme-tile__head">
                  <ThemeIcon
                    className="theme-tile__glyph"
                    themeId={theme.id}
                    width={22}
                    height={22}
                  />
                  <div className="theme-tile__titles">
                    <h2 className="theme-tile__name">{theme.name}</h2>
                    <p className="theme-tile__meta">
                      {count} {t.themes.feedsCount}
                    </p>
                  </div>
                </div>
                {blurb ? <p className="theme-tile__blurb">{blurb}</p> : null}
                {keywords.length > 0 ? (
                  <ul className="theme-tile__chips">
                    {keywords.map((keyword) => (
                      <li key={keyword}>{keyword}</li>
                    ))}
                  </ul>
                ) : null}
                <label className="theme-tile__watch">
                  <input
                    type="checkbox"
                    checked={onDiscord}
                    disabled={prefsBusy}
                    onChange={() => void toggleThemeWatch(theme.id)}
                  />
                  <span>{t.themes.watchLabel}</span>
                </label>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}