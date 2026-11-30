# ADR 0017 — Dossier de données `%APPDATA%\Popote`

Statut: acceptée (2026-11-28)

## Contexte

Par défaut, Tauri range les données sous l'identifiant de l'application
(`local.popote.desktop`), un nom peu parlant pour l'utilisateur.

## Décision

- Dossier `%APPDATA%\Popote`: `popote.db`, `profil_actif.txt`,
  `meteo.json`, `photos/`; créé au premier lancement.
- Si l'ancien dossier `%APPDATA%\local.popote.desktop` a une base et que le
  nouveau n'en a pas, son contenu est copié (l'ancien reste comme
  sauvegarde).
- L'identifiant Tauri reste `local.popote.desktop` (WebView2 y garde ses
  propres données, dont le thème).

## Conséquences

- Désinstaller l'app ne supprime pas les données.
- Deux dossiers coexistent sur les postes mis à jour depuis une ancienne
  version.
