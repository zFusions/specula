# Veille Specula hébergée sur GitHub Actions

Ta veille tourne 24/7 sur l'infrastructure GitHub — gratuite, sans serveur,
sans carte bancaire. Chaque cycle fetch les flux, score les articles,
déduplique et poste le digest sur ton Discord.

## Setup (5 minutes)

1. **Fork ce repo** sur ton compte GitHub.
2. **Règle ton profil** : édite `hosted/watch_preferences.json` —
   `keywords` (sujets à suivre), `excluded_keywords` (sujets à éviter),
   `volume` (`essential` / `balanced` / `complete`), `focus_types`
   (`incidents`, `releases`, `research`, `guides`, `industry`), `notes`.
   Tu peux aussi exporter ces valeurs depuis l'app de bureau.
3. **Choisis le mode de livraison** (les deux sont gratuits) :

   ### Mode A — Bot Discord (recommandé : serveur complet)

   Le bot crée tout seul une catégorie **Specula** dans ton serveur avec
   un salon par thème (Cybersécurité, IA, Dev…) **plus un salon
   `tops-de-la-semaine`** qui reçoit chaque semaine les meilleurs articles
   tous thèmes confondus.

   a. Crée une application sur https://discord.com/developers/applications
      → onglet **Bot** → Reset Token → copie le token.
   b. Onglet **OAuth2 → URL Generator** : scope `bot`, permissions
      `Send Messages` + `Embed Links` + `Manage Channels` → invite le bot
      sur ton serveur.
   c. Copie l'ID du serveur (clic droit sur le nom → Copier l'identifiant,
      mode développeur requis).
   d. Secrets GitHub : `SPECULA_BOT_TOKEN` = token, `SPECULA_GUILD_ID` = ID.

   ### Mode B — Webhook simple (un seul salon)

   a. Dans ton salon → Paramètres → Intégrations → Webhooks →
      « Nouveau webhook » → copie l'URL.
   b. Secret GitHub : `SPECULA_WEBHOOK_URL` = l'URL du webhook.

4. **Ajoute tes flux** (optionnel) : dépose des fichiers YAML dans
   `catalog-seed/` au même format que les fichiers existants, ou laisse le
   catalogue par défaut.
5. **Lance** : Actions → « specula-watch » → Run workflow. Ensuite le cron
   `17 */6 * * *` exécute un cycle toutes les 6 heures automatiquement.
   En mode bot, `--provision` tourne à chaque cycle : il est idempotent,
   il ne recrée jamais un salon existant.

## Ce qui se passe à chaque cycle

- `import-catalog` recharge les flux du catalogue dans la base
- `run-cycle` fetch tous les flux, score via tes mots-clés, déduplique
  (SQLite persistée entre les runs via commit auto), poste le digest
  sur ton webhook Discord
- `specula.db` est commité à la fin du job — c'est elle qui évite les
  doublons entre deux cycles
- **Le tout premier cycle ne rien envoie** : il marque tous les articles
  existants comme vus (baseline). Les digests commencent au cycle suivant.

## Coût et limites

- Repo **public** : Actions illimité, totalement gratuit.
- Repo **privé** : ~2000 minutes/mois offerts — un cycle dure ~2 min,
  donc ~240 min/mois pour du 6h, largement dans la limite.
- Un job GitHub Actions est plafonné à 6 h ; un cycle prend ~2 min.

## Personnalisation avancée

- **Fréquence** : change le `cron` dans `.github/workflows/veille.yml`
  (`17 */6 * * *` = toutes les 6h ; `0 8 * * *` = chaque matin à 8h).
- **Langue** : `language` dans `hosted/config.toml` (`fr`, `en`…).
- ** Âge max des articles** : `max_article_age_hours`.
- **Digest quotidien** plutôt que par cycle : les `digest_hour` des
  channels sont gérés côté app ; en mode webhook tout part en flux.
