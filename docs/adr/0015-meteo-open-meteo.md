# ADR 0015 — Météo optionnelle par Open-Meteo

Statut: acceptée

## Contexte

Le scoring favorise des plats selon la météo (froid, chaleur, pluie). L'app
doit rester utilisable hors ligne.

## Décision

- Open-Meteo (gratuit, sans clé). La ville est géocodée une fois et
  mémorisée dans `meteo.json`; sans ville, aucun appel réseau.
- Variables quotidiennes `temperature_2m_max`, `precipitation_sum`,
  `weather_code`. Jour pluvieux: code WMO bruine, pluie, averse ou orage
  (51-57, 61-67, 80-82, 95-99) avec au moins 1 mm, ou 2 mm sans code.
- Repli: température saisie à la main (jamais de pluie dans ce cas).
- Bonus par tags du seed: froid → `chaud`, `mijoté`, `soupe`, `comfort`;
  chaud → `froid`, `léger`, `salade`, `frais`; pluie → `comfort`, `mijoté`.

## Conséquences

- Aucun compte ni clé à gérer.
- Au-delà de 16 jours ou en cas de panne réseau, seule la saisie manuelle
  s'applique.
