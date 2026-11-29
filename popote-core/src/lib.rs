//! popote-core — modèles, stockage et moteurs métier de Popote.
//!
//! Cette crate n'a aucune dépendance Tauri. Tout l'accès aux données passe
//! par le trait [`CuisineStorage`]; le code métier reçoit un
//! `Arc<dyn CuisineStorage>` et ne touche jamais SQLite directement.

pub mod engine;
pub mod import;
pub mod models;
pub mod storage;
pub mod texte;

pub use storage::{CuisineStorage, SqliteCuisineStorage};

/// Résultat standard de popote-core.
pub type Result<T> = std::result::Result<T, PopotError>;

/// Erreur unifiée de popote-core.
#[derive(Debug, thiserror::Error)]
pub enum PopotError {
    #[error("erreur SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("erreur de migration: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("erreur JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("erreur de fichier: {0}")]
    Io(#[from] std::io::Error),

    #[error("{entite} introuvable: {id}")]
    Introuvable { entite: &'static str, id: String },

    #[error("donnée invalide: {0}")]
    Validation(String),

    #[error("verrou de la base de données empoisonné")]
    Verrou,

    /// Accès réseau (import d'URL, météo) impossible ou refusé.
    #[error("{0}")]
    Reseau(String),
}

impl PopotError {
    pub(crate) fn introuvable(entite: &'static str, id: impl ToString) -> Self {
        Self::Introuvable {
            entite,
            id: id.to_string(),
        }
    }

    pub(crate) fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }
}

/// Sérialisé comme simple message, pour remonter tel quel au frontend via Tauri.
impl serde::Serialize for PopotError {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
