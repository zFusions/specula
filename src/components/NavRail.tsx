import {
  LayoutDashboard,
  Layers,
  Rss,
  MessageSquare,
  History,
  Settings,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import { useT } from "../i18n";
import type { Screen } from "../types";
import { BrandLogo } from "./BrandLogo";

type Props = {
  screen: Screen;
  onNav: (s: Screen) => void;
};

const ITEMS: { id: Screen; icon: LucideIcon }[] = [
  { id: "overview", icon: LayoutDashboard },
  { id: "themes", icon: Layers },
  { id: "feeds", icon: Rss },
  { id: "discord", icon: MessageSquare },
  { id: "history", icon: History },
  { id: "settings", icon: Settings },
];

export function NavRail({ screen, onNav }: Props) {
  const { t } = useT();

  return (
    <nav className="rail" aria-label={t.navigation}>
      <button
        type="button"
        className="rail-brand"
        aria-label={t.appName}
        onClick={() => onNav("overview")}
      >
        <BrandLogo size={52} />
        <span className="rail-brand-copy">
          <strong>{t.appName}</strong>
          <span className="meta">Veille locale</span>
        </span>
      </button>
      <div className="rail-nav">
        {ITEMS.map((item) => {
          const active = screen === item.id;
          const Icon = item.icon;
          const label = t.nav[item.id as keyof typeof t.nav];
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onNav(item.id)}
              className="rail-item"
              aria-current={active ? "page" : undefined}
            >
              <span className="rail-icon">
                <Icon size={18} strokeWidth={1.75} />
              </span>
              <span className="rail-label">{label}</span>
            </button>
          );
        })}
      </div>
      <button
        type="button"
        onClick={() => onNav("profile")}
        className="rail-item rail-profile"
        aria-current={screen === "profile" ? "page" : undefined}
      >
        <span className="rail-icon"><UserRound size={18} strokeWidth={1.75} /></span>
        <span className="rail-label">{t.nav.profile}</span>
      </button>
      <p className="rail-foot">
        Sans cloud · données sur ce PC
      </p>
    </nav>
  );
}
