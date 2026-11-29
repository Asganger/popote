//! Analyse de préparation d'avance: transforme les étapes `preparable_avance`
//! des recettes d'un plan en une liste de tâches regroupées.
//!
//! 1. On collecte les étapes `preparable_avance = true` de chaque recette du
//!    plan (une recette placée deux fois compte deux fois).
//! 2. Dans chaque étape, on repère la première action connue (couper, hacher,
//!    émincer, râper, éplucher, laver, mariner, cuire, préparer, avec leurs
//!    synonymes et conjugaisons courantes) et les ingrédients de la recette
//!    qui y sont nommés: par nom complet, ou par un mot désignant unique dans
//!    la recette — le premier mot (« le poivron » → « poivron rouge ») ou un
//!    mot après « de » (« l'ail » → « gousses d'ail »). Eau,
//!    sel, poivre, huile, sucre et farine ne sont jamais des cibles de prep.
//! 3. Les couples (action, ingrédient normalisé) identiques sont fusionnés
//!    entre recettes, avec les quantités sommées et mises à l'échelle des
//!    portions du slot: « Hacher 2 kg d'oignons ».
//! 4. Une étape sans action ou sans ingrédient reconnu devient une tâche
//!    autonome reprenant sa description (fusionnée si elle est identique).
//! 5. Une tâche fusionnée garde la conservation la plus courte de ses étapes.
//!    Les tâches sont triées dans l'ordre d'exécution: `duree_conservation_h`
//!    décroissante (ce qui se conserve le moins longtemps est préparé en
//!    dernier), inconnue tout à la fin, puis par description; `ordre` part
//!    de 1.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::epicerie::{formater_quantite, SommeQuantites};
use crate::engine::{charger_plan, charger_recettes, occurrences};
use crate::models::{Ingredient, PlanSemaine, Recette};
use crate::storage::CuisineStorage;
use crate::texte::{cle_ingredient, contient_sequence, mots, mots_cles, normaliser};
use crate::Result;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanPrep {
    pub taches: Vec<TachePrep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TachePrep {
    pub description: String, // "Couper 2 kg d'oignons"
    pub recettes_concernees: Vec<Uuid>,
    pub duree_conservation_h: Option<u32>,
    pub ordre: u32, // ordre d'exécution: conservation décroissante
}

struct Action {
    canon: &'static str,
    affichage: &'static str,
    /// Radicaux des verbes du 1er groupe (formes: -er, -ez, -é, -és, -ée, -ées).
    radicaux: &'static [&'static str],
    /// Formes irrégulières, normalisées.
    formes: &'static [&'static str],
}

const ACTIONS: &[Action] = &[
    Action {
        canon: "couper",
        affichage: "Couper",
        radicaux: &["coup", "taill"],
        formes: &[],
    },
    Action {
        canon: "hacher",
        affichage: "Hacher",
        radicaux: &["hach", "cisel"],
        formes: &[],
    },
    Action {
        canon: "emincer",
        affichage: "Émincer",
        radicaux: &["eminc", "tranch"],
        formes: &[],
    },
    Action {
        canon: "raper",
        affichage: "Râper",
        radicaux: &["rap"],
        formes: &[],
    },
    Action {
        canon: "eplucher",
        affichage: "Éplucher",
        radicaux: &["epluch", "pel"],
        formes: &[],
    },
    Action {
        canon: "laver",
        affichage: "Laver",
        radicaux: &["lav", "rinc"],
        formes: &[],
    },
    Action {
        canon: "mariner",
        affichage: "Faire mariner",
        radicaux: &["marin"],
        formes: &[],
    },
    Action {
        canon: "cuire",
        affichage: "Cuire",
        radicaux: &[],
        formes: &[
            "cuire",
            "cuisez",
            "cuit",
            "cuite",
            "cuits",
            "cuites",
            "precuire",
            "precuisez",
            "precuit",
            "precuite",
            "precuits",
            "precuites",
        ],
    },
    Action {
        canon: "preparer",
        affichage: "Préparer",
        radicaux: &["prepar"],
        formes: &[],
    },
];

const TERMINAISONS: &[&str] = &["er", "ez", "e", "es", "ee", "ees"];

/// Ingrédients qu'on ne « prépare » pas d'avance (mots normalisés).
const IGNORES_PREP: &[&str] = &["eau", "sel", "poivre", "huile", "sucre", "farine"];

