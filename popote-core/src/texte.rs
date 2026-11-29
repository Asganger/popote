//! Utilitaires de texte partagés (recherche, matching d'ingrédients et de tags).

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Normalise un texte pour comparaison: espaces de bord retirés, minuscules,
/// accents supprimés, ligatures dépliées (`œ` → `oe`, `æ` → `ae`).
///
/// `"  Crème BRÛLÉE "` → `"creme brulee"`, `"Œufs"` → `"oeufs"`.
pub fn normaliser(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    for c in texte.trim().chars() {
        match c {
            'œ' | 'Œ' => sortie.push_str("oe"),
            'æ' | 'Æ' => sortie.push_str("ae"),
            _ => sortie.extend(c.to_lowercase().nfd().filter(|d| !is_combining_mark(*d))),
        }
    }
    sortie
}

/// Mots outils ignorés dans les clés d'ingrédient.
const MOTS_VIDES: &[&str] = &[
    "de", "d", "du", "des", "la", "le", "les", "l", "un", "une", "a", "au", "aux", "en", "et",
];

/// Mots normalisés d'un texte (découpage sur tout caractère non alphanumérique).
///
/// `"Gousses d'AIL"` → `["gousses", "d", "ail"]`.
pub fn mots(texte: &str) -> Vec<String> {
    normaliser(texte)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Singulier basique d'un mot normalisé: retire un `s` ou un `x` final aux
/// mots de plus de 3 lettres. Sert seulement à comparer des clés, jamais à
/// afficher (`"poireaux"` → `"poireau"`, `"riz"` → `"riz"`).
pub fn singulier(mot: &str) -> String {
    if mot.chars().count() > 3 && (mot.ends_with('s') || mot.ends_with('x')) {
        mot[..mot.len() - 1].to_owned()
    } else {
        mot.to_owned()
    }
}

/// Mots significatifs d'un texte: normalisés, sans mots outils, au singulier.
///
/// `"Pommes de terre"` → `["pomme", "terre"]`.
pub fn mots_cles(texte: &str) -> Vec<String> {
    mots(texte)
        .into_iter()
        .filter(|m| !MOTS_VIDES.contains(&m.as_str()))
        .map(|m| singulier(&m))
        .collect()
}

/// Clé de comparaison d'un nom d'ingrédient: « Oignons » et « oignon »
/// donnent la même clé.
pub fn cle_ingredient(nom: &str) -> String {
    mots_cles(nom).join(" ")
}

/// Vrai si `aiguille` apparaît comme suite contiguë de mots dans `meule`.
/// Une aiguille vide ne correspond à rien.
pub fn contient_sequence(meule: &[String], aiguille: &[String]) -> bool {
    !aiguille.is_empty() && meule.windows(aiguille.len()).any(|w| w == aiguille)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(mots: &[&str]) -> Vec<String> {
        mots.iter().map(|m| (*m).to_owned()).collect()
    }

    #[test]
    fn mots_et_mots_cles() {
        assert_eq!(mots("Gousses d'AIL"), v(&["gousses", "d", "ail"]));
        assert_eq!(mots_cles("Pommes de terre"), v(&["pomme", "terre"]));
        assert_eq!(mots_cles("  "), Vec::<String>::new());
    }

    #[test]
    fn singulier_basique() {
        assert_eq!(singulier("oignons"), "oignon");
        assert_eq!(singulier("poireaux"), "poireau");
        assert_eq!(singulier("riz"), "riz");
        assert_eq!(singulier("jus"), "jus");
        assert_eq!(cle_ingredient("Œufs"), cle_ingredient("oeuf"));
    }

    #[test]
    fn sequence_contigue() {
        let meule = mots_cles("Pommes de terre grelots");
        assert!(contient_sequence(&meule, &mots_cles("pomme de terre")));
        assert!(!contient_sequence(&meule, &mots_cles("terre pomme")));
        assert!(!contient_sequence(&meule, &[]));
        // Pas de faux positif par sous-chaîne: « ail » n'est pas dans « volaille ».
        assert!(!contient_sequence(
            &mots_cles("Bouillon de volaille"),
            &mots_cles("ail")
        ));
    }

    #[test]
    fn retire_accents_et_casse() {
        assert_eq!(normaliser("  Crème BRÛLÉE "), "creme brulee");
        assert_eq!(normaliser("Mijoté"), "mijote");
        assert_eq!(normaliser("Déjeuner"), "dejeuner");
    }

    #[test]
    fn deplie_les_ligatures() {
        assert_eq!(normaliser("Œufs"), "oeufs");
        assert_eq!(normaliser("bœuf"), "boeuf");
    }
}
