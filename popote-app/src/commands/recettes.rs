//! Recettes, catégories, tags et carnets.

use chrono::Utc;
use popote_core::import::texte::{importer, RecetteImportee};
use popote_core::import::url::importer_html;
use popote_core::models::{
    Carnet, Categorie, EvenementScoring, FiltreRecette, Recette, RecetteSummary, ResultatScoring,
    Tag,
};
use popote_core::PopotError;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

use super::{parse_id, Resultat};
use crate::state::{AppState, PREFIXE_PHOTO};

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
    supprimer_recette(&state, parse_id(&id)?)
}

/// Supprime la recette, puis sa photo.
pub fn supprimer_recette(state: &AppState, id: Uuid) -> Resultat<()> {
    let photo = state
        .storage
        .get_recette(id)
        .ok()
        .and_then(|r| r.photo_path);
    state.storage.delete_recette(id)?;
    if let Some(photo) = photo {
        supprimer_fichier_photo(state, &photo)?;
    }
    Ok(())
}

// --- Photos -------------------------------------------------------------------

/// Formats acceptés pour la photo d'une recette (extension, en minuscules).
const EXTENSIONS_PHOTO: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Ouvre le sélecteur de fichier natif, copie l'image choisie dans le
/// dossier des photos (`<uuid de la recette>.<ext>`) et l'enregistre sur la
/// recette, qui doit déjà exister. Retourne le `photo_path` enregistré
/// (`photos/<uuid>.<ext>`, relatif au dossier de données); si l'utilisateur
/// annule, le `photo_path` actuel (éventuellement `null`).
#[tauri::command(async)]
pub fn popote_choisir_photo(
    app: AppHandle,
    window: Window,
    state: State<'_, AppState>,
    recette_id: String,
) -> Resultat<Option<String>> {
    let id = parse_id(&recette_id)?;
    let actuelle = state.storage.get_recette(id)?.photo_path;
    let choix = app
        .dialog()
        .file()
        .set_title("Photo de la recette")
        .add_filter("Images", EXTENSIONS_PHOTO)
        .set_parent(&window)
        .blocking_pick_file();
    let Some(choix) = choix else {
        return Ok(actuelle);
    };
    let source = choix
        .into_path()
        .map_err(|_| PopotError::Validation("Fichier choisi illisible".to_owned()))?;
    installer_photo(&state, id, &source).map(Some)
}

/// Supprime le fichier de la photo et remet `photo_path` à `null`.
#[tauri::command(async)]
pub fn popote_supprimer_photo(state: State<'_, AppState>, recette_id: String) -> Resultat<()> {
    retirer_photo(&state, parse_id(&recette_id)?)
}

/// Copie `source` comme photo de la recette `id` et l'enregistre. Une photo
/// précédente d'une autre extension est supprimée.
pub fn installer_photo(state: &AppState, id: Uuid, source: &Path) -> Resultat<String> {
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| EXTENSIONS_PHOTO.contains(&e.as_str()))
        .ok_or_else(|| {
            PopotError::Validation(
                "Format d'image non pris en charge (JPEG, PNG ou WebP)".to_owned(),
            )
        })?;
    let cible = state.dossier_photos()?.join(format!("{id}.{extension}"));
    // Choisir la photo déjà en place ne doit pas la copier sur elle-même.
    let meme_fichier = matches!(
        (fs::canonicalize(source), fs::canonicalize(&cible)),
        (Ok(a), Ok(b)) if a == b
    );
    let octets = if meme_fichier {
        None
    } else {
        Some(fs::read(source)?)
    };
    enregistrer_photo(state, id, octets.as_deref(), &extension)
}

/// Écrit `octets` (s'il y en a) comme photo de la recette `id`
/// (`photos/<uuid>.<extension>`) et l'enregistre sur la recette, qui doit
/// exister. Une photo précédente d'une autre extension est supprimée.
/// Retourne le `photo_path` enregistré.
pub fn enregistrer_photo(
    state: &AppState,
    id: Uuid,
    octets: Option<&[u8]>,
    extension: &str,
) -> Resultat<String> {
    let mut recette = state.storage.get_recette(id)?;
    let nom = format!("{id}.{extension}");
    if let Some(octets) = octets {
        fs::write(state.dossier_photos()?.join(&nom), octets)?;
    }
    let chemin = format!("{PREFIXE_PHOTO}{nom}");
    if let Some(ancienne) = recette.photo_path.as_deref() {
        let meme = state.fichier_photo(ancienne) == state.fichier_photo(&chemin);
        if !meme {
            supprimer_fichier_photo(state, ancienne)?;
        }
    }
    recette.photo_path = Some(chemin.clone());
    state.storage.save_recette(&recette)?;
    Ok(chemin)
}

/// Retire la photo de la recette `id` (fichier compris).
pub fn retirer_photo(state: &AppState, id: Uuid) -> Resultat<()> {
    let mut recette = state.storage.get_recette(id)?;
    let Some(photo) = recette.photo_path.take() else {
        return Ok(());
    };
    supprimer_fichier_photo(state, &photo)?;
    state.storage.save_recette(&recette)?;
    Ok(())
}

