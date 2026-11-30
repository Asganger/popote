//! Ingrédients frais: ceux qui se perdent vite si on n'en utilise qu'une
//! partie (légumes, fruits, herbes fraîches, produits laitiers frais). Sert
//! à l'option « minimiser les ingrédients frais orphelins » du tirage.
//!
//! Un ingrédient est frais si son nom contient un aliment frais connu
//! (liste française et anglaise) et aucun signe de conservation longue
//! (conserve, boîte, surgelé, séché, en poudre…), ni dans le nom ni dans
//! l'unité. Les ingrédients universels (ail, oignon…) sont exclus: ils se
//! conservent et le chevauchement les ignore déjà.
//!
//! La clé d'un ingrédient frais est l'aliment reconnu (« carotte » pour
//! « 2 carottes » comme pour « carottes râpées »), pour que les recettes se
//! recoupent même quand leurs libellés diffèrent.

use std::collections::HashSet;

use crate::engine::scoring::est_universel;
use crate::models::{Ingredient, Recette};
use crate::texte::{contient_sequence, mots_cles};

/// Aliments frais (comparés par mots-clés normalisés, au singulier).
const ALIMENTS_FRAIS: &[&str] = &[
    // Légumes
    "carotte",
    "celeri",
    "poivron",
    "tomate",
    "tomate cerise",
    "concombre",
    "courgette",
    "aubergine",
    "brocoli",
    "chou",
    "chou fleur",
    "chou kale",
    "kale",
    "epinard",
    "laitue",
    "romaine",
    "roquette",
    "mesclun",
    "champignon",
    "haricot vert",
    "pois mange tout",
    "patate douce",
    "pomme terre",
    "poireau",
    "asperge",
    "betterave",
    "radis",
    "avocat",
    "oignon vert",
    "echalote verte",
    "gingembre",
    "piment",
    "jalapeno",
    "bok choy",
    "fenouil",
    "courge",
    "citrouille",
    "navet",
    "panais",
    "pousse",
    "germe",
    "mais frais",
    // Fruits
    "pomme",
    "poire",
    "citron",
    "lime",
    "orange",
    "pamplemousse",
    "banane",
    "fraise",
    "framboise",
    "bleuet",
    "mure",
    "peche",
    "nectarine",
    "abricot",
    "prune",
    "cerise",
    "mangue",
    "ananas",
    "raisin",
    "kiwi",
    "melon",
    "grenade",
    // Herbes fraîches
    "persil",
    "coriandre",
    "basilic",
    "menthe",
    "aneth",
    "ciboulette",
    "estragon",
    "cerfeuil",
    "thym frais",
    "romarin frais",
    "sauge fraiche",
    // Produits laitiers frais
    "lait",
    "creme",
    "creme sure",
    "yogourt",
    "yaourt",
    "fromage frais",
    "chevre frais",
    "fromage cottage",
    "ricotta",
    "feta",
    "mozzarella",
    "burrata",
    "stracciatella",
    "mascarpone",
    "fromage creme",
    "tzatziki",
    "labneh",
    "babeurre",
    "creme fraiche",
    // Anglais
    "carrot",
    "celery",
    "bell pepper",
    "tomato",
    "cucumber",
    "zucchini",
    "eggplant",
    "broccoli",
    "cabbage",
    "spinach",
    "lettuce",
    "arugula",
    "mushroom",
    "green bean",
    "sweet potato",
    "potato",
    "leek",
    "asparagus",
    "beet",
    "radish",
    "avocado",
    "green onion",
    "scallion",
    "ginger",
    "chili pepper",
    "apple",
    "pear",
    "lemon",
    "banana",
    "strawberry",
    "raspberry",
    "blueberry",
    "peach",
    "mango",
    "pineapple",
    "parsley",
    "cilantro",
    "basil",
    "mint",
    "dill",
    "chive",
    "milk",
    "cream",
    "sour cream",
    "heavy cream",
    "yogurt",
    "cream cheese",
];

