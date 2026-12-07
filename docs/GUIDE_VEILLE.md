# Créer ta veille Specula — guide pas à pas

Ce guide est fait pour **quelqu’un qui n’est pas développeur**. Une seule histoire, dans l’ordre : d’abord sur **ton PC**, puis sur **GitHub** pour que ça continue **24h/24** même PC éteint.

**Temps :** environ 25 minutes la première fois. Ensuite, plus rien à faire au quotidien.

---

## En une image (pour ne pas te perdre)

Specula, ce n’est **pas** deux applis différentes. C’est **le même moteur**, à deux endroits :

```text
  ÉTAPE A — Sur TON PC                    ÉTAPE B — Sur GITHUB (gratuit)
  ─────────────────────                   ─────────────────────────────
  Installer Specula                       Tu copies ton profil + tes accès Discord
  Dire ce qui t’intéresse                 GitHub lance Specula à heure fixe
  Brancher ton serveur Discord     →      Les articles arrivent toujours dans Discord
  Vérifier que ça marche                  Même quand ton PC est éteint
```

**Discord** est la destination finale (tes salons). **Le PC** sert à **configurer et tester**. **GitHub** sert à **ne pas dépendre de ton PC** allumé.

Tu n’achètes **aucun** serveur. Tu n’hébergees **rien** chez toi pour le 24/7 : ce sont les machines de GitHub qui tournent le job (gratuit pour un dépôt public).

---

## Ce qu’il te faut avant de commencer

| Besoin | Pourquoi |
|--------|----------|
| **Windows 10/11** | L’installateur Windows (releases du projet). |
| **Un compte Discord** + **un serveur** (le tien ou un serveur test) | C’est là que arrivent les articles. |
| **Un compte GitHub** (gratuit) | Uniquement pour l’étape B (24/7). |

---

# ÉTAPE A — Sur ton PC (configuration)

Tu fais **toute** cette partie dans l’application Specula, sur ton ordinateur.

## A1 — Installer Specula

1. Ouvre la page **Releases** du projet sur GitHub.
2. Télécharge **`Specula_…_x64-setup.exe`** (installateur classique).
3. Installe (options par défaut).
4. Lance **Specula** depuis le menu Démarrer.

## A2 — Remplir ton profil (premier écran)

Au premier lancement, Specula te pose des questions :

- ce qui t’intéresse (cyber, IA, dev…),
- le volume d’articles que tu veux,
- des mots-clés à suivre ou à éviter.

Réponds tranquillement : **c’est ça qui trie la veille pour toi**.  
Tout est enregistré **sur ton PC** (pas envoyé à un cloud Specula).

Tu peux modifier plus tard dans **Profil** dans l’app.

## A3 — Créer un « bot » Discord (10 minutes, une seule fois)

Specula envoie les messages **via un bot** que **tu** crées (gratuit).

