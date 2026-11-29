//! Tests d'intégration de `SqliteCuisineStorage`.

use chrono::{Datelike, Duration, Local, NaiveDate, Utc};
use popote_core::models::*;
use popote_core::{CuisineStorage, PopotError, SqliteCuisineStorage};
use uuid::Uuid;

const CAT_SOUPER: &str = "10000000-0000-0000-0000-000000000001";
const CAT_DESSERT: &str = "10000000-0000-0000-0000-000000000005";
const TAG_MIJOTE: &str = "20000000-0000-0000-0000-000000000002";
const PROFIL_1: &str = "00000000-0000-0000-0000-000000000001";

fn storage() -> SqliteCuisineStorage {
    SqliteCuisineStorage::open_in_memory().unwrap()
}

fn uuid(s: &str) -> Uuid {
    Uuid::parse_str(s).unwrap()
}

fn recette(nom: &str) -> Recette {
    let maintenant = Utc::now();
    Recette {
        id: Uuid::nil(),
        nom: nom.to_owned(),
        portions_base: 4,
        temps_prep_min: Some(15),
        temps_cuisson_min: Some(30),
        difficulte: Some(Difficulte::Moyen),
        notes_personnelles: None,
        evaluation: Some(4),
        photo_path: None,
        score_fraicheur: 1.0,
        categories: vec![],
        tags: vec![],
        carnets: vec![],
        ingredients: vec![],
        etapes: vec![],
        est_favori: false,
        envie_cuisiner: false,
        created_at: maintenant,
        updated_at: maintenant,
    }
}

fn ingredient(nom: &str, quantite: f32, ordre: u32) -> Ingredient {
    Ingredient {
        id: Uuid::nil(),
        recette_id: Uuid::nil(),
        nom: nom.to_owned(),
        quantite: Some(quantite),
        unite: Some("g".to_owned()),
        est_principal: ordre == 0,
        ordre,
    }
}

fn etape(description: &str, ordre: u32) -> Etape {
    Etape {
        id: Uuid::nil(),
        recette_id: Uuid::nil(),
        ordre,
        description: description.to_owned(),
        preparable_avance: ordre == 0,
        duree_conservation_h: (ordre == 0).then_some(48),
    }
}

fn lundi() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
}

fn plan(semaine: NaiveDate, slots: Vec<SlotPlan>) -> PlanSemaine {
    PlanSemaine {
        id: Uuid::new_v4(),
        semaine,
        gabarit_id: None,
        slots,
        valide: false,
        created_at: Utc::now(),
    }
}

fn slot(jour: JourSemaine, contenu: ContenuSlot) -> SlotPlan {
    SlotPlan {
        jour,
        moment: MomentRepas::Soir,
        contenu,
        portions: 2,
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
        temperature_c: Some(-3.5),
        resultat,
        raison_rejet: (resultat == ResultatScoring::Refuse).then_some(RaisonRejet::Repetition),
    }
}

fn veto(terme: &str, expire_le: NaiveDate) -> VetoIngredient {
    VetoIngredient {
        id: Uuid::nil(),
        terme: terme.to_owned(),
        expire_le,
        created_at: Utc::now(),
    }
}

// --- Migrations et seeds ---------------------------------------------------

#[test]
fn seeds_presents_apres_migration() {
    let s = storage();

    let profils = s.list_profils().unwrap();
    assert_eq!(profils.len(), 2);
    assert_eq!(profils[0].id, uuid(PROFIL_1));
    assert_eq!(profils[0].prefs.poids_chevauchement, 0.5);

    let categories: Vec<String> = s
        .list_categories()
        .unwrap()
        .into_iter()
        .map(|c| c.nom)
        .collect();
    assert_eq!(
        categories,
        ["Collation", "Déjeuner", "Dessert", "Dîner", "Souper"]
    );

    let tags: Vec<String> = s.list_tags().unwrap().into_iter().map(|t| t.nom).collect();
    for attendu in [
        "chaud", "mijoté", "soupe", "comfort", "froid", "léger", "salade", "frais",
    ] {
        assert!(
            tags.iter().any(|t| t == attendu),
            "tag météo manquant: {attendu}"
        );
    }
}

