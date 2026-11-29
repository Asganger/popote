//! Commandes Tauri (bridge Rust ↔ TypeScript), toutes préfixées `popote_`.
//!
//! Conventions:
//! - les commandes sont `async` au sens Tauri (exécutées hors du thread de
//!   l'interface) pour ne jamais figer la fenêtre pendant un accès disque;
//! - les ids arrivent en `String` et sont validés ici;
//! - les erreurs remontent en `PopotError`, sérialisée en simple message;
//! - côté JS, les arguments sont en camelCase (`planId` pour `plan_id`).
//!
//! Les wrappers restent minces; la logique qui dépasse un appel au storage
//! vit dans des fonctions ordinaires prenant `&AppState`, testées ici.

pub mod epicerie;
pub mod fichiers;
pub mod meteo;
pub mod planificateur;
pub mod prep;
pub mod profils;
pub mod recettes;

use chrono::NaiveDate;
use popote_core::PopotError;
use uuid::Uuid;

/// Résultat d'une commande Tauri.
pub type Resultat<T> = Result<T, PopotError>;

pub fn parse_id(id: &str) -> Resultat<Uuid> {
    Uuid::parse_str(id.trim())
        .map_err(|_| PopotError::Validation(format!("identifiant invalide: «{id}»")))
}

/// Date ISO `AAAA-MM-JJ`.
pub fn parse_date(date: &str) -> Resultat<NaiveDate> {
    NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").map_err(|_| {
        PopotError::Validation(format!("date invalide (AAAA-MM-JJ attendu): «{date}»"))
    })
}

#[cfg(test)]
pub(crate) mod fixtures {
    use std::sync::Arc;

    use chrono::{NaiveDate, Utc};
    use popote_core::models::{
        ContenuSlot, Ingredient, JourSemaine, MomentRepas, PlanSemaine, Recette, SlotPlan,
    };
    use popote_core::SqliteCuisineStorage;
    use uuid::Uuid;

    use crate::state::AppState;

    pub fn etat() -> AppState {
        let storage = Arc::new(SqliteCuisineStorage::open_in_memory().unwrap());
        AppState::avec_storage(storage, None).unwrap()
    }

    pub fn recette(nom: &str, ingredient: &str) -> Recette {
        let maintenant = Utc::now();
        Recette {
            id: Uuid::nil(),
            nom: nom.to_owned(),
            portions_base: 4,
            temps_prep_min: None,
            temps_cuisson_min: None,
            difficulte: None,
            notes_personnelles: None,
            evaluation: None,
            photo_path: None,
            score_fraicheur: 1.0,
            categories: vec![],
            tags: vec![],
            carnets: vec![],
            ingredients: vec![Ingredient {
                id: Uuid::nil(),
                recette_id: Uuid::nil(),
                nom: ingredient.to_owned(),
                quantite: Some(400.0),
                unite: Some("g".to_owned()),
                est_principal: true,
                ordre: 0,
            }],
            etapes: vec![],
            est_favori: false,
            envie_cuisiner: false,
            created_at: maintenant,
            updated_at: maintenant,
        }
    }

    pub fn plan(recette_id: Uuid) -> PlanSemaine {
        PlanSemaine {
            id: Uuid::new_v4(),
            semaine: NaiveDate::from_ymd_opt(2026, 11, 23).unwrap(),
            gabarit_id: None,
            slots: vec![SlotPlan {
                jour: JourSemaine::Lundi,
                moment: MomentRepas::Soir,
                contenu: ContenuSlot::Fixe { recette_id },
                portions: 4,
            }],
            valide: true,
            created_at: Utc::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_et_dates_valides() {
        let id = Uuid::new_v4();
        assert_eq!(parse_id(&format!(" {id} ")).unwrap(), id);
        assert!(matches!(parse_id("abc"), Err(PopotError::Validation(_))));
        assert_eq!(
            parse_date("2026-11-23").unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
        );
        assert!(matches!(
            parse_date("23/11/2026"),
            Err(PopotError::Validation(_))
        ));
    }
}
