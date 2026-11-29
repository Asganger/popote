//! Recettes, catégories, tags et carnets.

use chrono::Utc;
use popote_core::import::texte::{importer, RecetteImportee};
use popote_core::import::url::importer_html;
use popote_core::models::{
    Carnet, Categorie, EvenementScoring, FiltreRecette, Recette, RecetteSummary, ResultatScoring,
    Tag,
};
use popote_core::PopotError;
use tauri::State;

use super::{parse_id, Resultat};
use crate::state::AppState;

#[tauri::command(async)]
pub fn popote_list_recettes(
    state: State<'_, AppState>,
    filtre: Option<FiltreRecette>,
) -> Resultat<Vec<RecetteSummary>> {
    state.storage.list_recettes(&filtre.unwrap_or_default())
}

#[tauri::command(async)]
pub fn popote_get_recette(state: State<'_, AppState>, id: String) -> Resultat<Recette> {
    state.storage.get_recette(parse_id(&id)?)
}

/// Retourne l'id (créé si la recette arrive avec un id nul).
#[tauri::command(async)]
pub fn popote_save_recette(state: State<'_, AppState>, recette: Recette) -> Resultat<String> {
    Ok(state.storage.save_recette(&recette)?.to_string())
}

#[tauri::command(async)]
pub fn popote_delete_recette(state: State<'_, AppState>, id: String) -> Resultat<()> {
    state.storage.delete_recette(parse_id(&id)?)
}

/// Analyse un texte (ou du HTML) collé. La recette retournée n'est pas
/// sauvegardée: l'utilisateur la relit dans l'éditeur. La langue détectée
/// et le texte analysé permettent de proposer une traduction.
#[tauri::command(async)]
pub fn popote_import_texte(texte: String) -> Resultat<RecetteImportee> {
    importer(&texte, Utc::now())
}

/// Traduit un texte en français avec DeepL, avec la clé du profil actif.
#[tauri::command(async)]
pub fn popote_traduire_texte(state: State<'_, AppState>, texte: String) -> Resultat<String> {
    traduire_texte(&state, &texte)
}

pub fn traduire_texte(state: &AppState, texte: &str) -> Resultat<String> {
    let cle = state
        .profil_actif()?
        .prefs
        .deepl_api_key
        .filter(|c| !c.trim().is_empty())
        .ok_or_else(|| PopotError::Validation("Aucune clé DeepL configurée".to_owned()))?;
    crate::deepl::traduire(&cle, texte)
}

/// Télécharge une page de recette et l'analyse (JSON-LD schema.org, sinon
/// texte de la page). Comme pour l'import texte, rien n'est sauvegardé.
#[tauri::command(async)]
pub fn popote_import_url(url: String) -> Resultat<RecetteImportee> {
    let url = crate::reseau::valider_url(&url)?;
    let html = crate::reseau::telecharger_texte(&url)?;
    importer_html(&html, &url, Utc::now())
}

#[tauri::command(async)]
pub fn popote_get_historique_rejets_recette(
    state: State<'_, AppState>,
    id: String,
) -> Resultat<Vec<EvenementScoring>> {
    historique_rejets(&state, &id)
}

/// Tous les refus d'une recette, du plus récent au plus ancien.
pub fn historique_rejets(state: &AppState, id: &str) -> Resultat<Vec<EvenementScoring>> {
    let historique = state
        .storage
        .get_historique_recette(parse_id(id)?, u32::MAX)?;
    Ok(historique
        .into_iter()
        .filter(|e| e.resultat == ResultatScoring::Refuse)
        .collect())
}

#[tauri::command(async)]
pub fn popote_list_categories(state: State<'_, AppState>) -> Resultat<Vec<Categorie>> {
    state.storage.list_categories()
}

/// Idempotent: un nom existant retourne l'id existant.
#[tauri::command(async)]
pub fn popote_save_categorie(state: State<'_, AppState>, nom: String) -> Resultat<String> {
    Ok(state.storage.save_categorie(&nom)?.to_string())
}

#[tauri::command(async)]
pub fn popote_list_tags(state: State<'_, AppState>) -> Resultat<Vec<Tag>> {
    state.storage.list_tags()
}

