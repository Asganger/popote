//! Analyse d'une recette collée en texte brut (ou en HTML simple).
//!
//! Heuristiques, sans dépendance externe:
//! - le HTML éventuel est réduit en texte (balises de bloc → sauts de ligne,
//!   entités courantes décodées);
//! - le titre est la première ligne qui n'est ni une métadonnée ni un
//!   en-tête de section;
//! - métadonnées reconnues: portions (« 4 portions », « Pour 4 personnes »,
//!   « Portions : 4 »), temps de préparation et de cuisson (« 1 h 30 »,
//!   « 45 min »);
//! - sections « Ingrédients », « Préparation » / « Étapes » / « Instructions »,
//!   « Notes ». Sans en-tête, une ligne qui commence par une quantité est un
//!   ingrédient et les autres sont des étapes;
//! - ingrédient: quantité (entier, décimal à virgule, fraction, « 1 1/2 »,
//!   « ½ »), unité connue (g, kg, ml, c. à soupe, tasse…), « de »/« d' »
//!   ignorés, nom coupé à la première virgule (« 1 oignon, haché » →
//!   « oignon »);
//! - étapes: numérotation retirée; si les étapes sont numérotées, les lignes
//!   non numérotées qui suivent complètent l'étape en cours;
//! - le premier ingrédient pesé (g, kg, lb, oz) non universel est marqué
//!   principal;
//! - le texte d'introduction (entre le titre et les sections) et la section
//!   « Notes » vont dans `notes_personnelles`.
//!
//! Textes issus de PDF et d'OCR (fiches GoodFood, livres, pages web
//! imprimées, photos), traités en amont par `preparer`:
//! - les paragraphes (lignes vides) sont conservés: ils délimitent les
//!   étapes non numérotées;
//! - bruit retiré: URL, « Page 1 sur 2 », dates d'impression, numéros de
//!   page, codes GoodFood, blocs promotionnels (« Lavez nos produits
//!   frais », « Personnalisable avec », « Santé Canada recommande »…);
//! - mots coupés en fin de ligne recollés (« oi- / gnons »), étiquette et
//!   valeur rapprochées (« TEMPS DE CUISSON » / « 20 MINUTES »), confusions
//!   OCR courantes corrigées (« IO » → « 10 »);
//! - titre en capitales remis en casse de phrase, complété par un
//!   sous-titre en minuscule (« Velouté de maïs » / « au yogourt »);
//! - « (Double pour 4 portions) » → 2 portions; section « Il vous faudra »
//!   / « Equipment » versée aux notes;
//! - ingrédients: lignes de suite recollées (« 2 Poitrines de poulet » /
//!   « d'élevage canadien »), sous-titres « For the Steak: » ignorés, liste
//!   « a / b / c » éclatée, emballages « 1 30ml » (→ 30 ml), milliers
//!   « 1 500 g »;
//! - étapes titrées « 1. CUIRE LES PÂTES » → « Cuire les pâtes : … », remises
//!   dans l'ordre de leur numéro.
//!
//! La recette retournée n'est pas sauvegardée (id nul): l'utilisateur la
//! relit dans l'éditeur.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::engine::epicerie::analyser_unite;
use crate::engine::scoring::est_universel;
use serde::{Deserialize, Serialize};

use crate::import::avance::{detecter, IngredientBrut};
use crate::import::langue::{detecter_langue, est_francais};
use crate::models::{Etape, Ingredient, Recette};
use crate::texte::normaliser;
use crate::{PopotError, Result};

/// Portions retenues quand le texte n'en indique pas.
pub const PORTIONS_DEFAUT: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Section {
    Entete,
    Ingredients,
    Etapes,
    Notes,
    /// « Il vous faudra », « Equipment »: ustensiles et basiques du garde-manger.
    Materiel,
}

/// Recette importée, avec la langue détectée et le texte effectivement
/// analysé (HTML déjà réduit en texte): c'est ce texte que l'interface
/// propose de traduire, avant de relancer l'import sur la traduction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecetteImportee {
    pub recette: Recette,
    /// Code ISO 639-1 (« fr », « en »…); `None` si le texte est trop court.
    pub langue: Option<String>,
    pub texte_source: String,
}

/// Analyse le texte (ou du HTML) et retourne une recette non sauvegardée,
/// avec sa langue. La détection de préparation d'avance (participes
/// français) ne s'applique qu'à un texte français.
pub fn importer(texte: &str, maintenant: DateTime<Utc>) -> Result<RecetteImportee> {
    let source = if ressemble_a_du_html(texte) {
        html_en_texte(texte)
    } else {
        texte.to_owned()
    };
    let langue = detecter_langue(&source);
    let recette = analyser(&source, maintenant, est_francais(langue.as_deref()))?;
    Ok(RecetteImportee {
        recette,
        langue,
        texte_source: source,
    })
}

/// Raccourci: la recette seule.
pub fn importer_texte(texte: &str, maintenant: DateTime<Utc>) -> Result<Recette> {
    importer(texte, maintenant).map(|r| r.recette)
}

