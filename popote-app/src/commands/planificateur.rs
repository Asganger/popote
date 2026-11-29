//! Gabarits, plans de semaine, tirage, historique de scoring et vetos.

use chrono::Utc;
use popote_core::engine::scoring::{est_doublon_acceptation, tirer_recettes};
use popote_core::models::{
    ContexteTirage, EvenementScoring, GabaritSemaine, PlanSemaine, PlanSemaineSummary,
    RecetteSummary, ResultatScoring, VetoIngredient,
};
use popote_core::texte::normaliser;
use tauri::State;

use super::{parse_date, parse_id, Resultat};
use crate::state::AppState;

#[tauri::command(async)]
pub fn popote_list_gabarits(state: State<'_, AppState>) -> Resultat<Vec<GabaritSemaine>> {
    state.storage.list_gabarits()
}

#[tauri::command(async)]
pub fn popote_save_gabarit(
    state: State<'_, AppState>,
    gabarit: GabaritSemaine,
) -> Resultat<String> {
    Ok(state.storage.save_gabarit(&gabarit)?.to_string())
}

#[tauri::command(async)]
pub fn popote_delete_gabarit(state: State<'_, AppState>, id: String) -> Resultat<()> {
    state.storage.delete_gabarit(parse_id(&id)?)
}

/// `semaine`: n'importe quelle date `AAAA-MM-JJ` de la semaine visée.
#[tauri::command(async)]
pub fn popote_get_plan_semaine(
    state: State<'_, AppState>,
    semaine: String,
) -> Resultat<Option<PlanSemaine>> {
    state.storage.get_plan_semaine(parse_date(&semaine)?)
}

#[tauri::command(async)]
pub fn popote_list_plans_semaine(state: State<'_, AppState>) -> Resultat<Vec<PlanSemaineSummary>> {
    state.storage.list_plans_semaine()
}

#[tauri::command(async)]
pub fn popote_save_plan_semaine(state: State<'_, AppState>, plan: PlanSemaine) -> Resultat<()> {
    state.storage.save_plan_semaine(&plan)
}

#[tauri::command(async)]
pub fn popote_tirer_recette(
    state: State<'_, AppState>,
    contexte: ContexteTirage,
) -> Resultat<Vec<RecetteSummary>> {
    tirer(&state, contexte, Some(graine_aleatoire()))
}

/// Graine du bruit de variété: change à chaque tirage.
fn graine_aleatoire() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // RandomState est initialisé avec des clés aléatoires du système.
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    h.finish()
}

/// Tirage avec les préférences du profil actif. Les vetos actifs en base
/// s'ajoutent à ceux du contexte: le frontend n'a pas à les fournir.
/// `graine`: bruit de variété (voir `engine::scoring`); `None` = déterministe.
pub fn tirer(
    state: &AppState,
    mut contexte: ContexteTirage,
    graine: Option<u64>,
) -> Resultat<Vec<RecetteSummary>> {
    for veto in state.storage.list_vetos_actifs()? {
        let terme = normaliser(&veto.terme);
        if !contexte.vetos_actifs.iter().any(|t| normaliser(t) == terme) {
            contexte.vetos_actifs.push(veto.terme);
        }
    }
    let profil = state.profil_actif()?;
    let candidats = tirer_recettes(
        &*state.storage,
        &contexte,
        &profil.prefs,
        Utc::now(),
        graine,
    )?;
    Ok(candidats.into_iter().map(|c| c.recette).collect())
}

#[tauri::command(async)]
pub fn popote_enregistrer_evenement(
    state: State<'_, AppState>,
    evt: EvenementScoring,
) -> Resultat<()> {
    enregistrer_evenement(&state, &evt).map(|_| ())
}

/// Enregistre un événement de scoring, sauf une acceptation déjà connue pour
/// le même slot (même recette, même date de repas, même moment): rouvrir puis
/// revalider un plan ne compte pas deux fois ses repas. Retourne `false` si
/// l'événement a été ignoré comme doublon.
pub fn enregistrer_evenement(state: &AppState, evt: &EvenementScoring) -> Resultat<bool> {
    if evt.resultat == ResultatScoring::Accepte {
        // Fenêtre couvrant la date du repas (une date future est toujours incluse).
        let jours = (Utc::now() - evt.timestamp).num_days().max(0) as u32 + 2;
        let historique = state
            .storage
            .get_historique_recette(evt.recette_id, jours)?;
        if est_doublon_acceptation(evt, &historique) {
            return Ok(false);
        }
    }
    state.storage.save_evenement_scoring(evt)?;
    Ok(true)
}

