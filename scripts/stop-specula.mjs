// Arrête uniquement le build de DEV de Specula (target\debug\specula.exe de
// ce dépôt) avant `npm run app`. Une version installée de Specula n'est
// jamais touchée : on filtre par chemin d'exécutable.
import { execFileSync } from "node:child_process";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

if (process.platform !== "win32") process.exit(0);

const root = fileURLToPath(new URL("..", import.meta.url));
const targetRoots = [path.join(root, "target")];
if (process.env.CARGO_TARGET_DIR) targetRoots.push(path.resolve(process.env.CARGO_TARGET_DIR));
const devExes = targetRoots.map((dir) => path.join(dir, "debug", "specula.exe").toLowerCase());

let processes = [];
try {
  const out = execFileSync(
    "powershell.exe",
    [
      "-NoProfile",
      "-NonInteractive",
      "-Command",
      "Get-CimInstance Win32_Process -Filter \"Name='specula.exe'\" | Select-Object ProcessId,ExecutablePath | ConvertTo-Json -Compress",
    ],
    { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }
  ).trim();
  if (out) {
    const parsed = JSON.parse(out);
    processes = Array.isArray(parsed) ? parsed : [parsed];
  }
} catch {
  console.log("[stop-specula] Liste des processus indisponible : rien n'est arrêté.");
  console.log("[stop-specula] Ferme manuellement Specula (DEV) si le build échoue (fichier verrouillé).");
  process.exit(0);
}

for (const p of processes) {
  const exe = String(p.ExecutablePath ?? "").toLowerCase();
  if (!devExes.includes(exe)) continue;
  const pid = Number(p.ProcessId);
  if (!Number.isInteger(pid) || pid <= 0) continue;
  try {
    console.log(`[stop-specula] Arrêt du build DEV (PID ${pid}) : ${p.ExecutablePath}`);
    execFileSync("taskkill.exe", ["/PID", String(pid), "/F", "/T"], { stdio: "ignore" });
  } catch {
    // Déjà terminé : ok.
  }
}
