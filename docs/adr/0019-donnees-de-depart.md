# ADR 0019 — Données de départ embarquées dans l'installateur

Statut: acceptée (2026-11-29)

## Contexte

Une nouvelle installation doit pouvoir démarrer avec une collection de
recettes déjà importée, sans jamais écraser les données d'une installation
existante. Ces données ne doivent pas être dans le dépôt.

## Décision

- Dossier `bundle-data/` (ignoré par git), au format d'un dossier de
  données.
- Hook `popote-app/windows/hooks.nsh` (`NSIS_HOOK_POSTINSTALL`): embarque
  `bundle-data/` (`File /r`) et l'extrait dans `%APPDATA%\Popote`
  **seulement si ce dossier n'existe pas**.
- Sans `bundle-data/popote.db`, le build réussit avec un avertissement et
  l'installateur ne fournit aucune donnée.
- Chemin figé par un `!define` au niveau du fichier: dans une macro,
  `${__FILEDIR__}` serait évalué à l'insertion (dossier du `installer.nsi`
  généré).

## Conséquences

- Une mise à jour ou une réinstallation ne touche jamais aux données.
- L'installateur complet est lourd (~139 Mo, surtout les photos), d'où deux
  installateurs (ADR 0020).
