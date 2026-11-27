import ReactDOM from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { WindowControls } from "./components/WindowChrome";

const HOST_ID = "specula-chrome";

let chromeRoot: ReactDOM.Root | null = null;

function purgeGhostControls() {
  document.querySelectorAll("#root .win-chrome-controls").forEach((el) => {
    el.remove();
  });
}

/** Bandeau léger au-dessus de la colonne contenu (la sidebar monte jusqu’en haut). */
export function mountWindowChrome() {
  if (!isTauri()) return;

  purgeGhostControls();

  let host = document.getElementById(HOST_ID);
  if (!host) {
    host = document.createElement("div");
    host.id = HOST_ID;
    document.body.prepend(host);
  }

  chromeRoot ??= ReactDOM.createRoot(host);
  chromeRoot.render(
    <div className="specula-chrome-row">
      <div className="specula-chrome-drag" data-tauri-drag-region aria-hidden />
      <WindowControls className="specula-chrome-actions" />
    </div>
  );
}