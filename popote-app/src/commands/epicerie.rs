//! Liste d'épicerie.

use chrono::Utc;
use popote_core::engine::epicerie::{exporter_texte, generer_liste_epicerie, OptionsEpicerie};
use popote_core::models::ListeEpicerie;
use popote_core::PopotError;
use tauri::State;
use uuid::Uuid;

use super::{parse_id, Resultat};
use crate::state::AppState;

#[tauri::command(async)]
pub fn popote_generer_liste_epicerie(
    state: State<'_, AppState>,
    plan_id: String,
    options: Option<OptionsEpicerie>,
) -> Resultat<ListeEpicerie> {
    generer(&state, parse_id(&plan_id)?, &options.unwrap_or_default())
}

/// Génère (ou régénère) la liste du plan et la sauvegarde. Les cases cochées
/// et les items manuels d'une liste existante sont conservés.
pub fn generer(
    state: &AppState,
    plan_id: Uuid,
    options: &OptionsEpicerie,
) -> Resultat<ListeEpicerie> {
    let liste = generer_liste_epicerie(&*state.storage, plan_id, options, Utc::now())?;
    state.storage.save_liste_epicerie(&liste)?;
    Ok(liste)
}

/// Liste déjà générée pour un plan, sans la régénérer.
#[tauri::command(async)]
pub fn popote_get_liste_epicerie(
    state: State<'_, AppState>,
    plan_id: String,
) -> Resultat<Option<ListeEpicerie>> {
    state.storage.get_liste_epicerie(parse_id(&plan_id)?)
}

#[tauri::command(async)]
pub fn popote_save_liste_epicerie(
    state: State<'_, AppState>,
    liste: ListeEpicerie,
) -> Resultat<()> {
    state.storage.save_liste_epicerie(&liste)
}

#[tauri::command(async)]
pub fn popote_export_texte_epicerie(
    state: State<'_, AppState>,
    liste_id: String,
) -> Resultat<String> {
    export_texte(&state, parse_id(&liste_id)?)
}

/// Le storage indexe les listes par plan: on cherche la liste parmi les
/// plans existants (quelques dizaines au plus).
pub fn export_texte(state: &AppState, liste_id: Uuid) -> Resultat<String> {
    for plan in state.storage.list_plans_semaine()? {
        if let Some(liste) = state.storage.get_liste_epicerie(plan.id)? {
            if liste.id == liste_id {
                return Ok(exporter_texte(&liste));
            }
        }
    }
    Err(PopotError::Introuvable {
        entite: "liste d'épicerie",
        id: liste_id.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::fixtures::{etat, plan, recette};

    #[test]
    fn generer_sauvegarde_puis_exporter() {
        let state = etat();
        let rid = state
            .storage
            .save_recette(&recette("Chili", "Haricots rouges"))
            .unwrap();
        let p = plan(rid);
        state.storage.save_plan_semaine(&p).unwrap();

        let liste = generer(&state, p.id, &OptionsEpicerie::default()).unwrap();
        assert_eq!(liste.items.len(), 1);
        let sauvee = state.storage.get_liste_epicerie(p.id).unwrap().unwrap();
        assert_eq!(sauvee.id, liste.id);

        let texte = export_texte(&state, liste.id).unwrap();
        assert!(texte.contains("[ ] Haricots rouges — 400 g"), "{texte}");

        assert!(matches!(
            export_texte(&state, Uuid::new_v4()),
            Err(PopotError::Introuvable { .. })
        ));
        assert!(matches!(
            generer(&state, Uuid::new_v4(), &OptionsEpicerie::default()),
            Err(PopotError::Introuvable { .. })
        ));
    }
}
