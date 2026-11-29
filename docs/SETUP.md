# Installer Specula, de zéro au premier article

Ce guide te mène de l'installateur Windows à une veille Discord qui tourne,
avec les boutons de feedback actifs. Compte environ 20 minutes la première
fois ; ensuite tout est automatique.

Tu auras besoin de :

- Windows 10/11 (l'app est aussi prévue pour macOS et Linux, la release
  Windows est la plus aboutie pour l'instant)
- un compte Discord et un serveur personnel (le tien, ou un serveur de test)
- 10 minutes sur le portail développeur Discord
- un compte Cloudflare gratuit, seulement si tu veux les boutons de feedback
  (étape 4 — tu peux sauter cette étape et tout le reste marche)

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

Au passage, note la **Public Key** : menu **General Information** de
l'application. Tu en auras besoin à l'étape 4.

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

## 4. Les boutons 👍 / 👎 (optionnel mais recommandé)

Chaque embed Specula porte deux boutons : **Pertinent** et **Non
pertinent**. Le pouce bas ouvre une modale pour écrire pourquoi. Tes retours
seront pris en compte à la prochaine veille : les thèmes que tu rejettes
perdent du score, et tes commentaires guident le filtre de pertinence du
modèle local.

Le problème : Discord exige qu'un clic soit traité en moins de 3 secondes
par un endpoint joignable en permanence. L'app desktop ne peut pas tenir
ce rôle quand elle est fermée, et GitHub Actions non plus. D'où le worker.

### Créer le worker Cloudflare (gratuit)

1. Crée un compte sur `dash.cloudflare.com` (plan gratuit, aucune carte).
2. Menu **Workers & Pages** → **Create** → **Create Worker** → nom
   `specula-interactions` → **Deploy**.
3. Dans l'onglet **Edit code**, supprime le contenu par défaut et colle le
   fichier `worker/specula-interactions.js` du dépôt Specula → **Deploy**.
4. Onglet **Settings → Variables and Secrets → Add**, crée deux secrets :
   - `DISCORD_PUBLIC_KEY` : la Public Key de ton application Discord
   - `BOT_TOKEN` : le token du bot Specula
5. Récupère l'URL du worker, en haut de la page :
   `https://specula-interactions.<ton-compte>.workers.dev`
6. Retourne sur `discord.com/developers/applications` → ton app →
   **General Information** → champ **Interactions Endpoint URL** → colle
   l'URL du worker → **Save**.

Discord envoie alors un PING de vérification au worker. Si le endpoint
passe, c'est bon : les boutons répondent instantanément (« 👍 Noté, merci ! »,
ou la modale pour le pouce bas).

### Ce qui se passe ensuite

Chaque clic dépose un petit message JSON dans un salon
`#specula-feedback` (créé automatiquement au premier clic). À chaque cycle
de veille — dans l'app ou en GitHub Actions — Specula lit cette file,
importer le verdict et le commentaire dans sa base, puis vide le salon.
Le tout sans rien laisser tourner chez toi.

Si tu sautes cette étape : les boutons restent visibles sur les embeds
mais afficheront une erreur au clic. Dans ce cas utilise les réactions
👍/👎 sur le message, ou réponds à l'embed avec ton commentaire — le cycle
les prend aussi en compte.

## 5. La veille 24/7 (optionnel)

L'app a son propre planificateur : tant qu'elle tourne, elle veille. Pour
une veille qui continue quand le PC dort, le dépôt Specula embarque un
workflow GitHub Actions (`.github/workflows/veille.yml`) qui exécute un
cycle toutes les 6 heures avec le même moteur. Il faut pour ça un dépôt
GitHub, deux secrets (`SPECULA_BOT_TOKEN`, `SPECULA_GUILD_ID` ou
`SPECULA_WEBHOOK_URL`), et le fichier `hosted/config.toml` adapté — la
marche à suivre est dans `hosted/README.md`.

## 6. Donner du feedback au quotidien

Trois façons, toutes équivalentes :

- **Boutons** 👍 / 👎 sur l'embed (pouce bas → modale de commentaire)
- **Réactions** 👍 / 👎 directement sur le message
- **Réponse** à l'embed avec un commentaire

Le moteur retient le verdict par article, ajuste le score des thèmes
concernés, et injecte tes commentaires récents dans le prompt du modèle
qui juge la pertinence. Compte un cycle de veille pour voir l'effet.

## Dépannage

| Symptôme | Cause probable | Fix |
|---|---|---|
| `401` à la validation du token | Token invalide ou régénéré | Recopier le token dans Bot → Reset Token |
| Boutons Discord en erreur au clic | Worker pas déployé ou endpoint URL pas sauvegardée | Refaire l'étape 4, vérifier que l'URL est bien en vert dans le portail |
| « interaction failed » sur tous les boutons | `DISCORD_PUBLIC_KEY` ou `BOT_TOKEN` manquant côté worker | Settings → Variables and Secrets du worker |
| `#specula-feedback` jamais créé | Premier clic pas encore fait, ou `BOT_TOKEN` faux | Cliquer une fois sur un bouton, vérifier les secrets |
| Pas de message au premier cycle | Anti-flood volontaire | Attendre le cycle suivant |
| Doublons de salons après une mise à jour | Corrigé dans les versions récentes | Relancer « Créer les salons Specula » : le matching est idempotent |

## Pour aller plus loin

- `docs/BOT_GUIDE.md` : le guide bot Discord dans le détail
- `hosted/README.md` : la veille GitHub Actions pas à pas
- `docs/ARCHITECTURE.md` : comment le moteur est organisé
