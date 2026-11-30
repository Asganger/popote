# ADR 0016 — Photos en chemin relatif, servies par un protocole propre

Statut: acceptée

## Contexte

Les premières versions stockaient un chemin absolu et passaient par le
protocole asset de Tauri, ce qui liait la base à un emplacement précis et
exposait plus de fichiers que nécessaire.

## Décision

- `photo_path` = `photos/<uuid>.<ext>`, **relatif** au dossier de données;
  les anciens chemins absolus sont convertis à l'ouverture.
- Affichage par le protocole `popote://` (`servir_photo`), qui ne sert que
  les fichiers directement dans `photos/` (pas de `..`), 404 sinon. La
  feature `protocol-asset` est retirée.
- Seuls les fichiers de `photos/` sont supprimés avec leur recette, jamais
  un chemin externe.
- Une photo choisie ou supprimée est enregistrée tout de suite sur la
  recette, qui doit déjà exister.
- Photos extraites des PDF encodées en JPEG (1600 px max). Le rattrapage des
  anciens imports passe par l'option `--backfill-photos` de l'outil en ligne
  de commande plutôt que par le démarrage de l'app, qui relirait tous les
  PDF à chaque lancement.

## Conséquences

- Le dossier de données est déplaçable et livrable tel quel (ADR 0019).
- Surface d'accès aux fichiers limitée au dossier des photos.
