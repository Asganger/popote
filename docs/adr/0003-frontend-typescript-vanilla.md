# ADR 0003 — Frontend en TypeScript vanilla, sans framework ni bundler

Statut: acceptée

## Contexte

L'interface est modeste (4 onglets) et doit rester simple à maintenir sur la
durée, sans chaîne d'outils JavaScript lourde.

## Décision

- TypeScript vanilla, ES modules autonomes, compilés par `tsc` seul dans
  `frontend/dist/`. Pas de React, Vue, Vite ni Webpack.
- DOM construit par `ui.el()`, jamais `innerHTML`.
- Appels au backend uniquement via `api.ts`; interfaces de `types.ts` miroir
  exact des structs Rust, même nom; pas de `any` explicite.
- Pas d'état global mutable: chaque vue gère son état.
- Couleurs uniquement par variables CSS `--nc-*`; thèmes sombre (défaut),
  clair et système, persistés dans `localStorage` et appliqués avant le
  premier rendu (`theme-initial.ts`).
- CSP stricte: images `self`, `data:` et `popote:`.

## Conséquences

- Aucune dépendance npm à l'exécution; `npm` ne sert qu'à `tsc` et à la CLI
  Tauri.
- Plus de code manuel pour le DOM, compensé par les aides de `ui.ts`.
- `localStorage` ne sert qu'au confort local (thème, sous-vue, cases
  « fait »), jamais aux données métier.
