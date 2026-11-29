//! Détection automatique de la préparation d'avance dans une recette
//! importée (texte, URL, fichier).
//!
//! - Ingrédient dont le nom ou la note contient un participe de préparation
//!   (« 1 oignon, haché », « Carottes en juliennes »): une étape « Préparer :
//!   … » est ajoutée en tête, préparable d'avance, conservation 24 h.
//! - Étape qui annonce elle-même l'avance (« la veille », « d'avance »,
//!   « à l'avance », « plusieurs heures avant », « au moins 4 h »): toute
//!   l'étape est marquée préparable d'avance.
//! - Sinon, chaque phrase ou clause (séparées par `.`, `;`, `!`, `?`) qui
//!   contient un participe de préparation est sortie de l'étape et devient
//!   une étape préparable d'avance (24 h), placée juste avant elle; le reste
//!   de l'étape est conservé tel quel.
//!
//! « haché » n'est pas retenu pour une viande (« porc haché » est un
//! produit, pas une préparation); il l'est pour les légumes et les herbes.
//! Les participes sont reconnus avec leurs accents (« tranché », pas
//! « tranche »), pour ne pas confondre avec les noms (« 4 tranches de pain »).

use uuid::Uuid;

use crate::models::Etape;

/// Conservation retenue par défaut pour une préparation détectée.
pub const CONSERVATION_DEFAUT_H: u32 = 24;

/// Participes (forme masculin singulier); féminin et pluriel en découlent.
const PARTICIPES: &[&str] = &[
    "coupé",
    "émincé",
    "tranché",
    "découpé",
    "râpé",
    "pelé",
    "dénoyauté",
    "effiloché",
    "ciselé",
    "blanchi",
    "haché",
];

/// Locutions de découpe (mots consécutifs, en minuscules).
const LOCUTIONS: &[&[&str]] = &[
    &["en", "dés"],
    &["en", "julienne"],
    &["en", "juliennes"],
    &["en", "rondelles"],
];

/// Viandes pour lesquelles « haché » désigne le produit acheté.
const VIANDES: &[&str] = &[
    "poulet", "poulets", "boeuf", "bœuf", "boeufs", "bœufs", "porc", "porcs", "veau", "veaux",
    "dinde", "dindes", "agneau", "agneaux", "bison", "bisons",
];

fn mots(texte: &str) -> Vec<String> {
    texte
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .filter(|m| !m.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Forme fléchie d'un participe: « hachée » → Some("haché ».
fn participe_de(mot: &str) -> Option<&'static str> {
    PARTICIPES.iter().copied().find(|p| {
        mot == *p
            || [format!("{p}e"), format!("{p}s"), format!("{p}es")]
                .iter()
                .any(|f| f == mot)
    })
}

/// Vrai si le texte contient un participe ou une locution de préparation,
/// en écartant « haché » appliqué à une viande.
pub fn contient_preparation(texte: &str) -> bool {
    let mots = mots(texte);
    let viande = mots.iter().any(|m| VIANDES.contains(&m.as_str()));
    let participe = mots
        .iter()
        .filter_map(|m| participe_de(m))
        .any(|p| !(p == "haché" && viande));
    let locution = LOCUTIONS.iter().any(|l| {
        mots.windows(l.len())
            .any(|w| w.iter().zip(l.iter()).all(|(a, b)| a == b))
    });
    participe || locution
}

/// Vrai si l'étape annonce elle-même un travail fait d'avance.
pub fn annonce_avance(texte: &str) -> bool {
    let t = texte.to_lowercase().replace('’', "'");
    if [
        "la veille",
        "d'avance",
        "à l'avance",
        "plusieurs heures avant",
    ]
    .iter()
    .any(|m| t.contains(m))
    {
        return true;
    }
    // « au moins 4 h », « au moins 12 heures ».
    t.match_indices("au moins ").any(|(i, m)| {
        let reste = &t[i + m.len()..];
        let chiffres = reste.chars().take_while(char::is_ascii_digit).count();
        chiffres > 0 && reste[chiffres..].trim_start().starts_with('h')
    })
}

/// Ingrédient importé avec la ligne d'origine (qui porte la note coupée du
/// nom: « 1 oignon, haché finement »).
pub struct IngredientBrut<'a> {
    pub nom: &'a str,
    pub ligne: &'a str,
}

