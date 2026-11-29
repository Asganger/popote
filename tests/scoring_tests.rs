//! Tests d'intégration du moteur de scoring: tirage de bout en bout sur une
//! base SQLite en mémoire.

use chrono::{Duration, Utc};
use popote_core::engine::scoring::{tirer_recettes, MALUS_REPETITION_MAX, MALUS_VETO};
use popote_core::models::*;
use popote_core::{CuisineStorage, SqliteCuisineStorage};
use uuid::Uuid;

const CAT_SOUPER: &str = "10000000-0000-0000-0000-000000000001";
const CAT_DESSERT: &str = "10000000-0000-0000-0000-000000000005";
const TAG_SOUPE: &str = "20000000-0000-0000-0000-000000000003";

fn uuid(s: &str) -> Uuid {
    Uuid::parse_str(s).unwrap()
}

fn storage() -> SqliteCuisineStorage {
    SqliteCuisineStorage::open_in_memory().unwrap()
}

/// Recette ajoutée il y a un an (fraîcheur négligeable).
fn recette(nom: &str, categorie: &str, principal: &str) -> Recette {
    let date = Utc::now() - Duration::days(365);
    Recette {
        id: Uuid::nil(),
        nom: nom.to_owned(),
        portions_base: 4,
        temps_prep_min: None,
        temps_cuisson_min: None,
        difficulte: None,
        notes_personnelles: None,
        evaluation: None,
        photo_path: None,
        score_fraicheur: 0.0,
        categories: vec![uuid(categorie)],
        tags: vec![],
        carnets: vec![],
        ingredients: vec![Ingredient {
            id: Uuid::nil(),
            recette_id: Uuid::nil(),
            nom: principal.to_owned(),
            quantite: Some(500.0),
            unite: Some("g".to_owned()),
            est_principal: true,
            ordre: 0,
        }],
        etapes: vec![],
        est_favori: false,
        envie_cuisiner: false,
        created_at: date,
        updated_at: date,
    }
}

fn contexte() -> ContexteTirage {
    ContexteTirage {
        slot_jour: 2,
        slot_moment: "soir".to_owned(),
        categories_autorisees: vec![uuid(CAT_SOUPER)],
        tags_autorises: vec![],
        frequence_min_jours: None,
        frequence_max_jours: None,
        recettes_deja_planifiees: vec![],
        temperature_c: None,
        pluie: false,
        vetos_actifs: vec![],
        ingredients_frigo: vec![],
        top_n: 10,
    }
}

fn evenement(recette_id: Uuid, il_y_a_jours: i64, resultat: ResultatScoring) -> EvenementScoring {
    EvenementScoring {
        id: Uuid::nil(),
        recette_id,
        timestamp: Utc::now() - Duration::days(il_y_a_jours),
        jour_semaine: 2,
        moment: "soir".to_owned(),
        semaine_mois: 4,
        mois: 11,
        temperature_c: None,
        resultat,
        raison_rejet: (resultat == ResultatScoring::Refuse).then_some(RaisonRejet::Autre),
    }
}

fn noms(candidats: &[popote_core::engine::scoring::CandidatTirage]) -> Vec<String> {
    candidats.iter().map(|c| c.recette.nom.clone()).collect()
}

#[test]
fn tirage_filtre_par_categorie_et_trie() {
    let s = storage();
    s.save_recette(&recette("Burgers", CAT_SOUPER, "Boeuf haché"))
        .unwrap();
    s.save_recette(&recette("Alfredo", CAT_SOUPER, "Fettuccine"))
        .unwrap();
    s.save_recette(&recette("Brownies", CAT_DESSERT, "Chocolat"))
        .unwrap();

    let res = tirer_recettes(&s, &contexte(), &ProfilPrefs::default(), Utc::now(), None).unwrap();
    // Scores égaux: tri par nom. Le dessert est filtré.
    assert_eq!(noms(&res), ["Alfredo", "Burgers"]);
    assert!(res[0].score.total > 0.9);
}

