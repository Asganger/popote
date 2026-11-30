# ADR 0002 — Tauri v2 et un workspace Cargo en deux crates

Statut: acceptée

## Contexte

Application de bureau Windows, hors ligne, légère à installer. Le cœur
(modèles, stockage, moteurs, analyse des imports) doit être testable sans
fenêtre ni runtime graphique.

## Décision

- Tauri v2, backend en Rust (édition 2021).
- Workspace Cargo à deux membres:
  - `popote-core`: Rust pur, **aucune dépendance Tauri**, ni réseau ni OCR
    (analyse seulement);
  - `popote-app`: crate Tauri (commandes, état, réseau, OCR WinRT, plugins).
- Toutes les commandes Tauri sont préfixées `popote_` pour éviter les
  collisions si l'app est un jour intégrée dans un hôte plus large.
- `Result<T, PopotError>` partout; pas de `unwrap()` ni `expect()` hors des
  tests.

## Conséquences

- `cargo test -p popote-core` couvre la logique sans Tauri.
- Les entrées/sorties (HTTP, OCR, fichiers) restent confinées à
  `popote-app`; l'analyse des données reçues est dans `popote-core`.
- Binaire unique d'environ 18 Mo, frontend embarqué.