/// Idempotent: un nom existant retourne l'id existant.
#[tauri::command(async)]
pub fn popote_save_tag(state: State<'_, AppState>, nom: String) -> Resultat<String> {
    Ok(state.storage.save_tag(&nom)?.to_string())
}

#[tauri::command(async)]
pub fn popote_list_carnets(state: State<'_, AppState>) -> Resultat<Vec<Carnet>> {
    state.storage.list_carnets()
}

#[tauri::command(async)]
pub fn popote_get_carnet(state: State<'_, AppState>, id: String) -> Resultat<Carnet> {
    state.storage.get_carnet(parse_id(&id)?)
}

#[tauri::command(async)]
pub fn popote_save_carnet(state: State<'_, AppState>, carnet: Carnet) -> Resultat<String> {
    Ok(state.storage.save_carnet(&carnet)?.to_string())
}

#[tauri::command(async)]
pub fn popote_delete_carnet(state: State<'_, AppState>, id: String) -> Resultat<()> {
    state.storage.delete_carnet(parse_id(&id)?)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use popote_core::models::{EvenementScoring, RaisonRejet, ResultatScoring};
    use uuid::Uuid;

    use super::*;
    use crate::commands::fixtures::{etat, recette};

    #[test]
    fn historique_ne_garde_que_les_refus() {
        let state = etat();
        let id = state
            .storage
            .save_recette(&recette("Foie", "Foie de veau"))
            .unwrap();
        for (resultat, raison) in [
            (ResultatScoring::Accepte, None),
            (ResultatScoring::Refuse, Some(RaisonRejet::Ingredient)),
        ] {
            state
                .storage
                .save_evenement_scoring(&EvenementScoring {
                    id: Uuid::nil(),
                    recette_id: id,
                    timestamp: Utc::now(),
                    jour_semaine: 0,
                    moment: "soir".into(),
                    semaine_mois: 1,
                    mois: 11,
                    temperature_c: None,
                    resultat,
                    raison_rejet: raison,
                })
                .unwrap();
        }
        let refus = historique_rejets(&state, &id.to_string()).unwrap();
        assert_eq!(refus.len(), 1);
        assert_eq!(refus[0].raison_rejet, Some(RaisonRejet::Ingredient));
        assert!(historique_rejets(&state, "pas-un-uuid").is_err());
    }
}

#[cfg(test)]
mod tests_reseau {
    /// Vérification manuelle avec un vrai site: `cargo test -p popote-app -- --ignored import_url_reel`.
    #[test]
    #[ignore = "accès réseau"]
    fn import_url_reel() {
        let url = std::env::var("POPOTE_URL_TEST").unwrap_or_else(|_| {
            "https://www.allrecipes.com/recipe/24074/alysias-basic-meat-lasagna/".into()
        });
        let r = super::popote_import_url(url).unwrap().recette;
        println!(
            "{} — {} portions, {:?}/{:?} min, {} ingrédients, {} étapes",
            r.nom,
            r.portions_base,
            r.temps_prep_min,
            r.temps_cuisson_min,
            r.ingredients.len(),
            r.etapes.len()
        );
        for i in &r.ingredients {
            println!("  {:?} {:?} {}", i.quantite, i.unite, i.nom);
        }
        assert!(!r.ingredients.is_empty());
    }
}

#[cfg(test)]
mod tests_traduction {
    use popote_core::models::ProfilPrefs;
    use popote_core::PopotError;

    use super::traduire_texte;
    use crate::commands::fixtures::etat;

    #[test]
    fn sans_cle_deepl() {
        let state = etat();
        assert!(matches!(
            traduire_texte(&state, "Hello"),
            Err(PopotError::Validation(m)) if m == "Aucune clé DeepL configurée"
        ));
        // Une clé vide compte comme absente.
        let mut profil = state.profil_actif().unwrap();
        profil.prefs = ProfilPrefs {
            deepl_api_key: Some("  ".into()),
            ..ProfilPrefs::default()
        };
        state.storage.save_profil(&profil).unwrap();
        assert!(matches!(
            traduire_texte(&state, "Hello"),
            Err(PopotError::Validation(_))
        ));
    }
}