fn analyser(texte: &str, maintenant: DateTime<Utc>, francais: bool) -> Result<Recette> {
    let texte = if ressemble_a_du_html(texte) {
        html_en_texte(texte)
    } else {
        texte.to_owned()
    };
    let lignes = preparer(&texte);
    let avec_sections = lignes.iter().flatten().any(|l| section_de(l).is_some());

    let mut nom: Option<String> = None;
    let mut titre_ouvert = false;
    let mut portions: Option<u32> = None;
    let mut temps_prep: Option<u32> = None;
    let mut temps_cuisson: Option<u32> = None;
    let mut notes: Vec<String> = Vec::new();
    let mut note_ouverte = false;
    let mut materiel: Vec<String> = Vec::new();
    let mut lignes_ingredients: Vec<String> = Vec::new();
    let mut coupure_ingredients = false;
    let mut lignes_etapes: Vec<Option<String>> = Vec::new();
    let mut section = Section::Entete;

    for entree in lignes {
        let Some(ligne) = entree else {
            // Ligne vide: fin de paragraphe.
            coupure_ingredients = true;
            note_ouverte = false;
            if section == Section::Etapes
                || (section == Section::Entete && !avec_sections && !lignes_ingredients.is_empty())
            {
                lignes_etapes.push(None);
            }
            continue;
        };
        let ligne = ligne.as_str();
        if let Some(n) = portions_doublees(ligne) {
            portions.get_or_insert(n);
            continue;
        }
        if let Some(nouvelle) = section_de(ligne) {
            section = nouvelle;
            titre_ouvert = false;
            coupure_ingredients = true;
            continue;
        }
        // Fiches sans en-tête « Préparation » (GoodFood): la première étape
        // titrée « 1. CUIRE LE RIZ » ouvre la section des étapes.
        if !matches!(section, Section::Etapes | Section::Notes) && est_etape_titree(ligne) {
            section = Section::Etapes;
            titre_ouvert = false;
        }
        let meta_possible = match section {
            Section::Entete | Section::Notes | Section::Materiel => true,
            Section::Ingredients => !commence_par_quantite(ligne),
            Section::Etapes => false,
        };
        if meta_possible
            && lire_metadonnees(ligne, &mut portions, &mut temps_prep, &mut temps_cuisson)
        {
            continue;
        }
        match section {
            Section::Entete => {
                if nom.is_none() {
                    nom = Some(titre(ligne));
                    titre_ouvert = true;
                    continue;
                }
                if titre_ouvert {
                    if let Some(n) = nom.as_mut().filter(|n| suite_de_titre(n, ligne)) {
                        n.push(' ');
                        n.push_str(ligne);
                        continue;
                    }
                }
                titre_ouvert = false;
                if avec_sections {
                    ajouter_note(&mut notes, &mut note_ouverte, ligne);
                } else if commence_par_quantite(ligne) {
                    ajouter_ligne_ingredient(&mut lignes_ingredients, ligne, coupure_ingredients);
                    coupure_ingredients = false;
                } else if lignes_ingredients.is_empty() {
                    // Avant les ingrédients: présentation.
                    ajouter_note(&mut notes, &mut note_ouverte, ligne);
                } else {
                    lignes_etapes.push(Some(ligne.to_owned()));
                }
            }
            Section::Ingredients => {
                ajouter_ligne_ingredient(&mut lignes_ingredients, ligne, coupure_ingredients);
                coupure_ingredients = false;
            }
            Section::Etapes => lignes_etapes.push(Some(ligne.to_owned())),
            Section::Notes => ajouter_note(&mut notes, &mut note_ouverte, ligne),
            Section::Materiel => materiel.push(retirer_puces(ligne).to_owned()),
        }
    }

    let nom = nom
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| PopotError::validation("aucune recette reconnue dans le texte"))?;

    // Lignes brutes gardées: la note coupée du nom (« , haché ») sert à la
    // détection de la préparation d'avance.
    let lignes_ingredients: Vec<String> = lignes_ingredients
        .iter()
        .flat_map(|l| eclater_liste(l))
        .collect();
    let analyses: Vec<(Ingredient, &str)> = lignes_ingredients
        .iter()
        .filter_map(|l| analyser_ingredient(l).map(|i| (i, l.as_str())))
        .collect();
    let bruts: Vec<IngredientBrut<'_>> = analyses
        .iter()
        .map(|(i, l)| IngredientBrut {
            nom: &i.nom,
            ligne: l,
        })
        .collect();
    let etapes = construire_etapes(&lignes_etapes);
    let etapes = if francais {
        detecter(etapes, &bruts).0
    } else {
        etapes
    };
    let mut ingredients: Vec<Ingredient> = analyses.into_iter().map(|(i, _)| i).collect();
    for (ordre, ingredient) in ingredients.iter_mut().enumerate() {
        ingredient.ordre = u32::try_from(ordre).unwrap_or(u32::MAX);
    }
    if let Some(principal) = ingredients
        .iter_mut()
        .find(|i| analyser_unite(i.unite.as_deref()).famille == "g" && !est_universel(&i.nom))
    {
        principal.est_principal = true;
    }

    if !materiel.is_empty() {
        notes.push(format!("Il vous faudra : {}", materiel.join(", ")));
    }
    let notes = notes.join("\n");

    Ok(Recette {
        id: Uuid::nil(),
        nom,
        portions_base: portions.filter(|p| *p > 0).unwrap_or(PORTIONS_DEFAUT),
        temps_prep_min: temps_prep,
        temps_cuisson_min: temps_cuisson,
        difficulte: None,
        notes_personnelles: (!notes.is_empty()).then_some(notes),
        evaluation: None,
        photo_path: None,
        score_fraicheur: 1.0,
        categories: Vec::new(),
        tags: Vec::new(),
        carnets: Vec::new(),
        ingredients,
        etapes,
        est_favori: false,
        envie_cuisiner: false,
        created_at: maintenant,
        updated_at: maintenant,
    })
}

// ---------------------------------------------------------------------------
// Préparation du texte (PDF, OCR, pages web)
// ---------------------------------------------------------------------------

/// Marqueurs de blocs promotionnels ou administratifs (texte normalisé). Un
/// paragraphe court qui en contient un est retiré en entier.
const BLOCS_PARASITES: &[&str] = &[
    "lavez nos",
    "produits frais",
    "partagez vos repas",
    "goodfoodies",
    "mygoodfood",
    "goodfoodca",
    "probleme avec votre",
    "trucs et astuces",
    "personnalisable",
    "si vous avez personnalise",
    "raised by a",
    "eleve par un",
    "sante canada recommande",
    "ajouter au panier",
    "afficher le prix",
    "en cliquant sur les liens",
    "publicite",
];

/// Lignes entières sans intérêt (texte normalisé).
const LIGNES_PARASITES: &[&str] = &[
    "goodfood",
    "marche",
    "marche goodfood",
    "je cherche...",
    "inscription",
];

/// Préfixes qui gardent leur trait d'union en fin de ligne (« moyen- / vif »).
const PREFIXES_COMPOSES: &[&str] = &[
    "moyen", "demi", "mi", "semi", "extra", "sous", "sans", "essuie", "avant", "apres", "arriere",
    "porte", "faites", "rendez", "aigre", "sud", "nord", "pret", "grand", "petit", "pomme", "chou",
];

/// Étiquettes de métadonnées dont la valeur est parfois sur la ligne suivante.
const ETIQUETTES_SEULES: &[&str] = &[
    "temps de cuisson",
    "temps de preparation",
    "temps total",
    "cuisson",
    "portions",
    "rendement",
    "prep time",
    "cook time",
    "servings",
];

