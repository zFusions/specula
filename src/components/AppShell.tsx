import type { ReactNode } from "react";
import { useEffect } from "react";
import { AmbientBackdrop } from "./AmbientBackdrop";
import { NavRail } from "./NavRail";
import type { Screen } from "../types";

const NAV_KEYS: Screen[] = [
  "overview",
  "themes",
  "feeds",
  "discord",
  "history",
  "profile",
  "settings",
];

type Props = {
  children: ReactNode;
  screen: Screen;
  onNav: (s: Screen) => void;
};

export function AppShell({ children, screen, onNav }: Props) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey) return;
      const n = Number(e.key);
      if (n >= 1 && n <= NAV_KEYS.length) {
        e.preventDefault();
        onNav(NAV_KEYS[n - 1]!);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onNav]);

  return (
    <div className="app" data-shell="v8">
      <AmbientBackdrop />
      <a className="skip" href="#contenu">
        Aller au contenu
      </a>
      <div className="workspace">
        <NavRail screen={screen} onNav={onNav} />
        <div className="main-column">
          <div className="scroll" id="contenu">
            <div key={screen} className="view">
              {children}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}