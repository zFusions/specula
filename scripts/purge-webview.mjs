import { existsSync, rmSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const local = process.env.LOCALAPPDATA;
if (!local) {
  console.log("LOCALAPPDATA introuvable — rien à purger.");
  process.exit(0);
}

const dir = path.join(local, "com.specula.app", "EBWebView");
if (!existsSync(dir)) {
  console.log("Cache WebView déjà vide.");
  process.exit(0);
}

try {
  rmSync(dir, { recursive: true, force: true });
  console.log("Cache WebView2 supprimé:", dir);
} catch (e) {
  console.error("Fermez Specula puis réessayez.", e);
  process.exit(1);
}