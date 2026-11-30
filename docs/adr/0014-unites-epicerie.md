# ADR 0014 — Conversion des unités dans la liste d'épicerie

Statut: acceptée

## Contexte

Les recettes mélangent unités métriques, impériales et mesures de cuisine;
la liste d'épicerie doit additionner ce qui peut l'être.

## Décision

- Masses g/kg/lb/oz et volumes ml/cl/dl/l convertis et additionnés.
- Mesures de cuisine en volume métrique canadien: c. à thé = 5 ml, c. à
  soupe = 15 ml, tasse = 250 ml (la tasse américaine, 236,6 ml, est comptée
  comme 250 ml). Alias reconnus: « c.s. », « c.t. », « tbs »,
  « tablespoon(s) », « teaspoon(s) »…
- Unités incompatibles (masse et volume, unité inconnue): lignes séparées
  avec `fusion_suggeree`.
- Ingrédients universels exclus seulement si l'option est activée; cases
  cochées et items manuels conservés à la régénération.

## Conséquences

- Écart d'environ 5 % assumé sur la tasse américaine.
- Les recettes gardent leurs unités d'origine; seule la liste convertit.
