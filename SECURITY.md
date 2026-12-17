# Security Policy

## Signalement

Signale les vulnérabilités en privé via GitHub Security Advisories (onglet **Security** du dépôt). Ne pas ouvrir d'issue publique pour une faille non corrigée.

Délai de réponse cible : 7 jours. Si pas de réponse sous 14 jours, un signalement public peut être envisagé.

## Périmètre

Specula est une application desktop locale. Sont particulièrement bienvenus les rapports sur :

- **SSRF** : contournement du guard (`engine/src/fetcher.rs`) permettant d'atteindre des IP privées/loopback via flux, redirections ou DNS rebinding.
- **Mentions Discord** : tout chemin par lequel du contenu de flux pourrait déclencher une mention (`@everyone`, `@here`, `<@&role>`, `<@user>`).
- **Fuite de secrets** : token bot ou URL de webhook apparaissant dans les logs, la config, les exports de diagnostic ou le catalogue.
- **Catalogue** : mécanisme de validation ou de signature qui permettrait d'injecter des flux malveillants.
- **Injection de prompt** : un article qui ferait écrire au modèle un lien, une mention ou un faux contenu sur Discord malgré la consigne système et le nettoyage de sa sortie (`engine/src/ollama.rs`).
- **Identifiants Discord** : un identifiant de salon ou de message qui sortirait de l'API attendue (chemins validés dans `engine/src/discord.rs`).
- **Troncature embed** : cassure des limites Discord (titre 256, description 4096, total 6000) ou des blocs de code.

## Considérations notables

- Le guard SSRF est la pièce la plus sensible : toute modification de `fetcher.rs` doit être revue avec `engine/tests/ssrf_test.rs`.
- Les secrets ne vivent que dans le trousseau OS (`keyring`) ; jamais dans `config.toml`, la base ou les fixtures. En ligne, ils viennent des secrets GitHub Actions ; l'IA utilise le `GITHUB_TOKEN` éphémère du job (permission `models: read`), aucune clé à stocker.
- La sortie du modèle d'IA est traitée comme non fiable, au même titre que le contenu des flux.
- `test_webhook_url` est `skip_serializing` : l'export de diagnostic ne peut pas le fuiter.
