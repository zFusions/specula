import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

export function resolveLocalBin(name, platform = process.platform) {
  const suffix = platform === "win32" ? ".cmd" : "";
  return path.join(root, "node_modules", ".bin", `${name}${suffix}`);
}

export function resolveLocalBinScript(name) {
  const packageName = name === "tauri" ? "@tauri-apps/cli" : name;
  const packageRoot = path.join(root, "node_modules", ...packageName.split("/"));
  const manifestPath = path.join(packageRoot, "package.json");
  if (!existsSync(manifestPath)) {
    throw new Error(`Package local introuvable pour la commande : ${name}`);
  }

  const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  const entry = typeof manifest.bin === "string" ? manifest.bin : manifest.bin?.[name];
  if (typeof entry !== "string") {
    throw new Error(`Point d'entrée local introuvable pour la commande : ${name}`);
  }

  return path.resolve(packageRoot, entry);
}

function installDependencies() {
  const npm = process.platform === "win32" ? "npm.cmd" : "npm";
  // `npm ci` : installation reproductible, strictement conforme à
  // package-lock.json (ne modifie jamais le lockfile).
  const npmArgs = ["ci", "--no-audit", "--no-fund"];
  console.log(`> ${npm} ${npmArgs.join(" ")}  (dans ${root})`);
  const result = spawnSync(npm, npmArgs, {
    cwd: root,
    stdio: "inherit",
    shell: true,
  });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const [command, ...args] = process.argv.slice(2);
  if (!command) {
    console.error("Usage: node scripts/run-local-command.mjs <command> [...args]");
    process.exit(2);
  }

  let executable = resolveLocalBin(command);
  if (!existsSync(executable)) {
    console.log("Dépendances JavaScript absentes ou incomplètes : installation via npm ci (package-lock.json)...");
    installDependencies();
    executable = resolveLocalBin(command);
  }

  if (!existsSync(executable)) {
    console.error(`Commande locale introuvable après installation : ${command}`);
    process.exit(1);
  }

  const script = resolveLocalBinScript(command);
  if (!existsSync(script)) {
    console.error(`Point d'entrée de commande local introuvable : ${command}`);
    process.exit(1);
  }

  const env = {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      "--disable-http-cache --disk-cache-size=0 --disable-features=msWebView2EnableDrDC",
  };

  const result = spawnSync(process.execPath, [script, ...args], {
    cwd: root,
    stdio: "inherit",
    env,
  });
  if (result.error) {
    throw result.error;
  }
  process.exit(result.status ?? 1);
}