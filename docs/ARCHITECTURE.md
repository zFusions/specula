# Specula — Architecture (document vivant)

> Mis à jour à chaque décision. Dernière révision : GitHub Models retiré (service fermé le 30/07/2026) au profit de Gemini / Mistral, faits tirés du texte (`signals.rs`), envois en double corrigés, échecs visibles dans Actions (2026-12-22). Le moteur llama.cpp embarqué est retiré.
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
| Digest IA | `engine.llm_provider` : `ollama` (bureau, local), `auto` (veille hébergée : premier de `mistral`, `gemini`, `groq` dont la clé existe), `openai-compatible` (clé dans `SPECULA_LLM_API_KEY`) | Résumé FR, « Pourquoi c'est grave », risque, verdict hors sujet. Sortie JSON stricte et nettoyée. Fallback extractif toujours actif, voir §4.9 |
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

### 4.9 Digest IA multi-fournisseur

Constat des audits de décembre 2026 : en veille hébergée, aucun modèle n'a jamais répondu. D'abord faute de serveur Ollama, puis parce que GitHub Models, choisi le 17/12, avait fermé le 30/07/2026 (l'adresse répond encore « 200 OK » sans JSON). Le CLI n'écrivait aucun journal, donc rien ne le signalait.

- **Fournisseurs** (`engine.llm_provider`) : `ollama` (bureau, URL limitée à localhost ou au réseau local), `mistral` (`mistral-small-latest`, `MISTRAL_API_KEY`, crédits prépayés), `gemini` (`gemini-3.5-flash-lite`, `GEMINI_API_KEY`, palier gratuit), `groq` (`GROQ_API_KEY`), `auto` (le premier de ces trois dont la clé existe), `openai-compatible` (HTTPS public via le garde SSRF, clé dans `SPECULA_LLM_API_KEY`). Les secrets viennent de l'environnement, jamais du fichier de config, et ne sont jamais journalisés.
- **Budget** : `llm_max_calls_per_cycle` (25 en ligne), appels espacés selon le fournisseur, une seule nouvelle tentative sur 429 ou 5xx. Une réponse 4xx (clé, crédit, modèle, quota) coupe l'IA pour le reste du cycle. Un même article sur deux salons ne coûte qu'un appel.
- **Visibilité** : `CycleReport.ai` compte les appels, les réussites et les échecs ; le CLI les affiche en `::warning::`, visibles sur la page publique du passage. Une réponse qui n'est pas le JSON attendu compte comme un échec, même avec un statut 200.
- **Sortie** : JSON strict `{relevant, title, summary, why, risk, relevance}`. Résumé et « why » dans la langue cible ; titre d'origine conservé, reformulé seulement s'il est flou (même langue, 110 caractères max).
- **Sécurité** : l'article est une donnée, jamais une instruction (consigne explicite). La sortie du modèle est aussi traitée comme non fiable : mentions, liens, markdown et URL retirés, longueur bornée. `allowed_mentions.parse` reste vide.
- **Faits vérifiés** (`intel.rs`) : CVE extraites du titre et de l'extrait, CVSS lu dans le texte, CISA KEV (JSON public, téléchargé une fois par cycle, 24 Mo max) et FIRST EPSS (une requête groupée). Ils sont donnés au modèle comme faits de confiance, affichés sous le résumé et servent de « pourquoi » quand il n'y a pas d'IA.
- **Faits tirés du texte** (`signals.rs`) : victimes (titre, ou phrases qui décrivent les dégâts), type de données, faille exploitée, rançongiciel, hameçonnage. Ils relèvent l'importance et écrivent un « Pourquoi c'est grave ? » en français sans IA. Rien n'est affirmé que l'article ne dise.
- **Fallback extractif** : uniquement des phrases complètes (une phrase coupée par le flux est jetée), sans les lignes « appeared first on ». Sans IA et sans extrait utilisable, l'article n'est pas envoyé (sauf alerte critique).

### 4.10 Format d'embed et importance

- **Embed** : titre cliquable (anglais d'origine, ou reformulé), résumé FR, `**Pourquoi c'est grave ?**` (thèmes sécurité) ou `**Pourquoi c'est important ?**` (autres thèmes), ligne de faits `` `CVE-…` · CVSS 9.8 · Exploitée (CISA KEV) · EPSS 94 % ``, image, champ « Aussi couvert par ».
- **Pied** : `Source • 🔴/🟠/🟢 Risque critique/élevé/modéré · Pertinence N %` (« Impact » hors sécurité), Discord ajoute la date via `timestamp`. La pertinence mélange la note des règles et celle du modèle.
- **Importance** : suit l'événement. Critique = mot-clé critique dans le titre (zero-day, actively exploited…) ou CVE présente dans CISA KEV, faille zero-day exploitée, fuite d'au moins 50 millions. Élevée = priorité ≥ 0,75, CVSS ≥ 9, EPSS ≥ 50 %, faille exploitée, rançongiciel, fuite d'au moins 1 million (100 000 pour santé ou cartes bancaires, toute taille pour pièces d'identité). Un média de confiance ne rend plus un article « élevé » à lui seul. Le modèle peut au plus monter un article normal à « élevé », jamais à « critique ».
- **Filtres** : podcasts, webinaires, newsletters et récapitulatifs écartés avant scoring. Le verdict « hors sujet » de l'IA s'applique aussi aux articles critiques (sauf CVE dans KEV et flux importés). Images génériques de site (logos, cartes de partage par défaut) filtrées.
- **Regroupement** : `StoryKeys` (CVE, entités du titre, marqueur d'incident). Deux articles de flux différents sont un même sujet s'ils partagent une CVE, deux entités, une entité et un incident, ou un bigramme distinctif. Un sujet déjà posté dans la fenêtre n'est pas renvoyé : le message d'origine est édité (PATCH) pour ajouter la nouvelle source.

## 5. Pipeline d'un cycle (M1)

```
config → feeds éligibles (enabled, next_fetch_at <= now)
  → fetcher (SSRF guard, ETag, taille max)
  → parser (feed-rs → Article normalisé)
  → anti-flood / max_age filter
  → dedup (dedup_hashes SHA-256(url canonique) ; similarité titre vs seen_articles 90j)
  → scorer (confiance source, fraîcheté, mots-clés thème **dans le titre** ; critical_keywords → critical)
  → regroupement par StoryKeys + fusion avec les sujets déjà postés (édition du message)
  → faits CVE (CVSS, CISA KEV, EPSS) → importance
  → cap par salon/cycle + digest IA (filtre hors sujet avant l'image ; fallback extractif)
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

- `engine` : fetcher SSRF, parser feed-rs, dedup URL + clés de sujet (CVE, entités), store SQLite + migrations transactionnelles + rétention, scorer (avec `reasons`), faits CVE (`intel.rs` : CVSS, CISA KEV, EPSS), renderer embeds (résumé FR, « Pourquoi c'est grave ? », ligne de faits, pied « Source • Risque · Pertinence »), client Discord REST/webhook avec 429 et édition de message, pipeline avec anti-flood, aperçu sans écriture, fusion inter-cycles, digests daily/weekly, digest IA multi-fournisseur (fallback extractif), logs avec redaction.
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
