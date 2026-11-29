//! Météo: lieu des prévisions et météo d'une semaine (Open-Meteo).

use tauri::State;

use super::{parse_date, Resultat};
use crate::meteo::{
    lieu_depuis_geocodage, meteo_semaine, LieuMeteo, MeteoJour, JOURS_PASSES, JOURS_PREVUS,
    URL_GEOCODAGE, URL_PREVISIONS, VARIABLES_QUOTIDIENNES,
};
use crate::reseau::telecharger_json;
use crate::state::AppState;
use popote_core::PopotError;

#[tauri::command(async)]
pub fn popote_get_lieu_meteo(state: State<'_, AppState>) -> Resultat<Option<LieuMeteo>> {
    state.lieu_meteo()
}

/// Géocode `ville` et la mémorise comme lieu des prévisions. Une chaîne vide
/// oublie le lieu (plus aucun appel météo).
#[tauri::command(async)]
pub fn popote_set_lieu_meteo(
    state: State<'_, AppState>,
    ville: String,
) -> Resultat<Option<LieuMeteo>> {
    let ville = ville.trim();
    if ville.is_empty() {
        state.set_lieu_meteo(None)?;
        return Ok(None);
    }
    let reponse = telecharger_json(
        URL_GEOCODAGE,
        &[
            ("name", ville),
            ("count", "1"),
            ("language", "fr"),
            ("format", "json"),
        ],
    )?;
    let lieu = lieu_depuis_geocodage(&reponse)
        .ok_or_else(|| PopotError::Validation(format!("ville introuvable: «{ville}»")))?;
    state.set_lieu_meteo(Some(lieu.clone()))?;
    Ok(Some(lieu))
}

/// Météo du lundi au dimanche de `semaine` (n'importe quelle date de la
/// semaine): température maximale prévue et pluie. Vide sans lieu configuré;
/// température `null` (et pas de pluie) hors de l'horizon des prévisions.
#[tauri::command(async)]
pub fn popote_meteo_semaine(
    state: State<'_, AppState>,
    semaine: String,
) -> Resultat<Vec<MeteoJour>> {
    let Some(lieu) = state.lieu_meteo()? else {
        return Ok(Vec::new());
    };
    let date = parse_date(&semaine)?;
    let lundi = date
        - chrono::Days::new(u64::from(
            chrono::Datelike::weekday(&date).num_days_from_monday(),
        ));
    let (lat, lon) = (lieu.latitude.to_string(), lieu.longitude.to_string());
    let (passes, prevus) = (JOURS_PASSES.to_string(), JOURS_PREVUS.to_string());
    let reponse = telecharger_json(
        URL_PREVISIONS,
        &[
            ("latitude", &lat),
            ("longitude", &lon),
            ("daily", VARIABLES_QUOTIDIENNES),
            ("timezone", "auto"),
            ("past_days", &passes),
            ("forecast_days", &prevus),
        ],
    )?;
    Ok(meteo_semaine(&reponse, lundi))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vérification manuelle: `cargo test -p popote-app -- --ignored meteo_reelle`.
    #[test]
    #[ignore = "accès réseau"]
    fn meteo_reelle() {
        let geo = telecharger_json(
            URL_GEOCODAGE,
            &[("name", "Montréal"), ("count", "1"), ("language", "fr")],
        )
        .unwrap();
        let lieu = lieu_depuis_geocodage(&geo).unwrap();
        let (lat, lon) = (lieu.latitude.to_string(), lieu.longitude.to_string());
        let previsions = telecharger_json(
            URL_PREVISIONS,
            &[
                ("latitude", &lat),
                ("longitude", &lon),
                ("daily", VARIABLES_QUOTIDIENNES),
                ("timezone", "auto"),
                ("past_days", "14"),
                ("forecast_days", "16"),
            ],
        )
        .unwrap();
        let lundi = chrono::Local::now().date_naive()
            - chrono::Days::new(u64::from(
                chrono::Datelike::weekday(&chrono::Local::now().date_naive())
                    .num_days_from_monday(),
            ));
        let t = meteo_semaine(&previsions, lundi);
        println!("{} → {t:?}", lieu.nom);
        assert!(t.iter().all(|j| j.temperature_c.is_some()));
    }
}
