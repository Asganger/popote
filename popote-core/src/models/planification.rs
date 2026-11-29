use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GabaritSemaine {
    pub id: Uuid,
    pub nom: String,
    pub slots: Vec<SlotConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotConfig {
    pub jour: JourSemaine,
    pub moment: MomentRepas,
    pub mode: ModeSlot,
    pub categories_autorisees: Vec<Uuid>,
    pub tags_autorises: Vec<Uuid>,
    pub frequence_min_jours: Option<u32>,
    pub frequence_max_jours: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum ModeSlot {
    Inactif,
    Tirage,
    Batch {
        slot_reference: (JourSemaine, MomentRepas),
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanSemaine {
    pub id: Uuid,
    pub semaine: NaiveDate, // lundi de la semaine (ISO 8601)
    pub gabarit_id: Option<Uuid>,
    pub slots: Vec<SlotPlan>,
    pub valide: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanSemaineSummary {
    pub id: Uuid,
    pub semaine: NaiveDate,
    pub valide: bool,
    pub nb_slots_planifies: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotPlan {
    pub jour: JourSemaine,
    pub moment: MomentRepas,
    pub contenu: ContenuSlot,
    pub portions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum ContenuSlot {
    Vide,
    Fixe { recette_id: Uuid },
    Propose { recette_id: Uuid },
    Note { texte: String }, // restes, restaurant, commande
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JourSemaine {
    Lundi,
    Mardi,
    Mercredi,
    Jeudi,
    Vendredi,
    Samedi,
    Dimanche,
}

impl JourSemaine {
    pub const TOUS: [JourSemaine; 7] = [
        Self::Lundi,
        Self::Mardi,
        Self::Mercredi,
        Self::Jeudi,
        Self::Vendredi,
        Self::Samedi,
        Self::Dimanche,
    ];

    pub fn index(&self) -> u8 {
        match self {
            Self::Lundi => 0,
            Self::Mardi => 1,
            Self::Mercredi => 2,
            Self::Jeudi => 3,
            Self::Vendredi => 4,
            Self::Samedi => 5,
            Self::Dimanche => 6,
        }
    }

    /// Inverse de [`JourSemaine::index`] (0 = lundi … 6 = dimanche).
    pub fn depuis_index(index: u8) -> Option<Self> {
        Self::TOUS.get(usize::from(index)).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MomentRepas {
    Matin,
    Midi,
    Soir,
}

impl MomentRepas {
    /// Forme textuelle utilisée par `EvenementScoring.moment`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Matin => "matin",
            Self::Midi => "midi",
            Self::Soir => "soir",
        }
    }
}
