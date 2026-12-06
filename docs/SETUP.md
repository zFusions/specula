# Installer Specula, de zéro au premier article

Ce guide te mène de l'installateur Windows à une veille Discord qui tourne
toute seule. Compte environ 15 minutes la première fois ; ensuite tout est
automatique.

Tu auras besoin de :

- Windows 10/11 (l'app est aussi prévue pour macOS et Linux, la release
  Windows est la plus aboutie pour l'instant)
- un compte Discord et un serveur personnel (le tien, ou un serveur de test)
- 10 minutes sur le portail développeur Discord

## 1. Installer l'application

1. Va sur la page des releases du projet et télécharge
   `Specula_X.Y.Z_x64-setup.exe` (le NSIS, pas le `.msi`).
2. Lance l'installateur, garde les options par défaut.
3. Ouvre Specula depuis le menu Démarrer ou le bureau.

Au premier lancement, l'app te pose ses questions de profil : tes thèmes,
ce qui t'intéresse, ce que tu veux éviter. Réponds honnêtement, c'est ce
qui règle la qualité de la veille. Tes réponses sont enregistrées dans la
base locale (`%APPDATA%\Specula\specula.db`) : à la prochaine ouverture,
l'app ne te les redemande pas.

## 2. Créer le bot Discord

Specula parle à Discord avec un bot que tu crées toi-même. C'est gratuit et
ça prend 10 minutes.

1. Va sur `discord.com/developers/applications` → **New Application** →
   donne-lui un nom (peu importe, "Specula" par exemple).
2. Dans le menu de gauche, ouvre **Bot** → **Reset Token** → copie le token
   affiché. Garde-le précieusement : c'est la clé du bot, ne le partage pas.
   Si tu le perds, tu le régénères depuis la même page.
3. Tu n'as besoin d'**aucun** « Privileged Gateway Intent ». Specula
   n'utilise que l'API REST : laisse les trois interrupteurs désactivés.
4. Ouvre **OAuth2 → URL Generator** :
   - coche le scope `bot`
   - dans les permissions du bot, coche `View Channels`, `Send Messages`,
     `Embed Links`, `Manage Channels`, et `Mention Everyone` si tu veux les
     pings sur articles critiques
   - copie l'URL générée en bas, colle-la dans ton navigateur
5. Choisis ton serveur dans la liste → **Autoriser**. Le bot apparaît dans
   le membre du serveur, hors ligne, c'est normal : il ne se connecte pas
   en WebSocket, il agit par API.

## 3. Brancher Specula à ton serveur

1. Dans l'app, ouvre l'écran **Discord**.
2. Colle le token du bot → **Valider et enregistrer**. Le token part dans
   le trousseau Windows (Credential Manager), jamais dans un fichier.
3. Choisis ton serveur dans la liste → **Créer les salons Specula**. L'app
   crée une catégorie `Specula` et un salon par thème, plus un salon
   `tops-de-la-semaine`. L'opération est idempotente : tu peux la relancer
   sans créer de doublons.
4. Retourne à l'écran principal → **Lancer un cycle** pour un test
   immédiat. Le premier cycle n'envoie rien (anti-flood : il marque les
   articles comme vus) ; le second envoie les vrais digests.

Tu peux ensuite activer le planificateur dans les réglages : un cycle
toutes les heures par défaut, et l'app tourne en tray.

## 4. La veille 24/7 (recommandé)

L'app desktop a son propre planificateur, mais elle s'arrête quand tu éteins
le PC. Pour une veille qui tourne **24h/24, 7j/7, gratuitement**, on utilise
**GitHub Actions** : c'est le service d'automatisation de GitHub qui exécute
des scripts sur leurs serveurs. Toi tu ne paies rien, ton PC peut être éteint,
et Specula continue de livrer dans Discord.

### Comment ça marche (simple)

