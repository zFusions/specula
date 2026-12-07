import { useEffect, useState } from "react";
import { api, type DeliveryRow } from "../lib/ipc";
import { useT } from "../i18n";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";

export default function History() {
  const { t } = useT();
  const [items, setItems] = useState<DeliveryRow[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    api
      .listDeliveries(300)
      .then(setItems)
      .finally(() => setLoading(false));
  }, []);

  return (
    <div className="page">
      <header>
        <h1 className="page-title">{t.history.title}</h1>
        <p className="page-sub">{t.history.subtitle}</p>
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
              </tr>
            </thead>
            <tbody>
              {items.map((d) => (
                <tr key={d.id}>
                  <td className="cell-muted">{d.sent_at.slice(0, 16).replace("T", " ")}</td>
                  <td>
                    <a href={d.article_url} target="_blank" rel="noreferrer">
                      {d.article_title}
                    </a>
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
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </div>
  );
}