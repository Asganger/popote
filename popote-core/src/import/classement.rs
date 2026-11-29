//! Classement automatique d'une recette importée: catégories et tags
//! proposés d'après son nom, ses ingrédients et ses temps. Heuristiques par
//! mots-clés (français et anglais, normalisés); l'utilisateur corrige au
//! besoin dans l'éditeur.
//!
//! Catégories (celles du seed): Dessert, Collation, Déjeuner, sinon Souper
//! pour un plat salé, plus Dîner pour ce qui se mange aussi le midi
//! (salades, bols, wraps, sandwichs, soupes, burgers).
//!
//! Tags météo (seed 003): soupe, salade, mijoté, comfort, chaud, froid,
//! léger, frais; les mots-clés de type portent sur le plat principal (le nom
//! coupé avant « avec », « sur »…). Tags pratiques: rapide (prép. + cuisson
//! < 30 min, les deux temps connus, ou « rapido », « express » dans le nom),
//! végétarien (plat salé sans viande ni poisson), batch (se cuisine en
//! grande quantité: mijotés, sauces, lasagnes, ou 6 portions et plus).

use crate::models::Recette;
use crate::texte::mots;

pub const DESSERT: &str = "Dessert";
pub const COLLATION: &str = "Collation";
pub const DEJEUNER: &str = "Déjeuner";
pub const DINER: &str = "Dîner";
pub const SOUPER: &str = "Souper";

pub const TAG_RAPIDE: &str = "rapide";
pub const TAG_VEGETARIEN: &str = "végétarien";
pub const TAG_BATCH: &str = "batch";
pub const TAG_SOUPE: &str = "soupe";
pub const TAG_SALADE: &str = "salade";
pub const TAG_MIJOTE: &str = "mijoté";
pub const TAG_COMFORT: &str = "comfort";
pub const TAG_CHAUD: &str = "chaud";
pub const TAG_FROID: &str = "froid";
pub const TAG_LEGER: &str = "léger";
pub const TAG_FRAIS: &str = "frais";

/// Seuil du tag « rapide » (préparation + cuisson, en minutes).
pub const RAPIDE_MAX_MIN: u32 = 30;
/// Portions à partir desquelles une recette compte comme « batch ».
pub const BATCH_PORTIONS_MIN: u32 = 6;

