//! Génération de la liste d'épicerie d'un plan de semaine.
//!
//! 1. Chaque slot `Fixe` ou `Propose` apporte les ingrédients de sa recette,
//!    mis à l'échelle par `slot.portions / recette.portions_base` (ratio
//!    propre à chaque slot).
//! 2. Les ingrédients sont fusionnés par nom normalisé ([`cle_ingredient`]:
//!    minuscules, sans accents, singulier basique).
//! 3. Les quantités s'additionnent quand les unités sont compatibles: même
//!    unité, ou unités convertibles d'une même famille (g/kg/lb/oz,
//!    ml/cl/dl/l et mesures de cuisine: c. à thé = 5 ml, c. à soupe = 15 ml,
//!    tasse = 250 ml). Les alias courants sont reconnus (« c. à s. »,
//!    « cuillères à soupe », « tbsp »…). Une seule unité: total dans cette
//!    unité. Mesures de cuisine seulement: total dans la plus grande mesure
//!    utilisée qui fait au moins 1. Sinon, total en g ou en ml (kg ou l à
//!    partir de 1000).
//! 4. Même nom mais unités incompatibles (« 2 tasses » et « 100 g » de
//!    farine): items séparés, marqués `fusion_suggeree`.
//! 5. Les ingrédients universels apparaissent par défaut; l'option
//!    `exclure_universels` les retire.
//! 6. Tri alphabétique (nom normalisé). Les ingrédients n'ayant pas de
//!    catégorie dans le modèle, le tri par catégorie n'est pas appliqué.
//!
//! Un ingrédient sans quantité a `quantite_totale = 0.0` (« au besoin »).
//! Une régénération conserve l'id de la liste existante, ses items manuels
//! et les cases déjà cochées.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::scoring::est_universel;
use crate::engine::{charger_plan, charger_recettes, occurrences};
use crate::models::{ItemEpicerie, ListeEpicerie, PlanSemaine, Recette};
use crate::storage::CuisineStorage;
use crate::texte::{cle_ingredient, normaliser};
use crate::Result;

/// Options de génération.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OptionsEpicerie {
    /// Retire les ingrédients universels (ail, oignon, sel…) de la liste.
    pub exclure_universels: bool,
}

