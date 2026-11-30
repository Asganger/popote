# ADR 0020 — Mises à jour automatiques par GitHub Releases

Statut: acceptée (2026-11-29)

## Contexte

Redistribuer et réinstaller chaque version à la main est fastidieux. Tauri
v2 fournit un plugin de mise à jour signé.

## Décision

- `tauri-plugin-updater`, configuré dans `plugins.updater` de
  `tauri.conf.json` (en v2, `bundle.updater` et l'option `dialog` de v1
  n'existent plus): endpoint
  `https://github.com/Asganger/popote/releases/latest/download/latest.json`,
  clé publique minisign, `windows.installMode: passive`.
- Dépôt **public**: un dépôt privé renverrait 404, sans erreur visible.
- Boîte « Mise à jour disponible » (Installer / Plus tard) codée côté Rust
  (`verifier_mise_a_jour`), dans un fil séparé, en build release seulement;
  hors ligne ou en cas d'échec, rien ne s'affiche.
- `bundle.createUpdaterArtifacts: true`: le build exige la clé privée,
  fournie par `TAURI_SIGNING_PRIVATE_KEY_PATH` et
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` dans le shell de build seulement,
  **jamais dans le code ni dans le dépôt**.
- `scripts/release.ps1` produit deux installateurs signés: complet (avec
  `bundle-data/`, première installation) et léger (sans, référencé par
  `latest.json`). `bundle-data/` est mis de côté le temps du build léger et
  toujours restauré (`try/finally`). `latest.json` est rédigé à la main.

## Conséquences

- Une mise à jour télécharge ~5 Mo et ne touche pas aux données.
- Perdre la clé privée empêche de publier des mises à jour acceptées par
  les installations existantes.
- Le dépôt public impose de garder hors de git toute donnée personnelle
  (`bundle-data/`, notes locales).
