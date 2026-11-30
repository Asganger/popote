# ADR 0010 — Fréquences de retour réglées par slot de gabarit

Statut: acceptée (2026-11-28)

## Contexte

La spécification initiale plaçait les fréquences minimale et maximale sur la
recette. Une même recette peut pourtant revenir souvent à un repas et
rarement à un autre.

## Décision

Les fréquences sont des filtres du `SlotConfig` d'un gabarit:
- `frequence_min_jours` (« Délai minimum ») = pas plus d'une fois par N
  jours;
- `frequence_max_jours` (« Revenir après ») = au moins une fois par N jours.

## Conséquences

- Plus flexible que le réglage par recette.
- Vocabulaire inversé par rapport à la spécification initiale (sa
  « fréquence maximale » est notre `frequence_min_jours`): à garder en tête
  en lisant l'une et l'autre.
