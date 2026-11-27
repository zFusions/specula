import type { Plugin } from "vite";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import process from "node:process";

const host = process.env.TAURI_DEV_HOST || "127.0.0.1";

/** WebView2 ignore souvent le HMR React → reload complet à chaque save. */
function tauriWebviewSync(): Plugin {
  return {
    name: "tauri-webview-sync",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use((_req, res, next) => {
        res.setHeader("Cache-Control", "no-store, no-cache, must-revalidate");
        res.setHeader("Pragma", "no-cache");
        res.setHeader("Expires", "0");
        next();
      });
    },
    transformIndexHtml(html) {
      return html.replace(
        'src="/src/main.tsx"',
        `src="/src/main.tsx?t=${Date.now()}"`
      );
    },
    handleHotUpdate({ server, file }) {
      if (file.includes("node_modules")) return;
      server.ws.send({ type: "full-reload", path: "*" });
      return [];
    },
  };
}

export default defineConfig(({ command }) => ({
  base: command === "build" ? "./" : undefined,
  plugins: [tailwindcss(), react(), tauriWebviewSync()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host,
    origin: `http://${host}:1420`,
    hmr: {
      protocol: "ws",
      host,
      port: 1420,
      clientPort: 1420,
      overlay: true,
    },
    watch: {
      ignored: ["**/src-tauri/**", "**/target/**", "**/engine/**"],
      usePolling: true,
      interval: 250,
    },
    headers: {
      "Cache-Control": "no-store, no-cache, must-revalidate",
      Pragma: "no-cache",
    },
  },
}));