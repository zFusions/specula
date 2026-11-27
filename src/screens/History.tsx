import { useEffect, useState } from "react";
import { api, type DeliveryRow, type FeedbackMetrics } from "../lib/ipc";
import { useT } from "../i18n";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { Button } from "../components/ui/Button";

export default function History() {
  const { t } = useT();
  const [items, setItems] = useState<DeliveryRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [metrics, setMetrics] = useState<FeedbackMetrics | null>(null);

  const refresh = () => Promise.all([api.listDeliveries(300), api.feedbackMetrics()])
    .then(([deliveries, summary]) => { setItems(deliveries); setMetrics(summary); });

  useEffect(() => {
    refresh()
      .finally(() => setLoading(false));
  }, []);

  return (
    <div className="page">
      <header>
        <p className="kicker">05</p>
        <h1 className="page-title">{t.history.title}</h1>
        <p className="page-sub">{t.history.subtitle}</p>
        <p className="page-help">{t.history.feedbackHint}</p>
        {metrics ? <p className="themes-mast__meta">{t.history.feedbackStats} : {metrics.total} · {t.history.useful} {metrics.useful} · {t.history.noise} {metrics.noise} · {t.history.follow} {metrics.follow}</p> : null}
      </header>
      <Card className="data-table-scroll p-0" padded={false}>
        {loading ? (
          <div className="panel-pad">
            <Spinner />
          </div>
        ) : items.length === 0 ? (
          <p className="empty">{t.history.empty}</p>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>{t.history.when}</th>
                <th>{t.history.article}</th>
                <th>{t.history.channel}</th>
                <th>{t.history.status}</th>
                <th>{t.history.score}</th>
                <th>{t.history.feedback}</th>
              </tr>
            </thead>
            <tbody>
              {items.map((d) => (
                <tr key={d.id}>
                  <td className="cell-muted">{d.sent_at.slice(0, 16).replace("T", " ")}</td>
                  <td>
                    {/^https?:\/\//i.test(d.article_url) ? (
                      <a href={d.article_url} target="_blank" rel="noreferrer">
                        {d.article_title}
                      </a>
                    ) : (
                      <span>{d.article_title}</span>
                    )}
                  </td>
                  <td className="cell-muted">{d.channel_id.slice(0, 12)}</td>
                  <td>
                    <Badge
                      tone={
                        d.status === "sent"
                          ? "ok"
                          : d.status === "pending"
                            ? "warn"
                            : "danger"
                      }
                    >
                      {d.status}
                    </Badge>
                  </td>
                  <td className="cell-dim">{d.score != null ? d.score.toFixed(2) : "—"}</td>
                  <td><div className="feedback-actions">
                    {(["useful", "noise", "follow"] as const).map((feedback) => (
                      <Button key={feedback} size="sm" variant={d.feedback === feedback ? "primary" : "ghost"}
                        aria-pressed={d.feedback === feedback}
                        onClick={async () => { await api.setArticleFeedback(d.article_url, d.feedback === feedback ? "" : feedback); await refresh(); }}>
                        {feedback === "useful" ? t.history.useful : feedback === "noise" ? t.history.noise : t.history.follow}
                      </Button>
                    ))}
                  </div></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </div>
  );
}
