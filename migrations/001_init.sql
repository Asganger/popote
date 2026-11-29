-- 001_init.sql — Recettes, catégories, tags, carnets, gabarits et plans de semaine.

CREATE TABLE IF NOT EXISTS recettes (
    id                TEXT PRIMARY KEY,
    nom               TEXT NOT NULL,
    portions_base     INTEGER NOT NULL DEFAULT 4,
    temps_prep_min    INTEGER,
    temps_cuisson_min INTEGER,
    difficulte        TEXT CHECK (difficulte IN ('facile','moyen','difficile')),
    notes_personnelles TEXT,
    evaluation        INTEGER CHECK (evaluation BETWEEN 1 AND 5),
    photo_path        TEXT,
    score_fraicheur   REAL NOT NULL DEFAULT 1.0,
    est_favori        INTEGER NOT NULL DEFAULT 0,
    envie_cuisiner    INTEGER NOT NULL DEFAULT 0,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS categories (
    id  TEXT PRIMARY KEY,
    nom TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS recettes_categories (
    recette_id   TEXT NOT NULL REFERENCES recettes(id) ON DELETE CASCADE,
    categorie_id TEXT NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (recette_id, categorie_id)
);

CREATE TABLE IF NOT EXISTS tags (
    id  TEXT PRIMARY KEY,
    nom TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS recettes_tags (
    recette_id TEXT NOT NULL REFERENCES recettes(id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (recette_id, tag_id)
);

CREATE TABLE IF NOT EXISTS ingredients (
    id            TEXT PRIMARY KEY,
    recette_id    TEXT NOT NULL REFERENCES recettes(id) ON DELETE CASCADE,
    nom           TEXT NOT NULL,
    quantite      REAL,
    unite         TEXT,
    est_principal INTEGER NOT NULL DEFAULT 0,
    ordre         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_ingredients_recette ON ingredients(recette_id);

CREATE TABLE IF NOT EXISTS etapes (
    id                   TEXT PRIMARY KEY,
    recette_id           TEXT NOT NULL REFERENCES recettes(id) ON DELETE CASCADE,
    ordre                INTEGER NOT NULL,
    description          TEXT NOT NULL,
    preparable_avance    INTEGER NOT NULL DEFAULT 0,
    duree_conservation_h INTEGER
);
CREATE INDEX IF NOT EXISTS idx_etapes_recette ON etapes(recette_id);

-- Carnets (Cookbooks): vues filtrées sauvegardées par catégories/tags.
CREATE TABLE IF NOT EXISTS carnets (
    id  TEXT PRIMARY KEY,
    nom TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS carnets_categories (
    carnet_id    TEXT NOT NULL REFERENCES carnets(id) ON DELETE CASCADE,
    categorie_id TEXT NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (carnet_id, categorie_id)
);

CREATE TABLE IF NOT EXISTS carnets_tags (
    carnet_id TEXT NOT NULL REFERENCES carnets(id) ON DELETE CASCADE,
    tag_id    TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (carnet_id, tag_id)
);

CREATE TABLE IF NOT EXISTS gabarits_semaine (
    id    TEXT PRIMARY KEY,
    nom   TEXT NOT NULL,
    slots TEXT NOT NULL   -- JSON
);

CREATE TABLE IF NOT EXISTS plans_semaine (
    id         TEXT PRIMARY KEY,
    semaine    TEXT NOT NULL UNIQUE,  -- ISO date du lundi
    gabarit_id TEXT REFERENCES gabarits_semaine(id),
    slots      TEXT NOT NULL,         -- JSON
    valide     INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
