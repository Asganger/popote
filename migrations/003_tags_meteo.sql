-- 003_tags_meteo.sql — Tags utilisés par les priors météo du moteur de scoring.
-- Le moteur les matche par nom normalisé (minuscules, sans accents).

INSERT OR IGNORE INTO tags (id, nom) VALUES
    ('20000000-0000-0000-0000-000000000001', 'chaud'),
    ('20000000-0000-0000-0000-000000000002', 'mijoté'),
    ('20000000-0000-0000-0000-000000000003', 'soupe'),
    ('20000000-0000-0000-0000-000000000004', 'comfort'),
    ('20000000-0000-0000-0000-000000000005', 'froid'),
    ('20000000-0000-0000-0000-000000000006', 'léger'),
    ('20000000-0000-0000-0000-000000000007', 'salade'),
    ('20000000-0000-0000-0000-000000000008', 'frais');