/// Construit le plan de prep d'un plan de semaine (partie pure).
///
/// `recettes` doit contenir les recettes du plan; une recette absente est
/// ignorée.
pub fn construire_plan_prep(plan: &PlanSemaine, recettes: &HashMap<Uuid, Recette>) -> PlanPrep {
    let mut groupes: Vec<Groupe> = Vec::new();
    let mut index: HashMap<(String, String), usize> = HashMap::new();
    let mut contributions: HashSet<(usize, usize, Uuid)> = HashSet::new();

    for (rang, occurrence) in occurrences(plan).into_iter().enumerate() {
        let Some(recette) = recettes.get(&occurrence.recette_id) else {
            continue;
        };
        let ratio = occurrence.ratio(recette);

        for etape in recette.etapes.iter().filter(|e| e.preparable_avance) {
            let action = premiere_action(&etape.description);
            let cibles = match action {
                Some(_) => ingredients_mentionnes(&etape.description, &recette.ingredients),
                None => Vec::new(),
            };

            match action {
                Some(action) if !cibles.is_empty() => {
                    for ingredient in cibles {
                        let cle = (action.canon.to_owned(), cle_ingredient(&ingredient.nom));
                        let i = *index.entry(cle).or_insert_with(|| {
                            groupes.push(Groupe::nouveau(Sorte::Action {
                                affichage: action.affichage,
                                nom: ingredient.nom.trim().to_lowercase(),
                                somme: SommeQuantites::default(),
                            }));
                            groupes.len() - 1
                        });
                        let groupe = &mut groupes[i];
                        // Une même occurrence ne compte un ingrédient qu'une fois
                        // par groupe, même si plusieurs étapes le mentionnent.
                        if contributions.insert((rang, i, ingredient.id)) {
                            if let Sorte::Action { somme, .. } = &mut groupe.sorte {
                                somme.ajouter(
                                    ingredient.quantite,
                                    ingredient.unite.as_deref(),
                                    ratio,
                                    recette.id,
                                );
                            }
                        }
                        groupe.ajouter_source(recette.id, etape.duree_conservation_h);
                    }
                }
                _ => {
                    let cle = (String::new(), normaliser(&etape.description));
                    let i = *index.entry(cle).or_insert_with(|| {
                        groupes.push(Groupe::nouveau(Sorte::Autonome {
                            description: etape.description.trim().to_owned(),
                        }));
                        groupes.len() - 1
                    });
                    groupes[i].ajouter_source(recette.id, etape.duree_conservation_h);
                }
            }
        }
    }

    let mut taches: Vec<TachePrep> = groupes
        .into_iter()
        .map(|g| TachePrep {
            description: g.sorte.description(),
            recettes_concernees: g.recettes,
            duree_conservation_h: g.conservation,
            ordre: 0,
        })
        .collect();
    // Ordre d'exécution: ce qui se conserve le plus longtemps d'abord, le
    // plus fragile en dernier (au plus près du repas); conservation inconnue
    // à la toute fin, par prudence.
    taches.sort_by(|a, b| {
        let cle = |t: &TachePrep| {
            (
                t.duree_conservation_h.is_none(),
                std::cmp::Reverse(t.duree_conservation_h),
            )
        };
        cle(a)
            .cmp(&cle(b))
            .then_with(|| normaliser(&a.description).cmp(&normaliser(&b.description)))
    });
    for (i, tache) in taches.iter_mut().enumerate() {
        tache.ordre = u32::try_from(i + 1).unwrap_or(u32::MAX);
    }
    PlanPrep { taches }
}

/// Génère le plan de prep d'un plan stocké.
pub fn generer_plan_prep(storage: &dyn CuisineStorage, plan_id: Uuid) -> Result<PlanPrep> {
    let plan = charger_plan(storage, plan_id)?;
    let occ = occurrences(&plan);
    let recettes = charger_recettes(storage, occ.iter().map(|o| o.recette_id))?;
    Ok(construire_plan_prep(&plan, &recettes))
}

// ---------------------------------------------------------------------------
// Regroupement
// ---------------------------------------------------------------------------

enum Sorte {
    Action {
        affichage: &'static str,
        nom: String,
        somme: SommeQuantites,
    },
    Autonome {
        description: String,
    },
}

impl Sorte {
    fn description(&self) -> String {
        match self {
            Sorte::Autonome { description } => description.clone(),
            Sorte::Action {
                affichage,
                nom,
                somme,
            } => {
                let parts: Vec<_> = somme
                    .resultats()
                    .into_iter()
                    .filter_map(|q| q.quantite.filter(|v| *v > 0.0).map(|v| (v, q.unite)))
                    .collect();
                let Some((_, derniere_unite)) = parts.last() else {
                    return format!("{affichage} {nom}");
                };
                let liaison = if derniere_unite.is_some() {
                    de(nom)
                } else {
                    " "
                };
                let quantites = parts
                    .iter()
                    .map(|(q, u)| formater_quantite(*q, u.as_deref()))
                    .collect::<Vec<_>>()
                    .join(" + ");
                format!("{affichage} {quantites}{liaison}{nom}")
            }
        }
    }
}

