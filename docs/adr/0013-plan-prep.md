# ADR 0013 — Plan de préparation calculé, ordonné par conservation décroissante

Statut: acceptée (2026-11-28)

## Contexte

Le plan de préparation regroupe les étapes préparables d'avance des recettes
de la semaine. La première version triait par conservation croissante, à
l'inverse de l'ordre d'exécution souhaité.

## Décision

- Tâches calculées à la demande (`engine/prep.rs`), **jamais stockées**:
  seules les étapes portent `preparable_avance` et `duree_conservation_h`.
- Fusion entre recettes par action reconnue × ingrédient, quantités sommées
  (« Hacher 2 kg d'oignons »).
- Ordre d'exécution: conservation **décroissante** (ce qui se garde le moins
  est préparé en dernier, au plus près du repas), conservation inconnue à la
  fin.
- Onglet Préparation en deux sous-vues: « En avance » (tâches de la
  semaine) et « Le jour même » (recette d'un jour et d'un repas, aux portions
  du slot, sans changement côté Rust).

## Conséquences

- Pas de données à synchroniser quand une recette ou un plan change.
- Les cases « fait » de « Le jour même » sont un confort local
  (`localStorage`), non partagé.