1. **Tu forks le dépôt Specula** sur GitHub (le bouton "Fork" en haut de la page)
2. **Tu configures 2 secrets** dans ton fork :
   - `SPECULA_BOT_TOKEN` : le token du bot Discord (étape 2)
   - `SPECULA_GUILD_ID` : l'ID de ton serveur Discord (clic droit sur le nom du serveur → Copier l'identifiant)
3. **GitHub Actions s'occupe du reste** : toutes les heures, il exécute un
   cycle de veille — fetch les flux, score, filtre, envoie les digests dans
   tes salons Discord, et sauvegarde l'état (base SQLite) dans le dépôt.

C'est tout. Tu n'as pas besoin de serveur, de compte cloud, ou de payer quoi
que ce soit. GitHub Actions est gratuit pour les dépôts publics, et même pour
les dépôts privés tu as 2000 minutes/mois gratuites (largement suffisant pour
Specula qui tourne ~2 min par cycle).

### Ce que tu reçois

- **Tous les jours à 13h** : le digest `#tops-du-jour` avec les articles des
  dernières 24h
- **Tous les lundis à 13h** : le digest `#tops-de-la-semaine` avec le top de
  la semaine
- **En continu** : les articles instantanés dans les salons à thème
  (`#cybersécurité`, `#intelligence-artificielle`, etc.)

### Personnaliser ta veille

Le fichier `hosted/watch_preferences.json` dans ton fork contient ton profil :
- `focus_types` : ce qui t'intéresse (incidents, releases, recherche, guides, industry)
- `keywords` : mots-clés positifs
- `excluded_keywords` : mots-clés à éviter
- `volume` : "essential" (moins d'articles), "balanced" (défaut), "complete" (tout)

Modifie ce fichier dans ton fork pour adapter la veille à tes besoins. Les
changements sont pris en compte au prochain cycle.

### Alternative : webhook simple

Si tu ne veux pas créer de salons par thème, tu peux utiliser un simple
webhook Discord : crée un webhook dans un salon, copie son URL, et mets-la
dans le secret `SPECULA_WEBHOOK_URL` au lieu de `SPECULA_BOT_TOKEN` +
`SPECULA_GUILD_ID`. Specula enverra tous les digests dans ce salon unique.

### Pour aller plus loin

- `hosted/README.md` : la marche à suivre GitHub Actions pas à pas
- `docs/BOT_GUIDE.md` : le guide bot Discord dans le détail
- `docs/ARCHITECTURE.md` : comment le moteur est organisé

## 5. Donner du feedback au quotidien (optionnel)

Le tri est automatique : le score et le juge de pertinence du modèle local
écartent déjà les articles hors sujet. Si tu veux quand même orienter la
veille, deux façons suffisent :

- **Réactions** 👍 / 👎 directement sur le message d'un article
- **Réponse** à l'embed avec un commentaire

Le moteur retient le verdict par article, ajuste le score des thèmes
concernés, et injecte tes commentaires récents dans le prompt du modèle
qui juge la pertinence. Compte un cycle de veille pour voir l'effet.

## Dépannage

| Symptôme | Cause probable | Fix |
|---|---|---|
| `401` à la validation du token | Token invalide ou régénéré | Recopier le token dans Bot → Reset Token |
| `401` sur les salons | Token changé après enregistrement | Recoller le token et revalider dans l'écran Discord |
| Pas de message au premier cycle | Anti-flood volontaire | Attendre le cycle suivant |
| Doublons de salons après une mise à jour | Corrigé dans les versions récentes | Relancer « Créer les salons Specula » : le matching est idempotent |
| Deux fois le même article | App desktop et veille GitHub tournent en parallèle | N'utiliser qu'une veille à la fois (chacune a sa propre base) |

## Pour aller plus loin

- `docs/BOT_GUIDE.md` : le guide bot Discord dans le détail
- `hosted/README.md` : la veille GitHub Actions pas à pas
- `docs/ARCHITECTURE.md` : comment le moteur est organisé
