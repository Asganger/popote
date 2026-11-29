//! Prévisions météo (Open-Meteo, sans clé d'API) pour le bonus météo du
//! tirage. Le lieu est choisi par l'utilisateur (nom de ville, géocodé une
//! fois) et mémorisé dans le dossier de données; sans lieu, aucun appel
//! réseau n'est fait et la température se saisit à la main.
//!
//! Ce module ne contient que l'analyse des réponses (testée sans réseau);
//! les appels sont dans `commands::meteo`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const URL_GEOCODAGE: &str = "https://geocoding-api.open-meteo.com/v1/search";
pub const URL_PREVISIONS: &str = "https://api.open-meteo.com/v1/forecast";
/// Fenêtre demandée autour d'aujourd'hui: le passé récent (semaine en cours
/// déjà entamée) et l'horizon maximal des prévisions.
pub const JOURS_PASSES: u32 = 14;
pub const JOURS_PREVUS: u32 = 16;

/// Lieu des prévisions, tel que mémorisé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LieuMeteo {
    /// « Montréal, Québec, Canada »
    pub nom: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Premier résultat d'une réponse de géocodage Open-Meteo.
pub fn lieu_depuis_geocodage(reponse: &Value) -> Option<LieuMeteo> {
    let premier = reponse.get("results")?.as_array()?.first()?;
    let texte = |cle: &str| {
        premier
            .get(cle)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let mut parties = vec![texte("name")?];
    for cle in ["admin1", "country"] {
        if let Some(t) = texte(cle) {
            if !parties.contains(&t) {
                parties.push(t);
            }
        }
    }
    Some(LieuMeteo {
        nom: parties.join(", "),
        latitude: premier.get("latitude")?.as_f64()?,
        longitude: premier.get("longitude")?.as_f64()?,
    })
}

/// Températures maximales des 7 jours à partir de `lundi` (lundi → dimanche);
/// `None` pour un jour hors de la fenêtre de la réponse.
pub fn temperatures_semaine(reponse: &Value, lundi: NaiveDate) -> Vec<Option<f32>> {
    let quotidien = reponse.get("daily");
    let dates = quotidien
        .and_then(|d| d.get("time"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let maximums = quotidien
        .and_then(|d| d.get("temperature_2m_max"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    lundi
        .iter_days()
        .take(7)
        .map(|jour| {
            let cle = jour.format("%Y-%m-%d").to_string();
            let i = dates
                .iter()
                .position(|d| d.as_str() == Some(cle.as_str()))?;
            maximums.get(i)?.as_f64().map(|t| t as f32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn geocodage() {
        let r = json!({"results": [
            {"name": "Montréal", "latitude": 45.5, "longitude": -73.57, "admin1": "Québec", "country": "Canada"},
            {"name": "Montréal", "latitude": 43.2, "longitude": 2.1, "country": "France"}
        ]});
        assert_eq!(
            lieu_depuis_geocodage(&r),
            Some(LieuMeteo {
                nom: "Montréal, Québec, Canada".into(),
                latitude: 45.5,
                longitude: -73.57
            })
        );
        assert_eq!(
            lieu_depuis_geocodage(&json!({"generationtime_ms": 0.3})),
            None
        );
        assert_eq!(lieu_depuis_geocodage(&json!({"results": []})), None);
    }

    #[test]
    fn semaine_partiellement_couverte() {
        let r = json!({"daily": {
            "time": ["2026-11-29", "2026-11-30", "2026-12-01", "2026-12-02"],
            "temperature_2m_max": [1.5, -2.25, null, 4.0]
        }});
        let lundi = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        assert_eq!(
            temperatures_semaine(&r, lundi),
            [Some(-2.25), None, Some(4.0), None, None, None, None]
        );
        assert_eq!(temperatures_semaine(&json!({}), lundi), [None; 7]);
    }
}
