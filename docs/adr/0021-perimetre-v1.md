# ADR 0021 — Exclusions du périmètre V1

Statut: acceptée (2026-11-28)

## Contexte

La spécification initiale incluait des fonctions dont le coût dépasse
l'usage prévu.

## Décision

Hors V1:
- **Export Google Tasks**: OAuth complet (client à enregistrer, jetons à
  stocker et rafraîchir) trop lourd; l'export texte de la liste couvre le
  besoin. `popote_export_google_tasks` n'est pas implémentée.
- **Export PDF et HTML** (recette ou liste).
- **Veto par catégorie**: les vetos portent sur des ingrédients; un slot
  inactif ou restreint dans le gabarit couvre le cas.
- **Photos par étape**: demanderait l'extraction des images d'un PDF, leur
  association aux étapes par position, un champ `photo_path` sur `Etape` et
  une migration.
- Aussi: application mobile, vue mensuelle, import depuis d'autres
  gestionnaires, partage public, listes multiples, rayons, garde-manger,
  import par IA, profils de santé, coût par portion.

## Conséquences

- Périmètre tenable; le bonus météo « pluie » a été réalisé à la place de
  Google Tasks.
- Ces points pourront être rouverts par un nouvel ADR.
