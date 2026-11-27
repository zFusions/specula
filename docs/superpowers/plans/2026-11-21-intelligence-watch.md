# Veille intelligente Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ajouter une migration fluide depuis les lecteurs RSS existants et rendre la sélection de Specula explicable et pilotable.

**Architecture:** Un module Rust pur parse/exporte OPML et un classifieur local détermine le thème avec prudence. Les commandes Tauri exposent les rapports d’import, l’export et la santé ; React les présente sur les écrans existants.

**Tech Stack:** Rust, rusqlite, Tauri 2, React 18, TypeScript.

**Spec:** `docs/superpowers/specs/2026-11-21-intelligence-watch-design.md`

## Global Constraints

- 100 % local ; aucune API, aucun cloud, aucun secret dans les exports.
- Un OPML malformé, trop grand ou avec URL non publique est rejeté sans modifier la base.
- Les flux existants ne sont jamais désactivés ou réécrits par un import.
- Pas de nouvelle dépendance frontend ; sécurité SSRF inchangée.

## Review Focus

- OPML malformé ou vide : l’import échoue proprement et ne crée aucun flux.
- URLs dupliquées ou non HTTPS : elles sont signalées et n’écrasent jamais les flux existants.
- Flux hors taxonomie : ils restent importables sans thème arbitraire.
- Score critique : son explication doit faire apparaître le déclencheur critique.
- Export : il ne contient que les flux actifs et aucune donnée Discord/configuration.

---

### Task 1: OPML import/export pur

**Files:** `engine/src/opml.rs`, `engine/src/lib.rs`, `engine/tests/opml_test.rs`

**Interfaces:** Produit `parse_opml(input: &str) -> EngineResult<Vec<OpmlFeed>>` et `render_opml(feeds: &[OpmlFeed]) -> String`.

- [ ] Écrire les tests RED pour une hiérarchie OPML, les doublons et les URLs invalides.
- [ ] Implémenter le parseur borné et le générateur déterministe.
- [ ] Vérifier `cargo test -p specula-engine opml_test`.

### Task 2: Classement et stockage d’import

**Files:** `engine/src/discoverer.rs`, `engine/src/store.rs`, `engine/tests/import_test.rs`

**Interfaces:** Produit `classify_imported_feed`, `Store::import_feeds` et un rapport d’import.

- [ ] Écrire les tests RED pour classement, ambiguïté et non-écrasement d’un flux existant.
- [ ] Implémenter les règles de classement et l’import transactionnel.
- [ ] Vérifier `cargo test -p specula-engine import_test`.

### Task 3: Explication de score et santé

**Files:** `engine/src/scorer.rs`, `engine/src/store.rs`, `engine/src/pipeline.rs`, tests moteur associés.

**Interfaces:** Produit `ScoredArticle.reasons` et `Store::feed_health_summary`.

- [ ] Écrire les tests RED des raisons de score et agrégats de santé.
- [ ] Implémenter les structures et le transport dans le cycle.
- [ ] Vérifier les tests ciblés du moteur.

### Task 4: Commandes Tauri et interface de pilotage

**Files:** `src-tauri/src/lib.rs`, `src/lib/ipc.ts`, `src/screens/Feeds.tsx`, `src/screens/Overview.tsx`, `src/screens/History.tsx`.

**Interfaces:** Expose import/export OPML, santé et raisons de score via IPC.

- [ ] Ajouter les tests unitaires moteur nécessaires aux contrats utilisés par les commandes.
- [ ] Implémenter les commandes Tauri, le flux d’import/export et les panneaux UI accessibles.
- [ ] Vérifier `npm run build` et les tests complets.
