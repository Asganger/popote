# ADR 0011 — Calibration du malus de répétition

Statut: acceptée (2026-11-28)

## Contexte

Une recette cuisinée récemment ne doit pas être reproposée tout de suite,
mais le malus doit être quasi nul après trois semaines. La première version
(demi-vie de 10 jours) laissait encore 29 % du malus à 21 jours.

## Décision

`MALUS_REPETITION_MAX` = 3,0 pendant un plateau de 3 jours
(`MALUS_REPETITION_PLATEAU_JOURS`), puis décroissance exponentielle de
demi-vie 4 jours (`MALUS_REPETITION_HALFLIFE`): environ 4 % du maximum à
21 jours.

## Conséquences

- Les recettes reviennent dans les suggestions après deux à trois semaines.
- Constantes regroupées dans `engine/scoring.rs`, couvertes par les tests de
  scoring.
