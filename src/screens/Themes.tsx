import { useEffect, useMemo, useState } from "react";
import { api, type FeedRow, type ThemeRow } from "../lib/ipc";
import { useT } from "../i18n";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Spinner } from "../components/ui/Spinner";
import { Toggle } from "../components/ui/Toggle";
import { THEME_BLURBS, ThemeIcon } from "../components/ThemeIcon";

export default function Themes({ onPersonalize }: { onPersonalize: () => void }) {
  const { t } = useT();
  const [themes, setThemes] = useState<ThemeRow[]>([]);
  const [feeds, setFeeds] = useState<FeedRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [pending, setPending] = useState<string | null>(null);

  const refresh = () => {
    Promise.all([api.listThemes(), api.listFeeds()])
      .then(([th, fe]) => {
        setThemes(th);
        setFeeds(fe);
      })
      .finally(() => setLoading(false));
  };

  useEffect(refresh, []);

  const importCatalog = async () => {
    setImporting(true);
    try {
      await api.importCatalog();
      refresh();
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

  const toggleTheme = async (theme: ThemeRow) => {
    setPending(theme.id);
    try {
      await api.setThemePreference(theme.id, theme.preference === "like" ? "" : "like");
      refresh();
    } finally {
      setPending(null);
    }
  };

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
          <Button variant="primary" onClick={onPersonalize}>{t.themes.changeInterests}</Button>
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
            const checked = theme.preference === "like";
            return (
              <article key={theme.id} className={`theme-tile${checked ? " theme-tile--selected" : ""}`}>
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
                  <Toggle
                    layout="control"
                    checked={checked}
                    disabled={pending === theme.id}
                    onChange={() => void toggleTheme(theme)}
                    label={`${t.themes.selectTheme} : ${theme.name}`}
                  />
                </div>
                {blurb ? <p className="theme-tile__blurb">{blurb}</p> : null}
                {keywords.length > 0 ? (
                  <ul className="theme-tile__chips">
                    {keywords.map((keyword) => (
                      <li key={keyword}>{keyword}</li>
                    ))}
                  </ul>
                ) : null}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
