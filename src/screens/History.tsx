import { useEffect, useMemo, useState } from "react";
import { api, errorMessage, type ChannelRow, type DeliveryRow } from "../lib/ipc";
import { statusLabel, useT } from "../i18n";
import { useToast } from "../lib/toast";
import { formatWhen } from "../lib/format";
import { Card } from "../components/ui/Card";
import { Badge } from "../components/ui/Badge";
import { Spinner } from "../components/ui/Spinner";
import { ExternalLink } from "../components/ExternalLink";

export default function History() {
  const { t } = useT();
  const toast = useToast();
  const [items, setItems] = useState<DeliveryRow[]>([]);
  const [channels, setChannels] = useState<ChannelRow[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    api
      .listDeliveries(300)
      .then(setItems)
      .catch((e) => toast.push(errorMessage(e), "danger"))
      .finally(() => setLoading(false));
    api
      .listChannels()
      .then(setChannels)
      .catch(() => setChannels([]));
  }, [toast]);

  const channelNames = useMemo(
    () => new Map(channels.map((c) => [c.id, c.name])),
    [channels]
  );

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
              {items.map((d) => {
                const name = channelNames.get(d.channel_id);
                return (
                  <tr key={d.id}>
                    <td className="cell-muted">{formatWhen(d.sent_at) ?? "-"}</td>
                    <td>
                      <ExternalLink href={d.article_url}>{d.article_title}</ExternalLink>
                    </td>
                    <td className="cell-muted" title={d.channel_id}>
                      {name ? `#${name}` : d.channel_id.slice(0, 12)}
                    </td>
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
                        {statusLabel(t, d.status)}
                      </Badge>
                    </td>
                    <td className="cell-dim">{d.score != null ? d.score.toFixed(2) : "-"}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </Card>
    </div>
  );
}
