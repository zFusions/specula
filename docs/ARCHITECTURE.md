# Specula — Architecture (document vivant)

> Mis à jour à chaque décision. Dernière révision : IA locale embarquée llama.cpp + fallback Ollama (2026-11-22).
>
> **Statut** : jalons 1–4 implémentés — engine + CLI + app Tauri (UI React, scheduler, tray, autostart, digests daily/weekly, digest IA Ollama optionnel, historique). Jalons 5–6 partiellement couverts : doc catalogue signée (`docs/CATALOG.md`), CI étendue, README/SECURITY. Voir §9.

## 1. Dépôts et workspace

- `specula` (ce repo, local uniquement — aucun remote) : application desktop.
- `specula-catalog` : dépôt séparé, créé au jalon 5. En attendant, le catalogue vit dans `catalog-seed/` embarqué.

**Structure workspace Cargo** (décision ajustée par rapport au plan initial) :

```
Cargo.toml          # workspace
engine/             # crate `specula-engine` — toute la logique métier, sans Tauri
cli/                # crate `specula-cli` — exécution manuelle de cycles, vérification catalogue
src-tauri/          # ajouté au jalon 2, dépend de specula-engine
src/                # frontend React, ajouté au jalon 2
catalog-seed/       # catalogue initial YAML
```

L'engine est un crate indépendant : testable sans webview, réutilisable par le CLI et plus tard par Tauri. Le plan initial plaçait le moteur dans `src-tauri/src` ; séparation retenue car elle permet le CLI de vérification du jalon 1 et des tests d'intégration propres.

## 2. Stack — décisions

| Composant | Choix | Raison |
|---|---|---|
| Shell | Tauri 2 (jalon 2+) | Binaire léger, webview système |
| Moteur | Rust, crate `specula-engine` | Un seul binaire, pas de runtime embarqué |
| HTTP | `reqwest` **blocking**, rustls | Volumétrie faible (cycles horaires) ; le mode async n'apporte rien en V1 et complique les tests. Tauri exposera les commandes en `spawn_blocking`. |
| Parsing flux | **`feed-rs`** (RSS 0.x/1/2, Atom, JSON Feed) | Normalisation et parsing éprouvés sur flux réels. Évaluer puis réévaluer si un cas réel bloque — décision à documenter ici si changée. |
| Stockage | `rusqlite` (bundled) | SQLite embarqué, migrations SQL |
| Config | TOML (`config` crate ou serde+toml) | Lisible, versionné (`config_version`) |
| Secrets | `keyring` (jalon 2) | Trousseau OS. **Jamais de fichier, même chiffré** (voir §4.5) |
| Dates | `time` crate, **ISO 8601 UTC (`...Z`) partout en base** | `datetime('now')` produit `YYYY-MM-DD HH:MM:SS` sans fuseau — interdit. Toute écriture de date passe par un helper `now_rfc3339()`. |
| Logs | `tracing` + `tracing-appender` (rotation) | Voir §4.2 |
| Similarité titres | `dedup::same_story` : 3 mots communs minimum, Jaccard ≥ 0,5 ou (Jaccard ≥ 0,34 et SimHash ≥ 0,72), plus identifiants partagés (« GPT-6.3 », CVE) | Mesuré sur fixtures et sur 4 800 titres réels — voir §6 |
| Digest IA | **LLM embarqué** `gemma3-1b-it-qat` GGUF (~1 Go) via llama.cpp dans le process — Ollama en fallback uniquement | Résumé + traduction **sur la machine de l'utilisateur** — préserve « 100 % local ». Aucune API externe. Fallback extractif toujours actif — voir §4.9 |
| Catalogue | YAML + **minisign** | Voir §4.4 |
| Frontend (jalon 2) | React + TS + Vite + **Tailwind v4, config en CSS** (`@theme`) | Cohérent avec le défaut v4 ; pas de `tailwind.config.ts` |
| i18n | Dès le jalon 2 : fr + en, langue système par défaut | Coût faible maintenant, élevé plus tard |

## 3. Schéma SQLite (v1 — corrigé)

Base : `%APPDATA%/Specula/specula.db` (Windows), `~/Library/Application Support/Specula` (macOS), `$XDG_DATA_HOME/specula` (Linux).