/// Supprime le fichier d'une photo seulement s'il est dans le dossier des
/// photos: un `photo_path` pointant ailleurs n'appartient pas à Popote.
fn supprimer_fichier_photo(state: &AppState, photo_path: &str) -> Resultat<()> {
    if let Some(fichier) = state.fichier_photo(photo_path).filter(|f| f.is_file()) {
        fs::remove_file(fichier)?;
    }
    Ok(())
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
mod tests_photos {
    use std::fs;

    use popote_core::PopotError;

    use super::{installer_photo, retirer_photo, supprimer_recette};
    use crate::commands::fixtures::recette;
    use crate::state::{AppState, DOSSIER_PHOTOS};

    #[test]
    fn choisir_remplacer_et_supprimer_la_photo() {
        let donnees = tempfile::tempdir().unwrap();
        let sources = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(donnees.path()).unwrap();
        let id = state
            .storage
            .save_recette(&recette("Tarte", "Pommes"))
            .unwrap();
        let photos = donnees.path().join(DOSSIER_PHOTOS);

        let png = sources.path().join("tarte.PNG");
        fs::write(&png, b"png").unwrap();
        // Chemin enregistré relatif au dossier de données.
        let chemin = installer_photo(&state, id, &png).unwrap();
        assert_eq!(chemin, format!("photos/{id}.png"));
        let fichier = photos.join(format!("{id}.png"));
        assert_eq!(fs::read(&fichier).unwrap(), b"png");
        assert!(png.exists(), "l'original est copié, pas déplacé");
        assert_eq!(
            state.storage.get_recette(id).unwrap().photo_path.as_deref(),
            Some(chemin.as_str())
        );

        // Nouvelle photo d'une autre extension: l'ancienne disparaît.
        let jpg = sources.path().join("tarte.jpeg");
        fs::write(&jpg, b"jpg").unwrap();
        let chemin_jpg = installer_photo(&state, id, &jpg).unwrap();
        assert_eq!(chemin_jpg, format!("photos/{id}.jpeg"));
        assert!(!fichier.exists());
        let fichier_jpg = photos.join(format!("{id}.jpeg"));

        // Choisir la photo déjà en place la conserve.
        installer_photo(&state, id, &fichier_jpg).unwrap();
        assert_eq!(fs::read(&fichier_jpg).unwrap(), b"jpg");

        retirer_photo(&state, id).unwrap();
        assert!(!fichier_jpg.exists());
        assert_eq!(state.storage.get_recette(id).unwrap().photo_path, None);
        retirer_photo(&state, id).unwrap(); // sans photo: rien à faire
    }

    #[test]
    fn formats_et_recettes_refuses() {
        let donnees = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(donnees.path()).unwrap();
        let id = state
            .storage
            .save_recette(&recette("Tarte", "Pommes"))
            .unwrap();
        let gif = donnees.path().join("x.gif");
        fs::write(&gif, b"gif").unwrap();
        assert!(matches!(
            installer_photo(&state, id, &gif),
            Err(PopotError::Validation(_))
        ));
        let png = donnees.path().join("x.png");
        fs::write(&png, b"png").unwrap();
        assert!(matches!(
            installer_photo(&state, uuid::Uuid::new_v4(), &png),
            Err(PopotError::Introuvable { .. })
        ));
    }

    #[test]
    fn chemins_de_photo_acceptes() {
        let donnees = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(donnees.path()).unwrap();
        let photos = donnees.path().join(DOSSIER_PHOTOS);
        assert_eq!(
            state.fichier_photo("photos/a.jpg"),
            Some(photos.join("a.jpg"))
        );
        assert_eq!(
            state.fichier_photo("photos\\a.jpg"),
            Some(photos.join("a.jpg"))
        );
        let absolu = photos.join("b.png");
        assert_eq!(
            state.fichier_photo(&absolu.to_string_lossy()),
            Some(absolu.clone())
        );
        for refuse in [
            "photos/../popote.db",
            "photos/",
            "photos/x/y.jpg",
            "../photos/a.jpg",
            "a.jpg",
        ] {
            assert_eq!(state.fichier_photo(refuse), None, "{refuse}");
        }
        let ailleurs = donnees.path().join("ailleurs.jpg");
        assert_eq!(state.fichier_photo(&ailleurs.to_string_lossy()), None);
    }

    #[test]
    fn photo_hors_dossier_jamais_supprimee() {
        let donnees = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(donnees.path()).unwrap();
        let externe = donnees.path().join("ma-photo.jpg");
        fs::write(&externe, b"jpg").unwrap();
        let mut r = recette("Tarte", "Pommes");
        r.photo_path = Some(externe.to_string_lossy().into_owned());
        let id = state.storage.save_recette(&r).unwrap();
        retirer_photo(&state, id).unwrap();
        assert!(externe.exists());
        assert_eq!(state.storage.get_recette(id).unwrap().photo_path, None);
    }

    #[test]
    fn supprimer_la_recette_supprime_sa_photo() {
        let donnees = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(donnees.path()).unwrap();
        let id = state
            .storage
            .save_recette(&recette("Tarte", "Pommes"))
            .unwrap();
        let png = donnees.path().join("x.png");
        fs::write(&png, b"png").unwrap();
        let chemin = installer_photo(&state, id, &png).unwrap();
        let fichier = state.fichier_photo(&chemin).unwrap();
        assert!(fichier.is_file());
        supprimer_recette(&state, id).unwrap();
        assert!(!fichier.exists());
        assert!(state.storage.get_recette(id).is_err());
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