/// Vetos actifs (non expirés).
#[tauri::command(async)]
pub fn popote_list_vetos(state: State<'_, AppState>) -> Resultat<Vec<VetoIngredient>> {
    state.storage.list_vetos_actifs()
}

#[tauri::command(async)]
pub fn popote_save_veto(state: State<'_, AppState>, veto: VetoIngredient) -> Resultat<String> {
    Ok(state.storage.save_veto(&veto)?.to_string())
}

#[tauri::command(async)]
pub fn popote_delete_veto(state: State<'_, AppState>, id: String) -> Resultat<()> {
    state.storage.delete_veto(parse_id(&id)?)
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Local};
    use popote_core::models::{ProfilUtilisateur, VetoIngredient};
    use uuid::Uuid;

    use super::*;
    use crate::commands::fixtures::{etat, recette};

    fn contexte() -> ContexteTirage {
        ContexteTirage {
            slot_jour: 2,
            slot_moment: "soir".into(),
            categories_autorisees: vec![],
            tags_autorises: vec![],
            frequence_min_jours: None,
            frequence_max_jours: None,
            recettes_deja_planifiees: vec![],
            temperature_c: None,
            pluie: false,
            vetos_actifs: vec![],
            ingredients_frigo: vec![],
            top_n: 3,
        }
    }

    #[test]
    fn tirage_applique_les_vetos_en_base() {
        let state = etat();
        state
            .storage
            .save_recette(&recette("Aaa crevettes", "Crevettes"))
            .unwrap();
        state
            .storage
            .save_recette(&recette("Bbb poulet", "Poulet"))
            .unwrap();

        let noms = |res: Vec<RecetteSummary>| res.into_iter().map(|r| r.nom).collect::<Vec<_>>();
        assert_eq!(
            noms(tirer(&state, contexte(), None).unwrap()),
            ["Aaa crevettes", "Bbb poulet"]
        );

        state
            .storage
            .save_veto(&VetoIngredient {
                id: Uuid::nil(),
                terme: "Crevette".into(),
                expire_le: Local::now().date_naive() + Duration::days(2),
                created_at: Utc::now(),
            })
            .unwrap();
        assert_eq!(
            noms(tirer(&state, contexte(), None).unwrap()),
            ["Bbb poulet", "Aaa crevettes"]
        );

        // Le même veto déjà présent dans le contexte n'est pas dupliqué.
        let ctx = ContexteTirage {
            vetos_actifs: vec!["crevette".into()],
            ingredients_frigo: vec![],
            ..contexte()
        };
        assert_eq!(
            noms(tirer(&state, ctx, None).unwrap()),
            ["Bbb poulet", "Aaa crevettes"]
        );
    }

    #[test]
    fn tirage_utilise_le_profil_actif() {
        let state = etat();
        let mut profil: ProfilUtilisateur = state.profil_actif().unwrap();
        profil.prefs.poids_chevauchement = 1.0;
        state.storage.save_profil(&profil).unwrap();
        assert_eq!(state.profil_actif().unwrap().prefs.poids_chevauchement, 1.0);
        assert!(tirer(&state, contexte(), None).unwrap().is_empty());
    }

    #[test]
    fn revalidation_ignore_les_acceptations_deja_enregistrees() {
        let state = etat();
        let id = state
            .storage
            .save_recette(&recette("Chili", "Haricots"))
            .unwrap();
        let evt = |resultat: ResultatScoring| EvenementScoring {
            id: Uuid::new_v4(),
            recette_id: id,
            timestamp: Utc::now() + Duration::days(3),
            jour_semaine: 2,
            moment: "soir".into(),
            semaine_mois: 1,
            mois: 12,
            temperature_c: None,
            raison_rejet: None,
            resultat,
        };
        assert!(enregistrer_evenement(&state, &evt(ResultatScoring::Accepte)).unwrap());
        assert!(!enregistrer_evenement(&state, &evt(ResultatScoring::Accepte)).unwrap());
        assert_eq!(
            state.storage.get_historique_recette(id, 1).unwrap().len(),
            1
        );
    }
}
