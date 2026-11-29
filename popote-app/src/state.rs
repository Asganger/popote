//! État partagé de l'application, injecté dans chaque commande Tauri.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use popote_core::models::ProfilUtilisateur;

use crate::meteo::LieuMeteo;
use popote_core::{CuisineStorage, PopotError, Result, SqliteCuisineStorage};
use uuid::Uuid;

/// Nom du fichier SQLite dans le dossier de données de l'application.
pub const FICHIER_BASE: &str = "popote.db";
/// Fichier mémorisant le profil actif entre deux lancements.
pub const FICHIER_PROFIL_ACTIF: &str = "profil_actif.txt";
/// Lieu des prévisions météo (JSON), absent tant qu'aucun lieu n'est choisi.
pub const FICHIER_METEO: &str = "meteo.json";
/// Sous-dossier des photos de recettes (`<uuid>.<ext>`).
pub const DOSSIER_PHOTOS: &str = "photos";
/// Forme enregistrée d'une photo dans `photo_path`: `photos/<uuid>.<ext>`,
/// relative au dossier de données (indépendante de son emplacement).
pub const PREFIXE_PHOTO: &str = "photos/";

pub struct AppState {
    pub storage: Arc<dyn CuisineStorage>,
    profil_actif: Mutex<Uuid>,
    fichier_profil: Option<PathBuf>,
    lieu_meteo: Mutex<Option<LieuMeteo>>,
    fichier_meteo: Option<PathBuf>,
    dossier_photos: Option<PathBuf>,
}

impl AppState {
    /// Ouvre (ou crée) la base dans `dossier`, purge les vetos expirés et
    /// restaure le profil actif.
    pub fn initialiser(dossier: &Path) -> Result<Self> {
        fs::create_dir_all(dossier)?;
        let storage = SqliteCuisineStorage::open(dossier.join(FICHIER_BASE))?;
        storage.purge_vetos_expires()?;
        let mut state =
            Self::avec_storage(Arc::new(storage), Some(dossier.join(FICHIER_PROFIL_ACTIF)))?;
        let fichier_meteo = dossier.join(FICHIER_METEO);
        // Fichier illisible ou invalide: on repart sans lieu.
        let lieu = fs::read_to_string(&fichier_meteo)
            .ok()
            .and_then(|texte| serde_json::from_str(&texte).ok());
        state.lieu_meteo = Mutex::new(lieu);
        state.fichier_meteo = Some(fichier_meteo);
        state.dossier_photos = Some(dossier.join(DOSSIER_PHOTOS));
        Ok(state)
    }

    /// Le profil actif est celui mémorisé dans `fichier_profil` s'il existe
    /// toujours, sinon le premier profil.
    pub fn avec_storage(
        storage: Arc<dyn CuisineStorage>,
        fichier_profil: Option<PathBuf>,
    ) -> Result<Self> {
        let profils = storage.list_profils()?;
        let memorise = fichier_profil
            .as_deref()
            .and_then(|f| fs::read_to_string(f).ok())
            .and_then(|texte| Uuid::parse_str(texte.trim()).ok())
            .filter(|id| profils.iter().any(|p| p.id == *id));
        let actif = memorise
            .or_else(|| profils.first().map(|p| p.id))
            .ok_or_else(|| PopotError::Introuvable {
                entite: "profil",
                id: "aucun profil".to_owned(),
            })?;
        Ok(Self {
            storage,
            profil_actif: Mutex::new(actif),
            fichier_profil,
            lieu_meteo: Mutex::new(None),
            fichier_meteo: None,
            dossier_photos: None,
        })
    }

    pub fn profil_actif(&self) -> Result<ProfilUtilisateur> {
        let id = *self.profil_actif.lock().map_err(|_| PopotError::Verrou)?;
        self.storage.get_profil(id)
    }

    /// Change le profil actif (qui doit exister) et le mémorise sur disque.
    pub fn set_profil_actif(&self, id: Uuid) -> Result<()> {
        self.storage.get_profil(id)?;
        *self.profil_actif.lock().map_err(|_| PopotError::Verrou)? = id;
        if let Some(fichier) = &self.fichier_profil {
            fs::write(fichier, id.to_string())?;
        }
        Ok(())
    }
}

impl AppState {
    /// Dossier des photos (créé au besoin). Absent pour un état sans dossier
    /// de données (tests en mémoire).
    pub fn dossier_photos(&self) -> Result<&Path> {
        let dossier = self
            .dossier_photos
            .as_deref()
            .ok_or_else(|| PopotError::Validation("Dossier des photos indisponible".to_owned()))?;
        fs::create_dir_all(dossier)?;
        Ok(dossier)
    }

