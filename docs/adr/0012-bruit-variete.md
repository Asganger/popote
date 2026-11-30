# ADR 0012 — Bruit de variété tant que l'historique est court

Statut: acceptée (2026-11-29)

## Contexte

Sans historique, le score est presque identique d'un tirage à l'autre: les
mêmes recettes reviennent en tête.

## Décision

`score_tirage = score_final × (1 + U(-a, +a))`, U uniforme, où `a` dépend
du nombre de repas acceptés sur 30 jours (à venir compris):
- a = 0,15 sous 20 repas (`BRUIT_SEUIL_PLEIN`);
- décroissance linéaire jusqu'à 0 à 50 repas (`BRUIT_SEUIL_NUL`).

Le tirage de l'app passe une graine aléatoire. Avec la même graine, le
tirage est reproductible; sans graine (tests), il n'y a pas de bruit. Le
facteur appliqué est exposé dans `DetailScore.bruit`.

## Conséquences

- Suggestions variées au début, puis guidées par l'historique.
- Tests déterministes sans graine.
