# Specula

Application desktop **100 % locale** qui transforme des thèmes en salons Discord alimentés par une veille RSS/Atom/JSON Feed propre et configurable.

Specula tourne sur ta machine : les flux sont fetchés localement, la déduplication et le scoring sont déterministes, et le digest IA optionnel passe par **Ollama en local** — aucune API externe, aucun cloud.

## Fonctionnalités

- **Veille multi-thèmes** : catalogue embarqué vérifié (IA, cybersécurité, dev, open source) — 79 flux.
- **Digests Discord soignés** : TL;DR, points clés, « pourquoi c'est important », templates compact/standard/detailed.
- **IA locale optionnelle** : résumé + traduction via Ollama (`gemma3:1b`, ~800 Mo — modèles ≤ 1200 Mo uniquement). Fallback extractif toujours actif.
- **Salons intelligents** : un salon = un thème, modes temps réel / digest quotidien / hebdomadaire, pings de rôle sur articles critiques.
- **Veille qui apprend de tes retours** : 👍/👎 sur les embeds Discord + commentaires en réponse — les themes moins aimés perdent du score et le LLM local affine son filtre de pertinence.
- **Fiabilité** : dédup URL + similarité de titres, anti-flood au premier cycle, backoff exponentiel par flux, sémantique « au plus une fois ».
- **Sécurité** : guard SSRF (IP privées refusées, redirections re-filtrées), `allowed_mentions` vide, token bot dans le trousseau OS.
- **Scheduler + tray** : cycles automatiques, reprise après veille, lancement au démarrage (option).

## Stack

| Couche | Techno |
|---|---|
| Shell | Tauri 2 |
| Moteur | Rust (`specula-engine`, synchrone, testable sans UI) |
| Frontend | React 18 + TypeScript + Vite + Tailwind v4 |
| Stockage | SQLite (`rusqlite`, bundled) |
| HTTP | `reqwest` blocking + rustls, guard SSRF custom |
| Secrets | `keyring` (Credential Manager / Keychain / Secret Service) |
| LLM optionnel | Ollama local |

## Installation

Télécharge l'installateur Windows depuis les
[releases](https://github.com/zFusions/specula/releases) et suis le guide
complet **[docs/SETUP.md](docs/SETUP.md)** : installation, création du bot
Discord, branchement au serveur, boutons de feedback via Cloudflare
Worker, et veille 24/7. Vingt minutes la première fois, ensuite tout est
automatique.

## Démarrage rapide (développement)

```bash
# Prérequis : Rust (stable), Node 20+, WebView2 (Windows, préinstallé)
# L'IA locale est embarquée (llama.cpp) : il faut CMake et LLVM/libclang
# pour compiler une première fois — `winget install Kitware.CMake LLVM.LLVM`
# puis exporter LIBCLANG_PATH="C:\Program Files\LLVM\bin" dans le shell.
npm install

# Développement (comme Dollyt : fenêtre + modifications UI en direct)
npm run app              # = tauri dev — Vite :1420 + hot reload dans la fenêtre

# App embarquée (sans localhost, build release — plus lent, pas de HMR)
npm run preview:app      # exe dans target/release/specula.exe
npm run open:app         # relance l’exe après build
```

## Utilisation

1. **Thèmes** : importe le catalogue embarqué (ou réimporte depuis l'écran Thèmes).
2. **Discord** : colle le token du bot → choisis le serveur → « Créer les salons Specula » (catégorie + un salon par thème, idempotent).
3. **Cycles** : « Lancer un cycle » pour un test immédiat, ou active le planificateur (intervalle configurable, défaut 60 min).
4. **IA locale** : rien à installer — le modèle GGUF (`gemma3-1b-it-qat`, ~1 Go) est téléchargé automatiquement au premier usage dans `%APPDATA%\Specula\models\` et tourne dans le process de l'app. Ollama n'est plus nécessaire (fallback seulement).

### Permissions du bot Discord

Le bot a besoin de : `Send Messages`, `Embed Links`, `Manage Channels`, `View Channels`, et `Mention Everyone` **uniquement** si tu utilises les pings de rôle sur articles critiques (sinon le rôle doit être mentionnable).

Voir `docs/SETUP.md` pour l'installation complète de A à Z, et
`docs/BOT_GUIDE.md` pour le guide bot Discord dans le détail.

## Structure

```
engine/        # specula-engine : fetcher SSRF, parser, dedup, store, scorer,
               # renderer, discord client, pipeline, ollama digest
cli/           # specula-cli : run-cycle, import-catalog, verify-catalog, send-test
src-tauri/     # shell Tauri : commandes IPC, scheduler, tray, autostart
src/           # frontend React
catalog-seed/  # catalogue YAML embarqué (devient specula-catalog au jalon 5)
docs/          # SETUP.md (install A→Z), ARCHITECTURE.md (vivant), BOT_GUIDE.md, CATALOG.md
```

## Développement

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run build
```

## Licence

MIT — voir [LICENSE](LICENSE).
