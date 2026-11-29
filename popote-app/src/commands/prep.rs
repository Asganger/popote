//! Préparation d'avance.

use popote_core::engine::prep::{generer_plan_prep, PlanPrep};
use tauri::State;

use super::{parse_id, Resultat};
use crate::state::AppState;

#[tauri::command(async)]
pub fn popote_generer_plan_prep(state: State<'_, AppState>, plan_id: String) -> Resultat<PlanPrep> {
    generer_plan_prep(&*state.storage, parse_id(&plan_id)?)
}
