//! Moteurs métier. Chaque moteur expose:
//! - des fonctions pures (données en entrée, résultat en sortie), testées
//!   sans base de données;
//! - une fonction d'orchestration qui reçoit un `&dyn CuisineStorage`, charge
//!   les données nécessaires et appelle la partie pure. Aucun moteur ne touche
//!   SQLite directement.

pub mod epicerie;
pub mod frais;
pub mod prep;
pub mod scoring;

use std::collections::HashMap;

use uuid::Uuid;

use crate::models::{ContenuSlot, PlanSemaine, Recette};
use crate::storage::CuisineStorage;
use crate::{PopotError, Result};

/// Occurrence d'une recette dans un plan: un slot `Fixe` ou `Propose`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Occurrence {
    pub recette_id: Uuid,
    pub portions: u32,
}

impl Occurrence {
    /// Ratio de mise à l'échelle des quantités pour cette occurrence.
    /// Des portions à 0 (non renseignées) valent les portions de base.
    pub fn ratio(&self, recette: &Recette) -> f32 {
        let base = recette.portions_base.max(1);
        let portions = if self.portions == 0 {
            base
        } else {
            self.portions
        };
        portions as f32 / base as f32
    }
}

/// Recettes à cuisiner dans un plan, dans l'ordre des slots. Les slots
/// `Vide` et `Note` sont ignorés; une recette placée dans deux slots apparaît
/// deux fois.
pub(crate) fn occurrences(plan: &PlanSemaine) -> Vec<Occurrence> {
    plan.slots
        .iter()
        .filter_map(|slot| match slot.contenu {
            ContenuSlot::Fixe { recette_id } | ContenuSlot::Propose { recette_id } => {
                Some(Occurrence {
                    recette_id,
                    portions: slot.portions,
                })
            }
            ContenuSlot::Vide | ContenuSlot::Note { .. } => None,
        })
        .collect()
}

/// Charge un plan de semaine par son id.
pub fn charger_plan(storage: &dyn CuisineStorage, plan_id: Uuid) -> Result<PlanSemaine> {
    let resume = storage
        .list_plans_semaine()?
        .into_iter()
        .find(|p| p.id == plan_id)
        .ok_or_else(|| PopotError::introuvable("plan de semaine", plan_id))?;
    storage
        .get_plan_semaine(resume.semaine)?
        .ok_or_else(|| PopotError::introuvable("plan de semaine", plan_id))
}

/// Charge les recettes demandées. Une recette supprimée depuis (référencée
/// par un vieux plan ou un vieil événement) est ignorée silencieusement.
pub fn charger_recettes(
    storage: &dyn CuisineStorage,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, Recette>> {
    let mut recettes = HashMap::new();
    for id in ids {
        if recettes.contains_key(&id) {
            continue;
        }
        match storage.get_recette(id) {
            Ok(recette) => {
                recettes.insert(id, recette);
            }
            Err(PopotError::Introuvable { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(recettes)
}

/// Recettes et plans fabriqués pour les tests des moteurs.
#[cfg(test)]
pub(crate) mod fixtures {
    use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
    use uuid::Uuid;

    use crate::models::{
        ContenuSlot, Etape, Ingredient, JourSemaine, MomentRepas, PlanSemaine, Recette, SlotPlan,
    };

    /// Instant de référence fixe des tests.
    pub fn maintenant() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-11-25T18:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    pub fn il_y_a(jours: f32) -> DateTime<Utc> {
        maintenant() - TimeDelta::seconds((jours * 86_400.0) as i64)
    }

    /// Recette neutre: ajoutée il y a 10 ans, 4 portions, sans temps connus.
    pub fn recette(nom: &str) -> Recette {
        Recette {
            id: Uuid::new_v4(),
            nom: nom.to_owned(),
            portions_base: 4,
            temps_prep_min: None,
            temps_cuisson_min: None,
            difficulte: None,
            notes_personnelles: None,
            evaluation: None,
            photo_path: None,
            score_fraicheur: 0.0,
            categories: vec![],
            tags: vec![],
            carnets: vec![],
            ingredients: vec![],
            etapes: vec![],
            est_favori: false,
            envie_cuisiner: false,
            created_at: il_y_a(3650.0),
            updated_at: il_y_a(3650.0),
        }
    }

    pub fn ingredient(
        nom: &str,
        quantite: Option<f32>,
        unite: Option<&str>,
        principal: bool,
    ) -> Ingredient {
        Ingredient {
            id: Uuid::new_v4(),
            recette_id: Uuid::nil(),
            nom: nom.to_owned(),
            quantite,
            unite: unite.map(str::to_owned),
            est_principal: principal,
            ordre: 0,
        }
    }

    pub fn etape(description: &str, preparable: bool, conservation_h: Option<u32>) -> Etape {
        Etape {
            id: Uuid::new_v4(),
            recette_id: Uuid::nil(),
            ordre: 0,
            description: description.to_owned(),
            preparable_avance: preparable,
            duree_conservation_h: conservation_h,
        }
    }

    pub fn slot(jour: JourSemaine, contenu: ContenuSlot, portions: u32) -> SlotPlan {
        SlotPlan {
            jour,
            moment: MomentRepas::Soir,
            contenu,
            portions,
        }
    }

    pub fn fixe(recette: &Recette) -> ContenuSlot {
        ContenuSlot::Fixe {
            recette_id: recette.id,
        }
    }

    pub fn plan(slots: Vec<SlotPlan>) -> PlanSemaine {
        PlanSemaine {
            id: Uuid::new_v4(),
            semaine: NaiveDate::from_ymd_opt(2026, 11, 23).unwrap(),
            gabarit_id: None,
            slots,
            valide: true,
            created_at: maintenant(),
        }
    }

    pub fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;
    use crate::models::JourSemaine;

    #[test]
    fn occurrences_ignore_vides_et_notes() {
        let r = recette("Tacos");
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&r), 2),
            slot(JourSemaine::Mardi, ContenuSlot::Vide, 2),
            slot(
                JourSemaine::Mercredi,
                ContenuSlot::Note {
                    texte: "Resto".into(),
                },
                2,
            ),
            slot(
                JourSemaine::Jeudi,
                ContenuSlot::Propose { recette_id: r.id },
                6,
            ),
        ]);
        let occ = occurrences(&p);
        assert_eq!(occ.len(), 2);
        assert_eq!(occ[1].portions, 6);
        assert!(approx(occ[0].ratio(&r), 0.5));
        assert!(approx(occ[1].ratio(&r), 1.5));
    }

    #[test]
    fn ratio_portions_nulles_vaut_un() {
        let r = recette("Chili");
        let o = Occurrence {
            recette_id: r.id,
            portions: 0,
        };
        assert!(approx(o.ratio(&r), 1.0));
    }
}
