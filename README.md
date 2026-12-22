<p align="center">
  <img src="public/assets/brand/logo-blue.png" alt="Specula" width="96">
</p>

<h1 align="center">Specula</h1>

<p align="center">
  Ta veille tech dans Discord : cybersécurité, IA, dev.<br>
  Specula lit des dizaines de sources, garde ce qui compte et t'envoie un résumé clair dans le bon salon.
</p>

<p align="center">
  <a href="https://github.com/zFusions/specula/releases/latest">Télécharger</a> ·
  <a href="#installation-en-ligne-avec-github-recommandé">Installer en 10 minutes</a> ·
  <a href="#questions-fréquentes">FAQ</a>
</p>

---

## Ce que ça fait

Plusieurs fois par jour, Specula :

1. Lit une soixantaine de sources choisies à la main (BleepingComputer, CERT-FR, The Hacker News, OpenAI, Google DeepMind, The Verge, Hacker News…) ;
2. Jette ce qui ne te concerne pas : hors sujet, sponsorisé, trop vieux ;
3. Regroupe les articles qui parlent du même sujet (même CVE, même produit, même entreprise) et n'en garde qu'un, le plus fiable. Une annonce reprise par cinq médias arrive une seule fois, avec la mention « Aussi couvert par ». Si un autre média en parle plus tard, le message déjà posté est complété au lieu d'en envoyer un nouveau ;
4. Ecrit un résumé court en français et une section **Pourquoi c'est grave ?**, appuyée sur des faits vérifiés quand l'article cite une CVE : score CVSS, présence dans le catalogue des failles exploitées de la CISA (KEV), probabilité d'exploitation (EPSS) ;
5. Poste le tout dans ton serveur Discord, un salon par thème.

Le lundi, le salon **tops-de-la-semaine** reçoit les articles les plus importants de la semaine, uniquement sur les thèmes que tu suis.

Pas de compte à créer, pas d'abonnement, pas de serveur à louer. Tes réglages restent chez toi (sur ton PC ou dans ton dépôt GitHub).

## Deux façons de l'utiliser

| | En ligne avec GitHub | Application Windows |
|---|---|---|
| Installation | Rien à installer | Un installateur `.exe` |
| Tourne quand ton PC est éteint | Oui, 24 h/24 | Non |
| Réglages | Un petit fichier texte | Écrans avec questionnaire |
| Prix | Gratuit | Gratuit |

**Tu ne sais pas quoi choisir ? Prends GitHub.** L'application est pratique pour régler ton profil et voir un aperçu des messages, mais elle n'est pas obligatoire.

---

## Installation en ligne avec GitHub (recommandé)

Compte 10 minutes. Il te faut un compte Discord avec un serveur où tu es administrateur, et un compte GitHub gratuit.

### 1. Crée le bot Discord

