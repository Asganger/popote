//! Accès aux données. Tout passe par [`CuisineStorage`]: la migration vers
//! Nexus Core consistera à ajouter une seconde implémentation de ce trait.

pub mod migrations;
mod sqlite;

pub use sqlite::SqliteCuisineStorage;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::models::{
    Carnet, Categorie, EvenementScoring, FiltreRecette, GabaritSemaine, ListeEpicerie, PlanSemaine,
    PlanSemaineSummary, ProfilUtilisateur, Recette, RecetteSummary, Tag, VetoIngredient,
};
use crate::Result;

/// Contrat de stockage de Popote.
///
/// Conventions communes aux implémentations:
/// - un `save_*` recevant un id nul (`Uuid::nil()`) crée l'entité avec un
///   nouvel id, qu'il retourne; sinon il crée ou met à jour l'entité;
/// - un `get_*` ou `delete_*` sur un id inexistant retourne
///   [`PopotError::Introuvable`](crate::PopotError::Introuvable);
/// - `save_categorie` / `save_tag` sont idempotents: un nom déjà présent
///   (sans égard à la casse ni aux accents) retourne l'id existant;
/// - `Recette.carnets` / `RecetteSummary.carnets` sont calculés à la lecture
///   à partir des filtres des carnets ([`Carnet::contient`]); `save_recette`
///   les ignore.
pub trait CuisineStorage: Send + Sync {
    // Recettes
    fn get_recette(&self, id: Uuid) -> Result<Recette>;
    fn list_recettes(&self, filtre: &FiltreRecette) -> Result<Vec<RecetteSummary>>;
    fn save_recette(&self, recette: &Recette) -> Result<Uuid>;
    fn delete_recette(&self, id: Uuid) -> Result<()>;

    // Catégories, tags, carnets
    fn list_categories(&self) -> Result<Vec<Categorie>>;
    fn save_categorie(&self, nom: &str) -> Result<Uuid>;
    fn list_tags(&self) -> Result<Vec<Tag>>;
    fn save_tag(&self, nom: &str) -> Result<Uuid>;
    fn list_carnets(&self) -> Result<Vec<Carnet>>;
    fn get_carnet(&self, id: Uuid) -> Result<Carnet>;
    fn save_carnet(&self, carnet: &Carnet) -> Result<Uuid>;
    fn delete_carnet(&self, id: Uuid) -> Result<()>;

    // Plan de semaine
    fn get_plan_semaine(&self, semaine: NaiveDate) -> Result<Option<PlanSemaine>>;
    fn list_plans_semaine(&self) -> Result<Vec<PlanSemaineSummary>>;
    fn save_plan_semaine(&self, plan: &PlanSemaine) -> Result<()>;

    // Gabarits
    fn list_gabarits(&self) -> Result<Vec<GabaritSemaine>>;
    fn get_gabarit(&self, id: Uuid) -> Result<GabaritSemaine>;
    fn save_gabarit(&self, gabarit: &GabaritSemaine) -> Result<Uuid>;
    fn delete_gabarit(&self, id: Uuid) -> Result<()>;

    // Scoring et historique
    fn save_evenement_scoring(&self, evt: &EvenementScoring) -> Result<()>;
    fn get_historique_recette(&self, recette_id: Uuid, jours: u32)
        -> Result<Vec<EvenementScoring>>;
    fn get_evenements_scoring_recents(&self, jours: u32) -> Result<Vec<EvenementScoring>>;

    // Vetos
    fn list_vetos_actifs(&self) -> Result<Vec<VetoIngredient>>;
    fn save_veto(&self, veto: &VetoIngredient) -> Result<Uuid>;
    fn delete_veto(&self, id: Uuid) -> Result<()>;
    fn purge_vetos_expires(&self) -> Result<u32>;

    // Épicerie
    fn get_liste_epicerie(&self, plan_id: Uuid) -> Result<Option<ListeEpicerie>>;
    fn save_liste_epicerie(&self, liste: &ListeEpicerie) -> Result<()>;

    // Profils utilisateurs
    fn list_profils(&self) -> Result<Vec<ProfilUtilisateur>>;
    fn get_profil(&self, id: Uuid) -> Result<ProfilUtilisateur>;
    fn save_profil(&self, profil: &ProfilUtilisateur) -> Result<Uuid>;
}