struct Groupe {
    sorte: Sorte,
    recettes: Vec<Uuid>,
    conservation: Option<u32>,
}

impl Groupe {
    fn nouveau(sorte: Sorte) -> Self {
        Self {
            sorte,
            recettes: Vec::new(),
            conservation: None,
        }
    }

    fn ajouter_source(&mut self, recette_id: Uuid, conservation_h: Option<u32>) {
        if !self.recettes.contains(&recette_id) {
            self.recettes.push(recette_id);
        }
        self.conservation = match (self.conservation, conservation_h) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}

/// « d' » devant voyelle ou h, « de » sinon (avec les espaces).
fn de(nom: &str) -> &'static str {
    match normaliser(nom).chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'h') => " d'",
        _ => " de ",
    }
}

// ---------------------------------------------------------------------------
// Analyse des étapes
// ---------------------------------------------------------------------------

fn est_forme(mot: &str, action: &Action) -> bool {
    action.formes.contains(&mot)
        || action.radicaux.iter().any(|r| {
            mot.strip_prefix(r)
                .is_some_and(|fin| TERMINAISONS.contains(&fin))
        })
}

fn premiere_action(description: &str) -> Option<&'static Action> {
    mots(description)
        .iter()
        .find_map(|m| ACTIONS.iter().find(|a| est_forme(m, a)))
}

fn est_ignore_prep(nom: &str) -> bool {
    mots_cles(nom)
        .iter()
        .any(|m| IGNORES_PREP.contains(&m.as_str()))
}

/// Mots par lesquels une étape peut désigner un ingrédient: son premier mot
/// (« poivron » pour « poivron rouge ») et tout mot qui suit « de »
/// (« ail » pour « gousses d'ail », « céleri » pour « branches de céleri »).
fn mots_designants(nom: &str) -> Vec<String> {
    let bruts = mots(nom);
    let significatifs = mots_cles(nom);
    let mut designants: Vec<String> = significatifs.first().cloned().into_iter().collect();
    for paire in bruts.windows(2) {
        if matches!(paire[0].as_str(), "de" | "d" | "du" | "des") {
            let mot = crate::texte::singulier(&paire[1]);
            if !designants.contains(&mot) {
                designants.push(mot);
            }
        }
    }
    designants
}

