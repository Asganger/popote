-- 002_scoring.sql — Historique de scoring, vetos, épicerie, profils.

CREATE TABLE IF NOT EXISTS evenements_scoring (
    id            TEXT PRIMARY KEY,
    recette_id    TEXT NOT NULL REFERENCES recettes(id) ON DELETE CASCADE,
    timestamp     TEXT NOT NULL,
    jour_semaine  INTEGER NOT NULL CHECK (jour_semaine BETWEEN 0 AND 6),
    moment        TEXT NOT NULL CHECK (moment IN ('matin','midi','soir')),
    semaine_mois  INTEGER NOT NULL CHECK (semaine_mois BETWEEN 1 AND 5),
    mois          INTEGER NOT NULL CHECK (mois BETWEEN 1 AND 12),
    temperature_c REAL,
    resultat      TEXT NOT NULL CHECK (resultat IN ('accepte','refuse')),
    raison_rejet  TEXT CHECK (raison_rejet IN ('type','duree','ingredient','repetition','autre'))
);
CREATE INDEX IF NOT EXISTS idx_scoring_recette ON evenements_scoring(recette_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_scoring_ts ON evenements_scoring(timestamp DESC);

CREATE TABLE IF NOT EXISTS vetos_ingredients (
    id         TEXT PRIMARY KEY,
    terme      TEXT NOT NULL,
    expire_le  TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- Une seule liste par plan (listes multiples hors scope V1).
-- items_manuels: ajouté par rapport au schéma initial de CLAUDE.md pour
-- persister ListeEpicerie.items_manuels.
CREATE TABLE IF NOT EXISTS listes_epicerie (
    id            TEXT PRIMARY KEY,
    plan_id       TEXT NOT NULL UNIQUE REFERENCES plans_semaine(id) ON DELETE CASCADE,
    items         TEXT NOT NULL,                -- JSON
    items_manuels TEXT NOT NULL DEFAULT '[]',   -- JSON
    generated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS profils_utilisateurs (
    id    TEXT PRIMARY KEY,
    nom   TEXT NOT NULL,
    prefs TEXT NOT NULL DEFAULT '{}'
);

-- Seed: 2 profils par défaut
INSERT OR IGNORE INTO profils_utilisateurs (id, nom, prefs) VALUES
    ('00000000-0000-0000-0000-000000000001', 'Profil 1', '{"poids_chevauchement": 0.5}'),
    ('00000000-0000-0000-0000-000000000002', 'Profil 2', '{"poids_chevauchement": 0.5}');

-- Seed: catégories par défaut
INSERT OR IGNORE INTO categories (id, nom) VALUES
    ('10000000-0000-0000-0000-000000000001', 'Souper'),
    ('10000000-0000-0000-0000-000000000002', 'Dîner'),
    ('10000000-0000-0000-0000-000000000003', 'Déjeuner'),
    ('10000000-0000-0000-0000-000000000004', 'Collation'),
    ('10000000-0000-0000-0000-000000000005', 'Dessert');
