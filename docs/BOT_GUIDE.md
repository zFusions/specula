# Guide : créer le bot Discord de Specula

## 1. Créer l'application

1. [Discord Developer Portal](https://discord.com/developers/applications) → **New Application** → nom : `Specula`.
2. Onglet **Bot** → **Reset Token** → copie le token (secret, affiché une seule fois).
3. Sous **Privileged Gateway Intents** : rien à activer — Specula n'utilise que l'API REST, pas la gateway.

## 2. Inviter le bot sur ton serveur

Onglet **OAuth2 → URL Generator** :

- Scopes : `bot`
- Permissions :
  - `View Channels`
  - `Send Messages`
  - `Embed Links`
  - `Read Message History` (lecture des réactions 👍/👎 laissées sous les articles)
  - `Manage Channels` (création idempotente de la catégorie + des salons)
  - `Manage Roles` **non requis** pour les pings
  - `Mention Everyone` — **uniquement** si tu veux les pings de rôle sur articles critiques ; sinon rends le rôle mentionnable dans les paramètres du rôle.

Ouvre l'URL générée et choisis ton serveur de test.

## 3. Dans Specula

1. Écran **Discord** → colle le token → **Valider et enregistrer**.
   - Le token va dans le trousseau OS (Credential Manager sous Windows). S'il est indisponible, il est gardé en mémoire pour la session uniquement — jamais écrit sur disque.
2. Choisis le serveur → **Créer les salons Specula** : une catégorie `Specula` + un salon par thème (idempotent — relançable sans doublon).
3. **Vue d'ensemble → Aperçu (sans envoi)** pour vérifier les embeds avant le premier vrai envoi.

## 4. Comportement au premier cycle

Le premier fetch de chaque flux marque tous les articles comme vus **sans les envoyer** (anti-flood). Le second cycle envoie normalement. Pour désactiver : `engine.send_backfill = true` dans `config.toml` (déconseillé — flood garanti).

## 5. Donner du feedback sur les articles

Sur chaque embed Specula dans Discord :

- **👍** = article pertinent
- **👎** = article non pertinent
- **Répondre** à l'embed avec un commentaire = preciser pourquoi (surtout utile avec 👎)

À chaque cycle de veille, Specula relit les ~50 derniers messages de chaque salon et intègre ces retours : les thèmes moins aimés voient leur score baisser, et les commentaires récents sont donnés au modèle local qui affine son verdict de pertinence. Aucun bouton ni connexion permanente nécessaire — ça marche aussi en veille hébergée (GitHub Actions).

Limites connues : retirer une réaction après coup ne retire pas le feedback déjà enregistré ; seuls les ~50 derniers messages par salon sont scannés à chaque cycle.

## 6. Dépannage

| Symptôme | Cause probable | Fix |
|---|---|---|
| `401 Unauthorized` | Token invalide/réinitialisé | Re-valider le token dans le portail, recoller |
| `403 Missing Permissions` | Permissions bot insuffisantes | Réinviter avec les scopes ci-dessus |
| `429` en boucle | Rate limit Discord | Normal — le client backoff automatiquement (max 4 retries) |
| Pas de message au 1er cycle | Anti-flood | Attendre le cycle suivant |
| Embed vide | Flux sans résumé | Le renderer tronque proprement ; vérifier le flux source |