/// Les mots-clés sont des débuts de mots normalisés (« cheesecake » couvre
/// « cheesecakes », « mijot » couvre « mijoté » et « mijoter »).
const MOTS_DESSERT: &[&str] = &[
    "cheesecake",
    "gateau",
    "cake",
    "brownie",
    "cookie",
    "biscuit",
    "macaron",
    "pavlova",
    "leches",
    "cobbler",
    "baklava",
    "tarte",
    "tartelette",
    "dessert",
    "mousse",
    "creme brulee",
    "pouding",
    "pudding",
    "muffin",
    "cupcake",
    "beigne",
    "crumble",
    "croustade",
    "sucre a la creme",
    "ladyfinger",
    "tiramisu",
    "fudge",
    "carre",
    "bread",
];
const MOTS_COLLATION: &[&str] = &[
    "focaccia",
    "crostini",
    "bruschetta",
    "burrata",
    "trempette",
    "dip",
    "chips",
    "grignotine",
    "tapenade",
];
const MOTS_DEJEUNER: &[&str] = &[
    "crepe",
    "pancake",
    "gaufre",
    "omelette",
    "benedictine",
    "granola",
    "gruau",
    "porridge",
    "smoothie",
    "brunch",
    "dejeuner",
    "pain dore",
    "oeufs brouilles",
];
const MOTS_DINER: &[&str] = &[
    "salade", "salad", "bol", "bols", "bowl", "wrap", "sandwich", "soupe", "soup", "burger",
    "potage", "veloute",
];
const MOTS_SOUPE: &[&str] = &[
    "soupe", "soup", "potage", "veloute", "bouillon", "broth", "chaudree",
];
const MOTS_SALADE: &[&str] = &["salade", "salad", "fattouche"];
const MOTS_MIJOTE: &[&str] = &[
    "mijot",
    "braise",
    "ragout",
    "ragu",
    "bolognaise",
    "effiloche",
    "epaule",
    "korma",
    "curry",
    "adobo",
    "bourguignon",
    "confit",
];
/// Accompagnements réconfortants: comptent même après « avec ».
const MOTS_COMFORT_ACCOMPAGNEMENT: &[&str] = &["puree", "pommes de terre deux fois", "gratin"];
const MOTS_COMFORT: &[&str] = &[
    "lasagne",
    "pate chinois",
    "gratin",
    "pain de viande",
    "pains de viande",
    "boulette",
    "schnitzel",
    "cheeseburger",
    "burger",
    "puree",
    "macaroni",
    "mac",
    "pommes de terre deux fois",
    "rigatoni",
    "beurre",
    "fettucine",
    "creme",
    "cremeux",
    "frit",
    "croustillant",
];
const MOTS_FROID_DESSERT: &[&str] = &["cheesecake", "pavlova", "leches", "tiramisu", "mousse"];
const MOTS_LEGER: &[&str] = &["salade", "salad", "sante", "fattouche", "summer", "ete"];
const MOTS_FRAIS: &[&str] = &[
    "salade",
    "salad",
    "fattouche",
    "bruschetta",
    "crostini",
    "burrata",
    "summer",
    "ete",
    "gremolata",
];
const MOTS_BATCH: &[&str] = &[
    "mijot",
    "ragout",
    "ragu",
    "bolognaise",
    "lasagne",
    "soupe",
    "soup",
    "potage",
    "bouillon",
    "broth",
    "pain de viande",
    "pains de viande",
    "effiloche",
    "epaule",
    "korma",
    "curry",
];
/// Mots qui, dans un ingrédient seulement, désignent une viande (« Eggplant
/// Steaks » est végétarien, « sirloin steak » ne l'est pas).
const MOTS_VIANDE_INGREDIENT: &[&str] = &["sirloin", "lamb", "veal", "mince", "meat", "kebab"];
/// Mots qui terminent le nom du plat principal: ce qui suit décrit les
/// accompagnements (« … avec salade de concombres »).
const MOTS_ACCOMPAGNEMENT: &[&str] = &["avec", "sur", "with", "served", "and serve"];
/// Mots du nom signalant une recette rapide quand les temps manquent.
const MOTS_RAPIDE: &[&str] = &["rapide", "rapido", "express", "minute", "quick"];
/// Viandes et poissons: leur absence (plat salé) donne « végétarien ».
const MOTS_VIANDE: &[&str] = &[
    "poulet",
    "boeuf",
    "porc",
    "veau",
    "agneau",
    "dinde",
    "canard",
    "bacon",
    "jambon",
    "saucisse",
    "chorizo",
    "prosciutto",
    "pancetta",
    "pepperoni",
    "salami",
    "lardon",
    "viande",
    "bifteck",
    "poisson",
    "tilapia",
    "saumon",
    "thon",
    "morue",
    "aiglefin",
    "truite",
    "crevette",
    "petoncle",
    "moule",
    "homard",
    "crabe",
    "calmar",
    "anchois",
    "chicken",
    "beef",
    "pork",
    "lamb",
    "turkey",
    "ham",
    "sausage",
    "fish",
    "salmon",
    "tuna",
    "shrimp",
    "anchovy",
    "gelatine",
    "gelatin",
];

/// Catégories et tags proposés, par nom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Classement {
    pub categories: Vec<&'static str>,
    pub tags: Vec<&'static str>,
}

/// Vrai si un mot-clé (un ou plusieurs mots) apparaît dans le texte. Le
/// dernier mot d'un mot-clé de 4 lettres ou plus est un début de mot
/// (« mijot » couvre « mijoté »); plus court, il doit être exact (« bol »
/// ne couvre pas « bolognaise »).
fn contient(texte: &[String], cles: &[&str]) -> bool {
    cles.iter().any(|cle| {
        let cle = mots(cle);
        let n = cle.len();
        n > 0
            && texte.windows(n).any(|fenetre| {
                fenetre.iter().zip(&cle).enumerate().all(|(i, (m, c))| {
                    if i + 1 == n && c.len() >= 4 {
                        m.starts_with(c.as_str())
                    } else {
                        m == c
                    }
                })
            })
    })
}

/// Nom du plat principal: le nom coupé avant ses accompagnements.
fn plat_principal(nom: &[String]) -> &[String] {
    let fin = nom
        .iter()
        .position(|m| MOTS_ACCOMPAGNEMENT.contains(&m.as_str()))
        .filter(|&i| i > 0)
        .unwrap_or(nom.len());
    &nom[..fin]
}

