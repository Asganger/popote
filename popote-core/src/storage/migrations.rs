//! Migrations SQLite. Les fichiers SQL vivent dans `migrations/` à la racine
//! du dépôt et sont embarqués dans le binaire à la compilation.
//!
//! Ne jamais modifier une migration déjà livrée: ajouter un nouveau fichier.

use rusqlite_migration::{Migrations, M};

const MIGRATIONS: &[M<'static>] = &[
    M::up(include_str!("../../../migrations/001_init.sql")),
    M::up(include_str!("../../../migrations/002_scoring.sql")),
    M::up(include_str!("../../../migrations/003_tags_meteo.sql")),
];

pub fn migrations() -> Migrations<'static> {
    Migrations::from_slice(MIGRATIONS)
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_valides() {
        assert!(super::migrations().validate().is_ok());
    }
}