```sql
CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL  -- ISO 8601 UTC
);

-- Miroir local du catalogue
CREATE TABLE feeds (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    site_url TEXT,
    feed_url TEXT NOT NULL,
    language TEXT,
    source_type TEXT,               -- media | official_blog | researcher | security_bulletin | releases
    trust_level INTEGER CHECK (trust_level BETWEEN 1 AND 3),
    avg_publish_frequency_hours REAL,
    status TEXT NOT NULL DEFAULT 'active',   -- active | degraded | dead
    enabled INTEGER NOT NULL DEFAULT 1,
    consecutive_failures INTEGER NOT NULL DEFAULT 0,
    next_fetch_at TEXT,             -- backoff par flux, ISO 8601 UTC
    etag TEXT,
    last_modified TEXT,
    last_fetched_at TEXT,           -- NULL tant que jamais fetché → déclenche l'anti-flood
    last_error TEXT,
    last_verified_at TEXT
);
CREATE TABLE feed_themes (          -- liaison N-N, remplace feeds.themes JSON
    feed_id TEXT NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    theme_id TEXT NOT NULL,
    PRIMARY KEY (feed_id, theme_id)
);

-- Thèmes choisis par l'utilisateur
CREATE TABLE themes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    keywords TEXT,                  -- JSON array
    critical_keywords TEXT,         -- JSON array
    color_hex TEXT,
    created_at TEXT NOT NULL
);

-- Salons Discord (un salon = un flux de publications pour un thème)
CREATE TABLE channels (
    id TEXT PRIMARY KEY,            -- snowflake Discord
    guild_id TEXT NOT NULL,
    name TEXT NOT NULL,
    theme_id TEXT REFERENCES themes(id),
    category_id TEXT,
    mode TEXT NOT NULL DEFAULT 'realtime',   -- realtime | daily | weekly
    template TEXT NOT NULL DEFAULT 'standard',
    min_score REAL NOT NULL DEFAULT 0.0,
    max_articles_per_cycle INTEGER NOT NULL DEFAULT 10,
    max_article_age_hours REAL NOT NULL DEFAULT 48.0,
    digest_hour INTEGER,
    ping_role_id TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    last_digest_at TEXT,
    UNIQUE (guild_id, name)
);

-- Déduplication permanente : hash SHA-256 de l'URL canonique.
-- Survit à la purge de seen_articles → la dédup ne casse jamais.
CREATE TABLE dedup_hashes (
    url_hash TEXT PRIMARY KEY,
    first_seen_at TEXT NOT NULL
);

-- Articles vus récemment : alimente la similarité de titres et l'historique.
-- Rétention : 90 jours.
CREATE TABLE seen_articles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url_hash TEXT NOT NULL REFERENCES dedup_hashes(url_hash),
    canonical_url TEXT NOT NULL,
    title TEXT NOT NULL,
    title_norm TEXT NOT NULL,
    feed_id TEXT REFERENCES feeds(id),
    first_seen_at TEXT NOT NULL,
    score REAL,
    importance TEXT                  -- normal | high | critical
);
CREATE INDEX idx_seen_title ON seen_articles(title_norm);
CREATE INDEX idx_seen_first_seen ON seen_articles(first_seen_at);

-- Journal des envois : SEULE source de vérité pour « qu'est-ce qui a été posté ».
-- Un article peut partir dans plusieurs salons → pas de FK dure vers seen_articles
-- (purge possible). Snapshots titre/url pour l'historique.
-- Sémantique : au plus une fois — voir §4.7.
CREATE TABLE deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url_hash TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    article_title TEXT NOT NULL,
    article_url TEXT NOT NULL,
    message_id TEXT,
    sent_at TEXT NOT NULL,
    status TEXT NOT NULL,           -- pending | sent | failed | skipped
    error TEXT,
    score REAL,
    importance TEXT,
    UNIQUE (url_hash, channel_id)   -- idempotence : jamais deux envois du même article dans le même salon
);
CREATE INDEX idx_deliveries_channel ON deliveries(channel_id, sent_at DESC);

-- État scheduler (reprendre après veille)
CREATE TABLE scheduler_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL             -- ISO 8601 UTC
);
```

### Changements vs plan initial (corrections porteur)

