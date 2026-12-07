# Specula

Application **100 % locale** qui lit des flux RSS, choisit les articles utiles pour **toi**, et les envoie dans **tes salons Discord** — sans cloud Specula, sans abonnement.

---

## Tu veux créer ta veille ? (utilisateur, pas développeur)

**→ Guide pas à pas : [docs/GUIDE_VEILLE.md](docs/GUIDE_VEILLE.md)**

En résumé :

1. **Sur ton PC** : installer Specula, profil, bot Discord, test.
2. **Sur GitHub** (gratuit) : copier ton profil + 2 secrets → la veille continue **24/7** même PC éteint.

Tout est détaillé **dans l’ordre**, avec une checklist, dans le guide.

---

## C’est quoi Specula ?

- **Veille multi-thèmes** : catalogue embarqué (IA, cybersécurité, dev, open source — dizaines de flux).
- **Discord** : digests lisibles (résumé, points clés, pourquoi c’est important).
- **Profil** : questionnaire + mots-clés pour trier ce qui compte pour toi.
- **IA locale optionnelle** (Ollama, `qwen3:0.6b`) : digests plus soignés ; sinon mode automatique sans IA.
- **Fiabilité** : déduplication, anti-spam au premier cycle, token bot dans le trousseau Windows.

Specula sur le PC et la veille GitHub utilisent **le même moteur** ; le guide explique **quand** utiliser l’un, l’autre, ou les deux (sans doublons).

---

## Développeurs — démarrage rapide

```bash
# Prérequis : Rust (stable), Node 20+, WebView2 (Windows)
npm install
npm run app              # tauri dev — UI via Vite :1420
```

```bash
cargo test --workspace
npm run build
```

| Couche | Techno |
|--------|--------|
| Shell | Tauri 2 |
| Moteur | Rust `specula-engine` |
| UI | React 18 + TypeScript + Vite + Tailwind v4 |
| Données | SQLite |
| LLM optionnel | Ollama local |

## Structure du dépôt

```
engine/        # Moteur Rust (fetch, score, Discord, pipeline)
cli/           # Ligne de commande (cycles, catalogue — utilisé par GitHub Actions)
src-tauri/     # Application desktop
src/           # Interface React
catalog-seed/  # Flux et thèmes embarqués
hosted/        # Config pour la veille GitHub Actions
docs/          # GUIDE_VEILLE.md, BOT_GUIDE.md, ARCHITECTURE.md
```

## Docs

| Document | Public |
|----------|--------|
| [docs/GUIDE_VEILLE.md](docs/GUIDE_VEILLE.md) | **Tout le monde** — créer sa veille |
| [docs/BOT_GUIDE.md](docs/BOT_GUIDE.md) | Détail permissions Discord |
| [hosted/README.md](hosted/README.md) | Rappel étape GitHub 24/7 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Technique |

## Licence

MIT — voir [LICENSE](LICENSE).