1. Va sur [discord.com/developers/applications](https://discord.com/developers/applications) et clique **New Application**. Nomme-la `Specula`.
2. Menu **Bot**, puis **Reset Token**. Copie le token et garde-le de côté : c'est un mot de passe, ne le partage jamais.
3. Menu **OAuth2**, puis **URL Generator** :
   - coche `bot` ;
   - dans les permissions, coche **View Channels**, **Send Messages**, **Embed Links**, **Read Message History** et **Manage Channels** ;
   - ouvre l'URL générée en bas de page et choisis ton serveur.
4. Récupère l'identifiant de ton serveur : dans Discord, **Paramètres utilisateur > Avancés > Mode développeur**, puis clic droit sur le nom du serveur > **Copier l'identifiant du serveur**.

### 2. Copie Specula sur ton compte GitHub

Sur la page du projet, clique **Fork** (en haut à droite), puis **Create fork**.

### 3. Donne les accès Discord à GitHub

Dans ton fork : **Settings > Secrets and variables > Actions > New repository secret**. Crée ces deux secrets :

| Nom | Valeur |
|---|---|
| `SPECULA_BOT_TOKEN` | le token du bot (étape 1.2) |
| `SPECULA_GUILD_ID` | l'identifiant du serveur (étape 1.4) |

Pour les résumés en français et la section « Pourquoi c'est grave ? », ajoute aussi **une** clé d'IA :

| Nom | Où la créer | Coût |
|---|---|---|
| `GEMINI_API_KEY` | [aistudio.google.com](https://aistudio.google.com) > Get API key | gratuit (Google peut utiliser les textes envoyés, ici des articles publics) |
| `MISTRAL_API_KEY` | [console.mistral.ai](https://console.mistral.ai/api-keys) > New key, puis des crédits prépayés | moins de 1 $ par mois |

Sans clé, les résumés restent dans la langue de la source, et la page du passage (onglet Actions) affiche un avertissement.

GitHub chiffre les secrets. Personne ne peut les relire, même pas toi.

### 4. Choisis tes sujets

Ouvre `hosted/watch_preferences.json` dans ton fork, clique sur le crayon pour le modifier, puis **Commit changes**. Le détail de chaque champ est dans [Régler sa veille](#régler-sa-veille).

### 5. Allume la veille

1. Onglet **Actions** de ton fork. GitHub coupe les tâches automatiques sur un fork : clique **I understand my workflows, go ahead and enable them**.
2. Choisis **specula-watch** dans la liste, puis **Run workflow**.

Le premier passage prend environ 10 minutes (GitHub compile Specula). Il crée la catégorie **Specula** et les salons dans ton serveur, mais **n'envoie aucun article** : il note tout ce qui existe déjà pour ne pas te noyer sous des centaines de messages. Les articles arrivent à partir du passage suivant. GitHub en saute beaucoup : compte de une à quelques heures. Ensuite, tout est automatique.

> **Un seul salon te suffit ?** Saute l'étape 1. Dans ton salon Discord : **Modifier le salon > Intégrations > Webhooks > Nouveau webhook**, copie l'URL, et crée un seul secret `SPECULA_WEBHOOK_URL` avec cette URL. Tous les articles arriveront dans ce salon.

---

## Installation avec l'application Windows

1. Télécharge `Specula_x.y.z_x64-setup.exe` depuis la [dernière version](https://github.com/zFusions/specula/releases/latest) et installe-le.
2. Au premier lancement, réponds au questionnaire : c'est lui qui règle le tri.
3. Onglet **Discord** : colle le token du bot (voir l'étape 1 plus haut), choisis ton serveur, puis clique **Créer les salons Specula**. Le token est rangé dans le gestionnaire d'identifiants de Windows, jamais dans un fichier.
4. Onglet **Vue d'ensemble** : **Lancer un cycle**. Le premier cycle n'envoie rien (même raison que plus haut), le deuxième commence à poster.

Pour passer ensuite en 24 h/24 : onglet **Profil > Exporter pour GitHub**, colle le fichier obtenu dans `hosted/watch_preferences.json` de ton fork, puis suis l'installation GitHub. Pense alors à couper le planificateur dans **Réglages** : si le PC et GitHub tournent tous les deux, chacun a sa propre mémoire et tu recevras certains articles deux fois.

---

## Régler sa veille

Tout se passe dans `hosted/watch_preferences.json` :

```json
{
  "active_theme_ids": ["cybersecurity", "ai"],
  "focus_types": ["incidents", "releases", "research"],
  "keywords": ["ransomware", "zero-day", "nouveau modèle", "OpenAI"],
  "excluded_keywords": ["sponsored", "webinar"],
  "volume": "balanced",
  "notes": "Ce qui m'intéresse, en une phrase."
}
```

| Champ | À quoi ça sert | Valeurs possibles |
|---|---|---|
| `active_theme_ids` | Les thèmes que tu suis. Un salon par thème. | `cybersecurity`, `ai`, `development`, `open_source` |
| `focus_types` | Le genre d'articles à faire remonter. | `incidents`, `releases`, `research`, `guides`, `industry` |
| `keywords` | Mots ou expressions qui font monter un article. Mets des termes courts. | 20 au maximum |
| `excluded_keywords` | Mots qui font baisser un article. | 20 au maximum |
| `volume` | La quantité de messages. | `essential` (peu, que l'important), `balanced`, `complete` (plus large) |
| `notes` | Une phrase libre qui aide l'IA à juger ce qui t'intéresse. | texte |

Un mot-clé est cherché tel quel : `ransomware` fonctionne, une phrase entière comme `les grosses annonces IA` ne trouvera presque jamais rien.

**Réagir aux messages aide aussi.** Mets 👍 ou 👎 sous un article (et réponds au message pour dire pourquoi). À chaque passage, Specula relit ces réactions et ajuste le tri.

## Comment Specula choisit les articles

Chaque article reçoit une note de pertinence, calculée à partir de trois choses : la fiabilité de la source, la fraîcheur et les mots-clés du thème. Pour passer, il doit :

- parler vraiment du thème : un mot-clé dans le titre, ou au moins deux dans le résumé. Un billet sur une base de données qui cite GPT une fois ne passe pas ;
- dépasser la note minimale du salon ;
- avoir moins de 48 heures ;
- ne pas être un sujet déjà envoyé dans les 7 derniers jours, même sous un autre titre ou par un autre média.

Le niveau de risque suit l'événement, pas le média : 🔴 critique pour une faille déjà exploitée (catalogue CISA KEV) ou un zero-day, 🟠 élevé pour une faille notée CVSS 9 ou plus, une faille que des attaquants utilisent, une fuite d'au moins un million de personnes ou de pièces d'identité, 🟢 modéré sinon. Les podcasts, webinaires et newsletters sont écartés : les mêmes sujets arrivent par les médias d'actualité.

Ensuite, l'IA relit l'article, écrit le résumé en français, garde le titre d'origine (ou le reformule s'il est flou) et écarte ce qu'elle juge hors sujet. En ligne, c'est Gemini ou Mistral selon la clé que tu as ajoutée ; sur le PC, c'est Ollama si tu l'as installé. Sans IA, Specula reprend les phrases complètes de l'extrait de la source, et déduit le « Pourquoi c'est grave ? » des faits écrits dans l'article (nombre de victimes, type de données, faille déjà exploitée). Un article sans extrait ou sans image n'est pas envoyé, sauf alerte critique.

Exemple de pied de message : `BleepingComputer • 🔴 Risque critique · Pertinence 82 % • 15/12/2026 21:53`.

La liste des sources est dans [`catalog-seed/`](catalog-seed). Tu peux en ajouter dans ton fork en copiant le format d'un bloc existant.

---

## Questions fréquentes

**Je n'ai rien reçu après le premier passage.**
C'est voulu : le premier passage note les articles existants sans les envoyer. Attends le suivant.

**Le workflow est rouge dans l'onglet Actions.**
Ouvre-le et lis la dernière étape en erreur. Le plus souvent, un secret est mal nommé (les noms doivent être exactement `SPECULA_BOT_TOKEN` et `SPECULA_GUILD_ID`) ou le token a été régénéré entre-temps.

**Discord répond 403 (Missing Permissions).**
Le bot n'a pas toutes les permissions. Réinvite-le avec l'URL de l'étape 1.3.

**Je reçois trop de messages, ou pas assez.**
Change `volume`, et ajoute des mots dans `excluded_keywords` pour ce qui t'agace.

**J'ai supprimé un salon et il revient.**
Specula recrée les salons des thèmes que tu suis. Pour ne plus voir un thème, retire-le de `active_theme_ids`, puis supprime le salon. Le salon `tops-du-jour` des anciennes versions n'est plus utilisé : tu peux le supprimer.

**Ça coûte quelque chose ?**
Non. Sur un dépôt public, GitHub Actions est gratuit et illimité. Sur un dépôt privé, un passage prend 2 à 3 minutes : les passages dépassent le quota gratuit de 2 000 minutes par mois. Dans ce cas, espace-les en changeant la ligne `cron` de `.github/workflows/veille.yml` (par exemple `17 */2 * * *` pour toutes les deux heures).

**Où sont mes données ?**
En ligne, la mémoire de Specula (articles vus, messages envoyés) est gardée dans le cache de GitHub Actions de ton dépôt, pas dans le code. Si ce cache disparaît (7 jours sans passage), Specula repart de zéro et refait un passage silencieux. Avec l'application, tout reste dans `%APPDATA%\Specula`.

---

## Pour les développeurs

Prérequis : Rust stable, Node 20+, WebView2 (Windows).

```bash
npm install
npm run app                # application de bureau (Tauri + Vite)
cargo test --workspace     # tests du moteur
```

Lancer un cycle à blanc, sans rien envoyer :

```bash
cargo run -p specula-cli -- run-cycle --config hosted/config.toml --db /tmp/specula.db \
  --catalog-dir catalog-seed --prefs hosted/watch_preferences.json --dry-run
```

| Dossier | Contenu |
|---|---|
| `engine/` | Le moteur en Rust : lecture des flux, tri, regroupement, résumé, envoi Discord |
| `cli/` | La ligne de commande utilisée par GitHub Actions |
| `src-tauri/`, `src/` | L'application de bureau (Tauri 2, React, TypeScript) |
| `catalog-seed/` | Les sources et les thèmes |
| `hosted/` | Les réglages de la veille en ligne |
| `docs/` | [Architecture](docs/ARCHITECTURE.md), [catalogue](docs/CATALOG.md), [bot Discord en détail](docs/BOT_GUIDE.md) |

Sécurité : le contenu des flux n'est jamais interprété (HTML retiré, aucune mention possible), les requêtes vers les adresses privées sont bloquées, et le texte des articles est traité comme une donnée par l'IA (jamais comme une instruction) puis nettoyé avant d'arriver sur Discord. Pour signaler une faille : [SECURITY.md](SECURITY.md).

## Licence

MIT, voir [LICENSE](LICENSE).
