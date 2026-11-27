# Specula V2 UI — Design Document

## Intent

Transformer l'interface actuelle (tokens sombres Tailwind par défaut, composants génériques, emoji comme icônes) en une interface premium à la discipline Dollyt : palette crème + bleu électrique, composants avec état complet, typographie locale, motion contrôlée, architecture propre.

## Goals

- L'interface ressemble à un produit d'équipe senior, pas à un template IA.
- Navigation rail avec transition fluide entre vues.
- Tous les contrôles (boutons, inputs, toggles) ont tous les états (default, hover, focus, active, disabled, loading, error).
- Typographie Manrope (UI) + JetBrains Mono (code/valeurs), chargée localement sans CDN.
- Tokens CSS unifiés, pas de dépendance à la palette Tailwind par défaut.
- Motion avec durées 140-320ms, transform/opacity seulement, `prefers-reduced-motion` respecté.
- Structure : AppShell avec AmbientBackdrop, NavRail, WindowChrome (Tauri).

## Non-goals

- Changer la stack (React + Vite + Tailwind 4 reste).
- Refaire le backend Rust ou l'API Tauri.
- Ajouter des fonctionnalités manquantes au moteur (feed, channels, etc.).
- Copier le mode sombre de Dollyt (Specula v2 sera clair).

## Anti-goals

- Conserver les emojis comme icônes.
- Garder les classes Tailwind directes pour les couleurs (`bg-ink-950`, `text-accent-400`).
- Garder le layout simple sidebar/content actuel sans ambiance.
- Garder les composants sans tous les états (ex: bouton sans hover/active/disabled).

## Constraints

