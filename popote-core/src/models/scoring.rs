use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ValeurInconnue;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvenementScoring {
    pub id: Uuid,
    pub recette_id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub jour_semaine: u8, // 0=lundi … 6=dimanche
    pub moment: String,   // "matin" | "midi" | "soir"
    pub semaine_mois: u8, // 1-5
    pub mois: u8,         // 1-12
    pub temperature_c: Option<f32>,
    pub resultat: ResultatScoring,
    pub raison_rejet: Option<RaisonRejet>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ResultatScoring {
    Accepte,
    Refuse,
}

impl ResultatScoring {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Accepte => "accepte",
            Self::Refuse => "refuse",
        }
    }
}

impl FromStr for ResultatScoring {
    type Err = ValeurInconnue;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "accepte" => Ok(Self::Accepte),
            "refuse" => Ok(Self::Refuse),
            autre => Err(ValeurInconnue(autre.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RaisonRejet {
    Type,
    Duree,
    Ingredient,
    Repetition,
    Autre,
}

impl RaisonRejet {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Duree => "duree",
            Self::Ingredient => "ingredient",
            Self::Repetition => "repetition",
            Self::Autre => "autre",
        }
    }
}

impl FromStr for RaisonRejet {
    type Err = ValeurInconnue;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "type" => Ok(Self::Type),
            "duree" => Ok(Self::Duree),
            "ingredient" => Ok(Self::Ingredient),
            "repetition" => Ok(Self::Repetition),
            "autre" => Ok(Self::Autre),
            autre => Err(ValeurInconnue(autre.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VetoIngredient {
    pub id: Uuid,
    pub terme: String,
    pub expire_le: chrono::NaiveDate,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContexteScoring {
    pub jour_semaine: u8,
    pub moment: String,
    pub temperature_c: Option<f32>,
    pub semaine_mois: u8,
    pub mois: u8,
}

// Contexte passé au moteur pour le tirage d'une recette dans un slot donné.
// Différent de ContexteScoring: contient les contraintes du slot (catégories,
// tags, fréquences) et l'état du plan déjà en cours (recettes déjà placées).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContexteTirage {
    pub slot_jour: u8,
    pub slot_moment: String,
    pub categories_autorisees: Vec<Uuid>,
    pub tags_autorises: Vec<Uuid>,
    pub frequence_min_jours: Option<u32>,
    pub frequence_max_jours: Option<u32>,
    pub recettes_deja_planifiees: Vec<Uuid>, // pour le chevauchement et l'anti-répétition
    pub temperature_c: Option<f32>,
    // Pluie prévue ce jour-là (prévisions météo): favorise le réconfort.
    #[serde(default)]
    pub pluie: bool,
    pub vetos_actifs: Vec<String>, // termes des vetos actifs
    // Mode « dépense le frigo »: ingrédients à écouler en priorité.
    #[serde(default)]
    pub ingredients_frigo: Vec<String>,
    #[serde(default = "top_n_defaut")]
    pub top_n: u32, // nombre de candidats à retourner (défaut: 3)
}

fn top_n_defaut() -> u32 {
    3
}
