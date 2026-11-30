# ADR 0004 — SQLite embarqué et conventions de stockage

Statut: acceptée

## Contexte

Les données restent sur le poste, sans serveur ni installation séparée.

## Décision

- SQLite via `rusqlite` avec la feature `bundled` (compilé dans
  l'exécutable) et `rusqlite_migration`; migrations SQL numérotées dans
  `migrations/`, incluses par `include_str!` et appliquées à l'ouverture.
- UUID en `TEXT` (hyphenated), dates en `TEXT` ISO 8601 UTC.
- Structures complexes (slots de plan et de gabarit, items d'épicerie,
  préférences de profil) en JSON (`serde_json`).
- Préférences de profil en `#[serde(default)]`: un nouveau champ se lit sans
  migration SQL.

## Conséquences

- Aucune dépendance système; une mise à jour applique ses migrations au
  premier lancement.
- Les colonnes JSON ne sont pas interrogeables en SQL, ce qui est acceptable
  vu leur usage (lecture d'un plan ou d'une liste entière).
- Le schéma se transpose directement vers PostgreSQL (`UUID`,
  `TIMESTAMPTZ`, `JSONB`) si un autre stockage est ajouté (ADR 0001).