- Police locale : `public/assets/fonts/manrope.woff2` (65 Ko total).
- Palette imposée : crème (#faf8f5 à #5c5650) + bleu électrique (#0066ff).
- Tailwind 4 avec @theme inline.
- Fichiers existants : écrans (Overview, Themes, Feeds, Discord, Channels, History, Settings) restent fonctionnels.
- Tauri 2 desktop app, pas web.

## Approaches

### Option A : Migration progressive (refusée)

Garder les composants actuels `ui.tsx` et juste changer les tokens CSS.

- Pro : rapide, moins de code à écrire.
- Contre : les composants actuels sont trop basiques (pas de box-shadow, pas de motion, pas de tous les états). L'interface restera simpliste.

### Option B : Refonte complète avec AppShell (choisie)

Recréer l'architecture Dollyt : AppShell, AmbientBackdrop, NavRail, composants de contrôle riches, tokens CSS unifiés.

- Pro : résultat visuel premium, composants avec tous les états, motion cohérente, architecture extensible.
- Contre : plus de code à écrire (~600-800 lignes CSS + 200-300 lignes JSX).

### Option C : Hybride (refusée)

Garder App.tsx actuel mais améliorer les composants.

- Pro : moins de refonte structurelle.
- Contre : le layout actuel (sidebar/content simple) ne permet pas d'ajouter AmbientBackdrop ni WindowChrome proprement.

## Choix retenu : Option B

L'utilisateur a demandé "un truc de fou" et "copie tout". L'option B reproduit la discipline de Dollyt tout en adaptant la palette.

## How to build

### 1. Tokens CSS (src/styles/app.css)

Structure calquée sur Dollyt :
- `@layer tokens, base, components, utilities`
- Variables CSS pour surfaces, textes, accent, semantic colors, radius, heights, durations, easing.
- Police locale Manrope + JetBrains Mono chargée via @font-face.
- Couleurs : crème (#faf8f5 → #5c5650), bleu électrique (#0066ff), semantic (ok, warn, danger).
- Pont Tailwind ↔ tokens via `@theme inline`.

### 2. Base CSS (src/styles/base.css)

- `html, body, #root` : height 100 %.
- `body` : background var(--ground), color var(--fg), font-sans, antialiased.
- Typographie : classes utilitaires `.page-title`, `.page-sub`, `.section-title`, `.meta`.
- Focus-visible : outline trait fin bleu électrique.
- Selection : background semi-transparent bleu électrique.

### 3. AppShell (src/components/AppShell.tsx)

Structure Dollyt adaptée :
- `AppShell({ children, screen, onNav })`
- `AmbientBackdrop` : halo radial diffus en haut à gauche (couleur crème légère).
- `NavRail` : navigation à gauche avec logo Specula, icônes SVG (Lucide), labels FR/EN.
- `WindowChrome` : barre de titre native Tauri (mode frameless si activé dans tauri.conf.json).
- Motion sur le changement de vue (opacity + transform).

### 4. NavRail (src/components/NavRail.tsx)

- Logo Specula (icône SVG ou PNG local) + nom.
- 7 items : Overview, Themes, Feeds, Discord, Channels, History, Settings.
- États : default, hover, active (bleu électrique), disabled.
- Compact mode optionnel (juste icônes) pour narrow screens.

### 5. Composants de contrôle (src/components/ui/)

- `Button` : variants (primary, ghost, default), states (hover, active, disabled), motion.
- `Field` (input/select) : surface, border, focus ring (bleu électrique), hover.
- `Toggle` (switch) : track, thumb, spring animation on change.
- `Select` (custom dropdown) : trigger, menu, animation d'entrée.
- `Card` : panel avec border fine, surface crème.
- `Badge` : semantic tones (neutral, ok, warn, danger, accent).
- `Spinner` : loader rotation.

### 6. Écrans

Conserver la logique existante mais appliquer les nouveaux composants :
- Remplacer `<Button />` par le nouveau PrimaryButton.
- Remplacer `<Card />` par le nouveau Panel.
- Remplacer `<Toggle />` par le nouveau Switch.
- Appliquer les classes utilitaires `.page-title`, `.section-title`, `.meta`.
- Garder tout le code métier (API calls, state management).

### 7. Motion (src/styles/motion.css)

- Durées : 140ms (fast), 200ms (base), 320ms (slow).
- Easing : `cubic-bezier(0.22, 1, 0.36, 1)` pour les transitions, spring pour les toggles.
- View transitions : opacity + transform Y légère entre écrans.
- `prefers-reduced-motion` : durée 0.01ms, animation disabled.

### 8. AmbientBackdrop (src/components/AmbientBackdrop.tsx)

- Fixed pseudo-element en arrière-plan.
- `radial-gradient` crème très léger (6-10 % opacity) en haut à gauche.
- `pointer-events: none`, statique.

### 9. Icônes

- Utiliser Lucide React (déjà standard) ou icônes SVG locales.
- Supprimer tous les emojis (◈, ◐, ≋, etc.) de la nav.
- Style trait fin, couleur dimmée par défaut, brighten on hover/active.

### 10. i18n

- Ajouter toutes les nouvelles clés pour les nouveaux composants (si nécessaire).
- Garder FR/EN sur tout texte visible.

## What's left to the builder

- Créer les fichiers CSS (app.css, base.css, components.css, motion.css, ambient.css).
- Créer les composants React (AppShell, NavRail, AmbientBackdrop, ui/Button, ui/Field, ui/Toggle, ui/Select, ui/Card, ui/Badge, ui/Spinner).
- Migrer App.tsx pour utiliser AppShell au lieu du layout inline actuel.
- Migrer chaque écran pour utiliser les nouveaux composants et classes utilitaires.
- Ajouter les icônes Lucide ou SVG locales.
- Tester avec `npm run build` et `npm run tauri dev`.
- Vérifier que tous les états (hover, focus, disabled) fonctionnent.
- Vérifier `prefers-reduced-motion`.

## Checklist avant livraison

- [ ] Tous les fichiers CSS créés et importés dans src/styles/app.css
- [ ] Tous les composants React créés et utilisés
- [ ] App.tsx refactoré avec AppShell
- [ ] 7 écrans migrés
- [ ] Emoji supprimés, remplacés par icônes
- [ ] Typographie Manrope + JetBrains Mono chargée localement
- [ ] Motion appliquée (transitions entre vues, hover/active sur contrôles)
- [ ] `npm run build` passe
- [ ] `npm run tauri dev` lance l'app avec la nouvelle UI
- [ ] Palette crème + bleu électrique appliquée partout
- [ ] i18n FR/EN complet
