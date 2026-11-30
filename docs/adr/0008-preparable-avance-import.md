# ADR 0008 — « Préparable d'avance » détecté à l'import, en français seulement

Statut: acceptée

## Contexte

Le plan de préparation repose sur les étapes marquées `preparable_avance`.
Les marquer à la main pour chaque recette importée est fastidieux.

## Décision

`import/avance.rs`, appliqué par tous les imports **si le texte est en
français** (ou trop court pour en juger):
- ingrédient avec un participe de préparation (coupé, émincé, râpé,
  haché…) → étape « Préparer : … » en tête, 24 h de conservation;
- étape contenant « la veille », « d'avance », « au moins N h »… → étape
  entière préparable d'avance;
- sinon, chaque clause contenant un participe devient une étape d'avance
  placée avant l'étape d'origine;
- « haché » n'est pas retenu pour une viande; participes reconnus avec
  accents seulement.

## Conséquences

- Les recettes importées alimentent tout de suite l'onglet Préparation.
- Faux positifs ou négatifs possibles: l'éditeur signale le nombre
  d'éléments détectés pour relecture.
- Les recettes en d'autres langues doivent être traduites (ADR 0009) pour en
  profiter.