fn etape(description: String, avance: bool, conservation: Option<u32>) -> Etape {
    Etape {
        id: Uuid::nil(),
        recette_id: Uuid::nil(),
        ordre: 0,
        description,
        preparable_avance: avance,
        duree_conservation_h: conservation,
    }
}

/// Étape « Préparer : … » pour un ingrédient, s'il porte une préparation.
fn etape_d_ingredient(i: &IngredientBrut<'_>) -> Option<Etape> {
    if contient_preparation(i.nom) {
        return Some(etape(
            format!("Préparer : {}", i.nom),
            true,
            Some(CONSERVATION_DEFAUT_H),
        ));
    }
    let note = i
        .ligne
        .split_once(',')
        .map(|(_, n)| n.trim().trim_end_matches('.'))?;
    contient_preparation(note).then(|| {
        etape(
            format!("Préparer : {} ({note})", i.nom),
            true,
            Some(CONSERVATION_DEFAUT_H),
        )
    })
}

/// Découpe en clauses, ponctuation finale gardée avec chaque clause.
fn clauses(texte: &str) -> Vec<String> {
    let mut sortie = Vec::new();
    let mut courante = String::new();
    let mut car = texte.chars().peekable();
    while let Some(c) = car.next() {
        courante.push(c);
        // « c. à s. » ou « 1.5 »: un point suivi d'autre chose qu'un espace
        // puis une majuscule ne termine pas la phrase.
        let fin = match c {
            ';' | '!' | '?' => true,
            '.' => {
                let mut suite = car.clone();
                match (suite.next(), suite.next()) {
                    (None, _) => true,
                    (Some(' '), Some(n)) => n.is_uppercase(),
                    _ => false,
                }
            }
            _ => false,
        };
        if fin {
            sortie.push(courante.trim().to_owned());
            courante.clear();
        }
    }
    if !courante.trim().is_empty() {
        sortie.push(courante.trim().to_owned());
    }
    sortie
}