#[test]
fn base_fichier_persistante_et_reouvrable() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("popote.db");

    let id = {
        let s = SqliteCuisineStorage::open(&chemin).unwrap();
        s.save_recette(&recette("Pâté chinois")).unwrap()
    };
    // Réouverture: les migrations ne sont pas réappliquées, les données restent.
    let s = SqliteCuisineStorage::open(&chemin).unwrap();
    assert_eq!(s.get_recette(id).unwrap().nom, "Pâté chinois");
    assert_eq!(s.list_profils().unwrap().len(), 2);
}

// --- Recettes --------------------------------------------------------------

#[test]
fn recette_aller_retour_complet() {
    let s = storage();
    let mut r = recette("Soupe à l'oignon");
    r.notes_personnelles = Some("Gratiner au four".to_owned());
    r.photo_path = Some("photos/soupe.jpg".to_owned());
    r.categories = vec![uuid(CAT_SOUPER), uuid(CAT_SOUPER)]; // doublon ignoré
    r.tags = vec![uuid(TAG_MIJOTE)];
    r.ingredients = vec![
        ingredient("Oignon", 800.0, 0),
        ingredient("Gruyère", 150.0, 1),
    ];
    r.etapes = vec![etape("Émincer les oignons", 0), etape("Caraméliser", 1)];
    r.est_favori = true;

    let id = s.save_recette(&r).unwrap();
    assert!(!id.is_nil());

    let lu = s.get_recette(id).unwrap();
    assert_eq!(lu.id, id);
    assert_eq!(lu.nom, "Soupe à l'oignon");
    assert_eq!(lu.difficulte, Some(Difficulte::Moyen));
    assert_eq!(lu.evaluation, Some(4));
    assert_eq!(lu.notes_personnelles.as_deref(), Some("Gratiner au four"));
    assert_eq!(lu.photo_path.as_deref(), Some("photos/soupe.jpg"));
    assert!(lu.est_favori);
    assert_eq!(lu.categories, vec![uuid(CAT_SOUPER)]);
    assert_eq!(lu.tags, vec![uuid(TAG_MIJOTE)]);

    let noms: Vec<&str> = lu.ingredients.iter().map(|i| i.nom.as_str()).collect();
    assert_eq!(noms, ["Oignon", "Gruyère"]);
    assert!(lu
        .ingredients
        .iter()
        .all(|i| i.recette_id == id && !i.id.is_nil()));
    assert_eq!(lu.ingredients[0].quantite, Some(800.0));
    assert!(lu.ingredients[0].est_principal);

    assert_eq!(lu.etapes.len(), 2);
    assert_eq!(lu.etapes[0].description, "Émincer les oignons");
    assert!(lu.etapes[0].preparable_avance);
    assert_eq!(lu.etapes[0].duree_conservation_h, Some(48));
    assert!(lu.etapes.iter().all(|e| e.recette_id == id));
}

#[test]
fn mise_a_jour_remplace_enfants_et_garde_created_at() {
    let s = storage();
    let mut r = recette("Chili");
    r.ingredients = vec![
        ingredient("Haricots", 500.0, 0),
        ingredient("Boeuf", 450.0, 1),
    ];
    r.categories = vec![uuid(CAT_SOUPER)];
    let id = s.save_recette(&r).unwrap();
    let original = s.get_recette(id).unwrap();

    let mut modifie = original.clone();
    modifie.nom = "Chili végé".to_owned();
    modifie.created_at = Utc::now() + Duration::days(10); // doit être ignoré
    modifie.ingredients.retain(|i| i.nom == "Haricots");
    modifie.categories = vec![];
    assert_eq!(s.save_recette(&modifie).unwrap(), id);

    let lu = s.get_recette(id).unwrap();
    assert_eq!(lu.nom, "Chili végé");
    assert_eq!(lu.created_at, original.created_at);
    assert!(lu.updated_at >= original.updated_at);
    assert_eq!(lu.ingredients.len(), 1);
    assert_eq!(lu.ingredients[0].id, original.ingredients[0].id);
    assert!(lu.categories.is_empty());
}

#[test]
fn recette_invalide_refusee() {
    let s = storage();
    let mut r = recette("   ");
    assert!(matches!(s.save_recette(&r), Err(PopotError::Validation(_))));

    r.nom = "Tarte".to_owned();
    r.evaluation = Some(6);
    assert!(matches!(s.save_recette(&r), Err(PopotError::Validation(_))));

    r.evaluation = None;
    r.categories = vec![Uuid::new_v4()]; // catégorie inexistante: clé étrangère
    assert!(matches!(s.save_recette(&r), Err(PopotError::Sqlite(_))));
    assert!(s
        .list_recettes(&FiltreRecette::default())
        .unwrap()
        .is_empty());
}

