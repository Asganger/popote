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

/// Variables quotidiennes demandées à Open-Meteo.
pub const VARIABLES_QUOTIDIENNES: &str = "temperature_2m_max,precipitation_sum,weather_code";

/// Précipitations minimales (mm) pour qu'un code de pluie compte: écarte la
/// bruine passagère.
pub const PLUIE_MIN_MM: f64 = 1.0;
/// Sans code météo, précipitations à partir desquelles on retient la pluie.
pub const PLUIE_SANS_CODE_MM: f64 = 2.0;

/// Météo d'un jour pour le tirage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeteoJour {
    /// Température maximale prévue; `None` hors de l'horizon.
    pub temperature_c: Option<f32>,
    /// Pluie prévue (bruine, pluie, averses ou orage).
    pub pluie: bool,
}

/// Codes WMO de bruine, pluie (verglaçante comprise), averses de pluie et
/// orages. La neige (71-77, 85-86) n'en fait pas partie.
fn code_pluie(code: i64) -> bool {
    matches!(code, 51..=57 | 61..=67 | 80..=82 | 95..=99)
}

/// Pluie d'un jour: code de pluie avec au moins `PLUIE_MIN_MM` (ou cumul
/// inconnu); sans code, cumul d'au moins `PLUIE_SANS_CODE_MM`.
fn est_pluvieux(code: Option<i64>, precipitations: Option<f64>) -> bool {
    match code {
        Some(c) => code_pluie(c) && precipitations.is_none_or(|mm| mm >= PLUIE_MIN_MM),
        None => precipitations.is_some_and(|mm| mm >= PLUIE_SANS_CODE_MM),
    }
}

/// Météo des 7 jours à partir de `lundi` (lundi → dimanche). Un jour hors de
/// la fenêtre de la réponse n'a ni température ni pluie.
pub fn meteo_semaine(reponse: &Value, lundi: NaiveDate) -> Vec<MeteoJour> {
    let quotidien = reponse.get("daily");
    let serie = |cle: &str| {
        quotidien
            .and_then(|d| d.get(cle))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (dates, maximums) = (serie("time"), serie("temperature_2m_max"));
    let (cumuls, codes) = (serie("precipitation_sum"), serie("weather_code"));
    lundi
        .iter_days()
        .take(7)
        .map(|jour| {
            let cle = jour.format("%Y-%m-%d").to_string();
            let Some(i) = dates.iter().position(|d| d.as_str() == Some(cle.as_str())) else {
                return MeteoJour {
                    temperature_c: None,
                    pluie: false,
                };
            };
            MeteoJour {
                temperature_c: maximums.get(i).and_then(Value::as_f64).map(|t| t as f32),
                pluie: est_pluvieux(
                    codes.get(i).and_then(Value::as_i64),
                    cumuls.get(i).and_then(Value::as_f64),
                ),
            }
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
        let temperatures = |r: &Value| -> Vec<Option<f32>> {
            meteo_semaine(r, lundi)
                .iter()
                .map(|j| j.temperature_c)
                .collect()
        };
        assert_eq!(
            temperatures(&r),
            [Some(-2.25), None, Some(4.0), None, None, None, None]
        );
        assert_eq!(temperatures(&json!({})), [None; 7]);
        assert!(meteo_semaine(&r, lundi).iter().all(|j| !j.pluie));
    }

    #[test]
    fn pluie_par_code_wmo_et_cumul() {
        let r = json!({"daily": {
            "time": ["2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03",
                     "2026-12-04", "2026-12-05", "2026-12-06"],
            "temperature_2m_max": [8.0, 9.0, -4.0, 12.0, 10.0, 7.0, 6.0],
            // pluie, bruine trop faible, neige, orage, sans code, sans code, dégagé
            "precipitation_sum": [6.2, 0.3, 8.0, 12.0, 3.5, 0.8, 0.0],
            "weather_code": [63, 51, 73, 95, null, null, 0]
        }});
        let lundi = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let pluie: Vec<bool> = meteo_semaine(&r, lundi).iter().map(|j| j.pluie).collect();
        assert_eq!(pluie, [true, false, false, true, true, false, false]);
        // Code de pluie sans cumul connu: retenu.
        assert!(est_pluvieux(Some(61), None));
        assert!(!est_pluvieux(None, None));
    }
}