/// Découpe en lignes nettoyées; `None` marque une frontière de paragraphe.
fn preparer(texte: &str) -> Vec<Option<String>> {
    let mut blocs: Vec<Vec<String>> = vec![Vec::new()];
    for brute in texte.lines() {
        let ligne = brute.trim();
        if ligne.is_empty() {
            if blocs.last().is_some_and(|b| !b.is_empty()) {
                blocs.push(Vec::new());
            }
        } else if let Some(b) = blocs.last_mut() {
            b.push(ligne.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    let mut sortie: Vec<Option<String>> = Vec::new();
    for bloc in blocs {
        if bloc.is_empty() || bloc_parasite(&bloc) {
            continue;
        }
        let bloc: Vec<String> = bloc
            .into_iter()
            .filter(|l| !ligne_parasite(l))
            .map(|l| corriger_ocr(&l))
            .collect();
        let bloc = rapprocher_etiquettes(recoller_cesures(bloc));
        if bloc.is_empty() {
            continue;
        }
        if !sortie.is_empty() {
            sortie.push(None);
        }
        sortie.extend(bloc.into_iter().map(Some));
    }
    sortie
}

fn bloc_parasite(bloc: &[String]) -> bool {
    let promotionnel = bloc.len() <= 12 && {
        let texte = normaliser(&bloc.join(" "));
        BLOCS_PARASITES.iter().any(|m| texte.contains(m))
    };
    // Étiquettes décoratives isolées (« CUISSES », « POULET BIO »): mots en
    // capitales sans chiffre, qui ne sont pas des en-têtes de section.
    let etiquettes = bloc.iter().all(|l| {
        l.split_whitespace().count() <= 2
            && !l.chars().any(|c| c.is_ascii_digit())
            && section_de(l).is_none()
            && l.chars().any(char::is_alphabetic)
            && l.chars()
                .filter(|c| c.is_alphabetic())
                .all(char::is_uppercase)
    });
    promotionnel || etiquettes
}

fn ligne_parasite(ligne: &str) -> bool {
    let n = normaliser(ligne);
    let compact: String = n.chars().filter(|c| !c.is_whitespace()).collect();
    let mots: Vec<&str> = n.split_whitespace().collect();
    let date = n.len() >= 10
        && n.as_bytes()[..10].iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    let page =
        (mots.first() == Some(&"page") && mots.len() <= 4 && n.chars().any(|c| c.is_ascii_digit()))
            || (mots.len() == 3
                && mots[1] == "sur"
                && mots.iter().all(|m| *m == "sur" || m.parse::<u32>().is_ok()));
    let code_goodfood = mots.len() == 2
        && mots[0].parse::<u32>().is_ok()
        && mots[1]
            .strip_prefix("gf")
            .is_some_and(|c| !c.is_empty() && c.chars().all(|x| x.is_ascii_digit()));
    let sans_contenu = !n.chars().any(|c| c.is_alphanumeric());
    let numero_de_page = !n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit());
    compact.contains("http")
        || compact.starts_with("www")
        || date
        || page
        || code_goodfood
        || sans_contenu
        || numero_de_page
        || LIGNES_PARASITES.contains(&n.as_str())
}

/// Confusions OCR courantes sur les nombres: « IO min » → « 10 min ».
fn corriger_ocr(ligne: &str) -> String {
    ligne
        .split(' ')
        .map(|mot| {
            let coeur = mot.trim_end_matches([',', '.', ';', ':']);
            match coeur {
                "IO" | "I0" | "1O" | "lO" | "l0" => mot.replacen(coeur, "10", 1),
                _ => mot.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Recolle les mots coupés en fin de ligne (« oi- » + « gnons »); garde le
/// trait d'union des mots composés (« moyen- » + « vif »).
fn recoller_cesures(bloc: Vec<String>) -> Vec<String> {
    let mut sortie: Vec<String> = Vec::new();
    for ligne in bloc {
        let suite_minuscule = ligne.chars().next().is_some_and(char::is_lowercase);
        match sortie.last_mut() {
            Some(prec) if suite_minuscule && prec.ends_with('-') && !prec.ends_with(" -") => {
                let dernier_mot = prec.trim_end_matches('-').rsplit(' ').next().unwrap_or("");
                let compose = PREFIXES_COMPOSES.contains(&normaliser(dernier_mot).as_str())
                    || dernier_mot.contains('-');
                if !compose {
                    prec.pop();
                }
                prec.push_str(&ligne);
            }
            _ => sortie.push(ligne),
        }
    }
    sortie
}

/// « TEMPS DE CUISSON » suivi de « 20 MINUTES » → une seule ligne.
fn rapprocher_etiquettes(bloc: Vec<String>) -> Vec<String> {
    let mut sortie: Vec<String> = Vec::new();
    for ligne in bloc {
        let valeur =
            ligne.split_whitespace().count() <= 3 && ligne.chars().any(|c| c.is_ascii_digit());
        match sortie.last_mut() {
            Some(prec)
                if valeur
                    && ETIQUETTES_SEULES
                        .contains(&normaliser(prec.trim_end_matches(':')).as_str()) =>
            {
                prec.push(' ');
                prec.push_str(&ligne);
            }
            _ => sortie.push(ligne),
        }
    }
    sortie
}

/// Ajoute une ligne aux notes; une ligne coupée au milieu d'une phrase
/// (paragraphe de colonne étroite) prolonge la note précédente.
fn ajouter_note(notes: &mut Vec<String>, ouverte: &mut bool, ligne: &str) {
    match notes.last_mut() {
        Some(prec) if *ouverte && !prec.ends_with(['.', '!', '?', ':']) => {
            if prec.ends_with('-') && ligne.chars().next().is_some_and(char::is_lowercase) {
                prec.push_str(ligne);
            } else {
                prec.push(' ');
                prec.push_str(ligne);
            }
        }
        _ => notes.push(ligne.to_owned()),
    }
    *ouverte = true;
}

/// « (Double pour 4 portions) »: la recette de base en fait la moitié.
fn portions_doublees(ligne: &str) -> Option<u32> {
    let n = normaliser(ligne);
    if !(n.contains("double pour") || n.contains("doubler pour")) || !n.contains("portion") {
        return None;
    }
    premier_entier(&n).map(|p| (p / 2).max(1))
}

/// Titre en capitales → casse de phrase (« POULET AU CITRON » → « Poulet au citron »).
fn titre(ligne: &str) -> String {
    let ligne = retirer_puces(ligne);
    let lettres: Vec<char> = ligne.chars().filter(|c| c.is_alphabetic()).collect();
    let capitales = lettres.iter().filter(|c| c.is_uppercase()).count();
    if lettres.len() >= 4 && capitales * 5 >= lettres.len() * 4 {
        phrase(ligne)
    } else {
        ligne.to_owned()
    }
}

fn phrase(texte: &str) -> String {
    let bas = texte.to_lowercase();
    let mut car = bas.chars();
    match car.next() {
        Some(c) => c.to_uppercase().chain(car).collect(),
        None => String::new(),
    }
}

/// Sous-titre à joindre au titre: commence par une minuscule, reste court,
/// et n'est pas une signature (« by … », « par … »).
fn suite_de_titre(titre: &str, ligne: &str) -> bool {
    let n = normaliser(ligne);
    ligne.chars().next().is_some_and(char::is_lowercase)
        && !n.starts_with("by ")
        && !n.starts_with("par ")
        && titre.chars().count() + ligne.chars().count() <= 90
        && !ligne.ends_with('.')
}

/// Sous-titre de groupe d'ingrédients: « For the Steak: », « Pour la sauce ».
fn est_sous_titre_ingredients(ligne: &str) -> bool {
    let n = normaliser(ligne);
    let sans_chiffre = !n.chars().any(|c| c.is_ascii_digit());
    let court = n.split_whitespace().count() <= 7;
    sans_chiffre
        && court
        && (n.ends_with(':')
            || n.starts_with("for the ")
            || n.starts_with("pour la ")
            || n.starts_with("pour le ")
            || n.starts_with("pour les ")
            || n.starts_with("pour l'"))
}

/// Ajoute une ligne d'ingrédient, ou la recolle à la précédente si c'en est
/// la suite (minuscule, parenthèse, parenthèse restée ouverte).
fn ajouter_ligne_ingredient(lignes: &mut Vec<String>, ligne: &str, apres_coupure: bool) {
    if est_sous_titre_ingredients(ligne) {
        return;
    }
    let ligne = corriger_quantite_ocr(ligne);
    let suite = !apres_coupure
        && !commence_par_quantite(&ligne)
        && lignes.last().is_some_and(|prec| {
            let ouvertes = prec.matches('(').count() > prec.matches(')').count();
            ouvertes
                || ligne.starts_with('(')
                || ligne.chars().next().is_some_and(char::is_lowercase)
        });
    match lignes.last_mut() {
        Some(prec) if suite => {
            prec.push(' ');
            prec.push_str(&ligne);
        }
        _ => lignes.push(ligne),
    }
}

/// OCR: « I oignon » / « l lb » en tête d'ingrédient → « 1 ».
fn corriger_quantite_ocr(ligne: &str) -> String {
    let sans_puce = retirer_puces(ligne);
    for faux in ["I ", "l "] {
        if let Some(reste) = sans_puce.strip_prefix(faux) {
            if reste.chars().next().is_some_and(char::is_lowercase) {
                return format!("1 {reste}");
            }
        }
    }
    ligne.to_owned()
}

/// « 500 g de pommes de terre / 200 g de lard / sel » → trois ingrédients.
fn eclater_liste(ligne: &str) -> Vec<String> {
    let parts: Vec<String> = ligne
        .split(" / ")
        .map(|p| p.trim().trim_end_matches('.').trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() >= 2 {
        parts
    } else {
        vec![ligne.to_owned()]
    }
}

// ---------------------------------------------------------------------------
// HTML
// ---------------------------------------------------------------------------

fn ressemble_a_du_html(texte: &str) -> bool {
    let bas = texte.to_lowercase();
    [
        "<p", "<li", "<br", "<div", "<h1", "<h2", "<h3", "<ul", "<ol", "<span",
    ]
    .iter()
    .any(|b| bas.contains(b))
}

/// Réduit du HTML en texte: une ligne par bloc, balises retirées.
fn html_en_texte(html: &str) -> String {
    const BLOCS: &[&str] = &[
        "br", "p", "/p", "li", "/li", "div", "/div", "h1", "/h1", "h2", "/h2", "h3", "/h3", "h4",
        "/h4", "tr", "/tr", "ul", "/ul", "ol", "/ol",
    ];
    let mut sortie = String::with_capacity(html.len());
    let mut reste = html;
    while let Some(debut) = reste.find('<') {
        sortie.push_str(&reste[..debut]);
        let Some(fin) = reste[debut..].find('>') else {
            reste = &reste[debut..];
            break;
        };
        let interieur = reste[debut + 1..debut + fin].trim().to_lowercase();
        let (fermante, corps) = match interieur.strip_prefix('/') {
            Some(corps) => (true, corps),
            None => (false, interieur.as_str()),
        };
        let balise = corps
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let nom = if fermante {
            format!("/{balise}")
        } else {
            balise.to_owned()
        };
        if BLOCS.contains(&nom.as_str()) {
            sortie.push('\n');
        }
        reste = &reste[debut + fin + 1..];
    }
    sortie.push_str(reste);
    sortie
        .replace("&nbsp;", " ")
        .replace("&#39;", "'")
        .replace("&rsquo;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

// ---------------------------------------------------------------------------
// Sections et métadonnées
// ---------------------------------------------------------------------------

fn section_de(ligne: &str) -> Option<Section> {
    let propre = normaliser(retirer_puces(ligne.trim_start_matches('#')));
    let propre = propre.trim_end_matches([':', '.']).trim();
    // Variantes OCR de « INGRÉDIENTS » (« INCRÉDIENTS », « INGREDlENTS »).
    if propre.len() <= 13
        && (propre.starts_with("ingr") || propre.starts_with("incr"))
        && propre.ends_with("ents")
    {
        return Some(Section::Ingredients);
    }
    match propre {
        "il vous faudra"
        | "equipment"
        | "equipement"
        | "ustensiles"
        | "materiel"
        | "ce dont vous aurez besoin" => Some(Section::Materiel),
        "ingredients"
        | "ingredient"
        | "liste des ingredients"
        | "ce qu'il vous faut"
        | "ce qu'il faut" => Some(Section::Ingredients),
        "preparation"
        | "etapes"
        | "etape"
        | "instructions"
        | "directions"
        | "method"
        | "steps"
        | "methode"
        | "marche a suivre"
        | "mode de preparation"
        | "la recette" => Some(Section::Etapes),
        "notes" | "note" | "conseils" | "conseil" | "astuces" | "astuce" | "tips" | "remarques" => {
            Some(Section::Notes)
        }
        _ => None,
    }
}

/// Reconnaît portions et temps, éventuellement plusieurs sur une même ligne
/// séparés par « · », « | » ou « , ». Retourne vrai si la ligne entière était
/// faite de métadonnées.
fn lire_metadonnees(
    ligne: &str,
    portions: &mut Option<u32>,
    temps_prep: &mut Option<u32>,
    temps_cuisson: &mut Option<u32>,
) -> bool {
    let morceaux: Vec<&str> = ligne
        .split(['·', '|', '•', ','])
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    let mut tous = !morceaux.is_empty();
    for morceau in morceaux {
        let n = normaliser(morceau);
        let a_chiffre = n.chars().any(|c| c.is_ascii_digit());
        if !a_chiffre {
            tous = false;
            continue;
        }
        if n.contains("portion")
            || n.contains("personne")
            || n.starts_with("pour ")
            || n.contains("rendement")
        {
            if let Some(p) = premier_entier(&n) {
                portions.get_or_insert(p);
                continue;
            }
        }
        if n.contains("cuisson") {
            if let Some(d) = duree_minutes(&n) {
                temps_cuisson.get_or_insert(d);
                continue;
            }
        }
        if n.contains("preparation") || n.starts_with("prep") {
            if let Some(d) = duree_minutes(&n) {
                temps_prep.get_or_insert(d);
                continue;
            }
        }
        if n.contains("total") && duree_minutes(&n).is_some() {
            continue;
        }
        tous = false;
    }
    tous
}

fn premier_entier(texte: &str) -> Option<u32> {
    let chiffres: String = texte
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    chiffres.parse().ok()
}

/// « 1 h 30 » → 90, « 1h30 » → 90, « 45 min » → 45, « 2 heures » → 120.
fn duree_minutes(texte: &str) -> Option<u32> {
    let caracteres: Vec<char> = texte.chars().collect();
    let mut total = 0u32;
    let mut trouve = false;
    let mut apres_heures = false;
    let mut i = 0;
    while i < caracteres.len() {
        if !caracteres[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let debut = i;
        while i < caracteres.len() && caracteres[i].is_ascii_digit() {
            i += 1;
        }
        let nombre: u32 = caracteres[debut..i]
            .iter()
            .collect::<String>()
            .parse()
            .ok()?;
        while i < caracteres.len() && caracteres[i] == ' ' {
            i += 1;
        }
        let suite: String = caracteres[i..].iter().take(3).collect();
        if suite.starts_with('h') {
            total += nombre * 60;
            apres_heures = true;
        } else if suite.starts_with("min") || suite.starts_with('m') || apres_heures {
            total += nombre;
            apres_heures = false;
        } else {
            total += nombre;
        }
        trouve = true;
    }
    trouve.then_some(total)
}

// ---------------------------------------------------------------------------
// Ingrédients
// ---------------------------------------------------------------------------

const PUCES: &[char] = &['-', '*', '•', '–', '—', '▢', '☐', '□', '✓', '◦', '·', '>'];

fn retirer_puces(ligne: &str) -> &str {
    ligne.trim_start_matches(|c: char| PUCES.contains(&c) || c.is_whitespace())
}

fn fraction_unicode(c: char) -> Option<f32> {
    Some(match c {
        '½' => 0.5,
        '¼' => 0.25,
        '¾' => 0.75,
        '⅓' => 1.0 / 3.0,
        '⅔' => 2.0 / 3.0,
        '⅛' => 0.125,
        '⅕' => 0.2,
        _ => return None,
    })
}

fn commence_par_quantite(ligne: &str) -> bool {
    retirer_puces(ligne)
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || fraction_unicode(c).is_some())
}

/// Lit une quantité en tête: « 2 », « 1,5 », « 1/2 », « 1 1/2 », « ½ »,
/// « 1½ ». Une plage « 2 à 3 » ou « 2-3 » garde la première valeur.
fn lire_quantite(texte: &str) -> (Option<f32>, &str) {
    let mut total: Option<f32> = None;
    let mut reste = texte.trim_start();
    // Séparateur de milliers: « 1 500 g » (groupe de 3 chiffres suivi d'une espace).
    let tete: String = reste.chars().take_while(char::is_ascii_digit).collect();
    if (1..=3).contains(&tete.len()) {
        let apres = &reste[tete.len()..];
        if let Some(groupe) = apres.strip_prefix(' ') {
            let chiffres: String = groupe.chars().take_while(char::is_ascii_digit).collect();
            if chiffres.len() == 3 && groupe[3..].starts_with(' ') {
                if let Ok(v) = format!("{tete}{chiffres}").parse::<f32>() {
                    return (Some(v), groupe[3..].trim_start());
                }
            }
        }
    }
    loop {
        let (valeur, suite) = lire_nombre_simple(reste);
        let Some(v) = valeur else { break };
        // Un second nombre n'est ajouté que s'il est une fraction (« 1 1/2 »).
        if total.is_some() && v >= 1.0 {
            break;
        }
        total = Some(total.unwrap_or(0.0) + v);
        reste = suite.trim_start();
    }
    if total.is_some() {
        // Plage: « à 3 », « - 3 », « – 3 ».
        for separateur in ["à ", "a ", "- ", "-", "– ", "ou "] {
            if let Some(apres) = reste.strip_prefix(separateur) {
                let (valeur, suite) = lire_nombre_simple(apres.trim_start());
                if valeur.is_some() {
                    reste = suite.trim_start();
                    break;
                }
            }
        }
    }
    (total, reste)
}

/// Un nombre: entier, décimal (point ou virgule), fraction a/b ou fraction
/// unicode (éventuellement collée: « 1½ »).
fn lire_nombre_simple(texte: &str) -> (Option<f32>, &str) {
    let mut fin = 0;
    for (i, c) in texte.char_indices() {
        if c.is_ascii_digit() || ((c == ',' || c == '.' || c == '/') && i > 0) {
            fin = i + c.len_utf8();
        } else {
            break;
        }
    }
    let brut = texte[..fin].trim_end_matches([',', '.', '/']);
    let mut reste = &texte[brut.len()..];
    let mut valeur = if brut.is_empty() {
        None
    } else if let Some((num, den)) = brut.split_once('/') {
        match (num.parse::<f32>(), den.parse::<f32>()) {
            (Ok(n), Ok(d)) if d != 0.0 => Some(n / d),
            _ => None,
        }
    } else {
        brut.replace(',', ".").parse::<f32>().ok()
    };
    if let Some(c) = reste.chars().next() {
        if let Some(f) = fraction_unicode(c) {
            valeur = Some(valeur.unwrap_or(0.0) + f);
            reste = &reste[c.len_utf8()..];
        }
    }
    if valeur.is_none() {
        return (None, texte);
    }
    (valeur, reste)
}

/// Sépare « d'huile » en « d' » + « huile ».
fn mots_avec_elision(texte: &str) -> Vec<String> {
    let texte = texte.replace('’', "'");
    let mut mots = Vec::new();
    for mot in texte.split_whitespace() {
        let bas = mot.to_lowercase();
        if (bas.starts_with("d'") || bas.starts_with("l'")) && mot.len() > 2 {
            mots.push(mot[..2].to_owned());
            mots.push(mot[2..].to_owned());
        } else {
            mots.push(mot.to_owned());
        }
    }
    mots
}

fn analyser_ingredient(ligne: &str) -> Option<Ingredient> {
    let ligne = retirer_puces(ligne);
    if ligne.is_empty() {
        return None;
    }
    let (mut quantite, mut reste) = lire_quantite(ligne);
    // Multiplicateur « 2x 2 Poitrines », « 2 × 125 g ».
    if quantite.is_some() {
        for signe in ["x ", "× ", "X "] {
            if let Some(apres) = reste
                .strip_prefix(signe)
                .filter(|a| a.starts_with(|c: char| c.is_ascii_digit()))
            {
                reste = apres;
                break;
            }
        }
    }
    // Emballage: « 1 30ml Demi-glace » = un sachet de 30 ml; « 2 125g » = 250 g.
    if let Some(q) = quantite {
        let (seconde, suite) = lire_quantite(reste);
        if let Some(q2) = seconde.filter(|_| reste.starts_with(|c: char| c.is_ascii_digit())) {
            quantite = Some(q * q2);
            reste = suite;
        }
    }
    let mots = mots_avec_elision(reste);
    let mut debut_nom = 0;
    let mut unite = None;

    if quantite.is_some() {
        // L'unité la plus longue (jusqu'à 4 mots: « cuillères à soupe »),
        // gardée telle qu'écrite (« cups », « tbsp », « c. à s. »): aucune
        // conversion ni traduction. La reconnaissance (famille, facteur)
        // reste utile pour l'épicerie, qui fusionne les unités compatibles.
        let reconnue = |c: &str| {
            let a = analyser_unite(Some(c));
            !a.famille.is_empty() && !a.famille.starts_with("autre:")
        };
        for n in (1..=mots.len().min(4)).rev() {
            let candidat = mots[..n].join(" ");
            // « 500 g. de beurre »: le point final d'une unité d'un seul mot
            // est de la ponctuation; « c. à s. » garde ses points.
            let sans_point = candidat.trim_end_matches('.');
            let ecrite =
                if (!candidat.contains(' ') || !reconnue(&candidat)) && reconnue(sans_point) {
                    sans_point.to_owned()
                } else {
                    candidat
                };
            if reconnue(&ecrite) {
                unite = Some(ecrite);
                debut_nom = n;
                break;
            }
        }
    }
    // Équivalence entre parenthèses après l'unité, à la Ricardo:
    // « 45 ml (3 c. à soupe) de beurre ».
    if unite.is_some() && mots.get(debut_nom).is_some_and(|m| m.starts_with('(')) {
        if let Some(fin) = mots[debut_nom..].iter().position(|m| m.ends_with(')')) {
            debut_nom += fin + 1;
        }
    }
    // « de », « d' », « du », « des » entre l'unité et le nom.
    if unite.is_some() {
        if let Some(mot) = mots.get(debut_nom) {
            if matches!(normaliser(mot).as_str(), "de" | "d'" | "du" | "des") {
                debut_nom += 1;
            }
        }
    }
    let nom_complet = mots[debut_nom..]
        .join(" ")
        .replace("d' ", "d'")
        .replace("l' ", "l'");
    let nom_court = couper_nom(&nom_complet);
    let nom = nom_court.trim().trim_end_matches('.').trim();
    if nom.is_empty() {
        return None;
    }
    Some(Ingredient {
        id: Uuid::nil(),
        recette_id: Uuid::nil(),
        nom: nom.to_owned(),
        quantite,
        unite,
        est_principal: false,
        ordre: 0,
    })
}

/// Nom d'ingrédient: longues parenthèses (listes de composition) retirées,
/// coupé à la première virgule hors parenthèses (« 1 oignon, haché »).
fn couper_nom(nom: &str) -> String {
    let mut sortie = String::new();
    let mut profondeur = 0usize;
    let mut groupe = String::new();
    for c in nom.chars() {
        match c {
            '(' => {
                profondeur += 1;
                groupe.push(c);
            }
            ')' if profondeur > 0 => {
                profondeur -= 1;
                groupe.push(c);
                if profondeur == 0 {
                    if groupe.chars().count() <= 32 {
                        sortie.push_str(&groupe);
                    }
                    groupe.clear();
                }
            }
            ',' if profondeur == 0 => break,
            _ if profondeur > 0 => groupe.push(c),
            _ => sortie.push(c),
        }
    }
    if profondeur > 0 && groupe.chars().count() <= 32 {
        sortie.push_str(&groupe);
    }
    sortie.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// Étapes
// ---------------------------------------------------------------------------

/// Retire « 1. », « 1) », « 1 - », « Étape 1 : », les puces. Retourne le
/// texte et si la ligne était numérotée.
fn retirer_numero(ligne: &str) -> (&str, bool) {
    let sans_puce = retirer_puces(ligne);
    let normalise = normaliser(sans_puce);
    let mut reste = sans_puce;
    let mut numerote = false;

    if normalise.starts_with("etape") {
        // Avance au-delà de « Étape » (6 caractères, accent compris) et du numéro.
        let apres_mot: &str = sans_puce
            .char_indices()
            .nth(5)
            .map(|(i, c)| &sans_puce[i + c.len_utf8()..])
            .unwrap_or("");
        let apres_numero = apres_mot
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        if apres_numero.len() < apres_mot.trim_start().len() {
            reste = apres_numero;
            numerote = true;
        }
    } else {
        let chiffres = sans_puce.chars().take_while(char::is_ascii_digit).count();
        if chiffres > 0 && chiffres <= 2 {
            let apres = &sans_puce[chiffres..];
            if let Some(c) = apres.chars().next() {
                if matches!(c, '.' | ')' | '-' | ':' | '–')
                    || (c == ' ' && !commence_par_quantite(sans_puce))
                {
                    reste = &apres[c.len_utf8()..];
                    numerote = true;
                }
            }
        }
    }
    let reste = reste.trim_start_matches(|c: char| {
        matches!(c, '.' | ')' | '-' | ':' | '–') || c.is_whitespace()
    });
    (reste.trim(), numerote)
}

/// Numéro d'une ligne d'étape numérotée (« 3. », « 3) », « Étape 3 : »).
fn numero_etape(ligne: &str) -> Option<u32> {
    let (_, numerote) = retirer_numero(ligne);
    if !numerote {
        return None;
    }
    let chiffres: String = retirer_puces(ligne)
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    chiffres.parse().ok()
}

/// « 1. CUIRE LE RIZ »: ligne numérotée dont le texte est un titre en capitales.
fn est_etape_titree(ligne: &str) -> bool {
    let (texte, numerote) = retirer_numero(ligne);
    numerote && titre(texte) != texte && texte.split_whitespace().count() >= 2
}

/// Ajoute `suite` à une étape: espace simple dans une phrase coupée, point
/// entre un titre et son texte, trait d'union gardé dans « moyen-vif ».
fn joindre(courante: &mut String, suite: &str) {
    if courante.is_empty() {
        courante.push_str(suite);
        return;
    }
    let minuscule = suite
        .chars()
        .next()
        .is_some_and(|c| c.is_lowercase() || c.is_ascii_digit());
    if courante.ends_with('-') && minuscule {
        courante.push_str(suite);
        return;
    }
    if !courante.ends_with(['.', '!', '?', ':', ';', ',', ')']) && !minuscule {
        courante.push('.');
    }
    courante.push(' ');
    courante.push_str(suite);
}

/// Étapes depuis les lignes de la section (None = fin de paragraphe):
/// - numérotées: chaque numéro ouvre une étape, les lignes suivantes la
///   complètent; un titre en capitales devient « Titre : »; l'ordre des
///   numéros est rétabli s'il a été perdu;
/// - sinon, avec paragraphes: une étape par paragraphe;
/// - sinon: une étape par ligne (une ligne en minuscule prolonge la
///   précédente).
fn construire_etapes(lignes: &[Option<String>]) -> Vec<Etape> {
    let numerotees = lignes.iter().flatten().any(|l| numero_etape(l).is_some());
    let paragraphes = lignes.iter().any(Option::is_none);

    let mut etapes: Vec<(Option<u32>, String)> = Vec::new();
    let mut nouveau_paragraphe = true;
    for entree in lignes {
        let Some(ligne) = entree else {
            nouveau_paragraphe = true;
            continue;
        };
        let (texte, _) = retirer_numero(ligne);
        if texte.is_empty() {
            continue;
        }
        let numero = numero_etape(ligne);
        let ouvre = if numerotees {
            numero.is_some() || etapes.is_empty()
        } else if paragraphes {
            nouveau_paragraphe
        } else {
            etapes.is_empty() || !texte.chars().next().is_some_and(char::is_lowercase)
        };
        nouveau_paragraphe = false;
        if ouvre {
            let texte = if numero.is_some() && titre(texte) != texte {
                format!("{} :", titre(texte))
            } else {
                texte.to_owned()
            };
            etapes.push((numero, texte));
        } else if let Some((_, courante)) = etapes.last_mut() {
            joindre(courante, texte);
        }
    }

    // Intertitre isolé (« Quinoa », « Assemblage »): préfixe de l'étape suivante.
    if !numerotees {
        let mut fusion: Vec<(Option<u32>, String)> = Vec::new();
        let mut intertitre: Option<String> = None;
        for (n, texte) in etapes {
            let court = texte.split_whitespace().count() <= 4
                && !texte.ends_with(['.', '!', '?', ':', ';', ','])
                && texte.chars().next().is_some_and(char::is_uppercase);
            if court {
                if let Some(prec) = intertitre.replace(texte) {
                    fusion.push((n, prec));
                }
                continue;
            }
            match intertitre.take() {
                Some(t) => fusion.push((n, format!("{t} : {texte}"))),
                None => fusion.push((n, texte)),
            }
        }
        fusion.extend(intertitre.map(|t| (None, t)));
        etapes = fusion;
    }

    // Numéros tous distincts mais dans le désordre: on rétablit l'ordre.
    let numeros: Vec<u32> = etapes.iter().filter_map(|(n, _)| *n).collect();
    let mut tries = numeros.clone();
    tries.sort_unstable();
    tries.dedup();
    if numerotees && tries.len() == etapes.len() && tries != numeros {
        etapes.sort_by_key(|(n, _)| *n);
    }

    etapes
        .into_iter()
        .map(|(_, d)| d.trim_end_matches(':').trim().to_owned())
        .filter(|d| !d.is_empty())
        .enumerate()
        .map(|(ordre, description)| Etape {
            id: Uuid::nil(),
            recette_id: Uuid::nil(),
            ordre: u32::try_from(ordre).unwrap_or(u32::MAX),
            description,
            preparable_avance: false,
            duree_conservation_h: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maintenant() -> DateTime<Utc> {
        Utc::now()
    }

    fn ing(ligne: &str) -> (Option<f32>, Option<String>, String) {
        let i = analyser_ingredient(ligne).unwrap();
        (i.quantite, i.unite, i.nom)
    }

    fn approx(a: Option<f32>, b: f32) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-3)
    }

    #[test]
    fn recette_goodfood_avec_sections() {
        let texte = "Poulet au beurre express
Un classique réconfortant, prêt en 30 minutes.
2 portions · Préparation : 10 min · Cuisson : 1 h 05

INGRÉDIENTS
• 340 g de hauts de cuisse de poulet
• 2 c. à soupe de beurre
• 1 oignon, haché
• ½ tasse de crème 35 %
• Sel et poivre

PRÉPARATION
1. Préparer les légumes
Hacher l'oignon finement.
2. Cuire le poulet
Dorer le poulet 5 min dans le beurre

Notes
Se congèle bien.";
        let r = importer_texte(texte, maintenant()).unwrap();
        assert_eq!(r.nom, "Poulet au beurre express");
        assert_eq!(r.portions_base, 2);
        assert_eq!(r.temps_prep_min, Some(10));
        assert_eq!(r.temps_cuisson_min, Some(65));
        assert!(r.id.is_nil());

        let noms: Vec<&str> = r.ingredients.iter().map(|i| i.nom.as_str()).collect();
        assert_eq!(
            noms,
            [
                "hauts de cuisse de poulet",
                "beurre",
                "oignon",
                "crème 35 %",
                "Sel et poivre"
            ]
        );
        assert!(approx(r.ingredients[0].quantite, 340.0));
        assert_eq!(r.ingredients[0].unite.as_deref(), Some("g"));
        assert!(r.ingredients[0].est_principal);
        assert_eq!(r.ingredients[1].unite.as_deref(), Some("c. à soupe"));
        assert!(!r.ingredients[1].est_principal);
        assert!(approx(r.ingredients[3].quantite, 0.5));
        assert_eq!(r.ingredients[3].unite.as_deref(), Some("tasse"));
        assert_eq!(r.ingredients[4].quantite, None);
        let ordres: Vec<u32> = r.ingredients.iter().map(|i| i.ordre).collect();
        assert_eq!(ordres, [0, 1, 2, 3, 4]);

        let etapes: Vec<&str> = r.etapes.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(
            etapes,
            [
                "Préparer : oignon (haché)",
                "Préparer les légumes. Hacher l'oignon finement.",
                "Cuire le poulet. Dorer le poulet 5 min dans le beurre",
            ]
        );
        assert_eq!(
            r.notes_personnelles.as_deref(),
            Some("Un classique réconfortant, prêt en 30 minutes.\nSe congèle bien.")
        );
    }

    #[test]
    fn sans_sections_classement_par_quantite() {
        let texte = "Vinaigrette maison
3 c. à soupe d'huile d'olive
1 c. à thé de moutarde de Dijon
Fouetter tous les ingrédients ensemble.
Saler au goût.";
        let r = importer_texte(texte, maintenant()).unwrap();
        assert_eq!(r.nom, "Vinaigrette maison");
        assert_eq!(r.portions_base, PORTIONS_DEFAUT);
        assert_eq!(r.ingredients.len(), 2);
        assert_eq!(r.ingredients[0].nom, "huile d'olive");
        assert_eq!(r.ingredients[1].nom, "moutarde de Dijon");
        assert_eq!(r.ingredients[1].unite.as_deref(), Some("c. à thé"));
        assert_eq!(r.etapes.len(), 2);
        assert_eq!(r.etapes[1].description, "Saler au goût.");
    }

    #[test]
    fn quantites_variees() {
        assert!(approx(ing("1 1/2 tasse de farine").0, 1.5));
        assert!(approx(ing("1½ tasse de lait").0, 1.5));
        assert!(approx(ing("¾ c. à thé de sel").0, 0.75));
        assert!(approx(ing("0,5 kg de boeuf").0, 0.5));
        assert!(approx(ing("2.5 ml de vanille").0, 2.5));
        assert!(approx(ing("2 à 3 gousses d'ail").0, 2.0));
        assert_eq!(ing("2 à 3 gousses d'ail").2, "gousses d'ail");
        assert!(approx(ing("2-3 carottes").0, 2.0));
        assert_eq!(ing("2-3 carottes").2, "carottes");
    }

    #[test]
    fn unites_et_noms() {
        assert_eq!(
            ing("500 g de champignons, tranchés"),
            (Some(500.0), Some("g".into()), "champignons".into())
        );
        assert_eq!(ing("1 kg pommes de terre").1.as_deref(), Some("kg"));
        // Unités gardées telles qu'écrites, en français comme en anglais.
        assert_eq!(
            ing("2 cuillères à soupe de sirop d'érable").1.as_deref(),
            Some("cuillères à soupe")
        );
        assert_eq!(ing("2 c. à s. de beurre").1.as_deref(), Some("c. à s."));
        assert_eq!(ing("1 1/2 cups flour").1.as_deref(), Some("cups"));
        assert_eq!(ing("2 tbsp olive oil").1.as_deref(), Some("tbsp"));
        assert_eq!(ing("8 oz cream cheese").1.as_deref(), Some("oz"));
        assert_eq!(ing("2 lb sirloin steak").1.as_deref(), Some("lb"));
        assert_eq!(
            ing("2 cuillères à soupe de sirop d'érable").2,
            "sirop d'érable"
        );
        assert_eq!(ing("1 L de bouillon de poulet").1.as_deref(), Some("L"));
        // Unité inconnue: reste dans le nom.
        assert_eq!(
            ing("1 boîte (796 ml) de tomates"),
            (Some(1.0), None, "boîte (796 ml) de tomates".into())
        );
        assert_eq!(
            ing("3 oignons verts"),
            (Some(3.0), None, "oignons verts".into())
        );
        assert_eq!(
            ing("- Coriandre fraîche"),
            (None, None, "Coriandre fraîche".into())
        );
        assert!(analyser_ingredient("•  ").is_none());
    }

    #[test]
    fn durees() {
        assert_eq!(duree_minutes("preparation : 15 min"), Some(15));
        assert_eq!(duree_minutes("cuisson 1h30"), Some(90));
        assert_eq!(duree_minutes("cuisson : 2 heures"), Some(120));
        assert_eq!(duree_minutes("1 h"), Some(60));
        assert_eq!(duree_minutes("aucun"), None);
    }

    #[test]
    fn metadonnees_variantes() {
        let r = importer_texte("Chili\nPour 6 personnes\nTemps de préparation : 20 minutes\nTemps de cuisson : 45 min\nIngrédients\n1 lb de boeuf haché", maintenant()).unwrap();
        assert_eq!(r.portions_base, 6);
        assert_eq!(r.temps_prep_min, Some(20));
        assert_eq!(r.temps_cuisson_min, Some(45));
        assert!(r.notes_personnelles.is_none());
        assert_eq!(r.ingredients[0].unite.as_deref(), Some("lb"));
        assert!(r.ingredients[0].est_principal);

        let r =
            importer_texte("Soupe\nPortions : 8\nIngrédients\n1 poireau", maintenant()).unwrap();
        assert_eq!(r.portions_base, 8);
    }

    #[test]
    fn etapes_non_numerotees_et_formats_de_numero() {
        let (t, n) = retirer_numero("Étape 2 : Cuire les pâtes");
        assert_eq!((t, n), ("Cuire les pâtes", true));
        assert_eq!(retirer_numero("3) Servir"), ("Servir", true));
        assert_eq!(
            retirer_numero("- Laver la laitue"),
            ("Laver la laitue", false)
        );

        let r = importer_texte(
            "Salade\nPréparation\nLaver la laitue.\nAssaisonner.",
            maintenant(),
        )
        .unwrap();
        assert_eq!(r.etapes.len(), 2);
        assert_eq!(r.etapes[1].ordre, 1);
    }

    #[test]
    fn html_colle() {
        let html = "<h1>Tarte au sucre</h1><p>8 portions</p><h2>Ingrédients</h2><ul><li>1 tasse de cassonade</li><li>1 abaisse de pâte</li></ul><h2>Préparation</h2><ol><li>Préchauffer le four à 375&nbsp;°F.</li><li>Mélanger &amp; verser.</li></ol>";
        let r = importer_texte(html, maintenant()).unwrap();
        assert_eq!(r.nom, "Tarte au sucre");
        assert_eq!(r.portions_base, 8);
        assert_eq!(r.ingredients.len(), 2);
        assert_eq!(r.ingredients[0].nom, "cassonade");
        assert_eq!(r.etapes[0].description, "Préchauffer le four à 375 °F.");
        assert_eq!(r.etapes[1].description, "Mélanger & verser.");
    }

    #[test]
    fn texte_vide_refuse() {
        assert!(matches!(
            importer_texte("  \n\n ", maintenant()),
            Err(PopotError::Validation(_))
        ));
        assert!(matches!(
            importer_texte("Ingrédients\nPréparation", maintenant()),
            Err(PopotError::Validation(_))
        ));
    }

    #[test]
    fn equivalence_entre_parentheses_apres_l_unite() {
        let i = analyser_ingredient("45 ml (3 c. à soupe) de beurre").unwrap();
        assert_eq!(
            (i.quantite, i.unite.as_deref(), i.nom.as_str()),
            (Some(45.0), Some("ml"), "beurre")
        );
        let i = analyser_ingredient("125 ml (½ tasse) de crème 15 % ou 35 % à cuisson").unwrap();
        assert_eq!(i.nom, "crème 15 % ou 35 % à cuisson");
        let i = analyser_ingredient("1,75 l (7 tasses) d'eau").unwrap();
        assert_eq!(i.nom, "eau");
    }

    #[test]
    fn fiche_goodfood_issue_d_un_pdf() {
        let texte = "POULET AU CITRON
avec purée et haricots verts

PERSONNALISABLE
AVEC

Un poulet juteux
assaisonné au citron.

INGRÉDIENTS
(Double pour 4 portions)
2 Poitrines de poulet
d'élevage canadien
1 30ml Demi-glace de
légumes
9g Épices citron (ail, carottes séchées, épices, poivrons rouges, sucre)
600g Pommes de terre

TEMPS DE CUISSON
20 MINUTES

600 GF105387

Si vous avez personnalisé,
suivez la pour des
instructions modifiées.

IL VOUS FAUDRA
• Casserole moyenne
• Huile

Lavez nos
PRODUITS FRAIS

1. FAIRE LA PURÉE

Cuire les pommes de terre IO à 12 min, jusqu'à ce
qu'elles soient tendres.

2. CUIRE LE POULET

Chauffer l'huile à feu moyen-
vif. Cuire le poulet.

https://www2.makegoodfood.ca/recipe-card/GF105387/fr 2026-11-18 23:06
Page 2 sur 2";
        let r = importer_texte(texte, maintenant()).unwrap();
        assert_eq!(r.nom, "Poulet au citron avec purée et haricots verts");
        assert_eq!(r.portions_base, 2);
        assert_eq!(r.temps_cuisson_min, Some(20));
        let noms: Vec<&str> = r.ingredients.iter().map(|i| i.nom.as_str()).collect();
        assert_eq!(
            noms,
            [
                "Poitrines de poulet d'élevage canadien",
                "Demi-glace de légumes",
                "Épices citron",
                "Pommes de terre"
            ]
        );
        assert!(approx(r.ingredients[1].quantite, 30.0));
        assert_eq!(r.ingredients[1].unite.as_deref(), Some("ml"));
        let etapes: Vec<&str> = r.etapes.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(
            etapes,
            [
                "Faire la purée : Cuire les pommes de terre 10 à 12 min, jusqu'à ce qu'elles soient tendres.",
                "Cuire le poulet : Chauffer l'huile à feu moyen-vif. Cuire le poulet.",
            ]
        );
        assert_eq!(
            r.notes_personnelles.as_deref(),
            Some(
                "Un poulet juteux assaisonné au citron.
Il vous faudra : Casserole moyenne, Huile"
            )
        );
    }

    #[test]
    fn livre_paragraphes_et_intertitres() {
        let texte = "Velouté de maïs

au yogourt

Préparation 15 min
Cuisson 27 min
Portions 4

Ingrédients
2 c. à soupe (30 ml) de beurre
I oignon, haché

Préparation

Quinoa

Mettre le quinoa dans une casserole. Porter
à ébullition.

Baisser le feu. Laisser cuire pendant
15 minutes.";
        let r = importer_texte(texte, maintenant()).unwrap();
        assert_eq!(r.nom, "Velouté de maïs au yogourt");
        assert_eq!(
            (r.portions_base, r.temps_prep_min, r.temps_cuisson_min),
            (4, Some(15), Some(27))
        );
        assert_eq!(r.ingredients.len(), 2);
        assert!(approx(r.ingredients[1].quantite, 1.0));
        let etapes: Vec<&str> = r.etapes.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(
            etapes,
            [
                "Préparer : oignon (haché)",
                "Quinoa : Mettre le quinoa dans une casserole. Porter à ébullition.",
                "Baisser le feu. Laisser cuire pendant 15 minutes.",
            ]
        );
    }

    #[test]
    fn photo_de_livre_sans_sections() {
        let texte = "Pommes de terre au lard

1 500 g. de pommes de terre / 200 g. de lard fumé / 3 gros oi-
gnons / sel

Garnir la cocotte de lard ; recouvrir de
pommes de terre.

Fermer la cocotte et cuire 1 heure.

23";
        let r = importer_texte(texte, maintenant()).unwrap();
        let ingredients: Vec<(Option<f32>, Option<&str>, &str)> = r
            .ingredients
            .iter()
            .map(|i| (i.quantite, i.unite.as_deref(), i.nom.as_str()))
            .collect();
        assert_eq!(
            ingredients,
            [
                (Some(1500.0), Some("g"), "pommes de terre"),
                (Some(200.0), Some("g"), "lard fumé"),
                (Some(3.0), None, "gros oignons"),
                (None, None, "sel"),
            ]
        );
        assert_eq!(r.etapes.len(), 2);
        assert_eq!(
            r.etapes[0].description,
            "Garnir la cocotte de lard ; recouvrir de pommes de terre."
        );
    }

    #[test]
    fn recette_anglaise_avec_groupes() {
        let texte = "Fudgy Brownie
by Some Author

Ingredients

For the Batter:
1 3/4 cups (300g) chocolate chips
2x 2 eggs
Pinch of salt

Directions

Preheat the oven to 350F.

In a bowl, melt the chocolate and
butter. Set aside.";
        let r = importer_texte(texte, maintenant()).unwrap();
        assert_eq!(r.nom, "Fudgy Brownie");
        let noms: Vec<&str> = r.ingredients.iter().map(|i| i.nom.as_str()).collect();
        assert_eq!(noms, ["chocolate chips", "eggs", "Pinch of salt"]);
        assert!(approx(r.ingredients[1].quantite, 4.0));
        assert_eq!(r.etapes.len(), 2);
        assert_eq!(
            r.etapes[1].description,
            "In a bowl, melt the chocolate and butter. Set aside."
        );
        assert_eq!(r.notes_personnelles.as_deref(), Some("by Some Author"));
    }

    #[test]
    fn etapes_numerotees_remises_en_ordre() {
        let lignes: Vec<Option<String>> = [
            "2. CUIRE LE PORC",
            "Dorer.",
            "1. CUIRE LES PÂTES",
            "Bouillir.",
        ]
        .iter()
        .map(|l| Some((*l).to_owned()))
        .collect();
        let etapes = construire_etapes(&lignes);
        assert_eq!(etapes[0].description, "Cuire les pâtes : Bouillir.");
        assert_eq!(etapes[1].description, "Cuire le porc : Dorer.");
    }

    #[test]
    fn bruit_et_corrections() {
        assert!(ligne_parasite("Page 1 sur 2"));
        assert!(ligne_parasite("2026-11-18 23:06"));
        assert!(ligne_parasite("600 GF105387"));
        assert!(ligne_parasite("www.makegoodfood.ca"));
        assert!(ligne_parasite("59"));
        assert!(!ligne_parasite("2 Naans"));
        assert_eq!(corriger_ocr("Cuire IO min."), "Cuire 10 min.");
        assert_eq!(
            couper_nom("Épices (ail, sel, poivre noir, paprika, cumin), moulues"),
            "Épices"
        );
        assert_eq!(
            couper_nom("Parmigiano (contient présure)"),
            "Parmigiano (contient présure)"
        );
    }

    #[test]
    fn preparation_d_avance_detectee_a_l_import() {
        let texte = "Salade de chou
Ingrédients
1 chou, émincé
200 g de porc haché
Préparation
1. La veille, préparer la vinaigrette.
2. Cuire le porc. Mélanger le chou avec les carottes râpées.";
        let r = importer_texte(texte, maintenant()).unwrap();
        let d: Vec<(&str, bool, Option<u32>)> = r
            .etapes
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
                ("Préparer : chou (émincé)", true, Some(24)),
                ("La veille, préparer la vinaigrette.", true, None),
                ("Mélanger le chou avec les carottes râpées.", true, Some(24)),
                ("Cuire le porc.", false, None),
            ]
        );
    }

    #[test]
    fn recette_anglaise_sans_detection_d_avance() {
        // Mot français isolé dans une recette anglaise: la détection (en
        // français) ne s'applique pas; unités gardées en anglais.
        let texte = "Onion Soup
Ingredients
2 cups onions, émincés
1 tbsp butter
Directions
Melt the butter in a large pot over medium heat.

Add the onions and cook for 40 minutes, stirring often, until golden.";
        let r = importer(texte, maintenant()).unwrap();
        assert_eq!(r.langue.as_deref(), Some("en"));
        assert_eq!(r.texte_source, texte);
        assert!(r.recette.etapes.iter().all(|e| !e.preparable_avance));
        assert_eq!(r.recette.etapes.len(), 2);
        assert_eq!(r.recette.ingredients[0].unite.as_deref(), Some("cups"));
        assert_eq!(r.recette.ingredients[1].unite.as_deref(), Some("tbsp"));
    }

    #[test]
    fn recette_francaise_avec_langue_et_source_html() {
        let html = "<h1>Soupe à l'oignon</h1><h2>Ingrédients</h2><ul><li>4 oignons, émincés</li></ul>                    <h2>Préparation</h2><p>Faire fondre le beurre dans une grande casserole à feu moyen.</p>";
        let r = importer(html, maintenant()).unwrap();
        assert_eq!(r.langue.as_deref(), Some("fr"));
        assert!(!r.texte_source.contains('<'));
        assert!(r.recette.etapes[0].preparable_avance);
    }
}
