# Specula — Plan du jalon 0

> **Document historique** (jalon 0, novembre 2026). L'état actuel est décrit dans [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) ; ce plan n'est plus tenu à jour.

> Plan d'architecture soumis pour validation. Aucun code applicatif avant approbation.
> Licence : **MIT** (confirmé). Accent DA : à trancher sur mockup. Pas de référence NocturAI disponible — palette proposée ci-dessous, à itérer visuellement.

---

## 1. Vue d'ensemble

Specula = application desktop Tauri 2, 100 % locale, qui transforme des thèmes choisis en un serveur Discord alimenté par une veille RSS/Atom/JSON Feed propre et configurable.

Deux dépôts :

- **`specula`** (ce workspace) — l'application (Rust core + frontend React).
- **`specula-catalog`** (à créer plus tard, jalon 5) — catalogue communautaire de flux, fichiers YAML signés + workflows GitHub Actions.

---

## 2. Arborescence du dépôt `specula`

```
specula/
├── src-tauri/                      # Cœur Rust + shell Tauri
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── build.rs
│   ├── icons/
│   ├── capabilities/               # permissions Tauri (moindre privilège)
│   └── src/
│       ├── main.rs                 # point d'entrée, setup Tauri
│       ├── lib.rs                  # état, commandes Tauri exposées
│       ├── catalog/                # téléchargement + validation + cache du catalogue
│       ├── fetcher/                # HTTP : RSS/Atom/JSON Feed, ETag, timeouts, SSRF guard
│       ├── parser/                 # normalisation des entrées
│       ├── enricher/               # og:image, nettoyage d'extraits
│       ├── dedup/                  # URL canonique + similarité de titres
│       ├── scorer/                 # score de pertinence par règles
│       ├── renderer/               # embeds Discord, templates, troncature
│       ├── discord/                # client REST, rate limits, file d'attente
│       ├── scheduler/              # planification des cycles
│       ├── store/                  # SQLite, migrations (rusqlite)
│       ├── config/                 # config utilisateur TOML + validation
│       ├── secrets/                # trousseau OS (keyring crate)
│       ├── summarizer/             # trait vide prévu pour l'option IA future
│       └── discoverer/             # trait vide prévu pour la découverte future
├── src/                            # Frontend React + TS + Vite + Tailwind
│   ├── main.tsx
│   ├── App.tsx
│   ├── components/                 # primitives UI sobres
│   ├── screens/                    # onboarding, themes, discord, settings, history
│   ├── lib/                        # client IPC (invoke wrappers), types
│   └── styles/                     # tokens DA (couleurs, typo, espacements)
├── catalog-seed/                   # catalogue initial embarqué (V1, avant dépôt séparé)
│   └── *.yaml
├── tests/                          # tests Rust (intégration) + fixtures de flux
├── docs/                           # README, guide bot Discord, contribution catalogue
├── .github/workflows/              # CI : fmt, clippy, tests, build Tauri
├── Cargo.toml                      # workspace cargo (src-tauri membre)
├── package.json
├── vite.config.ts
├── tailwind.config.ts
├── tsconfig.json
├── .gitignore / .gitattributes
├── LICENSE                        # MIT
├── SECURITY.md
├── CODE_OF_CONDUCT.md
└── README.md
```

**Choix structurants :**

