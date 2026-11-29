//! Dossier de données de Popote: `%APPDATA%\Popote` (base SQLite, profil
//! actif, lieu météo, photos). Créé au premier lancement.
//!
//! Les versions précédentes utilisaient le dossier de l'identifiant Tauri
//! (`%APPDATA%\local.popote.desktop`). S'il contient une base et que le
//! nouveau dossier n'en a pas encore, son contenu y est copié (l'ancien
//! dossier reste en place, comme sauvegarde) et les chemins des photos sont
//! réécrits.

use std::fs;
use std::path::{Path, PathBuf};

use popote_core::models::FiltreRecette;
use popote_core::{CuisineStorage, PopotError, Result};

use crate::state::{AppState, DOSSIER_PHOTOS, FICHIER_BASE, PREFIXE_PHOTO};

/// Nom du dossier de données, sous `%APPDATA%`.
pub const NOM_DOSSIER: &str = "Popote";
/// Ancien dossier (identifiant Tauri), migré au premier lancement.
pub const ANCIEN_DOSSIER: &str = "local.popote.desktop";

/// Dossier parent des données: `%APPDATA%` (Roaming) sous Windows,
/// `$XDG_DATA_HOME` ou `~/.local/share` ailleurs.
fn racine() -> Result<PathBuf> {
    let depuis = |var: &str| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    depuis("APPDATA")
        .or_else(|| depuis("XDG_DATA_HOME"))
        .or_else(|| depuis("HOME").map(|h| h.join(".local").join("share")))
        .ok_or_else(|| {
            PopotError::Validation("dossier de données introuvable (APPDATA)".to_owned())
        })
}

/// `%APPDATA%\Popote`.
pub fn dossier_donnees() -> Result<PathBuf> {
    Ok(racine()?.join(NOM_DOSSIER))
}

/// Ouvre l'état de l'application dans le dossier de données, après migration
/// éventuelle de l'ancien dossier.
pub fn ouvrir_etat() -> Result<AppState> {
    let racine = racine()?;
    ouvrir_etat_dans(&racine.join(ANCIEN_DOSSIER), &racine.join(NOM_DOSSIER))
}

/// Comme [`ouvrir_etat`], avec des dossiers explicites (tests).
pub fn ouvrir_etat_dans(ancien: &Path, dossier: &Path) -> Result<AppState> {
    migrer(ancien, dossier)?;
    let state = AppState::initialiser(dossier)?;
    normaliser_chemins_photos(
        state.storage.as_ref(),
        &[ancien.join(DOSSIER_PHOTOS), dossier.join(DOSSIER_PHOTOS)],
    )?;
    Ok(state)
}

/// Copie `ancien` dans `nouveau` si `ancien` a une base et `nouveau` pas
/// encore. Retourne vrai si la copie a eu lieu.
fn migrer(ancien: &Path, nouveau: &Path) -> Result<bool> {
    if !ancien.join(FICHIER_BASE).is_file() || nouveau.join(FICHIER_BASE).exists() {
        return Ok(false);
    }
    copier_dossier(ancien, nouveau)?;
    Ok(true)
}

/// Copie récursive (fichiers et sous-dossiers, dont `photos/`). Une base en
/// mode WAL est copiée avec ses fichiers `-wal`/`-shm`.
fn copier_dossier(source: &Path, cible: &Path) -> Result<()> {
    fs::create_dir_all(cible)?;
    for entree in fs::read_dir(source)? {
        let entree = entree?;
        let chemin = entree.path();
        let destination = cible.join(entree.file_name());
        if entree.file_type()?.is_dir() {
            copier_dossier(&chemin, &destination)?;
        } else {
            fs::copy(&chemin, &destination)?;
        }
    }
    Ok(())
}

/// Les photos s'enregistrent en `photos/<fichier>`, relatif au dossier de
/// données. Les versions antérieures stockaient un chemin absolu (dans
/// l'ancien ou le nouveau dossier): il est converti à l'ouverture. Les autres
/// chemins (photo hors de Popote) restent tels quels.
fn normaliser_chemins_photos(storage: &dyn CuisineStorage, dossiers: &[PathBuf]) -> Result<()> {
    for resume in storage.list_recettes(&FiltreRecette::default())? {
        let Some(photo) = resume.photo_path.as_deref().map(Path::new) else {
            continue;
        };
        let nom = dossiers
            .iter()
            .find(|d| photo.parent() == Some(d.as_path()))
            .and_then(|_| photo.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let Some(nom) = nom else {
            continue;
        };
        let mut recette = storage.get_recette(resume.id)?;
        recette.photo_path = Some(format!("{PREFIXE_PHOTO}{nom}"));
        storage.save_recette(&recette)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::fixtures::recette;
    use crate::state::FICHIER_PROFIL_ACTIF;

    #[test]
    fn premier_lancement_cree_le_dossier_et_la_base() {
        let racine = tempfile::tempdir().unwrap();
        let dossier = racine.path().join(NOM_DOSSIER);
        ouvrir_etat_dans(&racine.path().join(ANCIEN_DOSSIER), &dossier).unwrap();
        assert!(dossier.join(FICHIER_BASE).is_file());
        assert!(!racine.path().join(ANCIEN_DOSSIER).exists());
    }

    #[test]
    fn migration_de_l_ancien_dossier_avec_photos() {
        let racine = tempfile::tempdir().unwrap();
        let ancien = racine.path().join(ANCIEN_DOSSIER);
        let dossier = racine.path().join(NOM_DOSSIER);

        // Ancienne installation: une recette avec photo, un profil mémorisé.
        let id = {
            let state = AppState::initialiser(&ancien).unwrap();
            let photos = ancien.join(DOSSIER_PHOTOS);
            fs::create_dir_all(&photos).unwrap();
            let mut r = recette("Tarte", "Pommes");
            let id = state.storage.save_recette(&r).unwrap();
            let photo = photos.join(format!("{id}.png"));
            fs::write(&photo, b"png").unwrap();
            r.id = id;
            r.photo_path = Some(photo.to_string_lossy().into_owned());
            state.storage.save_recette(&r).unwrap();
            fs::write(ancien.join(FICHIER_PROFIL_ACTIF), "x").unwrap();
            id
        };

        let state = ouvrir_etat_dans(&ancien, &dossier).unwrap();
        let attendu = dossier.join(DOSSIER_PHOTOS).join(format!("{id}.png"));
        let photo = state.storage.get_recette(id).unwrap().photo_path.unwrap();
        assert_eq!(photo, format!("photos/{id}.png"), "chemin relatif");
        assert_eq!(state.fichier_photo(&photo), Some(attendu.clone()));
        assert_eq!(fs::read(&attendu).unwrap(), b"png");
        assert!(dossier.join(FICHIER_PROFIL_ACTIF).is_file());
        assert!(
            ancien.join(FICHIER_BASE).is_file(),
            "l'ancien dossier reste en place"
        );
        drop(state);

        // Une fois migré, l'ancien dossier n'est plus relu.
        fs::remove_file(dossier.join(FICHIER_PROFIL_ACTIF)).unwrap();
        ouvrir_etat_dans(&ancien, &dossier).unwrap();
        assert!(!dossier.join(FICHIER_PROFIL_ACTIF).exists());
    }
}