#[test]
fn list_recettes_filtres() {
    let s = storage();

    let mut a = recette("Crème brûlée");
    a.categories = vec![uuid(CAT_DESSERT)];
    a.est_favori = true;
    a.ingredients = vec![ingredient("Œufs", 6.0, 0)];
    let id_a = s.save_recette(&a).unwrap();

    let mut b = recette("Bœuf bourguignon");
    b.categories = vec![uuid(CAT_SOUPER)];
    b.tags = vec![uuid(TAG_MIJOTE)];
    b.envie_cuisiner = true;
    let id_b = s.save_recette(&b).unwrap();

    let mut c = recette("100% pur_jus");
    c.categories = vec![uuid(CAT_SOUPER)];
    let id_c = s.save_recette(&c).unwrap();

    let ids = |f: FiltreRecette| -> Vec<Uuid> {
        s.list_recettes(&f)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect()
    };

    // Tri par nom normalisé.
    assert_eq!(ids(FiltreRecette::default()), vec![id_c, id_b, id_a]);

    assert_eq!(
        ids(FiltreRecette {
            favoris_seulement: true,
            ..Default::default()
        }),
        vec![id_a]
    );
    assert_eq!(
        ids(FiltreRecette {
            envie_seulement: true,
            ..Default::default()
        }),
        vec![id_b]
    );
    assert_eq!(
        ids(FiltreRecette {
            categories: vec![uuid(CAT_SOUPER)],
            ..Default::default()
        }),
        vec![id_c, id_b]
    );
    assert_eq!(
        ids(FiltreRecette {
            categories: vec![uuid(CAT_SOUPER), uuid(CAT_DESSERT)],
            tags: vec![uuid(TAG_MIJOTE)],
            ..Default::default()
        }),
        vec![id_b]
    );

    // Recherche insensible à la casse et aux accents, aussi sur les ingrédients.
    let recherche = |q: &str| {
        ids(FiltreRecette {
            recherche: Some(q.to_owned()),
            ..Default::default()
        })
    };
    assert_eq!(recherche("CREME"), vec![id_a]);
    assert_eq!(recherche("boeuf"), vec![id_b]);
    assert_eq!(recherche("oeuf"), vec![id_b, id_a]); // « bœuf » se normalise en « boeuf »
    assert_eq!(recherche("œufs"), vec![id_a]);
    // Les jokers LIKE sont littéraux.
    assert_eq!(recherche("%"), vec![id_c]);
    assert_eq!(recherche("_"), vec![id_c]);
    assert_eq!(recherche("   "), vec![id_c, id_b, id_a]);

    // Le résumé porte les catégories et tags.
    let resume = s.list_recettes(&FiltreRecette::default()).unwrap();
    let rb = resume.iter().find(|r| r.id == id_b).unwrap();
    assert_eq!(rb.categories, vec![uuid(CAT_SOUPER)]);
    assert_eq!(rb.tags, vec![uuid(TAG_MIJOTE)]);
}

#[test]
fn delete_recette_cascade() {
    let s = storage();
    let mut r = recette("Pouding chômeur");
    r.ingredients = vec![ingredient("Sirop d'érable", 250.0, 0)];
    r.categories = vec![uuid(CAT_DESSERT)];
    let id = s.save_recette(&r).unwrap();
    s.save_evenement_scoring(&evenement(id, 1, ResultatScoring::Accepte))
        .unwrap();

    s.delete_recette(id).unwrap();
    assert!(matches!(
        s.get_recette(id),
        Err(PopotError::Introuvable { .. })
    ));
    assert!(s.get_evenements_scoring_recents(30).unwrap().is_empty());
    assert!(matches!(
        s.delete_recette(id),
        Err(PopotError::Introuvable { .. })
    ));
}

#[test]
fn get_recette_inexistante() {
    let s = storage();
    let erreur = s.get_recette(Uuid::new_v4()).unwrap_err();
    assert!(matches!(
        erreur,
        PopotError::Introuvable {
            entite: "recette",
            ..
        }
    ));
}

