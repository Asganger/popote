//! Profils utilisateurs (2 profils locaux, sans authentification).

use popote_core::models::ProfilUtilisateur;
use tauri::State;

use super::{parse_id, Resultat};
use crate::state::AppState;

#[tauri::command(async)]
pub fn popote_list_profils(state: State<'_, AppState>) -> Resultat<Vec<ProfilUtilisateur>> {
    state.storage.list_profils()
}

#[tauri::command(async)]
pub fn popote_get_profil_actif(state: State<'_, AppState>) -> Resultat<ProfilUtilisateur> {
    state.profil_actif()
}

/// Le choix est mémorisé entre deux lancements.
#[tauri::command(async)]
pub fn popote_set_profil_actif(state: State<'_, AppState>, id: String) -> Resultat<()> {
    state.set_profil_actif(parse_id(&id)?)
}

#[tauri::command(async)]
pub fn popote_save_profil(state: State<'_, AppState>, profil: ProfilUtilisateur) -> Resultat<()> {
    state.storage.save_profil(&profil).map(|_| ())
}
