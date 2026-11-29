//! Structs de données de Popote. Les interfaces TS de `frontend/src/types.ts`
//! en sont le miroir exact.

pub mod epicerie;
pub mod planification;
pub mod recette;
pub mod scoring;

pub use epicerie::*;
pub use planification::*;
pub use recette::*;
pub use scoring::*;

/// Valeur textuelle qui ne correspond à aucune variante d'une enum.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("valeur inconnue: «{0}»")]
pub struct ValeurInconnue(pub String);