// --- Catégories et tags ----------------------------------------------------

#[test]
fn save_categorie_et_tag_idempotents() {
    let s = storage();
    // Insensible à la casse et aux accents: retourne l'existant.
    assert_eq!(s.save_categorie("souper").unwrap(), uuid(CAT_SOUPER));
    assert_eq!(s.save_tag("  MIJOTE ").unwrap(), uuid(TAG_MIJOTE));

    let id = s.save_categorie("  Brunch ").unwrap();
    assert_eq!(s.save_categorie("brunch").unwrap(), id);
    assert!(s
        .list_categories()
        .unwrap()
        .iter()
        .any(|c| c.id == id && c.nom == "Brunch"));

    assert!(matches!(s.save_tag(""), Err(PopotError::Validation(_))));
}

// --- Carnets ---------------------------------------------------------------

fn carnet(nom: &str, categories: &[&str], tags: &[&str]) -> Carnet {
    Carnet {
        id: Uuid::nil(),
        nom: nom.to_owned(),
        categories: categories.iter().map(|c| uuid(c)).collect(),
        tags: tags.iter().map(|t| uuid(t)).collect(),
    }
}

#[test]
fn carnet_aller_retour_et_suppression() {
    let s = storage();
    assert!(s.list_carnets().unwrap().is_empty());

    let mut c = carnet(
        "Soupers réconfort",
        &[CAT_SOUPER, CAT_SOUPER],
        &[TAG_MIJOTE],
    );
    let id = s.save_carnet(&c).unwrap();
    assert!(!id.is_nil());

    let lu = s.get_carnet(id).unwrap();
    assert_eq!(lu.nom, "Soupers réconfort");
    assert_eq!(lu.categories, vec![uuid(CAT_SOUPER)]); // doublon ignoré
    assert_eq!(lu.tags, vec![uuid(TAG_MIJOTE)]);

    // Mise à jour: les filtres sont remplacés en bloc.
    c.id = id;
    c.nom = "Desserts".to_owned();
    c.categories = vec![uuid(CAT_DESSERT)];
    c.tags = vec![];
    assert_eq!(s.save_carnet(&c).unwrap(), id);
    let liste = s.list_carnets().unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].nom, "Desserts");
    assert_eq!(liste[0].categories, vec![uuid(CAT_DESSERT)]);
    assert!(liste[0].tags.is_empty());

    s.delete_carnet(id).unwrap();
    assert!(matches!(
        s.get_carnet(id),
        Err(PopotError::Introuvable {
            entite: "carnet",
            ..
        })
    ));
    assert!(matches!(
        s.delete_carnet(id),
        Err(PopotError::Introuvable { .. })
    ));
}

#[test]
fn carnet_invalide_refuse() {
    let s = storage();
    assert!(matches!(
        s.save_carnet(&carnet("  ", &[], &[])),
        Err(PopotError::Validation(_))
    ));
    // Catégorie inexistante: clé étrangère, rien n'est écrit.
    let mut c = carnet("Fantôme", &[], &[]);
    c.categories = vec![Uuid::new_v4()];
    assert!(matches!(s.save_carnet(&c), Err(PopotError::Sqlite(_))));
    assert!(s.list_carnets().unwrap().is_empty());
}