    /// Fichier d'une photo d'après son `photo_path`, seulement s'il est dans
    /// le dossier des photos: forme enregistrée `photos/<fichier>` (relative
    /// au dossier de données), ou ancien chemin absolu vers ce dossier. Tout
    /// autre chemin (« ../ », dossier étranger) donne `None`.
    pub fn fichier_photo(&self, photo_path: &str) -> Option<PathBuf> {
        let dossier = self.dossier_photos.as_deref()?;
        let chemin = photo_path.replace('\\', "/");
        if let Some(nom) = chemin.strip_prefix(PREFIXE_PHOTO) {
            let valide = !nom.is_empty() && !nom.contains('/') && nom != "." && nom != "..";
            return valide.then(|| dossier.join(nom));
        }
        let absolu = Path::new(photo_path);
        (absolu.is_absolute() && absolu.parent() == Some(dossier)).then(|| absolu.to_path_buf())
    }

    pub fn lieu_meteo(&self) -> Result<Option<LieuMeteo>> {
        Ok(self
            .lieu_meteo
            .lock()
            .map_err(|_| PopotError::Verrou)?
            .clone())
    }

    /// Mémorise (ou oublie, avec `None`) le lieu des prévisions.
    pub fn set_lieu_meteo(&self, lieu: Option<LieuMeteo>) -> Result<()> {
        if let Some(fichier) = &self.fichier_meteo {
            match &lieu {
                Some(l) => fs::write(fichier, serde_json::to_string(l)?)?,
                None if fichier.exists() => fs::remove_file(fichier)?,
                None => {}
            }
        }
        *self.lieu_meteo.lock().map_err(|_| PopotError::Verrou)? = lieu;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFIL_1: &str = "00000000-0000-0000-0000-000000000001";
    const PROFIL_2: &str = "00000000-0000-0000-0000-000000000002";

    #[test]
    fn initialise_dossier_et_memorise_le_profil() {
        let dossier = tempfile::tempdir().unwrap();
        let sous_dossier = dossier.path().join("donnees");

        let state = AppState::initialiser(&sous_dossier).unwrap();
        assert!(sous_dossier.join(FICHIER_BASE).exists());
        assert_eq!(state.profil_actif().unwrap().id.to_string(), PROFIL_1);

        state
            .set_profil_actif(Uuid::parse_str(PROFIL_2).unwrap())
            .unwrap();
        drop(state);

        let state = AppState::initialiser(&sous_dossier).unwrap();
        assert_eq!(state.profil_actif().unwrap().id.to_string(), PROFIL_2);
    }

    #[test]
    fn fichier_profil_invalide_ou_inconnu_ignore() {
        let dossier = tempfile::tempdir().unwrap();
        let fichier = dossier.path().join(FICHIER_PROFIL_ACTIF);
        for contenu in ["n'importe quoi", "99999999-0000-0000-0000-000000000000"] {
            fs::write(&fichier, contenu).unwrap();
            let storage = Arc::new(SqliteCuisineStorage::open_in_memory().unwrap());
            let state = AppState::avec_storage(storage, Some(fichier.clone())).unwrap();
            assert_eq!(state.profil_actif().unwrap().id.to_string(), PROFIL_1);
        }
    }

    #[test]
    fn profil_inexistant_refuse() {
        let storage = Arc::new(SqliteCuisineStorage::open_in_memory().unwrap());
        let state = AppState::avec_storage(storage, None).unwrap();
        assert!(matches!(
            state.set_profil_actif(Uuid::new_v4()),
            Err(PopotError::Introuvable { .. })
        ));
        assert_eq!(state.profil_actif().unwrap().id.to_string(), PROFIL_1);
    }

    #[test]
    fn lieu_meteo_memorise() {
        let dossier = tempfile::tempdir().unwrap();
        let state = AppState::initialiser(dossier.path()).unwrap();
        assert_eq!(state.lieu_meteo().unwrap(), None);
        let lieu = LieuMeteo {
            nom: "Québec".into(),
            latitude: 46.8,
            longitude: -71.2,
        };
        state.set_lieu_meteo(Some(lieu.clone())).unwrap();
        drop(state);
        let state = AppState::initialiser(dossier.path()).unwrap();
        assert_eq!(state.lieu_meteo().unwrap(), Some(lieu));
        state.set_lieu_meteo(None).unwrap();
        assert!(!dossier.path().join(FICHIER_METEO).exists());
    }
}
