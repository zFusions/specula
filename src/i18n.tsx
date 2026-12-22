import { createContext, useContext, type ReactNode } from "react";

/** Interface en français uniquement (pas de sélecteur de langue UI). */
export type Lang = "fr";

const dict = {
  fr: {
    appName: "Specula",
    tagline: "Votre veille, votre Discord",
    navigation: "Navigation",
    nav: {
      overview: "Vue d'ensemble",
      themes: "Thèmes",
      discord: "Discord et salons",
      history: "Historique",
      profile: "Profil",
      settings: "Réglages",
      feeds: "Flux",
      overviewShort: "Vue",
      themesShort: "Thèmes",
      discordShort: "Discord",
      channelsShort: "Salons",
      historyShort: "Histo",
      profileShort: "Profil",
      settingsShort: "Régl",
      feedsShort: "Flux",
    },
    overview: {
      title: "Vue d'ensemble",
      runCycle: "Lancer un cycle",
      dryRun: "Aperçu (sans envoi)",
      cycleRunning: "Cycle en cours…",
      lastCycle: "Dernier cycle",
      never: "jamais",
      scheduler: "Planificateur",
      feedsOk: "flux OK",
      articlesSeen: "articles vus",
      sent: "envoyés",
      failed: "échecs",
      report: "Rapport du cycle",
      health: "État du système",
      recent: "Dernières publications",
      noRecent: "Aucun envoi récent.",
      emptyReport:
        "Lance un cycle : envois, échecs et doublons s’affichent ici.",
      badgeFetched: "flux lus",
      badgeNotModified: "inchangés (304)",
      badgeSent: "envoyés",
      badgePreview: "en aperçu",
      previewDone: "Aperçu : {n} articles analysés, {p} messages prêts (rien n'a été envoyé)",
      cycleDone: "Cycle terminé - {sent} envoi(s)",
      cycleDoneFailures: "Cycle terminé - {sent} envoi(s), {fail} flux en échec",
      schedulerError: "Impossible de modifier le planificateur",
    },
    status: {
      sent: "envoyé",
      failed: "échec",
      pending: "en attente",
    },
    importance: {
      critical: "critique",
      high: "haute",
      medium: "moyenne",
      normal: "normale",
      low: "faible",
    },
    feedsFilter: {
      all: "Tous",
      errors: "Erreurs",
      disabled: "Désactivés",
    },
    common: {
      save: "Enregistrer",
      cancel: "Annuler",
      delete: "Supprimer",
      edit: "Modifier",
      add: "Ajouter",
      enabled: "Activé",
      disabled: "Désactivé",
      loading: "Chargement…",
      error: "Erreur",
      none: "aucun",
      yes: "oui",
      no: "non",
      openLinkError: "Impossible d'ouvrir le lien",
    },
    onboarding: {
      title: "Bienvenue sur Specula",
      step1:
        "Specula lit les flux RSS de vos thèmes et poste le meilleur dans Discord, sur ce PC, sans cloud.",
      step2: "Choisissez vos thèmes pour commencer.",
      step3: "Connectez votre bot Discord pour créer les salons automatiquement.",
      start: "Commencer",
      skip: "Passer pour l'instant",
      loadError: "Impossible de charger ton profil existant.",
      saveError: "Enregistrement impossible, réessaie.",
      close: "Fermer",
      introNote: "Profil local",
      introTitle: "Construis ta veille en quelques minutes",
      introBody:
        "Réponds à des questions courtes : Specula priorisera les articles qui comptent pour toi et affinera les messages Discord. Tout reste sur ce PC.",
      editing: "Tu pourras tout modifier ensuite dans Profil.",
      beginProfile: "Commencer mon profil",
      testFill: "Remplir (dev) et tester l’IA",
      topicListLabel: "Exemples de sujets couverts",
      topicGroups: [
        {
          title: "Cybersécurité",
          examples: "CVE, ransomware, recherche menaces, vie privée",
        },
        {
          title: "IA et logiciel",
          examples: "Agents, benchmarks, frameworks, open source",
        },
        {
          title: "Systèmes",
          examples: "Cloud, matériel, web platform, pannes infra",
        },
      ],
      progress: "Question",
      progressOf: "sur",
      categories: {
        cybersecurity: "Cybersécurité",
        software: "Logiciel",
        ai: "Intelligence artificielle",
        systems: "Systèmes et infra",
      },
      questions: [
        "Les alertes CVE et failles critiques activement exploitées",
        "Les mises à jour de plateformes cloud, OS et infra",
        "Les agents IA, frameworks d’agents et tool use",
        "Les nouvelles versions de langages et runtimes",
        "La vie privée, fuites de données et surveillance",
        "Les sorties majeures de projets open source",
        "Semi-conducteurs, GPU et architecture matérielle",
        "Ransomware, cyberattaques et incidents majeurs",
        "Mises à jour de frameworks et bibliothèques",
        "Benchmarks, latence et performances de modèles",
        "Moteurs navigateur, standards web et bases de données",
        "Recherche IA, papers et avancées académiques",
        "Architecture logicielle, fiabilité et qualité",
        "Lancements produits et rachats dans la tech",
        "Recherche sécurité, exploits et threat intel",
        "Pannes cloud, réseau et incidents d’infrastructure",
      ],
      questionHint: "0 = pas pour moi · 3 = j’adore",
      levels: ["Pas pour moi", "Peu", "Oui", "J’adore"],
      back: "Retour",
      continue: "Continuer",
      complete: "Étape suivante",
      profileProgress: "Profil",
      profileStepOne: "Priorités",
      profileStepTwo: "Mots-clés",
      focusTitle: "Quel type d’articles veux-tu en priorité ?",
      focusHint: "Choisis jusqu’à trois axes (optionnel).",
      focusOptions: [
        { id: "incidents", title: "Incidents", detail: "Failles, attaques, urgences" },
        { id: "releases", title: "Sorties", detail: "Versions, lancements, changelog" },
        { id: "research", title: "Recherche", detail: "Analyses, papers, deep dives" },
        { id: "guides", title: "Guides", detail: "Tutos, bonnes pratiques" },
        { id: "industry", title: "Secteur", detail: "Marché, entreprises, stratégie" },
      ],
      volumeTitle: "Volume de veille",
      volumeOptions: [
        { id: "essential", title: "L’essentiel", detail: "Moins d’articles, seuil plus strict" },
        { id: "balanced", title: "Équilibré", detail: "Recommandé" },
        { id: "complete", title: "Complet", detail: "Plus large, plus de bruit possible" },
      ],
      keywordsTitle: "Affine avec tes mots",
      keywordsHint: "Optionnel : ça affine le tri des articles.",
      keywordsLabel: "Mots-clés à suivre",
      keywordsPlaceholder: "kubernetes, agent IA, CVE, benchmark…",
      excludedLabel: "Mots-clés à éviter",
      excludedPlaceholder: "crypto, gaming, marketing…",
      notesLabel: "Contexte libre",
      notesPlaceholder: "Ce que tu aimes, ce que tu refuses, ton métier…",
      keywordsPrivacy: "Rien ne quitte ce PC. Évite les données personnelles.",
      finishProfile: "Enregistrer le profil",
      personalizingTitle: "Specula adapte ta veille",
      personalizingStages: [
        "Import du catalogue",
        "Lecture de tes réponses",
        "Préparation des signaux",
        "Enregistrement local",
      ],
      readyTitle: "Profil enregistré",
      readyBody: "Tu peux connecter Discord ou lancer un cycle depuis la vue d’ensemble.",
      enterApp: "Ouvrir Specula",
    },
    profile: {
      title: "Mon profil de veille",
      subtitle: "Intérêts, mots-clés et documents générés localement.",
      redo: "Refaire le questionnaire",
      history: "Historique des modifications",
      historyHint: "Les trois dernières versions enregistrées sur ce PC.",
      emptyHistory: "Pas encore de révision enregistrée.",
      restore: "Restaurer",
    },
    themes: {
      title: "Thèmes",
      subtitle: "Rubriques de veille (cyber, IA, dev…). Chaque thème alimente un salon Discord.",
      help:
        "Un thème, ce n’est pas une source web : c’est le filtre et la destination. Les articles viennent des flux RSS listés dans Flux ; Specula les classe par thème, puis publie dans le salon lié.",
      feedsCount: "flux RSS",
      noThemes: "Aucun thème - importez le catalogue.",
      keepOne: "Garde au moins un thème",
      watchLabel: "Salon Discord + veille sur ce thème",
      importDone: "Catalogue importé",
      importCatalog: "Importer le catalogue",
    },
    feeds: {
      title: "Flux",
      subtitle:
        "Sources RSS (blogs, bulletins, médias). Chaque flux est rattaché à un ou plusieurs thèmes.",
      help:
        "Tu ne configures presque rien ici : tu actives ou coupes une source. Le thème indique où l’article peut être publié sur Discord.",
      sourceColumn: "Source",
      themesColumn: "Thème(s)",
      status: "Statut",
      lastFetch: "Dernière lecture",
      error: "Erreur",
      trust: "Confiance",
    },
    discord: {
      title: "Discord et salons",
      subtitle:
        "Bot, serveur, puis salons de publication. Le token reste dans le trousseau Windows, pas sur disque.",
      tokenLabel: "Token du bot",
      tokenPlaceholder: "Coller le token du bot…",
      validate: "Valider et enregistrer",
      clear: "Oublier le token",
      connectedAs: "Connecté en tant que",
      sessionOnly: "stocké pour la session uniquement (trousseau OS indisponible)",
      persisted: "stocké dans le trousseau OS",
      guild: "Serveur",
      selectGuild: "Choisir un serveur",
      provision: "Créer les salons Specula",
      provisioned: "Salons créés",
      roles: "Rôles (pour les pings)",
      noToken: "Ajoutez d'abord un token de bot.",
      envToken:
        "Token fourni par la variable d'environnement SPECULA_DISCORD_TOKEN : il ne peut être ni remplacé ni effacé depuis l'application.",
      cleared: "Token oublié",
      guildSaveError: "Serveur choisi, mais impossible de le mémoriser",
      textChannelsCount: "{c} salons texte · {r} rôles",
    },
    channels: {
      title: "Salons",
      subtitle: "Un salon = un flux de publications pour un thème.",
      new: "Nouveau salon",
      name: "Nom",
      theme: "Thème",
      mode: "Mode",
      template: "Template",
      minScore: "Score min",
      maxPerCycle: "Max/cycle",
      maxAge: "Âge max (h)",
      digestHour: "Heure d'envoi du récap (0-23, heure UTC)",
      pingRole: "Rôle ping (critique)",
      modeRealtime: "Temps réel",
      modeDaily: "Récap du jour",
      modeWeekly: "Top de la semaine",
      templateCompact: "Compact",
      templateStandard: "Standard",
      templateDetailed: "Détaillé",
      allThemes: "Tous les thèmes",
      lastDigest: "Dernier récap",
      discordChannel: "Salon Discord",
      selectChannel: "Choisir un salon texte",
      needGuild: "Choisis d'abord un serveur dans la section Discord ci-dessus.",
      channelRequired: "Choisis un salon Discord existant avant d'enregistrer.",
      pingUser: "Utilisateur à mentionner (ID Discord)",
      pingUserPlaceholder: "17 à 20 chiffres",
      pingUserInvalid: "ID utilisateur invalide : 17 à 20 chiffres attendus.",
      pingMin: "Seuil de mention",
      pingOff: "Jamais",
      pingHigh: "Importance haute et critique",
      pingCritical: "Critique uniquement",
      confirmDelete:
        "Retirer le salon « {name} » de Specula ? Le salon Discord lui-même n'est pas supprimé.",
      saved: "Salon enregistré",
      deleted: "Salon retiré",
    },
    history: {
      title: "Historique",
      subtitle: "Derniers envois Discord.",
      when: "Date",
      article: "Article",
      channel: "Salon",
      status: "Statut",
      score: "Score",
      empty: "Aucun envoi pour l'instant.",
    },
    settings: {
      title: "Réglages",
      subtitle: "Moteur, IA locale, application.",
      sectionEngine: "Moteur",
      interval: "Intervalle des cycles (min)",
      retention: "Rétention (jours)",
      maxAge: "Âge max article (h)",
      sendBackfill: "Envoyer le backlog au premier fetch",
      sectionAi: "IA locale (Ollama)",
      ollamaEnabled: "Résumés par IA locale",
      ollamaModel: "Modèle",
      ollamaUrl: "URL Ollama",
      language: "Langue du contenu",
      ollamaModelFixed:
        "modèle imposé, le plus léger compatible avec Specula",
      ollamaHint:
        "Installe ce modèle : ollama pull qwen3:0.6b. Specula l’utilise tel quel.",
      ollamaOffline: "Ollama injoignable : résumés simples à la place",
      sectionApp: "Application",
      schedulerEnabled: "Planificateur actif",
      autostart: "Lancer au démarrage",
      exportDiag: "Exporter le diagnostic",
      imported: "Catalogue importé",
      configError: "Configuration illisible",
      saved: "Enregistré",
      diagHint: "Fichier local pour le dépannage (secrets masqués)",
      diagExport: "Exporter",
      diagExported: "Diagnostic exporté",
      loadError: "Impossible de charger les réglages",
      retry: "Réessayer",
    },
    errors: {
      generic: "Une erreur est survenue",
    },
  },
} as const;

export type Dict = (typeof dict)["fr"];

const LangContext = createContext<{ lang: Lang; t: Dict }>({
  lang: "fr",
  t: dict.fr,
});

export function LangProvider({ children }: { children: ReactNode }) {
  return <LangContext.Provider value={{ lang: "fr", t: dict.fr }}>{children}</LangContext.Provider>;
}

export function useT() {
  return useContext(LangContext);
}

/** Remplace les marqueurs `{cle}` d'un libellé. */
export function fmt(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (m, k: string) =>
    k in values ? String(values[k]) : m
  );
}

/** Libellé FR d'un statut d'envoi (sent, failed, pending), sinon brut. */
export function statusLabel(t: Dict, status: string): string {
  return (t.status as Record<string, string>)[status] ?? status;
}

/** Libellé FR d'un niveau d'importance, sinon brut. */
export function importanceLabel(t: Dict, importance: string): string {
  return (t.importance as Record<string, string>)[importance] ?? importance;
}
