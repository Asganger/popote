use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ValeurInconnue;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recette {
    pub id: Uuid,
    pub nom: String,
    pub portions_base: u32,
    pub temps_prep_min: Option<u32>,
    pub temps_cuisson_min: Option<u32>,
    pub difficulte: Option<Difficulte>,
    pub notes_personnelles: Option<String>, // notes libres du cuisinier
    pub evaluation: Option<u8>,             // 1-5
    pub photo_path: Option<String>,
    pub score_fraicheur: f32, // 1.0 au départ, décroît dans le temps
    pub categories: Vec<Uuid>,
    pub tags: Vec<Uuid>,
    /// Carnets dont le filtre retient cette recette. Valeur calculée à la
    /// lecture (voir [`Carnet`]); ignorée par `save_recette`.
    pub carnets: Vec<Uuid>,
    pub ingredients: Vec<Ingredient>,
    pub etapes: Vec<Etape>,
    pub est_favori: bool,
    pub envie_cuisiner: bool, // file "envie de cuisiner ça"
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecetteSummary {
    pub id: Uuid,
    pub nom: String,
    pub portions_base: u32,
    pub temps_prep_min: Option<u32>,
    pub temps_cuisson_min: Option<u32>,
    pub difficulte: Option<Difficulte>,
    pub evaluation: Option<u8>,
    pub photo_path: Option<String>,
    pub score_fraicheur: f32,
    pub categories: Vec<Uuid>,
    pub tags: Vec<Uuid>,
    pub est_favori: bool,
    pub envie_cuisiner: bool,
    pub carnets: Vec<Uuid>,
}

impl From<&Recette> for RecetteSummary {
    fn from(r: &Recette) -> Self {
        Self {
            id: r.id,
            nom: r.nom.clone(),
            portions_base: r.portions_base,
            temps_prep_min: r.temps_prep_min,
            temps_cuisson_min: r.temps_cuisson_min,
            difficulte: r.difficulte,
            evaluation: r.evaluation,
            photo_path: r.photo_path.clone(),
            score_fraicheur: r.score_fraicheur,
            categories: r.categories.clone(),
            tags: r.tags.clone(),
            est_favori: r.est_favori,
            envie_cuisiner: r.envie_cuisiner,
            carnets: r.carnets.clone(),
        }
    }
}

/// Carnet (Cookbook): vue filtrée sauvegardée par combinaison de
/// catégories/tags. Ce n'est pas une catégorie ni un tag — c'est une entité
/// propre.
///
/// Une recette appartient à un carnet si elle a au moins une des catégories
/// du carnet (ou si le carnet n'en liste aucune) ET au moins un de ses tags
/// (ou si le carnet n'en liste aucun) — même logique que [`FiltreRecette`].
/// Un carnet sans catégorie ni tag contient donc toutes les recettes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Carnet {
    pub id: Uuid,
    pub nom: String,
    pub categories: Vec<Uuid>,
    pub tags: Vec<Uuid>,
}

impl Carnet {
    /// Vrai si une recette portant ces catégories et tags appartient au carnet.
    pub fn contient(&self, categories: &[Uuid], tags: &[Uuid]) -> bool {
        let categorie_ok =
            self.categories.is_empty() || self.categories.iter().any(|c| categories.contains(c));
        let tag_ok = self.tags.is_empty() || self.tags.iter().any(|t| tags.contains(t));
        categorie_ok && tag_ok
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: Uuid,
    pub recette_id: Uuid,
    pub nom: String,
    pub quantite: Option<f32>,
    pub unite: Option<String>,
    pub est_principal: bool,
    pub ordre: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Etape {
    pub id: Uuid,
    pub recette_id: Uuid,
    pub ordre: u32,
    pub description: String,
    pub preparable_avance: bool,
    pub duree_conservation_h: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Categorie {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Difficulte {
    Facile,
    Moyen,
    Difficile,
}

impl Difficulte {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Facile => "facile",
            Self::Moyen => "moyen",
            Self::Difficile => "difficile",
        }
    }
}

impl FromStr for Difficulte {
    type Err = ValeurInconnue;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "facile" => Ok(Self::Facile),
            "moyen" => Ok(Self::Moyen),
            "difficile" => Ok(Self::Difficile),
            autre => Err(ValeurInconnue(autre.to_owned())),
        }
    }
}

/// Filtre de liste des recettes. Les listes `categories` et `tags` sont des
/// « au moins un parmi » (OU); les critères entre eux se combinent en ET.
/// `recherche` porte sur le nom de la recette et de ses ingrédients, sans
/// égard à la casse ni aux accents.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FiltreRecette {
    pub categories: Vec<Uuid>,
    pub tags: Vec<Uuid>,
    pub favoris_seulement: bool,
    pub envie_seulement: bool,
    pub recherche: Option<String>,
}