- Un **workspace Cargo** unique : `src-tauri` est le seul crate applicatif, les modules internes vivent dans `src/` (un crate par module = overhead inutile à cette échelle). Tests dans `src-tauri/src/*/tests.rs` ou `src-tauri/tests/`.
- Les traits `summarizer`/`discoverer` sont des **interfaces vides documentées** (pas d'implémentation) — la section 9 du document l'exige sans refonte.
- Le catalogue vit d'abord en fichiers embarqués dans `catalog-seed/` (jalons 1–4) ; le dépôt `specula-catalog` distant n'arrive qu'au jalon 5. L'interface `catalog` abstrait la source (bundle local → URL distante signée) pour que la bascule soit transparente.

---

## 3. Justification de la stack et objections

### Confirmé

| Choix | Justification |
|---|---|
| **Tauri 2** | Binaire ~10–20 Mo, webview système, RAM faible au repos. Electron est hors sujet (bundle Chromium = 100+ Mo). |
| **React + TS + Vite + Tailwind** | Standard mature, écosystème accessible. Tailwind v4 pour la rapidité ; tokens DA centralisés dans `styles/` pour rester cohérent avec le design system. |
| **Moteur en Rust** | Un seul binaire, pas de runtime embarqué, parsing XML/JSON rapide et sûr, scheduler fiable. Node/Python sidecar = +50–100 Mo et packaging pénible. Je valide ce choix. |
| **SQLite via `rusqlite`** | Bundle SQLite compilé, zéro service externe, migrations SQL simples. `sqlx` est overkill sans Postgres/MySQL. |
| **Secrets via `keyring` crate** | Couvre Windows Credential Manager / macOS Keychain / Secret Service. Le token ne touche jamais le disque. |
| **Discord REST uniquement** | Pas de gateway = pas de connexion permanente, pas d'intents privilégiées à déclarer, permissions bot minimales (`Send Messages`, `Embed Links`, `Manage Channels`, `Manage Roles` si pings). |

### Objections / ajustements au document

1. **`If-Modified-Since`** : de nombreux flux RSS l'ignorent ou sont mal supportés. Je propose ETag + `Last-Modified` côté requête, mais déduplication applicative (SQLite) reste la garantie réelle. Je le note dans les risques.
2. **Signature du catalogue** : le document exige une signature (section 4) mais ne précise pas le mécanisme. Proposition : **minisign** (Ed25519, simple, outils CLI matures) ou **cosign**. Je recommande minisign : vérification en une commande, clé publique embarquée dans le binaire. À valider.
3. **Parser XML** : `quick-xml` (streaming, rapide) plutôt qu'un DOM complet. Atom + RSS couverts ; JSON Feed via `serde_json`.
4. **HTTP client** : `reqwest` (rustls, pas d'OpenSSL → packaging plus simple sur Windows/macOS).
5. **Similarité de titres pour le consensus** : Jaccard sur trigrammes de tokens normalisés — suffisant sans ML, déterministe et testable.
6. **Point d'attention licences** : `keyring`, `rusqlite`, `quick-XML`, `reqwest` sont MIT/Apache — compatibles MIT.

---

## 4. Modèle de données SQLite

Base : `specula.db` dans le dossier de données applicatif (`%APPDATA%/Specula` sous Windows, `~/Library/Application Support` macOS, `$XDG_DATA_HOME` Linux). Migrations versionnées via `rusqlite` + table `schema_migrations` (pas de crate de migration supplémentaire au départ — ou `refinery` si on préfère ; à trancher à l'implémentation, faible enjeu).

```sql
-- Version du schéma
CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Flux connus (miroir du catalogue + état local)
CREATE TABLE feeds (
    id TEXT PRIMARY KEY,               -- id du catalogue
    name TEXT NOT NULL,
    site_url TEXT,
    feed_url TEXT NOT NULL,
    language TEXT,
    themes TEXT NOT NULL,              -- JSON array
    source_type TEXT,                  -- media | official_blog | researcher | security_bulletin | releases
    trust_level INTEGER CHECK (trust_level BETWEEN 1 AND 3),
    status TEXT NOT NULL DEFAULT 'active',  -- active | degraded | dead
    enabled INTEGER NOT NULL DEFAULT 1,
    etag TEXT,
    last_modified TEXT,
    last_fetched_at TEXT,
    last_error TEXT,
    avg_publish_frequency_hours REAL,
    last_verified_at TEXT
);

-- Thèmes activés par l'utilisateur
CREATE TABLE themes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    keywords TEXT,                     -- JSON array (scoring)
    critical_keywords TEXT,            -- JSON array
    color_hex TEXT,                    -- couleur d'embed du thème
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Configuration par salon Discord (un salon = un thème ou un digest)
CREATE TABLE channels (
    id TEXT PRIMARY KEY,               -- snowflake Discord
    guild_id TEXT NOT NULL,
    name TEXT NOT NULL,
    theme_id TEXT REFERENCES themes(id),
    category_id TEXT,                  -- snowflake catégorie Discord
    mode TEXT NOT NULL DEFAULT 'realtime', -- realtime | daily | weekly
    template TEXT NOT NULL DEFAULT 'standard', -- compact | standard | detailed
    min_score REAL NOT NULL DEFAULT 0.0,
    max_articles_per_cycle INTEGER NOT NULL DEFAULT 10,
    digest_hour INTEGER,               -- 0-23 pour daily/weekly
    ping_role_id TEXT,                 -- rôle pingé sur articles critiques
    enabled INTEGER NOT NULL DEFAULT 1,
    last_digest_at TEXT,
    UNIQUE (guild_id, name)
);

-- Historique de déduplication : ce qui a déjà été vu/envoyé
CREATE TABLE seen_articles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    canonical_url TEXT NOT NULL,
    title_norm TEXT NOT NULL,          -- titre normalisé pour similarité
    feed_id TEXT REFERENCES feeds(id),
    first_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
    sent_at TEXT,                      -- NULL = vu mais pas encore envoyé
    channel_id TEXT,
    score REAL,
    importance TEXT                    -- normal | high | critical
);
CREATE UNIQUE INDEX idx_seen_canonical ON seen_articles(canonical_url);
CREATE INDEX idx_seen_title ON seen_articles(title_norm);

-- Regroupements de consensus (même sujet, plusieurs sources)
CREATE TABLE article_clusters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    representative_url TEXT NOT NULL,
    member_count INTEGER NOT NULL DEFAULT 1,
    first_seen_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE cluster_members (
    cluster_id INTEGER NOT NULL REFERENCES article_clusters(id),
    article_id INTEGER NOT NULL REFERENCES seen_articles(id),
    PRIMARY KEY (cluster_id, article_id)
);

-- Journal des envois Discord (historique UI)
CREATE TABLE deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id TEXT NOT NULL,
    article_id INTEGER REFERENCES seen_articles(id),
    message_id TEXT,                   -- snowflake message Discord
    sent_at TEXT NOT NULL DEFAULT (datetime('now')),
    status TEXT NOT NULL,              -- sent | failed | skipped_rate_limit
    error TEXT,
    score REAL,
    importance TEXT
);
CREATE INDEX idx_deliveries_channel ON deliveries(channel_id, sent_at DESC);

-- État du scheduler (reprendre proprement après veille)
CREATE TABLE scheduler_state (
    key TEXT PRIMARY KEY,              -- 'last_cycle_at', 'last_daily_digest', etc.
    value TEXT NOT NULL
);
```

Points clés :
- **Dédup** : `canonical_url` unique + `title_norm` indexé pour le regroupement par similarité.
- **Reprise après veille** : `scheduler_state` + comparaison `last_cycle_at` vs maintenant au démarrage (on rattrape les cycles manqués ou on saute selon config).
- **Historique UI** : `deliveries` joint `seen_articles` pour afficher titre/lien/score.

---

## 5. Schéma du catalogue (`specula-catalog`)

Un fichier YAML par thème : `feeds/ai.yaml`, `feeds/cybersecurity.yaml`, etc. + `catalog.yaml` (index + version + signature).

```yaml
# catalog.yaml
version: 1
catalog_version: "2026.11.17"
generated_at: "2026-11-17T00:00:00Z"
themes:
  - id: ai
    name: "Intelligence Artificielle"
    description: "..."
    color: "#38BDF8"
    critical_keywords: ["CVE", "zero-day", "RCE", "exploited in the wild"]
    feeds_file: feeds/ai.yaml
  # ...
signature_file: catalog.yaml.minisig
```

```yaml
# feeds/ai.yaml
feeds:
  - id: "the-decoder"
    name: "The Decoder"
    feed_url: "https://the-decoder.com/feed/"
    site_url: "https://the-decoder.com"
    language: "en"
    themes: ["ai"]
    subthemes: ["llm", "agents"]
    source_type: media            # media | official_blog | researcher | security_bulletin | releases
    trust_level: 2                # 1-3
    avg_publish_frequency_hours: 8
    status: active                # active | degraded | dead
    last_verified_at: "2026-11-17"
```

Validation : schéma JSON Schema (ou `serde` typé + validation manuelle) + checklist du workflow GitHub Actions (HTTPS, parsable, contenu récent, pas de doublon, domaine non bloqué). Signature **minisign** sur `catalog.yaml` (clé publique embarquée dans le binaire).

**Catalogue initial embarqué** : 15–25 flux vérifiés par thème pour IA, cybersécurité, développement, open source — chaque URL testée réellement (fetch + parse + date récente). C'est un livrable du jalon 1, pas du jalon 0.

---

## 6. Découpage des jalons (estimation indicative)

| Jalon | Contenu | Estimation |
|---|---|---|
| **0 — Plan** | Ce document. Validation porteur. | Fait (en attente de validation) |
| **1 — Moteur minimal** | fetcher, parser, dedup, store (SQLite), renderer (embeds), discord (envoi webhook/salon test), scoring basique. Tests : parsing RSS/Atom/JSON, dédup URL+titre, troncature embed, rate limit 429. Catalogue seed vérifié. | ~1–2 sem |
| **2 — Application Tauri** | UI React : onboarding 3 phrases, grille thèmes avec aperçu sources, token bot (keyring) + test + liste guildes, création idempotente catégories/salons, cycle manuel, historique envois. Permissions Tauri minimales, CSP stricte. | ~1–2 sem |
| **3 — Veille auto** | Scheduler, tray icon, background fetch, démarrage avec système (option), reprise après veille. | ~3–5 j |
| **4 — Options avancées** | Score détaillé + explication UI, pings rôles, filtres, digests daily/weekly, templates embed, bouton aperçu. | ~1 sem |
| **5 — Catalogue communautaire** | Dépôt `specula-catalog`, schéma, workflows validation + santé hebdo, signature minisign, doc contribution. | ~3–5 j |
| **6 — Finition/distribution** | Installateurs Win/macOS/Linux, updates signés, README, CI complète, audit sécurité interne, SECURITY.md, Code of Conduct. | ~1 sem |

Total V1 : ~5–7 semaines de travail agent-effectif, étalé selon validation humaine par jalon.

---

## 7. Risques identifiés

| Risque | Impact | Mitigation |
|---|---|---|
| `If-Modified-Since` peu fiable sur RSS | Fetch inutile ou ratés | ETag prioritaire + dédup SQLite comme filet |
| Rate limits Discord sur création de salons | Échec onboarding | File d'attente + backoff sur `X-RateLimit-Reset`, création séquentielle |
| Flux RSS malformés / encodages exotiques | Crash parser | `quick-xml` tolérant + tests fixtures réelles, isolation par flux (un flux KO ne bloque pas le cycle) |
| Contenu malveillant dans extraits (mentions mass, XSS Discord) | Spam/attaque | `allowed_mentions` vide, assainissement `@`, `#`, `everyone`, limite longueurs |
| SSRF via flux ou og:image | Accès réseau interne | Guard : refuser IP privées/loopback/link-local après résolution DNS, pas de redirect vers hôte privé |
| Signature catalogue compromise | Injection de flux malveillants | Clé publique embarquée, rotation documentée, fallback dernière version valide |
| Webview Tauri : CSP/XSS | Exécution distante | CSP stricte `default-src 'self'`, pas de `dangerouslySetInnerHTML` sur contenu de flux, sanitizer DOMPurify si HTML rendu |
| OAuth2 Discord ? | Non requis | Token bot seul suffit pour REST — pas d'OAuth nécessaire |
| `keyring` indisponible sur Linux sans Secret Service | Token non stocké | Fallback chiffré fichier + avertissement UI explicite |
| Tauri 2 encore jeune sur Linux (WebKitGTK) | Bugs webview | Tester tôt sur Linux, pin version, documenter dépendances système |
| Estimation optimiste | Retard | Chaque jalon livre un état compilable/testable ; ajuster après jalon 1 |

---

## 8. Questions ouvertes (à trancher avant ou pendant les jalons)

1. **Accent DA** : ambre vs cyan froid — à trancher sur mockup (tu as choisi « après mockup »). Je produirai les deux variantes en CSS tokens au jalon 2.
2. **Signature catalogue** : minisign vs cosign — je recommande minisign, OK ?
3. **Nom du dépôt GitHub** : `specula` sous ton compte ? Et `specula-catalog` séparé confirmé ?
4. **Dépôt cible** : ce workspace `D:\11- Ai thing\Specula` sera le repo `specula` — confirmer qu'il faut `git init` ici.
5. **Bot Discord de test** : auras-tu un serveur de test pour le jalon 2 ? (Sinon je teste via webhook + mocks.)
6. **Linux en priorité ?** Tauri/WebKitGTK ajoute du packaging ; je vise les 3 OS mais si Linux est secondaire je le marque « best effort ».

---

## 9. Prochaine étape

Sur validation de ce plan : `git init`, scaffolding Tauri 2 + React + Tailwind (jalon 1, phase setup), puis moteur minimal sans UI. Je livre un compte rendu à la fin du jalon 1 avant de passer au jalon 2.