#[test]
fn carnets_calcules_sur_les_recettes() {
    let s = storage();
    let soupers = s
        .save_carnet(&carnet("Soupers", &[CAT_SOUPER], &[]))
        .unwrap();
    let mijotes = s
        .save_carnet(&carnet("Soupers mijotés", &[CAT_SOUPER], &[TAG_MIJOTE]))
        .unwrap();
    let desserts = s
        .save_carnet(&carnet("Desserts", &[CAT_DESSERT], &[]))
        .unwrap();
    let tout = s.save_carnet(&carnet("Tout", &[], &[])).unwrap();

    let mut ragout = recette("Ragoût");
    ragout.categories = vec![uuid(CAT_SOUPER)];
    ragout.tags = vec![uuid(TAG_MIJOTE)];
    ragout.carnets = vec![desserts]; // valeur fournie ignorée: calculée à la lecture
    let id_ragout = s.save_recette(&ragout).unwrap();

    let mut tarte = recette("Tarte au sucre");
    tarte.categories = vec![uuid(CAT_DESSERT)];
    let id_tarte = s.save_recette(&tarte).unwrap();

    // Ordre: celui de list_carnets (tri par nom).
    assert_eq!(
        s.get_recette(id_ragout).unwrap().carnets,
        vec![soupers, mijotes, tout]
    );
    assert_eq!(
        s.get_recette(id_tarte).unwrap().carnets,
        vec![desserts, tout]
    );

    let resumes = s.list_recettes(&FiltreRecette::default()).unwrap();
    let carnets_de = |id: Uuid| resumes.iter().find(|r| r.id == id).unwrap().carnets.clone();
    assert_eq!(carnets_de(id_ragout), vec![soupers, mijotes, tout]);
    assert_eq!(carnets_de(id_tarte), vec![desserts, tout]);

    // Supprimer un carnet le retire des recettes; les recettes restent.
    s.delete_carnet(mijotes).unwrap();
    assert_eq!(
        s.get_recette(id_ragout).unwrap().carnets,
        vec![soupers, tout]
    );
}

// --- Plans de semaine ------------------------------------------------------

#[test]
fn plan_semaine_aller_retour() {
    let s = storage();
    let rid = s.save_recette(&recette("Tacos")).unwrap();
    let p = plan(
        lundi(),
        vec![
            slot(JourSemaine::Lundi, ContenuSlot::Fixe { recette_id: rid }),
            slot(JourSemaine::Mardi, ContenuSlot::Propose { recette_id: rid }),
            slot(
                JourSemaine::Mercredi,
                ContenuSlot::Note {
                    texte: "Restes".to_owned(),
                },
            ),
            slot(JourSemaine::Jeudi, ContenuSlot::Vide),
        ],
    );
    s.save_plan_semaine(&p).unwrap();

    // N'importe quel jour de la semaine retrouve le plan.
    let jeudi = lundi() + Duration::days(3);
    let lu = s.get_plan_semaine(jeudi).unwrap().unwrap();
    assert_eq!(lu.id, p.id);
    assert_eq!(lu.semaine, lundi());
    assert_eq!(lu.slots.len(), 4);
    assert_eq!(lu.slots[0].contenu, ContenuSlot::Fixe { recette_id: rid });
    assert_eq!(
        lu.slots[2].contenu,
        ContenuSlot::Note {
            texte: "Restes".to_owned()
        }
    );

    assert!(s
        .get_plan_semaine(lundi() + Duration::days(7))
        .unwrap()
        .is_none());

    let resumes = s.list_plans_semaine().unwrap();
    assert_eq!(resumes.len(), 1);
    assert_eq!(resumes[0].nb_slots_planifies, 3);

    // Mise à jour du même plan.
    let mut modifie = lu.clone();
    modifie.valide = true;
    s.save_plan_semaine(&modifie).unwrap();
    assert!(s.get_plan_semaine(lundi()).unwrap().unwrap().valide);
}

#[test]
fn plan_semaine_contraintes() {
    let s = storage();
    let mardi = lundi() + Duration::days(1);
    assert_eq!(mardi.weekday(), chrono::Weekday::Tue);
    assert!(matches!(
        s.save_plan_semaine(&plan(mardi, vec![])),
        Err(PopotError::Validation(_))
    ));

    s.save_plan_semaine(&plan(lundi(), vec![])).unwrap();
    // Un second plan (autre id) pour la même semaine est refusé.
    assert!(matches!(
        s.save_plan_semaine(&plan(lundi(), vec![])),
        Err(PopotError::Validation(_))
    ));

    s.save_plan_semaine(&plan(lundi() + Duration::days(7), vec![]))
        .unwrap();
    let semaines: Vec<NaiveDate> = s
        .list_plans_semaine()
        .unwrap()
        .into_iter()
        .map(|p| p.semaine)
        .collect();
    assert_eq!(semaines, vec![lundi() + Duration::days(7), lundi()]); // plus récent d'abord
}

// --- Gabarits --------------------------------------------------------------

