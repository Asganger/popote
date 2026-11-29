//! Détection de la langue d'un texte importé (`whichlang`, hors ligne).
//!
//! Le résultat est un code ISO 639-1 (« fr », « en », « de »…). Un texte trop
//! court ne permet pas une détection fiable: `None` (traité comme du
//! français par l'import, la langue par défaut de Popote).

use whichlang::{detect_language, Lang};

/// En deçà, la détection n'est pas fiable (un titre seul, une ligne).
pub const LETTRES_MIN: usize = 20;

pub const FRANCAIS: &str = "fr";
pub const ANGLAIS: &str = "en";

fn code(langue: Lang) -> &'static str {
    match langue {
        Lang::Ara => "ar",
        Lang::Cmn => "zh",
        Lang::Deu => "de",
        Lang::Eng => ANGLAIS,
        Lang::Fra => FRANCAIS,
        Lang::Hin => "hi",
        Lang::Ita => "it",
        Lang::Jpn => "ja",
        Lang::Kor => "ko",
        Lang::Nld => "nl",
        Lang::Por => "pt",
        Lang::Rus => "ru",
        Lang::Spa => "es",
        Lang::Swe => "sv",
        Lang::Tur => "tr",
        Lang::Vie => "vi",
    }
}

/// Langue du texte, ou `None` s'il est trop court pour être jugé.
pub fn detecter_langue(texte: &str) -> Option<String> {
    let lettres = texte.chars().filter(|c| c.is_alphabetic()).count();
    (lettres >= LETTRES_MIN).then(|| code(detect_language(texte)).to_owned())
}

/// Vrai si le texte est en français ou trop court pour en juger.
pub fn est_francais(langue: Option<&str>) -> bool {
    langue.is_none_or(|l| l == FRANCAIS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recette_francaise() {
        let texte = "Poulet au citron\nIngrédients\n2 poitrines de poulet\n1 citron\n\
                     Préparation\nPréchauffer le four à 200 °C. Cuire le poulet 25 minutes.";
        assert_eq!(detecter_langue(texte).as_deref(), Some("fr"));
    }

    #[test]
    fn recette_anglaise() {
        let texte = "Fudgy Brownie\nIngredients\n1 cup granulated sugar\n2 tbsp olive oil\n\
                     Directions\nPreheat the oven to 350F. Bake for 30 to 35 minutes, then let cool.";
        assert_eq!(detecter_langue(texte).as_deref(), Some("en"));
    }

    #[test]
    fn autres_langues() {
        let texte = "Mezclar la harina con los huevos y la leche hasta obtener una masa homogénea.";
        assert_eq!(detecter_langue(texte).as_deref(), Some("es"));
    }

    #[test]
    fn texte_trop_court() {
        assert_eq!(detecter_langue("Soupe"), None);
        assert_eq!(detecter_langue("  12 g  "), None);
        assert!(est_francais(None));
        assert!(est_francais(Some("fr")));
        assert!(!est_francais(Some("en")));
    }
}