#[test]
fn tirage_tient_compte_de_l_historique() {
    let s = storage();
    let burgers = s
        .save_recette(&recette("Burgers", CAT_SOUPER, "Boeuf haché"))
        .unwrap();
    let alfredo = s
        .save_recette(&recette("Alfredo", CAT_SOUPER, "Fettuccine"))
        .unwrap();
    s.save_recette(&recette("Chili", CAT_SOUPER, "Haricots"))
        .unwrap();

    // Alfredo cuisiné hier, Burgers refusé aujourd'hui.
    s.save_evenement_scoring(&evenement(alfredo, 1, ResultatScoring::Accepte))
        .unwrap();
    s.save_evenement_scoring(&evenement(burgers, 0, ResultatScoring::Refuse))
        .unwrap();

    let res = tirer_recettes(&s, &contexte(), &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert_eq!(noms(&res), ["Chili", "Burgers", "Alfredo"]);
    let alfredo_score = res.iter().find(|c| c.recette.id == alfredo).unwrap().score;
    assert!((alfredo_score.malus_repetition - MALUS_REPETITION_MAX).abs() < 1e-3);

    // Fréquence minimale de 7 jours: Alfredo disparaît.
    let ctx = ContexteTirage {
        frequence_min_jours: Some(7),
        ..contexte()
    };
    let res = tirer_recettes(&s, &ctx, &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert_eq!(noms(&res), ["Chili", "Burgers"]);
}

#[test]
fn tirage_exclut_le_plan_et_penalise_l_ingredient_principal() {
    let s = storage();
    let tacos = s
        .save_recette(&recette("Tacos", CAT_SOUPER, "Boeuf haché"))
        .unwrap();
    s.save_recette(&recette("Burgers", CAT_SOUPER, "boeuf hache"))
        .unwrap();
    s.save_recette(&recette("Pad thaï", CAT_SOUPER, "Crevettes"))
        .unwrap();
    // Une recette planifiée puis supprimée ne fait pas échouer le tirage.
    let supprimee = s
        .save_recette(&recette("Supprimée", CAT_SOUPER, "Tofu"))
        .unwrap();
    s.delete_recette(supprimee).unwrap();

    let ctx = ContexteTirage {
        recettes_deja_planifiees: vec![tacos, supprimee],
        ..contexte()
    };
    let res = tirer_recettes(&s, &ctx, &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert_eq!(noms(&res), ["Pad thaï", "Burgers"]);
    assert!(res[1].score.malus_ingredient > 0.0);
}

#[test]
fn tirage_meteo_veto_et_top_n() {
    let s = storage();
    let mut soupe = recette("Soupe aux pois", CAT_SOUPER, "Pois jaunes");
    soupe.tags = vec![uuid(TAG_SOUPE)];
    s.save_recette(&soupe).unwrap();
    s.save_recette(&recette("Pizza", CAT_SOUPER, "Pâte à pizza"))
        .unwrap();
    s.save_recette(&recette("Moules", CAT_SOUPER, "Moules"))
        .unwrap();

    let ctx = ContexteTirage {
        temperature_c: Some(-15.0),
        vetos_actifs: vec!["moule".to_owned()],
        ingredients_frigo: vec![],
        top_n: 2,
        ..contexte()
    };
    let res = tirer_recettes(&s, &ctx, &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert_eq!(noms(&res), ["Soupe aux pois", "Pizza"]);
    assert!(res[0].score.bonus_meteo > 0.0);

    let ctx = ContexteTirage { top_n: 10, ..ctx };
    let res = tirer_recettes(&s, &ctx, &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert_eq!(res[2].recette.nom, "Moules");
    assert!((res[2].score.malus_veto - MALUS_VETO).abs() < 1e-3);
}

#[test]
fn tirage_sans_candidat() {
    let s = storage();
    s.save_recette(&recette("Brownies", CAT_DESSERT, "Chocolat"))
        .unwrap();
    let res = tirer_recettes(&s, &contexte(), &ProfilPrefs::default(), Utc::now(), None).unwrap();
    assert!(res.is_empty());
}