#[test]
fn gabarit_aller_retour_et_suppression() {
    let s = storage();
    let g = GabaritSemaine {
        id: Uuid::nil(),
        nom: "Semaine type".to_owned(),
        slots: vec![
            SlotConfig {
                jour: JourSemaine::Lundi,
                moment: MomentRepas::Soir,
                mode: ModeSlot::Tirage,
                categories_autorisees: vec![uuid(CAT_SOUPER)],
                tags_autorises: vec![],
                frequence_min_jours: Some(7),
                frequence_max_jours: None,
            },
            SlotConfig {
                jour: JourSemaine::Mardi,
                moment: MomentRepas::Midi,
                mode: ModeSlot::Batch {
                    slot_reference: (JourSemaine::Lundi, MomentRepas::Soir),
                },
                categories_autorisees: vec![],
                tags_autorises: vec![],
                frequence_min_jours: None,
                frequence_max_jours: None,
            },
        ],
    };
    let id = s.save_gabarit(&g).unwrap();
    let lu = s.get_gabarit(id).unwrap();
    assert_eq!(lu.nom, "Semaine type");
    assert_eq!(lu.slots[0].mode, ModeSlot::Tirage);
    assert_eq!(lu.slots[0].frequence_min_jours, Some(7));
    assert_eq!(
        lu.slots[1].mode,
        ModeSlot::Batch {
            slot_reference: (JourSemaine::Lundi, MomentRepas::Soir)
        }
    );

    let mut renomme = lu.clone();
    renomme.nom = "Semaine chargée".to_owned();
    assert_eq!(s.save_gabarit(&renomme).unwrap(), id);
    assert_eq!(s.list_gabarits().unwrap().len(), 1);
    assert_eq!(s.list_gabarits().unwrap()[0].nom, "Semaine chargée");

    // Un plan qui référence le gabarit survit à sa suppression.
    let mut p = plan(lundi(), vec![]);
    p.gabarit_id = Some(id);
    s.save_plan_semaine(&p).unwrap();
    s.delete_gabarit(id).unwrap();
    assert!(s
        .get_plan_semaine(lundi())
        .unwrap()
        .unwrap()
        .gabarit_id
        .is_none());
    assert!(matches!(
        s.get_gabarit(id),
        Err(PopotError::Introuvable { .. })
    ));
    assert!(matches!(
        s.delete_gabarit(id),
        Err(PopotError::Introuvable { .. })
    ));
}

// --- Scoring ---------------------------------------------------------------

#[test]
fn historique_scoring_fenetre_et_ordre() {
    let s = storage();
    let r1 = s.save_recette(&recette("Pad thaï")).unwrap();
    let r2 = s.save_recette(&recette("Ramen")).unwrap();

    s.save_evenement_scoring(&evenement(r1, 1, ResultatScoring::Accepte))
        .unwrap();
    s.save_evenement_scoring(&evenement(r1, 5, ResultatScoring::Refuse))
        .unwrap();
    s.save_evenement_scoring(&evenement(r1, 40, ResultatScoring::Accepte))
        .unwrap();
    s.save_evenement_scoring(&evenement(r2, 2, ResultatScoring::Accepte))
        .unwrap();

    let historique = s.get_historique_recette(r1, 30).unwrap();
    assert_eq!(historique.len(), 2);
    assert!(historique[0].timestamp > historique[1].timestamp);
    assert_eq!(historique[1].resultat, ResultatScoring::Refuse);
    assert!(matches!(
        historique[1].raison_rejet,
        Some(RaisonRejet::Repetition)
    ));
    assert_eq!(historique[1].temperature_c, Some(-3.5));
    assert_eq!(historique[1].moment, "soir");

    assert_eq!(s.get_historique_recette(r1, 365).unwrap().len(), 3);

    let recents: Vec<Uuid> = s
        .get_evenements_scoring_recents(3)
        .unwrap()
        .into_iter()
        .map(|e| e.recette_id)
        .collect();
    assert_eq!(recents, vec![r1, r2]);
}

#[test]
fn evenement_invalide_refuse() {
    let s = storage();
    let r = s.save_recette(&recette("Poutine")).unwrap();
    let mut e = evenement(r, 0, ResultatScoring::Accepte);
    e.moment = "nuit".to_owned();
    assert!(matches!(
        s.save_evenement_scoring(&e),
        Err(PopotError::Validation(_))
    ));
    e.moment = "midi".to_owned();
    e.mois = 13;
    assert!(matches!(
        s.save_evenement_scoring(&e),
        Err(PopotError::Validation(_))
    ));
}

// --- Vetos -----------------------------------------------------------------