/// Construit la liste d'épicerie d'un plan (partie pure).
///
/// `recettes` doit contenir les recettes du plan; une recette absente est
/// ignorée.
pub fn construire_liste(
    plan: &PlanSemaine,
    recettes: &HashMap<Uuid, Recette>,
    options: &OptionsEpicerie,
    existante: Option<&ListeEpicerie>,
    maintenant: DateTime<Utc>,
) -> ListeEpicerie {
    let mut groupes: Vec<(String, String, SommeQuantites)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();

    for occurrence in occurrences(plan) {
        let Some(recette) = recettes.get(&occurrence.recette_id) else {
            continue;
        };
        let ratio = occurrence.ratio(recette);
        for ingredient in &recette.ingredients {
            if options.exclure_universels && est_universel(&ingredient.nom) {
                continue;
            }
            let cle = cle_ingredient(&ingredient.nom);
            if cle.is_empty() {
                continue;
            }
            let i = *index.entry(cle.clone()).or_insert_with(|| {
                groupes.push((
                    cle,
                    ingredient.nom.trim().to_owned(),
                    SommeQuantites::default(),
                ));
                groupes.len() - 1
            });
            groupes[i].2.ajouter(
                ingredient.quantite,
                ingredient.unite.as_deref(),
                ratio,
                recette.id,
            );
        }
    }

    let coches: HashSet<(String, String)> = existante
        .map(|l| {
            l.items
                .iter()
                .filter(|i| i.coche)
                .map(|i| {
                    (
                        cle_ingredient(&i.ingredient_nom),
                        analyser_unite(i.unite.as_deref()).famille,
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let mut items: Vec<(String, ItemEpicerie)> = Vec::new();
    for (cle, nom, somme) in groupes {
        let resultats = somme.resultats();
        let fusion_suggeree = resultats.len() > 1;
        for q in resultats {
            let coche = coches.contains(&(cle.clone(), q.famille.clone()));
            items.push((
                cle.clone(),
                ItemEpicerie {
                    ingredient_nom: nom.clone(),
                    quantite_totale: q.quantite.unwrap_or(0.0),
                    unite: q.unite,
                    recettes_sources: q.sources,
                    coche,
                    fusion_suggeree,
                },
            ));
        }
    }
    items.sort_by(|(cle_a, a), (cle_b, b)| {
        cle_a.cmp(cle_b).then_with(|| {
            let ua = a.unite.as_deref().map(normaliser).unwrap_or_default();
            let ub = b.unite.as_deref().map(normaliser).unwrap_or_default();
            ua.cmp(&ub)
        })
    });

    ListeEpicerie {
        id: existante.map_or_else(Uuid::new_v4, |l| l.id),
        plan_id: plan.id,
        items: items.into_iter().map(|(_, item)| item).collect(),
        items_manuels: existante
            .map(|l| l.items_manuels.clone())
            .unwrap_or_default(),
        generated_at: maintenant,
    }
}

/// Génère la liste d'un plan stocké. La liste n'est pas sauvegardée: c'est
/// à l'appelant de le faire (`save_liste_epicerie`).
pub fn generer_liste_epicerie(
    storage: &dyn CuisineStorage,
    plan_id: Uuid,
    options: &OptionsEpicerie,
    maintenant: DateTime<Utc>,
) -> Result<ListeEpicerie> {
    let plan = charger_plan(storage, plan_id)?;
    let occ = occurrences(&plan);
    let recettes = charger_recettes(storage, occ.iter().map(|o| o.recette_id))?;
    let existante = storage.get_liste_epicerie(plan_id)?;
    Ok(construire_liste(
        &plan,
        &recettes,
        options,
        existante.as_ref(),
        maintenant,
    ))
}

/// Export texte brut, une ligne par item (`[ ]` / `[x]`), items manuels à
/// la fin.
pub fn exporter_texte(liste: &ListeEpicerie) -> String {
    let case = |coche: bool| if coche { "[x]" } else { "[ ]" };
    let mut lignes = vec!["Liste d'épicerie".to_owned(), String::new()];
    for item in &liste.items {
        let mut ligne = format!("{} {}", case(item.coche), item.ingredient_nom);
        if item.quantite_totale > 0.0 {
            ligne.push_str(" — ");
            ligne.push_str(&formater_quantite(
                item.quantite_totale,
                item.unite.as_deref(),
            ));
        }
        lignes.push(ligne);
    }
    if !liste.items_manuels.is_empty() {
        lignes.push(String::new());
        lignes.push("Autres :".to_owned());
        for item in &liste.items_manuels {
            lignes.push(format!("{} {}", case(item.coche), item.texte));
        }
    }
    let mut texte = lignes.join("\n");
    texte.push('\n');
    texte
}

// ---------------------------------------------------------------------------
// Unités et quantités (partagé avec le moteur de prep)
// ---------------------------------------------------------------------------

/// Unité analysée: famille de conversion, facteur vers l'unité de base de la
/// famille, forme d'affichage canonique.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Unite {
    /// `""` pour les quantités sans unité (comptes: « 3 carottes »).
    pub famille: String,
    pub facteur: f32,
    pub affichage: Option<String>,
}

/// Alias (forme compacte: normalisée, sans espaces ni ponctuation), famille,
/// facteur vers la base, affichage.
const UNITES: &[(&[&str], &str, f32, &str)] = &[
    (&["g", "gr", "gramme", "grammes"], "g", 1.0, "g"),
    (
        &["kg", "kilo", "kilos", "kilogramme", "kilogrammes"],
        "g",
        1000.0,
        "kg",
    ),
    (&["lb", "lbs", "livre", "livres"], "g", 453.592, "lb"),
    (&["oz", "once", "onces"], "g", 28.3495, "oz"),
    (&["ml", "millilitre", "millilitres"], "ml", 1.0, "ml"),
    (&["cl", "centilitre", "centilitres"], "ml", 10.0, "cl"),
    (&["dl", "decilitre", "decilitres"], "ml", 100.0, "dl"),
    (&["l", "litre", "litres"], "ml", 1000.0, "l"),
    // Mesures de cuisine, converties en ml (mesures métriques canadiennes:
    // tasse = 250 ml; la tasse américaine, 236,6 ml, n'est pas distinguée).
    (
        &[
            "cas",
            "cs",
            "casoupe",
            "csoupe",
            "cuilasoupe",
            "cuillereasoupe",
            "cuilleresasoupe",
            "tbsp",
            "tbsps",
            "tbs",
            "tablespoon",
            "tablespoons",
        ],
        "ml",
        15.0,
        "c. à soupe",
    ),
    (
        &[
            "cat",
            "ct",
            "cathe",
            "cthe",
            "cuilathe",
            "cuillereathe",
            "cuilleresathe",
            "cac",
            "cacafe",
            "cuilacafe",
            "cuillereacafe",
            "cuilleresacafe",
            "tsp",
            "tsps",
            "teaspoon",
            "teaspoons",
        ],
        "ml",
        5.0,
        "c. à thé",
    ),
    (&["tasse", "tasses", "cup", "cups"], "ml", 250.0, "tasse"),
];

/// Mesures de cuisine (famille `ml`), de la plus petite à la plus grande.
const MESURES_CUISINE: &[&str] = &["c. à thé", "c. à soupe", "tasse"];

/// Unité d'affichage d'un total en ml venant uniquement de mesures de
/// cuisine: la plus grande mesure utilisée dont le total fait au moins 1,
/// sinon la plus petite utilisée (« 1 tasse + 2 c. à soupe » → 1,12 tasse;
/// « 1 c. à soupe + 1 c. à thé » → 1,33 c. à soupe).
fn mesure_cuisine(total_ml: f32, affichages: &[(Option<String>, f32)]) -> Option<(f32, String)> {
    let mut utilisees: Vec<(&str, f32)> = Vec::new();
    for (affichage, facteur) in affichages {
        let nom = affichage.as_deref()?;
        let rang = MESURES_CUISINE.iter().position(|m| *m == nom)?;
        if !utilisees.iter().any(|(n, _)| *n == nom) {
            utilisees.push((MESURES_CUISINE[rang], *facteur));
        }
    }
    utilisees.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (nom, facteur) = utilisees
        .iter()
        .rev()
        .find(|(_, f)| total_ml / f >= 1.0)
        .or_else(|| utilisees.first())?;
    Some((total_ml / facteur, (*nom).to_owned()))
}

pub(crate) fn analyser_unite(unite: Option<&str>) -> Unite {
    let sans_unite = Unite {
        famille: String::new(),
        facteur: 1.0,
        affichage: None,
    };
    let Some(brute) = unite.map(str::trim).filter(|u| !u.is_empty()) else {
        return sans_unite;
    };
    let compacte: String = normaliser(brute)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if compacte.is_empty() {
        return sans_unite;
    }
    for (alias, famille, facteur, affichage) in UNITES {
        if alias.contains(&compacte.as_str()) {
            return Unite {
                famille: (*famille).to_owned(),
                facteur: *facteur,
                affichage: Some((*affichage).to_owned()),
            };
        }
    }
    Unite {
        famille: format!("autre:{compacte}"),
        facteur: 1.0,
        affichage: Some(brute.to_owned()),
    }
}

/// Somme de quantités d'un même ingrédient, ventilée par famille d'unités.
#[derive(Debug, Clone, Default)]
pub(crate) struct SommeQuantites {
    parts: Vec<Part>,
}

#[derive(Debug, Clone)]
struct Part {
    famille: String,
    total_base: f32,
    a_quantite: bool,
    /// Unités d'affichage rencontrées, avec leur facteur.
    affichages: Vec<(Option<String>, f32)>,
    sources: Vec<Uuid>,
}

/// Quantité totale d'une famille d'unités, prête à afficher.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QuantiteCalculee {
    pub famille: String,
    /// `None` si aucune source n'a précisé de quantité.
    pub quantite: Option<f32>,
    pub unite: Option<String>,
    pub sources: Vec<Uuid>,
}

impl SommeQuantites {
    pub fn ajouter(
        &mut self,
        quantite: Option<f32>,
        unite: Option<&str>,
        ratio: f32,
        source: Uuid,
    ) {
        let u = analyser_unite(unite);
        let i = match self.parts.iter().position(|p| p.famille == u.famille) {
            Some(i) => i,
            None => {
                self.parts.push(Part {
                    famille: u.famille.clone(),
                    total_base: 0.0,
                    a_quantite: false,
                    affichages: Vec::new(),
                    sources: Vec::new(),
                });
                self.parts.len() - 1
            }
        };
        let part = &mut self.parts[i];
        if let Some(q) = quantite {
            part.total_base += q * ratio * u.facteur;
            part.a_quantite = true;
        }
        if !part.affichages.iter().any(|(a, _)| *a == u.affichage) {
            part.affichages.push((u.affichage, u.facteur));
        }
        if !part.sources.contains(&source) {
            part.sources.push(source);
        }
    }

    pub fn resultats(&self) -> Vec<QuantiteCalculee> {
        self.parts
            .iter()
            .map(|p| {
                let premiere = p.affichages.first().cloned().unwrap_or((None, 1.0));
                let (quantite, unite) = if !p.a_quantite {
                    (None, premiere.0)
                } else if p.affichages.len() == 1 {
                    let (q, u) = promouvoir(p.total_base / premiere.1, premiere.0);
                    (Some(q), u)
                } else if let Some((q, u)) = (p.famille == "ml")
                    .then(|| mesure_cuisine(p.total_base, &p.affichages))
                    .flatten()
                {
                    // Seulement des mesures de cuisine: on reste en cuisine.
                    (Some(q), Some(u))
                } else if p.famille == "g" || p.famille == "ml" {
                    // Unités mélangées mais convertibles: affichage en base.
                    let (q, u) = promouvoir(p.total_base, Some(p.famille.clone()));
                    (Some(q), u)
                } else {
                    // Variantes d'écriture d'une même unité inconnue.
                    (Some(p.total_base), premiere.0)
                };
                QuantiteCalculee {
                    famille: p.famille.clone(),
                    quantite: quantite.map(arrondir),
                    unite,
                    sources: p.sources.clone(),
                }
            })
            .collect()
    }
}

/// 1500 g → 1.5 kg; 1200 ml → 1.2 l. Les autres unités sont inchangées.
fn promouvoir(quantite: f32, unite: Option<String>) -> (f32, Option<String>) {
    match unite.as_deref() {
        Some("g") if quantite >= 1000.0 => (quantite / 1000.0, Some("kg".to_owned())),
        Some("ml") if quantite >= 1000.0 => (quantite / 1000.0, Some("l".to_owned())),
        _ => (quantite, unite),
    }
}

fn arrondir(q: f32) -> f32 {
    (q * 1000.0).round() / 1000.0
}

/// Nombre à la française, 2 décimales au plus: `1.5` → `"1,5"`, `2.0` → `"2"`.
pub(crate) fn formater_nombre(q: f32) -> String {
    let texte = format!("{q:.2}");
    texte
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// `1.5, Some("kg")` → `"1,5 kg"`; `3.0, None` → `"3"`.
pub(crate) fn formater_quantite(q: f32, unite: Option<&str>) -> String {
    match unite {
        Some(u) => format!("{} {u}", formater_nombre(q)),
        None => formater_nombre(q),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fixtures::*;
    use crate::models::{ContenuSlot, ItemManuel, JourSemaine};

    fn avec(nom: &str, ingredients: Vec<crate::models::Ingredient>) -> Recette {
        let mut r = recette(nom);
        r.ingredients = ingredients;
        r
    }

    fn carte(recettes: &[&Recette]) -> HashMap<Uuid, Recette> {
        recettes.iter().map(|r| (r.id, (*r).clone())).collect()
    }

    fn liste(plan: &PlanSemaine, recettes: &[&Recette]) -> ListeEpicerie {
        construire_liste(
            plan,
            &carte(recettes),
            &OptionsEpicerie::default(),
            None,
            maintenant(),
        )
    }

    fn item<'a>(l: &'a ListeEpicerie, nom: &str) -> &'a ItemEpicerie {
        let cle = cle_ingredient(nom);
        l.items
            .iter()
            .find(|i| cle_ingredient(&i.ingredient_nom) == cle)
            .unwrap_or_else(|| panic!("item absent: {nom}"))
    }

    #[test]
    fn unites_alias_et_familles() {
        assert_eq!(
            analyser_unite(Some(" c. à s. ")).affichage.as_deref(),
            Some("c. à soupe")
        );
        assert_eq!(analyser_unite(Some("cuillères à soupe")).famille, "ml");
        assert_eq!(analyser_unite(Some("cuillères à soupe")).facteur, 15.0);
        assert_eq!(analyser_unite(Some("c. à thé")).facteur, 5.0);
        assert_eq!(analyser_unite(Some("Tasses")).facteur, 250.0);
        for alias in ["c.s.", "cuil. à soupe", "Tablespoons", "tbs"] {
            let u = analyser_unite(Some(alias));
            assert_eq!(u.affichage.as_deref(), Some("c. à soupe"), "{alias}");
        }
        for alias in ["c.t.", "cuil. à café", "teaspoon"] {
            let u = analyser_unite(Some(alias));
            assert_eq!(u.affichage.as_deref(), Some("c. à thé"), "{alias}");
        }
        assert_eq!(analyser_unite(Some("KG")).facteur, 1000.0);
        assert_eq!(analyser_unite(Some("Litres")).famille, "ml");
        assert_eq!(analyser_unite(None).famille, "");
        assert_eq!(analyser_unite(Some("  ")).affichage, None);
        let pincee = analyser_unite(Some("Pincée"));
        assert_eq!(pincee.famille, "autre:pincee");
        assert_eq!(pincee.affichage.as_deref(), Some("Pincée"));
    }

    #[test]
    fn formatage_des_nombres() {
        assert_eq!(formater_nombre(1.5), "1,5");
        assert_eq!(formater_nombre(2.0), "2");
        assert_eq!(formater_nombre(0.333), "0,33");
        assert_eq!(formater_nombre(10.0), "10");
        assert_eq!(formater_quantite(1.5, Some("kg")), "1,5 kg");
        assert_eq!(formater_quantite(3.0, None), "3");
    }

    #[test]
    fn mise_a_l_echelle_par_slot() {
        let r = avec(
            "Potage",
            vec![ingredient("Carottes", Some(200.0), Some("g"), true)],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&r), 4),    // ratio 1
            slot(JourSemaine::Mercredi, fixe(&r), 2), // ratio 0.5
        ]);
        let l = liste(&p, &[&r]);
        assert_eq!(l.items.len(), 1);
        let i = item(&l, "carotte");
        assert!(approx(i.quantite_totale, 300.0));
        assert_eq!(i.unite.as_deref(), Some("g"));
        assert_eq!(i.recettes_sources, vec![r.id]); // sans doublon
        assert!(!i.fusion_suggeree);
    }

    #[test]
    fn fusion_entre_recettes_pluriels_et_accents() {
        let a = avec(
            "A",
            vec![ingredient("Carottes", Some(300.0), Some("g"), false)],
        );
        let b = avec(
            "B",
            vec![ingredient("carotte", Some(200.0), Some("grammes"), false)],
        );
        let c = avec("C", vec![ingredient("Échalotes", Some(2.0), None, false)]);
        let d = avec("D", vec![ingredient("echalote", Some(1.0), None, false)]);
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
            slot(JourSemaine::Jeudi, fixe(&c), 4),
            slot(JourSemaine::Vendredi, fixe(&d), 4),
        ]);
        let l = liste(&p, &[&a, &b, &c, &d]);
        assert_eq!(l.items.len(), 2);
        let carottes = item(&l, "carotte");
        assert_eq!(carottes.ingredient_nom, "Carottes"); // premier nom rencontré
        assert!(approx(carottes.quantite_totale, 500.0));
        assert_eq!(carottes.recettes_sources, vec![a.id, b.id]);
        let echalotes = item(&l, "echalote");
        assert!(approx(echalotes.quantite_totale, 3.0));
        assert_eq!(echalotes.unite, None);
    }

    #[test]
    fn conversions_et_promotion_kg() {
        let a = avec(
            "A",
            vec![
                ingredient("Oignons", Some(1.0), Some("kg"), false),
                ingredient("Lait", Some(600.0), Some("ml"), false),
                ingredient("Fromage", Some(600.0), Some("g"), false),
            ],
        );
        let b = avec(
            "B",
            vec![
                ingredient("Oignons", Some(500.0), Some("g"), false),
                ingredient("Lait", Some(5.0), Some("dl"), false),
                ingredient("Fromage", Some(500.0), Some("g"), false),
            ],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
        ]);
        let l = liste(&p, &[&a, &b]);
        let oignons = item(&l, "oignon");
        assert!(approx(oignons.quantite_totale, 1.5));
        assert_eq!(oignons.unite.as_deref(), Some("kg"));
        let lait = item(&l, "lait");
        assert!(approx(lait.quantite_totale, 1.1));
        assert_eq!(lait.unite.as_deref(), Some("l"));
        // Même unité « g » partout: promue en kg au-delà de 1000.
        let fromage = item(&l, "fromage");
        assert!(approx(fromage.quantite_totale, 1.1));
        assert_eq!(fromage.unite.as_deref(), Some("kg"));
    }

    #[test]
    fn meme_unite_non_metrique_conservee() {
        let a = avec(
            "A",
            vec![ingredient("Porc haché", Some(1.0), Some("lb"), true)],
        );
        let b = avec(
            "B",
            vec![ingredient("porc haché", Some(1.5), Some("livres"), true)],
        );
        let c = avec(
            "C",
            vec![ingredient("Sauce soya", Some(2.0), Some("c. à s."), false)],
        );
        let d = avec(
            "D",
            vec![ingredient(
                "Sauce soya",
                Some(1.0),
                Some("cuillère à soupe"),
                false,
            )],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
            slot(JourSemaine::Mercredi, fixe(&c), 4),
            slot(JourSemaine::Jeudi, fixe(&d), 4),
        ]);
        let l = liste(&p, &[&a, &b, &c, &d]);
        let porc = item(&l, "porc haché");
        assert!(approx(porc.quantite_totale, 2.5));
        assert_eq!(porc.unite.as_deref(), Some("lb"));
        let soya = item(&l, "sauce soya");
        assert!(approx(soya.quantite_totale, 3.0));
        assert_eq!(soya.unite.as_deref(), Some("c. à soupe"));
    }

    #[test]
    fn lb_et_g_melanges_convertis_en_base() {
        let a = avec("A", vec![ingredient("Boeuf", Some(1.0), Some("lb"), true)]);
        let b = avec("B", vec![ingredient("Boeuf", Some(600.0), Some("g"), true)]);
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
        ]);
        let l = liste(&p, &[&a, &b]);
        let boeuf = item(&l, "boeuf");
        assert!(approx(boeuf.quantite_totale, 1.054));
        assert_eq!(boeuf.unite.as_deref(), Some("kg"));
    }

    fn total(unites: &[(f32, &str)]) -> (f32, Option<String>) {
        let mut somme = SommeQuantites::default();
        for (q, u) in unites {
            somme.ajouter(Some(*q), Some(u), 1.0, Uuid::nil());
        }
        let r = somme.resultats();
        assert_eq!(r.len(), 1, "une seule famille attendue: {r:?}");
        (r[0].quantite.unwrap_or(0.0), r[0].unite.clone())
    }

    #[test]
    fn mesures_de_cuisine_converties() {
        // Une seule mesure: gardée telle quelle.
        assert_eq!(
            total(&[(2.0, "tasses"), (1.0, "cup")]),
            (3.0, Some("tasse".into()))
        );
        // Cuisine seulement: plus grande mesure qui fait au moins 1.
        let (q, u) = total(&[(1.0, "tasse"), (2.0, "c. à s.")]);
        assert!(approx(q, 1.12));
        assert_eq!(u.as_deref(), Some("tasse"));
        let (q, u) = total(&[(1.0, "c. à soupe"), (1.0, "tsp")]);
        assert!(approx(q, 1.333));
        assert_eq!(u.as_deref(), Some("c. à soupe"));
        // Total sous la plus petite unité: exprimé dans la plus petite.
        let (q, u) = total(&[(0.25, "c. à thé"), (0.1, "c. à soupe")]);
        assert!(approx(q, 0.55));
        assert_eq!(u.as_deref(), Some("c. à thé"));
        // Avec une unité métrique: en ml (l à partir de 1000).
        assert_eq!(
            total(&[(1.0, "tasse"), (250.0, "ml")]),
            (500.0, Some("ml".into()))
        );
        assert_eq!(
            total(&[(3.0, "tasses"), (0.5, "L")]),
            (1.25, Some("l".into()))
        );
    }

    #[test]
    fn tasse_et_ml_du_meme_ingredient_fusionnent() {
        let a = avec(
            "A",
            vec![ingredient("Lait", Some(1.0), Some("tasse"), false)],
        );
        let b = avec(
            "B",
            vec![ingredient("lait", Some(250.0), Some("ml"), false)],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 2), // ratio 0.5
        ]);
        let l = liste(&p, &[&a, &b]);
        let lait = item(&l, "lait");
        assert!(approx(lait.quantite_totale, 375.0));
        assert_eq!(lait.unite.as_deref(), Some("ml"));
        assert!(!lait.fusion_suggeree);
        assert_eq!(l.items.len(), 1);
    }

    #[test]
    fn unites_incompatibles_suggerent_fusion() {
        let a = avec(
            "A",
            vec![
                ingredient("Farine", Some(2.0), Some("tasses"), false),
                ingredient("Lait", Some(250.0), Some("ml"), false),
            ],
        );
        let b = avec(
            "B",
            vec![ingredient("farine", Some(100.0), Some("g"), false)],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, fixe(&a), 4),
            slot(JourSemaine::Mardi, fixe(&b), 4),
        ]);
        let l = liste(&p, &[&a, &b]);
        let farines: Vec<&ItemEpicerie> = l
            .items
            .iter()
            .filter(|i| cle_ingredient(&i.ingredient_nom) == "farine")
            .collect();
        assert_eq!(farines.len(), 2);
        assert!(farines.iter().all(|i| i.fusion_suggeree));
        assert_eq!(farines[0].unite.as_deref(), Some("g")); // tri par unité
        assert_eq!(farines[1].unite.as_deref(), Some("tasse"));
        assert_eq!(farines[0].recettes_sources, vec![b.id]);
        assert!(!item(&l, "lait").fusion_suggeree);
    }

    #[test]
    fn sans_quantite_et_universels() {
        let r = avec(
            "Pâtes",
            vec![
                ingredient("Spaghetti", Some(450.0), Some("g"), true),
                ingredient("Sel", None, None, false),
                ingredient("Gousses d'ail", Some(3.0), None, false),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);

        let l = liste(&p, &[&r]);
        assert_eq!(l.items.len(), 3);
        assert!(approx(item(&l, "sel").quantite_totale, 0.0));
        assert_eq!(item(&l, "sel").unite, None);

        let options = OptionsEpicerie {
            exclure_universels: true,
        };
        let l = construire_liste(&p, &carte(&[&r]), &options, None, maintenant());
        assert_eq!(l.items.len(), 1);
        assert_eq!(l.items[0].ingredient_nom, "Spaghetti");
    }

    #[test]
    fn slots_vides_notes_et_recettes_absentes_ignores() {
        let r = avec(
            "Tacos",
            vec![ingredient("Tortillas", Some(8.0), None, true)],
        );
        let fantome = avec(
            "Supprimée",
            vec![ingredient("Truffe", Some(1.0), None, true)],
        );
        let p = plan(vec![
            slot(JourSemaine::Lundi, ContenuSlot::Vide, 4),
            slot(
                JourSemaine::Mardi,
                ContenuSlot::Note {
                    texte: "Restes".into(),
                },
                4,
            ),
            slot(JourSemaine::Mercredi, fixe(&fantome), 4),
            slot(
                JourSemaine::Jeudi,
                ContenuSlot::Propose { recette_id: r.id },
                4,
            ),
        ]);
        let l = liste(&p, &[&r]);
        assert_eq!(l.items.len(), 1);
        assert_eq!(l.items[0].ingredient_nom, "Tortillas");
        assert_eq!(l.plan_id, p.id);
        assert_eq!(l.generated_at, maintenant());
        assert!(l.items_manuels.is_empty());
    }

    #[test]
    fn tri_alphabetique_normalise() {
        let r = avec(
            "Salade",
            vec![
                ingredient("Tomates", Some(3.0), None, false),
                ingredient("Échalote", Some(1.0), None, false),
                ingredient("avocat", Some(2.0), None, false),
                ingredient("Fromage feta", Some(100.0), Some("g"), false),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        let noms: Vec<String> = liste(&p, &[&r])
            .items
            .into_iter()
            .map(|i| i.ingredient_nom)
            .collect();
        assert_eq!(noms, ["avocat", "Échalote", "Fromage feta", "Tomates"]);
    }

    #[test]
    fn regeneration_conserve_id_coches_et_manuels() {
        let r = avec(
            "Lasagne",
            vec![
                ingredient("Tomates", Some(796.0), Some("ml"), false),
                ingredient("Pâtes à lasagne", Some(12.0), None, true),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 4)]);
        let mut ancienne = liste(&p, &[&r]);
        for i in &mut ancienne.items {
            i.coche = i.ingredient_nom == "Tomates";
        }
        ancienne.items_manuels = vec![ItemManuel {
            id: Uuid::new_v4(),
            texte: "Papier d'aluminium".into(),
            coche: false,
        }];

        // On double les portions: les quantités changent, la coche reste.
        let p2 = PlanSemaine {
            slots: vec![slot(JourSemaine::Lundi, fixe(&r), 8)],
            ..p.clone()
        };
        let nouvelle = construire_liste(
            &p2,
            &carte(&[&r]),
            &OptionsEpicerie::default(),
            Some(&ancienne),
            maintenant(),
        );
        assert_eq!(nouvelle.id, ancienne.id);
        assert_eq!(nouvelle.items_manuels.len(), 1);
        let tomates = item(&nouvelle, "tomate");
        assert!(tomates.coche);
        assert!(approx(tomates.quantite_totale, 1.592));
        assert_eq!(tomates.unite.as_deref(), Some("l"));
        assert!(!item(&nouvelle, "pâtes à lasagne").coche);
    }

    #[test]
    fn export_texte_brut() {
        let r = avec(
            "Crêpes",
            vec![
                ingredient("Farine", Some(1.5), Some("tasse"), false),
                ingredient("Sel", None, None, false),
            ],
        );
        let p = plan(vec![slot(JourSemaine::Dimanche, fixe(&r), 4)]);
        let mut l = liste(&p, &[&r]);
        l.items[0].coche = true;
        l.items_manuels.push(ItemManuel {
            id: Uuid::new_v4(),
            texte: "Sirop d'érable".into(),
            coche: false,
        });
        assert_eq!(
            exporter_texte(&l),
            "Liste d'épicerie\n\n[x] Farine — 1,5 tasse\n[ ] Sel\n\nAutres :\n[ ] Sirop d'érable\n"
        );
    }

    #[test]
    fn generation_depuis_le_storage() {
        use crate::models::FiltreRecette;
        use crate::{PopotError, SqliteCuisineStorage};

        let s = SqliteCuisineStorage::open_in_memory().unwrap();
        let mut r = avec(
            "Chili",
            vec![ingredient("Haricots rouges", Some(540.0), Some("ml"), true)],
        );
        r.id = s.save_recette(&r).unwrap();
        assert_eq!(s.list_recettes(&FiltreRecette::default()).unwrap().len(), 1);
        let p = plan(vec![slot(JourSemaine::Lundi, fixe(&r), 8)]);
        s.save_plan_semaine(&p).unwrap();

        let l =
            generer_liste_epicerie(&s, p.id, &OptionsEpicerie::default(), maintenant()).unwrap();
        assert!(approx(item(&l, "haricot rouge").quantite_totale, 1.08));
        assert_eq!(item(&l, "haricot rouge").unite.as_deref(), Some("l"));

        // Après sauvegarde, la régénération réutilise l'id.
        s.save_liste_epicerie(&l).unwrap();
        let l2 =
            generer_liste_epicerie(&s, p.id, &OptionsEpicerie::default(), maintenant()).unwrap();
        assert_eq!(l2.id, l.id);

        assert!(matches!(
            generer_liste_epicerie(
                &s,
                Uuid::new_v4(),
                &OptionsEpicerie::default(),
                maintenant()
            ),
            Err(PopotError::Introuvable { .. })
        ));
    }
}