- `seen_articles` ne porte plus `sent_at`/`channel_id` : `deliveries` est la seule source de vérité.
- `deliveries` : `UNIQUE(url_hash, channel_id)` au lieu de `UNIQUE(article_id, channel_id)` — équivalent fonctionnel (l'`article_id` peut être purgé), documenté ici.
- `feeds.consecutive_failures` + `feeds.next_fetch_at` : backoff et passage degraded/dead.
- `feed_themes` : table de liaison au lieu du JSON dans `feeds`.
- `dedup_hashes` : hash permanent, survit à la purge.
- `article_clusters`/`cluster_members` : **retirés du schéma v1**, créés au jalon 4 avec le consensus.
- `channels.max_article_age_hours` : âge maximum d'article (défaut 48 h).

### Rétention

- `deliveries`, `seen_articles` : purge > 90 jours (job dans le scheduler).
- `dedup_hashes`, `feeds`, `channels`, `themes` : conservés.
- Toutes les dates en ISO 8601 UTC via `time::OffsetDateTime` formaté `...Z`.

## 4. Sécurité et fiabilité (exigences du porteur)

### 4.1 Mentions

- **Tout message embed** : `allowed_mentions: { parse: [] }` — aucune mention possible depuis le contenu du flux.
- **Ping de rôle (jalon 4)** : `content` généré par l'app (`<@&role_id>`), `allowed_mentions: { parse: [], roles: [role_id] }` **uniquement** sur ce message.
- Permission requise pour pinger un rôle non mentionnable : **`Mention Everyone`** (ou rendre le rôle mentionnable). `Manage Roles` n'est PAS nécessaire. Documenté dans le guide bot.
- Les flux ne sont jamais rendus en HTML dans l'UI : texte brut uniquement → pas de DOMPurify, surface d'attaque réduite.

### 4.2 Logs et diagnostic

- `tracing` + fichiers rotatifs dans le dossier de données.
- **Redaction systématique** : token Discord, URL de webhook (secret dans le path), toute query string sensible — helper `redact_url()` appliqué avant tout log d'URL. Jamais de header `Authorization` loggé.
- Bouton « exporter le diagnostic » : bundle logs récents + versions (jalon 2 UI, fonction engine au jalon 1).
- Aucun token ni webhook dans config, fixtures ou historique git.

### 4.3 SSRF

- Résolution DNS **au moment de la connexion** via un `Resolve` custom reqwest (`reqwest::blocking` + `dns_resolver`) : chaque connexion et chaque redirection repasse par le filtre → DNS rebinding couvert. La résolution utilise le résolveur système (`to_socket_addrs`), pas hickory-dns — volume faible, pas de dépendance DNS supplémentaire.
- Pré-contrôle `check_url` avant chaque requête : schéma (https seul en prod, http seulement si `allow_private` pour les tests), IP littérale, et pré-résolution DNS pour des erreurs explicites. Le résolveur custom reste la garde faisant foi à la connexion.
- IP vérifiée : refus loopback, private, link-local, multicast, documentation ranges (IPv4 + IPv6, y compris IPv4-mapped IPv6).
- Redirections : `Policy::limited(5)`, chaque hop re-résolu via le même filtre.
- Réponses : `Content-Length` vérifié + lecture bornée (`Read::take`, 5 Mio pour les flux, 2 Mio pour og:image).
- Timeouts : connexion 10 s, requête totale 20 s.

### 4.4 Catalogue signé (jalon 5)

- **minisign** (Ed25519). Signature hors ligne par le mainteneur — la clé privée n'est **pas** un secret de CI.
- `catalog.yaml` signé ET contient le **SHA-256 de chaque `feeds/*.yaml`** ; l'app vérifie chaque fichier avant usage.
- Protection retour en arrière : refuser `catalog_version` < version déjà acceptée (stockée en config).
- Clé publique embarquée dans le binaire ; rotation documentée (deux clés acceptées pendant transition).
- Clé de l'**updater Tauri distincte** de la clé catalogue.
- Signature des binaires : risque documenté — Windows SmartScreen et macOS notarization (compte Apple payant). Options gratuites pour l'OSS : SignPath Foundation (à vérifier éligibilité). README documente le contournement en attendant. **macOS non promis en V1.**

### 4.5 Trousseau (jalon 2)

- `keyring` : Windows Credential Manager / macOS Keychain / Secret Service.
- **Si aucun trousseau disponible : le token n'est conservé que pour la session** (redemandé au lancement) avec avertissement UI. Jamais de fichier, chiffré ou non.

### 4.6 Anti-flood premier cycle

- `feeds.last_fetched_at IS NULL` au premier fetch → tous les articles marqués vus **sans envoi** (sauf si `send_backfill = true` en config, défaut false).
- `channels.max_article_age_hours` (défaut 48) filtre les articles trop vieux en temps réel.

### 4.7 Sémantique de livraison : au plus une fois

- Insert `deliveries` status `pending` **avant** l'appel Discord, passage à `sent` après réponse (avec `message_id`).
- Crash entre les deux : au redémarrage, les `pending` sont marqués `failed` (`error='interrupted'`) et **ne sont pas renvoyés** — un doublon agace plus qu'une absence. `UNIQUE(url_hash, channel_id)` interdit le re-envoi de toute façon.

### 4.8 Fiabilité flux

- Un flux en échec n'interrompt jamais le cycle : chaque fetch est isolé (erreur loggée, `consecutive_failures++`, backoff exponentiel via `next_fetch_at`, `status` → `degraded` à 3 échecs, `dead` à 10).
- 304 Not Modified : flux sauté sans re-parse.

### 4.9 Digest IA local — moteur embarqué llama.cpp (Ollama en fallback)

Demande du porteur après le premier test réel : les embeds envoyaient des extraits bruts trop longs et illisibles. Solution retenue : **résumé + traduction par un LLM local**, jamais d'API externe (préserve « 100 % local » et la confidentialité — le texte des articles ne quitte pas la machine).

**Architecture embarquée (comme Handy)** : l'inférence tourne **dans le process Specula** via `llama-cpp-2` (bindings Rust de llama.cpp), pas de serveur séparé. Le modèle est un fichier GGUF `gemma3-1b-it-qat` (~1 Go, QAT) stocké dans `<data_dir>/models/` et téléchargé une fois depuis le registry Ollama au premier usage. Ollama HTTP reste un **fallback** uniquement — plus besoin qu'il tourne en arrière-plan.

- **Modèle** : `gemma3-1b-it-qat.gguf` (Q4_0, ~950 Mio). Plafond ~1 Go. Template de chat Gemma3 reconstruit en dur (les blobs Ollama n'embarquent pas de template).
- **Config** : `engine.language`, `engine.ollama_url`/`ollama_model`/`ollama_timeout_seconds` (utilisés seulement en fallback Ollama), `local_model_dir` sur `OllamaConfig` active le backend embarqué.
- **Sortie** : `ArticleDigest { title, tldr, key_points, why_it_matters }` — titre traduit si la langue diffère, résumé 2–3 phrases, points clés à puces, section « pourquoi c'est important ».
- **Prompt** : le texte de l'article est traité comme *donnée*, jamais comme instruction (délimité, consigne explicite de ne pas suivre les instructions contenues). Style inspiré du skill `humanizer` : direct, pas de formules creuses, pas d'inflation, chaque phrase utile — distillé dans le prompt système, pas de dépendance runtime au skill.
- **Robustesse** : fences ` ```json ` retirées, extraction `{...}` tolérante, une retry sur JSON malformé pour le profil, fallback extractif sur toute erreur LLM. Le cycle ne casse jamais à cause du modèle.
- **Fallback obligatoire** : modèle embarqué indisponible **et** Ollama absent/en erreur → résumé **extractif** local (meilleures phrases par position/longueur) et texte d'origine.
- **Coût** : CPU seul (pas de backend GPU pour l'instant), ~3 s pour une réponse courte à modèle chaud, quelques dizaines de secondes pour un profil complet (~1400 tokens). Traitement séquentiel.

### 4.10 Format d'embed et scoring resserré (jalon 1 étendu)

Constat du porteur : embeds = pavés anglais illisibles, score 0,79 partout, flood arXiv. Corrections :

- **Scoring** : le match de mot-clé doit toucher le **titre** pour les articles « normal » — un match uniquement dans l'abstract ne suffit plus. `critical_keywords` → importance `critical` automatique. Plafond par flux et par cycle (défaut 3) pour qu'un flux « dump » (arXiv-like) ne noie pas le cycle. Le mode digest arXiv complet reste au jalon 4.
- **Embed** : titre cliquable, `**TL;DR**` (résumé + puces), `**Pourquoi c'est important**`, ligne méta `Source · date · Importance`. Description ≤ ~1200 caractères (Discord autorise 4096). Gras sur les termes clés. Couleur par importance : normal / high / critical. Pas de vrai H1/H2 (Discord n'en supporte pas) — les lignes en gras font office de sections.
- **Images** : thumbnail conservé s'il illustre l'article ; images génériques (logos, arXiv) filtrées.

## 5. Pipeline d'un cycle (M1)

```
config → feeds éligibles (enabled, next_fetch_at <= now)
  → fetcher (SSRF guard, ETag, taille max)
  → parser (feed-rs → Article normalisé)
  → anti-flood / max_age filter
  → dedup (dedup_hashes SHA-256(url canonique) ; similarité titre vs seen_articles 90j)
  → scorer (confiance source, fraîcheté, mots-clés thème **dans le titre** ; critical_keywords → critical)
  → cap par flux/cycle + digest (Ollama optionnel : résumé + traduction ; fallback extractif)
  → renderer (embed structuré TL;DR/points/impact, couleurs par importance)
  → discord client (pending → API → sent ; rate limits 429/backoff)
  → store (deliveries, seen_articles, scheduler_state)
```

## 6. Similarité de titres — décision prise (jalon 1)

Fixtures : ~30 paires étiquetées (doublons, quasi-doublons, sujets proches distincts) dans `engine/src/dedup.rs` (test `similarity_eval`).

Résultats mesurés :

- Jaccard tokens : doublons min ~0,14 / non-doublons max ~0,33 — recouvrement, inutilisable seul.
- Jaccard trigrammes de caractères : doublons min ~0,14 / non-doublons max ~0,26 — idem.
- SimHash 64 bits : doublons min ~0,59 / non-doublons max ~0,75 — recouvrement.
- Filtre de stopwords anglais ajouté aux tokens : améliore Jaccard mais ne sépare pas les paraphrases.

**Règle retenue : `simhash_similarity ≥ 0,72` OU `token_jaccard ≥ 0,5`** → 0 faux positif, 13/17 doublons détectés sur les fixtures. Les 4 manqués sont des paraphrases extrêmes : un doublé affiché deux fois est préférable à la suppression d'une vraie news. Tout changement de seuil doit être re-mesuré sur les fixtures.

**Révision (décembre 2026).** Mesurée sur 4 816 titres réels (catalogue complet), la règle ci-dessus fusionnait des milliers de sujets sans rapport : deux titres aléatoires passent SimHash ≥ 0,72 environ une fois sur 10 000 paires, et un cycle en compare des centaines de milliers. Règle actuelle (`dedup::same_story`) :

- jamais entre deux articles d'un même flux (titres récurrents type « CISA Adds One Known Exploited Vulnerability to Catalog ») ;
- jamais si les deux titres portent des numéros incompatibles (« Node.js 26.15.0 » / « Node.js 24.1.0 », deux dates) ;
- 3 mots porteurs communs minimum, puis Jaccard ≥ 0,5, ou Jaccard ≥ 0,34 avec SimHash ≥ 0,72 ;
- ou un identifiant précis commun (lettres + chiffres : « GPT-6.3 », « CVE-2026-1234 ») avec au moins deux autres mots communs.

Résultat : 0 faux positif sur les fixtures, 6/15 paraphrases libres détectées, et sur les titres réels les regroupements restants sont de vrais doublons. La précision passe avant le rappel : un avis de sécurité fusionné à tort est une alerte perdue. Les sujets déjà envoyés dans la fenêtre `dedup_window_hours` ne sont pas renvoyés, même par un autre média.

**Limite acceptée et documentée : les titres de langues différentes ne sont pas regroupés** (SimHash et tokens sont sensibles à la langue).

## 7. Jalons — estimations recalibrées

Deux chiffres : **temps de travail effectif** (sessions agent) et **délai de validation humaine** attendu.

| Jalon | Contenu | Travail effectif | Validation humaine |
|---|---|---|---|
| 0 | Plan + corrections | fait | fait |
| **1** | Engine complet sans UI : fetcher, parser, dedup, store, renderer, discord (mock), scoring basique, logs, anti-flood, SSRF, catalogue seed vérifié (60–100 fetches réels) | ~6–9 sessions | ~1–2 j de relecture + contrôle échantillon catalogue |
| 2 | Tauri + UI React : onboarding, thèmes, token (keyring), salons idempotents, cycle manuel, historique, i18n fr/en, tokens DA + mockup (attente captures NocturAI), logo + icône | ~8–12 sessions | ~2–3 j + attente DA |
| 3 | Scheduler, tray, autostart, `tauri-plugin-single-instance`, reprise veille, verrou DB | ~3–4 sessions | ~1 j |
| 4 | Score expliqué, pings rôles, filtres, digests, templates, clusters (schéma dédié), aperçu | ~5–7 sessions | ~1–2 j |
| 5 | `specula-catalog`, schéma, workflows, minisign, doc contribution | ~3–4 sessions | revue mainteneur |
| 6 | Installateurs, updates signés, docs, CI, audit sécu | ~4–6 sessions | ~2 j |

Le jalon 1 est plus lourd qu'annoncé initialement : la vérification réelle de ~60–80 flux et la couverture de tests exigée (SSRF, 429, idempotence, anti-flood) sont le gros du travail.

## 8. Risques (mise à jour)

- **Signature de code** : SmartScreen/notarization — §4.4. Windows seul garanti V1.
- **`feed-rs`** : maturité sur flux exotiques à valider sur le seed réel ; fallback `quick-xml` documenté si blocage.
- **WebKitGTK** (macOS/Linux) : hors scope V1, best effort CI uniquement.
- **Trousseau Linux** sans Secret Service : session-only (§4.5), pas de faux fallback.
- **Estimation** : le catalogue seed peut révéler des flux morts → réitérer la liste, ne jamais baisser le seuil des 15/thème sans accord.

## 9. État d'avancement (2026-11-18)

**Jalons 1–4 implémentés :**

- `engine` : fetcher SSRF, parser feed-rs, dedup URL+titre, store SQLite+migrations+rétention, scorer (avec `reasons` pour l'explication du score), renderer embeds (templates + digest structuré TL;DR/points/clés), client Discord REST/webhook avec 429, pipeline avec anti-flood, isolation des erreurs, digests daily/weekly (canaux non-realtime), digest IA optionnel via Ollama (`gemma3:1b` ≤ 1200 Mo, fallback extractif), logs avec redaction.
- `cli` : `run-cycle`, `import-catalog`, `verify-catalog`, `send-test`.
- `src-tauri` : commandes IPC (config, thèmes, flux, salons, Discord token/guildes/rôles, provisioning idempotent, cycles, historique, diagnostic, autostart), scheduler thread avec reprise après veille, tray icon, `tauri-plugin-single-instance`, keyring pour le token (session-only si trousseau absent).
- `src/` : frontend React + Tailwind v4 — onboarding, thèmes, flux, Discord, salons (édition complète : mode, template, score min, âge max, heure digest, rôle ping), historique, réglages (moteur, Ollama, autostart, export diagnostic). i18n fr/en prêt (fr actif).
- Catalogue seed : 79 flux vérifiés — `catalog-seed/VERIFICATION.md`.

**Jalons 5–6 (partiel) :** `docs/CATALOG.md` (schéma + règles + signature minisign), CI frontend+rust+bundle, README, SECURITY.md, CODE_OF_CONDUCT.md, guide bot. Reste : dépôt `specula-catalog` distant, workflows de santé du catalogue, installateurs signés (SmartScreen/notarization — §4.4).

Limites connues :
- Mocks HTTP uniquement pour Discord : rate limits et création de salons **à revalider sur le vrai serveur**.
- Similarité de titres : paraphrases extrêmes non détectées, langues différentes non regroupées (§6).
- LLM local : timeout fixé par le client HTTP engine (20 s requête) — sous les 60 s de §4.9 ; `keep_alive` 2 min.
- i18n : dictionnaire fr/en présent, seul le français est sélectionnable pour l'instant.
- Linux : « best effort » — non testé (WebKitGTK).