#[test]
fn vetos_actifs_et_purge() {
    let s = storage();
    let aujourdhui = Local::now().date_naive();
    let id_actif = s
        .save_veto(&veto("coriandre", aujourdhui + Duration::days(3)))
        .unwrap();
    let id_jour = s.save_veto(&veto("champignons", aujourdhui)).unwrap();
    s.save_veto(&veto("poivron", aujourdhui - Duration::days(1)))
        .unwrap();

    let actifs: Vec<Uuid> = s
        .list_vetos_actifs()
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect();
    assert_eq!(actifs, vec![id_jour, id_actif]); // expire_le inclus, tri par expiration

    assert_eq!(s.purge_vetos_expires().unwrap(), 1);
    assert_eq!(s.purge_vetos_expires().unwrap(), 0);

    s.delete_veto(id_actif).unwrap();
    assert_eq!(s.list_vetos_actifs().unwrap().len(), 1);
    assert!(matches!(
        s.delete_veto(id_actif),
        Err(PopotError::Introuvable { .. })
    ));
    assert!(matches!(
        s.save_veto(&veto(" ", aujourdhui)),
        Err(PopotError::Validation(_))
    ));
}

// --- Épicerie --------------------------------------------------------------

#[test]
fn liste_epicerie_une_par_plan() {
    let s = storage();
    let rid = s.save_recette(&recette("Lasagne")).unwrap();
    let p = plan(lundi(), vec![]);
    s.save_plan_semaine(&p).unwrap();
    assert!(s.get_liste_epicerie(p.id).unwrap().is_none());

    let liste = ListeEpicerie {
        id: Uuid::new_v4(),
        plan_id: p.id,
        items: vec![ItemEpicerie {
            ingredient_nom: "tomates".to_owned(),
            quantite_totale: 796.0,
            unite: Some("ml".to_owned()),
            recettes_sources: vec![rid],
            coche: false,
            fusion_suggeree: false,
        }],
        items_manuels: vec![ItemManuel {
            id: Uuid::new_v4(),
            texte: "Papier essuie-tout".to_owned(),
            coche: true,
        }],
        generated_at: Utc::now(),
    };
    s.save_liste_epicerie(&liste).unwrap();

    let lu = s.get_liste_epicerie(p.id).unwrap().unwrap();
    assert_eq!(lu.id, liste.id);
    assert_eq!(lu.items[0].ingredient_nom, "tomates");
    assert_eq!(lu.items[0].recettes_sources, vec![rid]);
    assert_eq!(lu.items_manuels[0].texte, "Papier essuie-tout");
    assert!(lu.items_manuels[0].coche);

    // Une régénération remplace la liste existante du plan.
    let regeneree = ListeEpicerie {
        id: Uuid::new_v4(),
        items: vec![],
        ..liste.clone()
    };
    s.save_liste_epicerie(&regeneree).unwrap();
    let lu = s.get_liste_epicerie(p.id).unwrap().unwrap();
    assert_eq!(lu.id, regeneree.id);
    assert!(lu.items.is_empty());
}

// --- Profils ---------------------------------------------------------------

#[test]
fn profils_lecture_et_mise_a_jour() {
    let s = storage();
    let mut p = s.get_profil(uuid(PROFIL_1)).unwrap();
    assert_eq!(p.nom, "Profil 1");

    p.nom = "Alex".to_owned();
    p.prefs.poids_chevauchement = 0.8;
    assert_eq!(s.save_profil(&p).unwrap(), p.id);
    let lu = s.get_profil(p.id).unwrap();
    assert_eq!(lu.nom, "Alex");
    assert_eq!(lu.prefs.poids_chevauchement, 0.8);
    assert_eq!(s.list_profils().unwrap().len(), 2);

    assert!(matches!(
        s.get_profil(Uuid::new_v4()),
        Err(PopotError::Introuvable { .. })
    ));
}

#[test]
fn storage_utilisable_comme_trait_objet() {
    use std::sync::Arc;
    let s: Arc<dyn CuisineStorage> = Arc::new(storage());
    let s2 = Arc::clone(&s);
    let fil = std::thread::spawn(move || s2.save_recette(&recette("Bannique")).unwrap());
    let id = fil.join().unwrap();
    assert_eq!(s.get_recette(id).unwrap().nom, "Bannique");
}
