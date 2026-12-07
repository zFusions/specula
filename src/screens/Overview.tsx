import { useEffect, useState } from "react";
import {
  api,
  onCycleFinished,
  type CycleReport,
  type DeliveryRow,
} from "../lib/ipc";
import { useT } from "../i18n";
import { useToast } from "../lib/toast";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Toggle } from "../components/ui/Toggle";

const RECENT_LIMIT = 8;

function formatWhen(iso: string | null | undefined) {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 19).replace("T", " ");
  return new Intl.DateTimeFormat("fr-FR", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(d);
}

export default function Overview() {
  const { t } = useT();
  const toast = useToast();
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<CycleReport | null>(null);
  const [sched, setSched] = useState<{
    enabled: boolean;
    interval_minutes: number;
    last_cycle_at: string | null;
  } | null>(null);
  const [feedsCount, setFeedsCount] = useState(0);
  const [recent, setRecent] = useState<DeliveryRow[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refreshMeta = () => {
    api.schedulerStatus().then(setSched).catch(() => {});
    api
      .listFeeds()
      .then((f) => setFeedsCount(f.filter((x) => x.enabled).length))
      .catch(() => {});
    api.listDeliveries(RECENT_LIMIT).then(setRecent).catch(() => {});
  };

  useEffect(() => {
    refreshMeta();
    const un = onCycleFinished((r) => {
      setReport(r);
      setRunning(false);
      refreshMeta();
      const sent = r.sent.length;
      const fail = r.feeds_failed.length;
      toast.push(
        fail > 0
          ? `Cycle terminé — ${sent} envoi${sent > 1 ? "s" : ""}, ${fail} flux en échec`
          : `Cycle terminé — ${sent} envoi${sent > 1 ? "s" : ""}`,
        fail > 0 ? "warn" : "ok"
      );
    });
    return () => {
      un.then((f) => f());
    };
  }, [toast]);

  const run = async (dry: boolean) => {
    setRunning(true);
    setError(null);
    try {
      const r = await api.runCycle(dry);
      setReport(r);
      refreshMeta();
      if (dry) {
        toast.push(`Aperçu : ${r.articles_seen} articles analysés`, "neutral");
      }
    } catch (e) {
      setError(String(e));
      toast.push(String(e), "danger");
    } finally {
      setRunning(false);
    }
  };

  const toggleScheduler = async (v: boolean) => {
    if (sched && sched.enabled === v) return;
    await api.setSchedulerEnabled(v);
    setSched((s) => (s ? { ...s, enabled: v } : s));
  };

  const lastCycle = formatWhen(sched?.last_cycle_at) ?? t.overview.never;

  return (
    <div className="page page--dashboard">
      <header className="page-hero">
        <div>
          <h1 className="page-title">{t.overview.title}</h1>
          <p className="page-sub">{t.tagline}</p>
        </div>
        <div className="mast-actions">
          <Toggle
            layout="inline"
            checked={sched?.enabled ?? true}
            onChange={toggleScheduler}
            label={`${t.overview.scheduler} · ${sched?.interval_minutes ?? 60} min`}
          />
          <Button variant="ghost" onClick={() => run(true)} disabled={running}>
            {t.overview.dryRun}
          </Button>
          <Button variant="primary" onClick={() => run(false)} disabled={running}>
            {running ? <Spinner /> : t.overview.runCycle}
          </Button>
        </div>
      </header>

      {error ? <Card className="note-bad">{error}</Card> : null}

      <div className="dashboard-body">
        <section className="stat-grid" aria-label={t.overview.report}>
          <article className="stat-card">
            <span className="stat-label">{t.feeds.title}</span>
            <strong className="stat-value">{feedsCount}</strong>
          </article>
          <article className="stat-card stat-card--live">
            <span className="stat-label">{t.overview.articlesSeen}</span>
            <strong className={`stat-value${report ? "" : " is-empty"}`}>
              {report?.articles_seen ?? "—"}
            </strong>
          </article>
          <article className="stat-card stat-card--ok">
            <span className="stat-label">{t.overview.sent}</span>
            <strong className={`stat-value${report ? "" : " is-empty"}`}>
              {report?.sent.length ?? "—"}
            </strong>
          </article>
          <article className="stat-card stat-card--bad">
            <span className="stat-label">{t.overview.failed}</span>
            <strong className={`stat-value${report ? "" : " is-empty"}`}>
              {report ? report.feeds_failed.length : "—"}
            </strong>
          </article>
        </section>

        <div className="dashboard-split">
          <Card className="dashboard-report">
            <h2 className="section-title card-title">{t.overview.report}</h2>
            {!report ? (
              <div className="report-empty">
                <p className="meta">{t.overview.lastCycle}</p>
                <p className="report-meta">{lastCycle}</p>
                <p className="page-sub" style={{ margin: "12px auto 0", maxWidth: "36ch" }}>
                  {t.overview.emptyReport}
                </p>
              </div>
            ) : (
              <div className="report-stack">
                <p className="report-meta">
                  {t.overview.lastCycle} · {lastCycle}
                </p>
                <div className="flex flex-wrap gap-2">
                  <Badge tone="accent">{report.feeds_fetched} fetch</Badge>
                  <Badge>{report.feeds_not_modified} ×304</Badge>
                  <Badge tone="ok">{report.sent.length} sent</Badge>
                  {report.dry_run_payloads.length > 0 ? (
                    <Badge tone="warn">{report.dry_run_payloads.length} preview</Badge>
                  ) : null}
                </div>
                {report.feeds_failed.length > 0 ? (
                  <ul className="report-list report-list--compact">
                    {report.feeds_failed.slice(0, 5).map(([id, err]) => (
                      <li key={id} className="cell-danger">
                        <span className="mono">{id}</span> — {err}
                      </li>
                    ))}
                  </ul>
                ) : null}
                {report.sent.length > 0 ? (
                  <ul className="report-list">
                    {report.sent.slice(0, 8).map((s, i) => (
                      <li key={i} className="flex items-center gap-2">
                        <Badge
                          tone={
                            s.importance === "critical"
                              ? "danger"
                              : s.importance === "high"
                                ? "warn"
                                : "neutral"
                          }
                        >
                          {s.importance}
                        </Badge>
                        <a href={s.url} target="_blank" rel="noreferrer">
                          {s.title}
                        </a>
                      </li>
                    ))}
                  </ul>
                ) : null}
              </div>
            )}
          </Card>

          <Card className="dashboard-recent">
            <h2 className="section-title card-title">{t.overview.recent}</h2>
            {recent.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                {t.overview.noRecent}
              </p>
            ) : (
              <ul className="recent-list">
                {recent.map((d) => (
                  <li key={d.id}>
                    <time className="recent-time">
                      {d.sent_at.slice(11, 16)} · {d.sent_at.slice(0, 10)}
                    </time>
                    <a href={d.article_url} target="_blank" rel="noreferrer">
                      {d.article_title}
                    </a>
                    <Badge tone={d.status === "sent" ? "ok" : "warn"}>{d.status}</Badge>
                  </li>
                ))}
              </ul>
            )}
          </Card>
        </div>
      </div>
    </div>
  );
}