/// Les mots-clés de type (dessert, salade, soupe…) portent sur le plat
/// principal; le réconfort (« avec purée ») et la viande regardent tout.
pub fn classer(recette: &Recette) -> Classement {
    let complet = mots(&recette.nom);
    let nom = plat_principal(&complet);
    let ingredients: Vec<String> = recette
        .ingredients
        .iter()
        .flat_map(|i| mots(&i.nom))
        .collect();
    let mut c = Classement::default();

    let dessert = contient(nom, MOTS_DESSERT);
    let collation = !dessert && contient(nom, MOTS_COLLATION);
    let dejeuner = !dessert && contient(nom, MOTS_DEJEUNER);
    if dessert {
        c.categories.push(DESSERT);
    } else if collation {
        c.categories.push(COLLATION);
    } else if dejeuner {
        c.categories.push(DEJEUNER);
    } else {
        c.categories.push(SOUPER);
        if contient(nom, MOTS_DINER) {
            c.categories.push(DINER);
        }
    }
    let sale = !dessert;

    // Rapide: les deux temps connus et leur somme sous le seuil (les fiches
    // GoodFood n'indiquent souvent que la cuisson), ou un nom explicite.
    let rapide = match (recette.temps_prep_min, recette.temps_cuisson_min) {
        (Some(p), Some(c)) => p + c > 0 && p + c < RAPIDE_MAX_MIN,
        _ => contient(&complet, MOTS_RAPIDE),
    };
    if rapide {
        c.tags.push(TAG_RAPIDE);
    }
    let viande = contient(&complet, MOTS_VIANDE)
        || contient(&ingredients, MOTS_VIANDE)
        || contient(&ingredients, MOTS_VIANDE_INGREDIENT);
    if sale && !viande {
        c.tags.push(TAG_VEGETARIEN);
    }
    let soupe = sale && contient(nom, MOTS_SOUPE);
    let salade = sale && contient(nom, MOTS_SALADE);
    let mijote =
        sale && (contient(nom, MOTS_MIJOTE) || recette.temps_cuisson_min.unwrap_or(0) >= 90);
    if sale && (contient(nom, MOTS_BATCH) || recette.portions_base >= BATCH_PORTIONS_MIN) && !salade
    {
        c.tags.push(TAG_BATCH);
    }
    if soupe {
        c.tags.push(TAG_SOUPE);
    }
    if salade {
        c.tags.push(TAG_SALADE);
    }
    if mijote {
        c.tags.push(TAG_MIJOTE);
    }
    let comfort = sale
        && !salade
        && (mijote
            || contient(nom, MOTS_COMFORT)
            || contient(&complet, MOTS_COMFORT_ACCOMPAGNEMENT));
    if comfort {
        c.tags.push(TAG_COMFORT);
    }
    if soupe || mijote || comfort {
        c.tags.push(TAG_CHAUD);
    }
    if salade
        || (dessert && contient(nom, MOTS_FROID_DESSERT))
        || (collation && contient(nom, &["burrata"]))
    {
        c.tags.push(TAG_FROID);
    }
    if sale && contient(nom, MOTS_LEGER) {
        c.tags.push(TAG_LEGER);
    }
    if contient(nom, MOTS_FRAIS) {
        c.tags.push(TAG_FRAIS);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Ingredient;
    use chrono::Utc;
    use uuid::Uuid;

    fn recette(
        nom: &str,
        ingredients: &[&str],
        prep: Option<u32>,
        cuisson: Option<u32>,
    ) -> Recette {
        Recette {
            id: Uuid::nil(),
            nom: nom.into(),
            portions_base: 4,
            temps_prep_min: prep,
            temps_cuisson_min: cuisson,
            difficulte: None,
            notes_personnelles: None,
            evaluation: None,
            photo_path: None,
            score_fraicheur: 1.0,
            categories: vec![],
            tags: vec![],
            carnets: vec![],
            ingredients: ingredients
                .iter()
                .enumerate()
                .map(|(i, n)| Ingredient {
                    id: Uuid::nil(),
                    recette_id: Uuid::nil(),
                    nom: (*n).into(),
                    quantite: None,
                    unite: None,
                    est_principal: false,
                    ordre: i as u32,
                })
                .collect(),
            etapes: vec![],
            est_favori: false,
            envie_cuisiner: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn desserts_et_collations() {
        let c = classer(&recette(
            "Basque Burnt Cheesecake",
            &["cream cheese", "sugar"],
            None,
            None,
        ));
        assert_eq!(c.categories, [DESSERT]);
        assert_eq!(c.tags, [TAG_FROID]);
        let c = classer(&recette(
            "Cheddar Jalapeño Focaccia",
            &["flour", "cheddar"],
            Some(20),
            Some(25),
        ));
        assert_eq!(c.categories, [COLLATION]);
        assert!(c.tags.contains(&TAG_VEGETARIEN));
        assert!(!c.tags.contains(&TAG_RAPIDE)); // 45 min
    }

    #[test]
    fn plats_sales() {
        let c = classer(&recette(
            "Salade style grec au poulet",
            &["poulet", "concombre"],
            Some(10),
            Some(15),
        ));
        assert_eq!(c.categories, [SOUPER, DINER]);
        assert_eq!(
            c.tags,
            [TAG_RAPIDE, TAG_SALADE, TAG_FROID, TAG_LEGER, TAG_FRAIS]
        );

        let c = classer(&recette(
            "Bolognaise blanche de porc haché",
            &["porc haché"],
            Some(10),
            Some(30),
        ));
        assert_eq!(c.categories, [SOUPER]);
        assert_eq!(c.tags, [TAG_BATCH, TAG_MIJOTE, TAG_COMFORT, TAG_CHAUD]);

        let c = classer(&recette(
            "Korma de pois chiches et carottes",
            &["pois chiches", "carottes"],
            None,
            None,
        ));
        assert!(c.tags.contains(&TAG_VEGETARIEN));
        assert!(c.tags.contains(&TAG_MIJOTE));

        let c = classer(&recette(
            "Spicy Tomato Orzo Soup",
            &["chicken broth", "orzo"],
            None,
            None,
        ));
        assert_eq!(c.categories, [SOUPER, DINER]);
        assert!(!c.tags.contains(&TAG_VEGETARIEN), "bouillon de poulet");
        assert!(c.tags.contains(&TAG_SOUPE) && c.tags.contains(&TAG_CHAUD));
    }

    #[test]
    fn accompagnements_temps_partiels_et_viandes_en_anglais() {
        // « avec salade de concombres » ne fait pas une salade; la purée
        // donne quand même le réconfort.
        let c = classer(&recette(
            "Korma de pois chiches avec riz et salade de concombres",
            &["pois chiches"],
            None,
            Some(20),
        ));
        assert_eq!(c.categories, [SOUPER]);
        assert!(!c.tags.contains(&TAG_SALADE) && !c.tags.contains(&TAG_FROID));
        assert!(
            !c.tags.contains(&TAG_RAPIDE),
            "temps de préparation inconnu"
        );
        let c = classer(&recette(
            "Poulet au citron avec purée",
            &["poulet"],
            None,
            None,
        ));
        assert!(c.tags.contains(&TAG_COMFORT));
        let c = classer(&recette("Keema de porc rapido", &["porc"], None, Some(20)));
        assert!(c.tags.contains(&TAG_RAPIDE));
        assert!(!c.tags.contains(&TAG_MIJOTE));
        let c = classer(&recette(
            "Ali Nazik Kebab",
            &["sirloin steak", "eggplant"],
            None,
            None,
        ));
        assert!(!c.tags.contains(&TAG_VEGETARIEN));
        let c = classer(&recette(
            "Roasted Eggplant Steaks 2 Ways",
            &["eggplant", "tahini"],
            None,
            None,
        ));
        assert!(c.tags.contains(&TAG_VEGETARIEN));
    }

    #[test]
    fn mots_cles_par_debut_de_mot() {
        let texte = mots("Pains de viande de porc à l'érable");
        assert!(contient(&texte, &["pains de viande"]));
        assert!(!contient(&mots("Bolognaise"), MOTS_DINER));
        assert!(contient(&mots("Bols de boeuf"), MOTS_DINER));
        assert!(contient(&mots("Poulet mijoté"), MOTS_MIJOTE));
        assert!(!contient(&mots("Tacos au poulet"), &["mac"]));
    }
}
