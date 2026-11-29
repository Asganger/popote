use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListeEpicerie {
    pub id: Uuid,
    pub plan_id: Uuid,
    pub items: Vec<ItemEpicerie>,
    pub items_manuels: Vec<ItemManuel>,
    pub generated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemEpicerie {
    pub ingredient_nom: String,
    pub quantite_totale: f32,
    pub unite: Option<String>,
    pub recettes_sources: Vec<Uuid>,
    pub coche: bool,
    /// Vrai quand le même ingrédient apparaît aussi dans une unité qu'on ne
    /// peut pas convertir (ex.: « tasse » et « g »): l'utilisateur est invité
    /// à fusionner à la main.
    #[serde(default)]
    pub fusion_suggeree: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemManuel {
    pub id: Uuid,
    pub texte: String,
    pub coche: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilUtilisateur {
    pub id: Uuid,
    pub nom: String,
    pub prefs: ProfilPrefs,
}

/// Préférences d'un profil. Les champs absents du JSON prennent leur valeur
/// par défaut, ce qui permet d'ajouter des préférences sans migration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfilPrefs {
    pub poids_chevauchement: f32, // 0.0 = variété absolue; 1.0 = max overlap
    /// Clé de l'API DeepL (traduction des recettes importées); absente par
    /// défaut. Stockée en clair dans la base locale, comme le reste du profil.
    pub deepl_api_key: Option<String>,
    /// Favorise au tirage les recettes qui partagent des ingrédients frais
    /// (légumes, fruits, herbes, laitiers frais) avec la semaine déjà
    /// planifiée, pour éviter les restes qui se perdent. Désactivé par défaut.
    pub minimiser_frais: bool,
}

impl Default for ProfilPrefs {
    /// `poids_chevauchement` vaut 0.5 par défaut (paramètre POIDS_CHEVAUCHEMENT).
    fn default() -> Self {
        Self {
            poids_chevauchement: 0.5,
            deepl_api_key: None,
            minimiser_frais: false,
        }
    }
}
