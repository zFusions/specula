# Veille intelligente — conception

## Intention

Faire de Specula une infrastructure de veille locale qui accueille les flux existants d’un utilisateur, les classe, les qualifie et explique clairement pourquoi chaque information mérite son attention.

## Objectifs

- Importer un fichier OPML de flux RSS/Atom avec une validation locale et un résultat lisible.
- Classer chaque flux importé dans les thèmes Specula à partir de son nom, de son URL et des groupes OPML, sans appeler de service distant.
- Rendre la qualité de la veille observable : état des flux, erreurs, date de dernière récupération et synthèse opérationnelle.
- Donner une explication de score par article et la rendre disponible à l’UI et au mode aperçu.
- Permettre d’exporter les flux actifs au format OPML pour ne jamais enfermer l’utilisateur.

## Non-objectifs de ce lot

- Pas de compte, cloud, synchronisation ni télémétrie.
- Pas de découverte web automatique ou de classement par LLM : ces fonctions exigent une politique éditoriale et seront traitées après les métriques réelles d’import.
- Pas de migration destructive des thèmes, flux ou canaux existants.

## Choix de conception

Le moteur reçoit un module `opml` pur, testable, qui transforme un document OPML en définitions de flux validées. Le module `discoverer` devient le point d’entrée de l’import et applique un classement déterministe avec scores de mots-clés ; les cas ambigus sont importés sans thème afin de rester honnête.

Le stockage conserve le contrat existant des feeds. L’import ignore les URL déjà connues, crée uniquement les nouveaux flux et retourne un rapport détaillé. L’export lit les flux actifs et produit un document OPML sans secret.

L’explication de scoring est calculée avec le score à la source de vérité, puis transportée dans les enregistrements d’envoi et le mode aperçu. L’interface concentre ces capacités dans les écrans Feeds, Overview et History, sans nouvel écran.

## Approches considérées

1. Import brut sans classement : rapide mais ne résout pas le besoin de tri automatique.
2. Classement par LLM local : plus flexible mais dépend d’Ollama et rend le résultat moins reproductible.
3. Classement déterministe local, recommandé : rapide, explicable, sans dépendance et améliorable avec des règles éditables.

## Contraintes

- Toute entrée OPML est considérée non fiable : taille bornée, URL HTTPS publique, aucune requête déclenchée durant le parsing.
- Compatibilité avec les flux et thèmes actuels ; SQLite reste la source de vérité.
- L’import ne doit jamais désactiver ni modifier un flux déjà existant.
- Le frontend reste React/TypeScript, le moteur Rust, sans nouvelle dépendance lourde.