/// Signes de conservation longue, dans le nom ou l'unité.
const CONSERVATION_LONGUE: &[&str] = &[
    "conserve",
    "boite",
    "canne",
    "surgele",
    "congele",
    "seche",
    "sec",
    "deshydrate",
    "poudre",
    "moulu",
    "flocon",
    "lyophilise",
    "concentre",
    "pate",
    "sirop",
    "confiture",
    "marmelade",
    "jus bouteille",
    "condense",
    "evapore",
    "uht",
    "canned",
    "can",
    "frozen",
    "dried",
    "dry",
    "powder",
    "ground",
    "paste",
    "flake",
    "jar",
];

fn sequences(liste: &[&str]) -> Vec<Vec<String>> {
    liste
        .iter()
        .map(|t| mots_cles(t))
        .filter(|t| !t.is_empty())
        .collect()
}

/// Aliment frais reconnu dans l'ingrédient (sa clé), ou `None`.
pub fn aliment_frais(ingredient: &Ingredient) -> Option<String> {
    if est_universel(&ingredient.nom) {
        return None;
    }
    let nom = mots_cles(&ingredient.nom);
    let unite = ingredient
        .unite
        .as_deref()
        .map(mots_cles)
        .unwrap_or_default();
    let longue = sequences(CONSERVATION_LONGUE);
    if longue
        .iter()
        .any(|m| contient_sequence(&nom, m) || contient_sequence(&unite, m))
    {
        return None;
    }
    // L'aliment le plus précis (le plus de mots) l'emporte: « creme sure »
    // plutôt que « creme », « patate douce » plutôt que « patate ».
    sequences(ALIMENTS_FRAIS)
        .into_iter()
        .filter(|a| contient_sequence(&nom, a))
        .max_by_key(Vec::len)
        .map(|a| a.join(" "))
}

/// Aliments frais d'une recette (clés).
pub fn aliments_frais(recette: &Recette) -> HashSet<String> {
    recette
        .ingredients
        .iter()
        .filter_map(aliment_frais)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fixtures::ingredient;

    fn frais(nom: &str, unite: Option<&str>) -> Option<String> {
        aliment_frais(&ingredient(nom, Some(1.0), unite, false))
    }

    #[test]
    fn frais_et_conservation_longue() {
        assert_eq!(frais("Carottes râpées", None).as_deref(), Some("carotte"));
        assert_eq!(
            frais("Coriandre fraîche", None).as_deref(),
            Some("coriandre")
        );
        assert_eq!(
            frais("Crème sure", Some("ml")).as_deref(),
            Some("creme sure")
        );
        assert_eq!(
            frais("Patates douces", None).as_deref(),
            Some("patate douce")
        );
        assert_eq!(frais("Fresh parsley", None).as_deref(), Some("parsley"));
        assert_eq!(
            frais("Mozzarella fraîche", Some("g")).as_deref(),
            Some("mozzarella")
        );
        // Clé normalisée au singulier, comme « fromage frai ».
        assert_eq!(
            frais("Chèvre frais", Some("g")).as_deref(),
            Some("chevre frai")
        );
        // « de » est un mot vide: « fromage chevre frai » contient la suite.
        assert_eq!(
            frais("Fromage de chèvre frais", None).as_deref(),
            Some("chevre frai")
        );
        // Conserve, surgelé, sec, poudre: pas frais.
        assert_eq!(frais("Tomates en dés", Some("boîte")), None);
        assert_eq!(frais("Tomates broyées en conserve", None), None);
        assert_eq!(frais("Petits pois surgelés", None), None);
        assert_eq!(frais("Gingembre moulu", None), None);
        assert_eq!(frais("Pâte de tomate", None), None);
        assert_eq!(frais("Canned chickpeas", None), None);
        // Universels et produits secs.
        assert_eq!(frais("Oignon", None), None);
        assert_eq!(frais("Gousses d'ail", None), None);
        assert_eq!(frais("Riz basmati", None), None);
        assert_eq!(frais("Parmigiano Reggiano", None), None);
    }
}