fn ingredients_mentionnes<'a>(
    description: &str,
    ingredients: &'a [Ingredient],
) -> Vec<&'a Ingredient> {
    let mots_etape = mots_cles(description);
    let designants: Vec<Vec<String>> = ingredients
        .iter()
        .map(|i| mots_designants(&i.nom))
        .collect();
    // Un mot désignant n'est fiable que s'il n'appartient qu'à un ingrédient.
    let est_unique = |mot: &String| designants.iter().filter(|d| d.contains(mot)).count() == 1;

    let mut trouves = Vec::new();
    let mut cles_vues = HashSet::new();
    for (ingredient, siens) in ingredients.iter().zip(&designants) {
        if est_ignore_prep(&ingredient.nom) {
            continue;
        }
        let complet = contient_sequence(&mots_etape, &mots_cles(&ingredient.nom));
        let partiel = siens
            .iter()
            .any(|m| mots_etape.contains(m) && est_unique(m));
        if (complet || partiel) && cles_vues.insert(cle_ingredient(&ingredient.nom)) {
            trouves.push(ingredient);
        }
    }
    trouves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fixtures::*;
    use crate::models::{ContenuSlot, Etape, JourSemaine};

    fn avec(nom: &str, ingredients: Vec<Ingredient>, etapes: Vec<Etape>) -> Recette {
        let mut r = recette(nom);
        r.ingredients = ingredients;
        r.etapes = etapes;
        r
    }

    fn prep(plan: &PlanSemaine, recettes: &[&Recette]) -> PlanPrep {
        let carte = recettes.iter().map(|r| (r.id, (*r).clone())).collect();
        construire_plan_prep(plan, &carte)
    }

    fn descriptions(p: &PlanPrep) -> Vec<&str> {
        p.taches.iter().map(|t| t.description.as_str()).collect()
    }

    #[test]
    fn detection_des_actions() {
        let canon = |d: &str| premiere_action(d).map(|a| a.canon);
        assert_eq!(canon("Hachez finement l'oignon"), Some("hacher"));
        assert_eq!(canon("Émincer le poireau"), Some("emincer"));
        assert_eq!(canon("Trancher le pain"), Some("emincer"));
        assert_eq!(canon("Faites mariner le poulet"), Some("mariner"));
        assert_eq!(canon("Cuisez le riz"), Some("cuire"));
        assert_eq!(canon("Râpez le fromage"), Some("raper"));
        assert_eq!(canon("Pelez et coupez les pommes"), Some("eplucher"));
        assert_eq!(canon("Servir chaud"), None);
        assert_eq!(canon("Un plat rapide"), None); // « rapide » n'est pas « râper »
    }

    #[test]
    fn regroupe_entre_recettes_avec_quantites_mises_a_l_echelle() {
        let a = avec(
            "Soupe",
            vec![ingredient("Oignons", Some(1.0), Some("kg"), true)],
            vec![etape("Hacher les oignons", true, Some(48))],
        );
        let b = avec(
            "Tarte",
            vec![ingredient("oignon", Some(500.0), Some("g"), true)],
            vec![etape("Hachez l'oignon finement", true, Some(24))],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4), // 1 kg
            slot(JourSemaine::Mardi, fixe(&b), 8), // 2 × 500 g
        ]);
        let r = prep(&p, &[&a, &b]);
        assert_eq!(r.taches.len(), 1);
        let t = &r.taches[0];
        assert_eq!(t.description, "Hacher 2 kg d'oignons");
        assert_eq!(t.recettes_concernees, vec![a.id, b.id]);
        assert_eq!(t.duree_conservation_h, Some(24)); // la plus courte
        assert_eq!(t.ordre, 1);
    }

    #[test]
    fn recette_presente_deux_fois_compte_deux_fois() {
        let r = avec(
            "Riz frit",
            vec![ingredient("Riz", Some(300.0), Some("g"), true)],
            vec![
                etape("Cuire le riz", true, Some(72)),
                etape("Laisser refroidir le riz cuit", false, None),
            ],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&r), 4),
            slot(
                JourSemaine::Jeudi,
                ContenuSlot::Propose { recette_id: r.id },
                4,
            ),
        ]);
        let t = prep(&p, &[&r]);
        assert_eq!(descriptions(&t), ["Cuire 600 g de riz"]);
        assert_eq!(t.taches[0].recettes_concernees, vec![r.id]);
    }

    #[test]
    fn actions_differentes_restent_separees() {
        let r = avec(
            "Salade et potage",
            vec![ingredient("Carottes", Some(4.0), None, false)],
            vec![
                etape("Couper les carottes en dés", true, Some(48)),
                etape("Râper les carottes", true, Some(24)),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        assert_eq!(
            descriptions(&prep(&p, &[&r])),
            ["Couper 4 carottes", "Râper 4 carottes"]
        );
    }

    #[test]
    fn plusieurs_ingredients_dans_une_etape() {
        let r = avec(
            "Bolognaise",
            vec![
                ingredient("Oignon", Some(1.0), None, false),
                ingredient("Gousses d'ail", Some(3.0), None, false),
                ingredient("Céleri", Some(2.0), Some("branches"), false),
                ingredient("Huile d'olive", Some(2.0), Some("c. à s."), false),
                ingredient("Boeuf haché", Some(450.0), Some("g"), true),
            ],
            vec![etape(
                "Hacher l'oignon, l'ail et le céleri; réserver avec l'huile",
                true,
                Some(24),
            )],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        assert_eq!(
            descriptions(&prep(&p, &[&r])),
            [
                "Hacher 1 oignon",
                "Hacher 2 branches de céleri",
                "Hacher 3 gousses d'ail"
            ]
        );
    }

    #[test]
    fn correspondance_par_premier_mot_si_unique() {
        let unique = avec(
            "Fajitas",
            vec![ingredient("Poivron rouge", Some(2.0), None, false)],
            vec![etape("Émincer le poivron", true, Some(24))],
        );
        let ambigu = avec(
            "Ratatouille",
            vec![
                ingredient("Poivron rouge", Some(1.0), None, false),
                ingredient("Poivron vert", Some(1.0), None, false),
            ],
            vec![etape("Émincer les poivrons", true, Some(24))],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&unique), 4),
            slot(JourSemaine::Mardi, fixe(&ambigu), 4),
        ]);
        let resultat = prep(&p, &[&unique, &ambigu]);
        let mut d = descriptions(&resultat);
        d.sort_unstable();
        assert_eq!(d, ["Émincer 2 poivron rouge", "Émincer les poivrons"]);
    }

    #[test]
    fn etapes_autonomes_et_non_preparables() {
        let r = avec(
            "Salade",
            vec![
                ingredient("Épinards", Some(142.0), Some("g"), true),
                ingredient("Huile", Some(3.0), Some("c. à s."), false),
            ],
            vec![
                etape("Laver les épinards à l'eau froide", true, Some(48)),
                etape("Préparer la vinaigrette avec l'huile", true, Some(168)),
                etape("Servir aussitôt", false, None),
            ],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&r), 4),
            slot(JourSemaine::Mercredi, fixe(&r), 4),
        ]);
        let t = prep(&p, &[&r]);
        // L'eau et l'huile ne sont pas des cibles: la vinaigrette reste autonome,
        // fusionnée entre les deux occurrences.
        assert_eq!(
            descriptions(&t),
            [
                "Préparer la vinaigrette avec l'huile",
                "Laver 284 g d'épinards"
            ]
        );
        assert_eq!(t.taches[0].recettes_concernees, vec![r.id]);
    }

    #[test]
    fn sans_quantite_ou_sans_unite() {
        let r = avec(
            "Tacos",
            vec![
                ingredient("Coriandre", None, None, false),
                ingredient("Échalotes", Some(3.0), None, false),
            ],
            vec![etape(
                "Hacher la coriandre et les échalotes",
                true,
                Some(12),
            )],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        assert_eq!(
            descriptions(&prep(&p, &[&r])),
            ["Hacher 3 échalotes", "Hacher coriandre"]
        );
    }

    #[test]
    fn tri_par_conservation_decroissante_inconnue_en_dernier() {
        let r = avec(
            "Mijoté",
            vec![
                ingredient("Poulet", Some(500.0), Some("g"), true),
                ingredient("Carottes", Some(3.0), None, false),
                ingredient("Pommes de terre", Some(4.0), None, false),
                ingredient("Parmesan", Some(50.0), Some("g"), false),
            ],
            vec![
                etape("Éplucher les pommes de terre", true, None),
                etape("Faire mariner le poulet", true, Some(24)),
                etape("Râper le parmesan", true, Some(120)),
                etape("Couper les carottes", true, Some(72)),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        let t = prep(&p, &[&r]);
        assert_eq!(
            descriptions(&t),
            [
                "Râper 50 g de parmesan",        // 120 h: en premier
                "Couper 3 carottes",             // 72 h
                "Faire mariner 500 g de poulet", // 24 h: en dernier
                "Éplucher 4 pommes de terre",    // inconnue: tout à la fin
            ]
        );
        let ordres: Vec<u32> = t.taches.iter().map(|t| t.ordre).collect();
        assert_eq!(ordres, [1, 2, 3, 4]);
        assert_eq!(t.taches[3].duree_conservation_h, None);
    }

    #[test]
    fn unites_incompatibles_jointes() {
        let a = avec(
            "A",
            vec![ingredient("Persil", Some(1.0), Some("tasse"), false)],
            vec![etape("Hacher le persil", true, Some(24))],
        );
        let b = avec(
            "B",
            vec![ingredient("Persil", Some(30.0), Some("g"), false)],
            vec![etape("Hacher le persil", true, Some(48))],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
        ]);
        assert_eq!(
            descriptions(&prep(&p, &[&a, &b])),
            ["Hacher 1 tasse + 30 g de persil"]
        );
    }

    #[test]
    fn plan_vide_ou_recettes_absentes() {
        let fantome = recette("Supprimée");
        let p = plan(vec![
            slot(JourSemaine::Lundi, ContenuSlot::Vide, 4),
            slot(JourSemaine::Mardi, fixe(&fantome), 4),
        ]);
        assert!(prep(&p, &[]).taches.is_empty());
    }

    #[test]
    fn generation_depuis_le_storage() {
        use crate::{PopotError, SqliteCuisineStorage};

        let s = SqliteCuisineStorage::open_in_memory().unwrap();
        let mut r = avec(
            "Curry",
            vec![ingredient("Patates douces", Some(2.0), None, true)],
            vec![etape("Peler les patates douces", true, Some(48))],
        );
        r.id = s.save_recette(&r).unwrap();
        let p = plan(vec![slot(JourSemaine::Mardi, fixe(&r), 2)]);
        s.save_plan_semaine(&p).unwrap();

        let resultat = generer_plan_prep(&s, p.id).unwrap();
        assert_eq!(descriptions(&resultat), ["Éplucher 1 patates douces"]);
        assert_eq!(resultat.taches[0].recettes_concernees, vec![r.id]);
        assert!(matches!(
            generer_plan_prep(&s, Uuid::new_v4()),
            Err(PopotError::Introuvable { .. })
        ));
    }
}
