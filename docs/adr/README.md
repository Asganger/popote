# Décisions d'architecture (ADR)

Chaque fichier décrit une décision technique de Popote: contexte, décision,
conséquences. Une décision remplacée reste en place avec le statut
« remplacée par ADR NNNN »; une nouvelle décision prend le numéro suivant.

| N° | Décision | Statut |
|---|---|---|
| [0001](0001-trait-stockage-unique.md) | Un seul trait pour l'accès aux données | acceptée |
| [0002](0002-tauri-v2-workspace.md) | Tauri v2 et un workspace Cargo en deux crates | acceptée |
| [0003](0003-frontend-typescript-vanilla.md) | Frontend en TypeScript vanilla, sans framework ni bundler | acceptée |
| [0004](0004-sqlite-embarque.md) | SQLite embarqué et conventions de stockage | acceptée |
| [0005](0005-profils-locaux.md) | Deux profils locaux sans authentification | acceptée |
| [0006](0006-ocr-winrt.md) | OCR et rendu d'images par les API Windows | acceptée |
| [0007](0007-chaine-import-commune.md) | Une chaîne d'import commune avec relecture | acceptée |
| [0008](0008-preparable-avance-import.md) | « Préparable d'avance » détecté à l'import | acceptée |
| [0009](0009-langue-traduction.md) | Langue détectée hors ligne, traduction DeepL optionnelle | acceptée |
| [0010](0010-frequences-par-slot.md) | Fréquences de retour réglées par slot de gabarit | acceptée |
| [0011](0011-malus-repetition.md) | Calibration du malus de répétition | acceptée |
| [0012](0012-bruit-variete.md) | Bruit de variété tant que l'historique est court | acceptée |
| [0013](0013-plan-prep.md) | Plan de préparation calculé, par conservation décroissante | acceptée |
| [0014](0014-unites-epicerie.md) | Conversion des unités dans la liste d'épicerie | acceptée |
| [0015](0015-meteo-open-meteo.md) | Météo optionnelle par Open-Meteo | acceptée |
| [0016](0016-photos-protocole.md) | Photos en chemin relatif, protocole `popote://` | acceptée |
| [0017](0017-dossier-donnees.md) | Dossier de données `%APPDATA%\Popote` | acceptée |
| [0018](0018-installateur-nsis.md) | Installateur NSIS par utilisateur | acceptée |
| [0019](0019-donnees-de-depart.md) | Données de départ embarquées dans l'installateur | acceptée |
| [0020](0020-mises-a-jour-github.md) | Mises à jour automatiques par GitHub Releases | acceptée |
| [0021](0021-perimetre-v1.md) | Exclusions du périmètre V1 | acceptée |
| [0022](0022-import-url-youtube.md) | Import depuis une vidéo YouTube | proposée |
