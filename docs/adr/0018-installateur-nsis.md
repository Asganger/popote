# ADR 0018 — Installateur NSIS par utilisateur

Statut: acceptée (2026-11-28)

## Contexte

L'app doit s'installer sans droits administrateur et sans étape technique.

## Décision

- Bundler NSIS seulement, en français, installation par utilisateur
  (`%LOCALAPPDATA%\Popote`).
- WebView2 en `downloadBootstrapper`: téléchargé seulement s'il manque
  (présent sur la grande majorité des Windows récents). Alternative écartée:
  `offlineInstaller` (~289 Mo), à reprendre pour un poste sans Internet ni
  WebView2.
- Raccourci menu Démarrer; raccourci bureau proposé, coché par défaut.
- Aucune police livrée: la pile retombe sur Segoe UI.
- Même numéro de `version` dans `tauri.conf.json` et `popote-app/Cargo.toml`
  à chaque distribution, pour que l'installateur reconnaisse une mise à jour.

## Conséquences

- Installateur d'environ 5 Mo sans données de départ.
- Internet requis à l'installation seulement si WebView2 manque.
