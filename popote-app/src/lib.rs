//! Application Tauri Popote. La bibliothèque porte tout le code (commandes,
//! OCR, état); `main.rs` ne fait que lancer [`run`], et l'outil
//! `examples/popote-import.rs` réutilise l'OCR et le stockage.

pub mod commands;
pub mod deepl;
pub mod donnees;
pub mod meteo;
pub mod ocr;
pub mod reseau;
pub mod state;

use tauri::Manager;

use crate::commands::{epicerie, planificateur, prep, profils, recettes};

/// En développement seulement: à chaque (re)chargement de la page, la
/// fenêtre est restaurée et ramenée au premier plan. Windows refuse souvent
/// `set_focus` seul (anti vol de focus); le passage bref en « toujours au
/// premier plan » contourne cette protection.
#[cfg(debug_assertions)]
fn ramener_au_premier_plan<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    chargement: &tauri::webview::PageLoadPayload<'_>,
) {
    if matches!(chargement.event(), tauri::webview::PageLoadEvent::Finished) {
        let fenetre = webview.window();
        // Échecs ignorés: simple confort de développement.
        let _ = fenetre.unminimize();
        let _ = fenetre.show();
        let _ = fenetre.set_always_on_top(true);
        let _ = fenetre.set_focus();
        let _ = fenetre.set_always_on_top(false);
    }
}

/// Lance l'application (fenêtre principale).
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    #[cfg(debug_assertions)]
    let builder = builder.on_page_load(ramener_au_premier_plan);

    let resultat = builder
        .setup(|app| {
            app.manage(crate::donnees::ouvrir_etat()?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Recettes, catégories, tags, carnets
            recettes::popote_list_recettes,
            recettes::popote_get_recette,
            recettes::popote_save_recette,
            recettes::popote_delete_recette,
            recettes::popote_choisir_photo,
            recettes::popote_supprimer_photo,
            recettes::popote_import_texte,
            recettes::popote_import_url,
            recettes::popote_traduire_texte,
            commands::fichiers::popote_ouvrir_fichier,
            commands::fichiers::popote_apercu_fichier,
            commands::fichiers::popote_lire_pages,
            recettes::popote_get_historique_rejets_recette,
            recettes::popote_list_categories,
            recettes::popote_save_categorie,
            recettes::popote_list_tags,
            recettes::popote_save_tag,
            recettes::popote_list_carnets,
            recettes::popote_get_carnet,
            recettes::popote_save_carnet,
            recettes::popote_delete_carnet,
            // Planificateur et vetos
            planificateur::popote_list_gabarits,
            planificateur::popote_save_gabarit,
            planificateur::popote_delete_gabarit,
            planificateur::popote_get_plan_semaine,
            planificateur::popote_list_plans_semaine,
            planificateur::popote_save_plan_semaine,
            planificateur::popote_tirer_recette,
            planificateur::popote_enregistrer_evenement,
            planificateur::popote_list_vetos,
            planificateur::popote_save_veto,
            planificateur::popote_delete_veto,
            // Épicerie
            epicerie::popote_generer_liste_epicerie,
            epicerie::popote_get_liste_epicerie,
            epicerie::popote_save_liste_epicerie,
            epicerie::popote_export_texte_epicerie,
            // Préparation
            prep::popote_generer_plan_prep,
            // Météo
            commands::meteo::popote_get_lieu_meteo,
            commands::meteo::popote_set_lieu_meteo,
            commands::meteo::popote_meteo_semaine,
            // Profils
            profils::popote_list_profils,
            profils::popote_get_profil_actif,
            profils::popote_set_profil_actif,
            profils::popote_save_profil,
        ])
        .run(tauri::generate_context!());

    if let Err(erreur) = resultat {
        eprintln!("Popote n'a pas pu démarrer: {erreur}");
        std::process::exit(1);
    }
}
