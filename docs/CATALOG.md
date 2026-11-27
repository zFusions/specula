# Le catalogue Specula

Le catalogue est la liste vérifiée des flux surveillés. En V1 il vit dans `catalog-seed/` (YAML embarqué dans le binaire). Au jalon 5 il devient le dépôt séparé **`specula-catalog`**, distribué en YAML signés **minisign**.

## Format

`themes.yaml` — un bloc `themes:` par thème :

```yaml
themes:
  - id: ai                        # slug minuscules/tirets, unique
    name: "Intelligence Artificielle"
    description: "..."
    color: "#38BDF8"              # couleur d'embed
    keywords: ["LLM", "agent", ...]        # scoring pertinence
    critical_keywords: ["CVE", "zero-day"] # → importance "critical" + ping rôle possible
```

`<theme>.yaml` — un bloc `feeds:` par fichier :

```yaml
feeds:
  - id: "the-decoder"             # slug unique
    name: "The Decoder"
    feed_url: "https://the-decoder.com/feed/"   # HTTPS obligatoire
    site_url: "https://the-decoder.com"
    language: "en"
    themes: ["ai"]                # ≥ 1 thème
    subthemes: ["llm"]
    source_type: media            # media | official_blog | researcher | security_bulletin | releases
    trust_level: 2                # 1 (faible) → 3 (très fiable)
    avg_publish_frequency_hours: 8
    status: active
    last_verified_at: "2026-11-17"
```

## Règles de contribution

1. **HTTPS uniquement**, flux parsable (RSS/Atom/JSON Feed), contenu majoritairement editorial.
2. **Test réel obligatoire** : `cargo run -p specula-cli -- verify-catalog --filter <id>` doit retourner `status: ok` avec une date d'article récente (< 30 jours idéalement).
3. Pas de doublon d'URL ou de flux miroir ; `id` unique dans tout le catalogue.
4. `trust_level` honnête : 3 = médias/PDF de référence, 2 = blogs sérieux, 1 = agrégateurs.
5. `critical_keywords` sobres : ce qui mérite un ping de rôle, pas du bruit.

## Signature (jalon 5)

- Le mainteneur signe `catalog.yaml` avec **minisign** (Ed25519) : `minisign -Sm catalog.yaml`.
- Chaque `feeds/*.yaml` est hashé SHA-256 dans `catalog.yaml` ; l'app vérifie avant usage.
- La clé publique est embarquée dans le binaire ; rotation documentée (deux clés acceptées en transition).
- Protection anti-retour-en-arrière via `catalog_version` (stocké en config, jamais descendante).

## Santé

Un workflow GitHub Actions du dépôt catalogue re-vérifie chaque flux hebdomadairement (fetch + parse + fraîcheur) et ouvre une issue/PR quand un flux passe `degraded` ou `dead`.
