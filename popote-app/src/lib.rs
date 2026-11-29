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

/// Schéma des photos: `popote://<photo_path encodé>`, soit
/// `http://popote.localhost/<photo_path encodé>` sous Windows (le frontend
/// l'obtient par `convertFileSrc(photo_path, "popote")`).
pub const SCHEMA_PHOTOS: &str = "popote";

/// Sert une photo d'après son `photo_path` (relatif `photos/<fichier>` ou
/// ancien chemin absolu), seulement si elle est dans le dossier des photos.
/// La requête (`?v=…`, contournement du cache) est ignorée.
fn servir_photo<R: tauri::Runtime>(
    contexte: tauri::UriSchemeContext<'_, R>,
    requete: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let photo_path =
        commands::fichiers::decoder_pourcents(requete.uri().path().trim_start_matches('/'));
    let fichier = contexte
        .app_handle()
        .try_state::<state::AppState>()
        .and_then(|s| s.fichier_photo(&photo_path));
    let contenu = fichier.as_deref().and_then(|f| std::fs::read(f).ok());
    let reponse = tauri::http::Response::builder();
    let reponse = match (contenu, fichier) {
        (Some(octets), Some(f)) => {
            let type_mime = match f
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                _ => "image/jpeg",
            };
            reponse
                .status(200)
                .header(tauri::http::header::CONTENT_TYPE, type_mime)
                .body(octets)
        }
        _ => reponse.status(404).body(Vec::new()),
    };
    reponse.unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Mises à jour (release seulement): au démarrage, interroge l'endpoint
/// GitHub Releases (`plugins.updater` de `tauri.conf.json`). Si une version
/// plus récente est publiée, une boîte de dialogue propose de l'installer;
/// sur « Installer », l'installateur signé est téléchargé, sa signature
/// vérifiée avec la clé publique, puis lancé (Popote se ferme et redémarre).
/// Hors ligne, endpoint introuvable ou signature invalide: rien ne s'affiche,
/// l'application reste utilisable. Fil séparé: le démarrage n'attend pas.
#[cfg(not(debug_assertions))]
fn verifier_mise_a_jour(app: tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    use tauri_plugin_updater::UpdaterExt;

    std::thread::spawn(move || {
        let Ok(updater) = app.updater() else {
            return;
        };
        let Ok(Some(maj)) = tauri::async_runtime::block_on(updater.check()) else {
            return;
        };
        let installer = app
            .dialog()
            .message(format!(
                "La version {} de Popote est disponible (version installée : {}).\n\n\
                 L'installer maintenant ? Popote se fermera puis redémarrera; \
                 vos recettes et vos données sont conservées.",
                maj.version, maj.current_version
            ))
            .title("Mise à jour disponible")
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Installer".to_owned(),
                "Plus tard".to_owned(),
            ))
            .blocking_show();
        if !installer {
            return;
        }
        match tauri::async_runtime::block_on(maj.download_and_install(|_, _| {}, || {})) {
            Ok(()) => app.restart(),
            Err(e) => {
                app.dialog()
                    .message(format!("La mise à jour a échoué : {e}"))
                    .title("Mise à jour")
                    .kind(MessageDialogKind::Error)
                    .blocking_show();
            }
        }
    });
}

/// Lance l'application (fenêtre principale).
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol(SCHEMA_PHOTOS, servir_photo);
    #[cfg(debug_assertions)]
    let builder = builder.on_page_load(ramener_au_premier_plan);

    let resultat = builder
        .setup(|app| {
            app.manage(crate::donnees::ouvrir_etat()?);
            #[cfg(not(debug_assertions))]
            verifier_mise_a_jour(app.handle().clone());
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