1. Va sur [discord.com/developers/applications](https://discord.com/developers/applications).
2. **New Application** → un nom (ex. `Specula`).
3. Menu **Bot** → **Reset Token** → **copie le token** (garde-le secret, comme un mot de passe).
4. Laisse **désactivés** les 3 « Privileged Gateway Intents » (Specula n’en a pas besoin).
5. Menu **OAuth2 → URL Generator** :
   - coche **bot** ;
   - permissions : **View Channels**, **Send Messages**, **Embed Links**, **Manage Channels** ;
   - copie l’URL en bas, ouvre-la dans le navigateur ;
6. Choisis **ton serveur** → **Autoriser**.

Le bot apparaît dans les membres du serveur (souvent « hors ligne » : normal).

**Note l’ID de ton serveur** (pour l’étape B) :

- Discord → **Paramètres utilisateur** → **Avancés** → active **Mode développeur**.
- Clic droit sur le **nom du serveur** → **Copier l’identifiant du serveur**.

## A4 — Connecter Specula à Discord (dans l’app)

1. Onglet **Discord** dans Specula.
2. Colle le **token** → **Valider et enregistrer** (stocké dans le trousseau Windows).
3. Choisis **ton serveur** dans la liste.
4. Clique **Créer les salons Specula**.

L’app crée une catégorie **Specula** et des salons par thème. Tu peux recliquer sans créer de doublons.

## A5 — Tester que tout fonctionne

1. Onglet **Vue d’ensemble**.
2. Clique **Lancer un cycle**.

**Important :** le **premier** cycle envoie souvent **rien** dans Discord (normal : Specula marque les vieux articles comme déjà vus pour ne pas tout spammer d’un coup).

3. Attends la fin du cycle, puis **lance un deuxième cycle** : là tu devrais commencer à voir des messages (s’il y a du nouveau dans les flux).

Si tu vois des messages dans tes salons → **l’étape A est réussie**.

## A6 — Préparer la suite (export pour GitHub)

1. Onglet **Profil**.
2. Clique **Exporter pour GitHub** : tu obtiens un fichier JSON (ex. `watch_preferences.json`).
3. Garde ce fichier : tu le mettras dans ton fork GitHub à l’étape **B2**.

**Option PC seulement :** dans **Réglages**, tu peux activer le **planificateur** pour que Specula relance des cycles tant que le PC est allumé.  
**Si tu fais l’étape B**, désactive ce planificateur ensuite (voir plus bas) pour éviter les doublons.

---

# ÉTAPE B — Veille 24/7 avec GitHub (recommandé)

**Pourquoi ?** L’app sur ton PC s’arrête quand tu éteins l’ordinateur.  
**GitHub Actions** = un robot qui, **à heure fixe**, refait la même chose que « Lancer un cycle », sur les serveurs de GitHub, **gratuitement** (dépôt public).

Tu réutilises **le même bot Discord** et **le même profil** que sur le PC. Tu ne recrées pas Discord depuis zéro.

## B1 — Dupliquer le projet sur ton compte GitHub (« Fork »)

1. Ouvre la page du projet Specula sur GitHub (connecté à ton compte).
2. Clique **Fork** en haut à droite → confirme.

Tu as maintenant **ta copie** du projet (c’est sur **cette** copie que le robot travaillera).

## B2 — Mettre ton profil dans la copie

1. Dans **ton** fork, ouvre le fichier : `hosted/watch_preferences.json`.
2. Remplace son contenu par ce que tu as exporté à l’étape **A6**  
   *(ou édite à la main : mots-clés, volume, etc.)*.
3. **Commit** / enregistre le fichier sur GitHub (bouton **Commit changes** sur le site).

## B3 — Donner à GitHub les clés Discord (secrets)

Dans **ton fork** :

1. **Settings** → **Secrets and variables** → **Actions**.
2. **New repository secret** :
   - Nom : `SPECULA_BOT_TOKEN` → Valeur : le **même token** qu’à l’étape A3.
3. **New repository secret** :
   - Nom : `SPECULA_GUILD_ID` → Valeur : l’**ID du serveur** noté à l’étape A3.

*(Alternative plus simple mais un seul salon : voir [Webhook seul](#mode-alternatif-un-seul-salon-webhook) en bas.)*

## B4 — Lancer le robot une première fois (test)

1. Onglet **Actions** de ton fork.
2. Workflow **specula-watch** (ou `specula-watch`) → **Run workflow** → **Run workflow**.

Attends quelques minutes (barre verte = OK). Regarde **Discord** : même logique que sur PC — le **tout premier** run peut ne rien poster ; le **suivant** commence à envoyer.

## B5 — Automatique après ça

Le projet est réglé pour lancer un cycle **toutes les heures** (minute 17). Tu n’as plus rien à lancer à la main.

Le robot enregistre aussi une petite base (`hosted/specula.db`) dans le repo pour **ne pas renvoyer deux fois le même article**.

## B6 — Dernier réglage sur ton PC (important)

Dans Specula → **Réglages** → **désactive le planificateur** si tu laisses GitHub faire la veille 24/7.

Sinon : PC allumé **et** GitHub en même temps → risque de **voir deux fois** le même article (deux mémoires séparées).

---

## Checklist (coche au fur et à mesure)

**Étape A — PC**

- [ ] Specula installé
- [ ] Profil (questionnaire) terminé
- [ ] Bot Discord créé et invité sur le serveur
- [ ] Token collé dans l’app + salons créés
- [ ] Au moins **2 cycles** lancés ; des messages visibles dans Discord
- [ ] Fichier profil exporté pour GitHub

**Étape B — GitHub 24/7**

- [ ] Fork du projet sur ton compte
- [ ] `hosted/watch_preferences.json` mis à jour
- [ ] Secrets `SPECULA_BOT_TOKEN` et `SPECULA_GUILD_ID` ajoutés
- [ ] Workflow lancé une fois (Actions) et terminé en vert
- [ ] Planificateur **désactivé** dans l’app si GitHub tourne

---

## Mode alternatif : un seul salon (webhook)

Si tu **ne veux pas** plusieurs salons par thème :

1. Dans Discord : un salon → **Paramètres** → **Intégrations** → **Webhooks** → **Nouveau webhook** → copie l’**URL**.
2. Sur GitHub : un seul secret `SPECULA_WEBHOOK_URL` = cette URL.  
   *(Pas besoin de `SPECULA_BOT_TOKEN` ni `SPECULA_GUILD_ID` pour ce mode.)*

Tous les digests partent dans **ce salon unique**.

---

## Problèmes fréquents

| Tu vois… | En général… | Tu fais… |
|----------|-------------|----------|
| Rien au **premier** cycle | Normal (anti-spam) | Relance un **2e** cycle (PC ou Actions) |
| Erreur **401** sur le token | Token invalide ou régénéré | Recopie le token depuis le portail Discord → révalide dans l’app |
| **Deux fois** le même article | PC planificateur **et** GitHub actifs | Désactive le planificateur PC ; garde **une** source 24/7 |
| GitHub en **rouge** dans Actions | Secret manquant ou token faux | Vérifie les noms exacts des secrets et le token |

---

## Aller plus loin (optionnel)

| Sujet | Fichier |
|--------|---------|
| Détail bot Discord | `docs/BOT_GUIDE.md` |
| Détail technique GitHub | `hosted/README.md` |
| Développeurs / architecture | `docs/ARCHITECTURE.md` |

**IA plus jolie sur le PC :** installe [Ollama](https://ollama.com), `ollama pull qwen3:0.6b`, active dans **Réglages**. Ce n’est **pas obligatoire** pour faire marcher la veille.