/// Applique la détection; retourne les étapes (renumérotées) et le nombre
/// d'éléments détectés.
pub fn detecter(etapes: Vec<Etape>, ingredients: &[IngredientBrut<'_>]) -> (Vec<Etape>, usize) {
    let mut detectes = 0;
    let mut sortie: Vec<Etape> = ingredients.iter().filter_map(etape_d_ingredient).collect();
    detectes += sortie.len();

    for mut e in etapes {
        if e.preparable_avance {
            sortie.push(e);
            continue;
        }
        if annonce_avance(&e.description) {
            e.preparable_avance = true;
            detectes += 1;
            sortie.push(e);
            continue;
        }
        let morceaux = clauses(&e.description);
        let (avance, reste): (Vec<String>, Vec<String>) =
            morceaux.into_iter().partition(|c| contient_preparation(c));
        if avance.is_empty() {
            sortie.push(e);
            continue;
        }
        detectes += avance.len();
        if reste.is_empty() {
            // Toute l'étape est de la préparation: on la marque telle quelle.
            e.preparable_avance = true;
            e.duree_conservation_h.get_or_insert(CONSERVATION_DEFAUT_H);
            sortie.push(e);
            continue;
        }
        for clause in avance {
            sortie.push(etape(clause, true, Some(CONSERVATION_DEFAUT_H)));
        }
        e.description = reste.join(" ");
        sortie.push(e);
    }

    for (ordre, e) in sortie.iter_mut().enumerate() {
        e.ordre = u32::try_from(ordre).unwrap_or(u32::MAX);
    }
    (sortie, detectes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple(description: &str) -> Etape {
        etape(description.to_owned(), false, None)
    }

    #[test]
    fn participes_et_variantes() {
        for t in [
            "oignon émincé",
            "carottes râpées",
            "pommes pelées et tranchées",
            "olives dénoyautées",
            "poulet effiloché",
            "persil ciselé",
            "amandes blanchies",
            "Couper les poivrons en dés.",
            "carottes en juliennes",
            "concombre en rondelles",
            "ail haché",
            "coriandre hachée",
        ] {
            assert!(contient_preparation(t), "{t}");
        }
        for t in [
            "4 tranches de bacon",
            "1 coupe de fruits",
            "Faire chauffer l'huile.",
            "râpe à fromage",
        ] {
            assert!(!contient_preparation(t), "{t}");
        }
    }

    #[test]
    fn viande_hachee_exclue() {
        assert!(!contient_preparation("340 g de porc haché"));
        assert!(!contient_preparation("Bœuf haché maigre"));
        assert!(!contient_preparation("dinde hachée"));
        // Les autres participes restent détectés sur une viande.
        assert!(contient_preparation("poulet coupé en lanières"));
    }

    #[test]
    fn annonces_d_avance() {
        assert!(annonce_avance("LA VEILLE: Enrober l'épaule de sel."));
        assert!(annonce_avance("Préparer la sauce d’avance."));
        assert!(annonce_avance("Faire mariner à l'avance."));
        assert!(annonce_avance("Sortir la viande plusieurs heures avant."));
        assert!(annonce_avance("Laisser mariner au moins 4 h."));
        assert!(annonce_avance("Réfrigérer au moins 12 heures."));
        assert!(!annonce_avance("Cuire au moins 5 minutes."));
        assert!(!annonce_avance("Servir aussitôt."));
    }

    #[test]
    fn ingredients_generent_des_etapes() {
        let ingredients = [
            IngredientBrut {
                nom: "oignon",
                ligne: "1 oignon, haché finement",
            },
            IngredientBrut {
                nom: "Carottes en juliennes",
                ligne: "300g Carottes en juliennes",
            },
            IngredientBrut {
                nom: "porc haché",
                ligne: "340 g de porc haché",
            },
            IngredientBrut {
                nom: "Sel et poivre",
                ligne: "Sel et poivre",
            },
        ];
        let (etapes, n) = detecter(vec![simple("Servir.")], &ingredients);
        assert_eq!(n, 2);
        let d: Vec<(&str, bool, Option<u32>)> = etapes
            .iter()
            .map(|e| {
                (
                    e.description.as_str(),
                    e.preparable_avance,
                    e.duree_conservation_h,
                )
            })
            .collect();
        assert_eq!(
            d,
            [
                ("Préparer : oignon (haché finement)", true, Some(24)),
                ("Préparer : Carottes en juliennes", true, Some(24)),
                ("Servir.", false, None),
            ]
        );
        assert_eq!(
            etapes.iter().map(|e| e.ordre).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    #[test]
    fn etape_entiere_annoncee_d_avance() {
        let (etapes, n) = detecter(
            vec![simple("LA VEILLE : Enrober l'épaule. Réfrigérer.")],
            &[],
        );
        assert_eq!(n, 1);
        assert!(etapes[0].preparable_avance);
        assert_eq!(
            etapes[0].description,
            "LA VEILLE : Enrober l'épaule. Réfrigérer."
        );
    }

    #[test]
    fn clause_extraite_de_l_etape() {
        let (etapes, n) = detecter(
            vec![simple(
                "Préchauffer le four à 400 °F. Couper les poivrons en dés; émincer l'oignon. Cuire 2 c. à s. de beurre 5 min.",
            )],
            &[],
        );
        assert_eq!(n, 1);
        let d: Vec<(&str, bool)> = etapes
            .iter()
            .map(|e| (e.description.as_str(), e.preparable_avance))
            .collect();
        assert_eq!(
            d,
            [
                ("Couper les poivrons en dés;", true),
                ("Préchauffer le four à 400 °F. émincer l'oignon. Cuire 2 c. à s. de beurre 5 min.", false),
            ]
        );
        assert_eq!(etapes[0].duree_conservation_h, Some(24));
    }

    #[test]
    fn etape_toute_en_preparation_reste_entiere() {
        let (etapes, n) = detecter(vec![simple("Garnir de fromage râpé.")], &[]);
        assert_eq!(n, 1);
        assert_eq!(etapes.len(), 1);
        assert!(etapes[0].preparable_avance);
    }

    #[test]
    fn viande_hachee_dans_une_etape_ignoree() {
        let (etapes, n) = detecter(vec![simple("Ajouter le porc haché et cuire 5 min.")], &[]);
        assert_eq!(n, 0);
        assert!(!etapes[0].preparable_avance);
    }
}
