//! Import d'une recette depuis la page HTML d'un site.
//!
//! Le téléchargement est fait par l'appelant (popote-app): ce module ne fait
//! que de l'analyse, sans réseau.
//!
//! 1. La plupart des sites de recettes publient leurs données structurées en
//!    JSON-LD (`<script type="application/ld+json">`, type schema.org
//!    `Recipe`, éventuellement dans un `@graph` ou un tableau). On les
//!    convertit en texte structuré (titre, métadonnées, sections
//!    « Ingrédients » et « Préparation »), relu ensuite par
//!    [`importer_texte`]: un seul parseur d'ingrédients pour toutes les
//!    sources.
//! 2. Sans JSON-LD exploitable, la page entière passe par [`importer_texte`]
//!    (conversion HTML → texte puis repérage des sections).
//!
//! L'adresse de la page est ajoutée aux notes personnelles (« Source : … »).

use chrono::{DateTime, Utc};
use scraper::{Html, Selector};
use serde_json::Value;

use crate::import::texte::{importer, RecetteImportee};
use crate::Result;

/// Analyse une page HTML et retourne une recette non sauvegardée, avec sa
/// langue et le texte analysé.
pub fn importer_html(html: &str, url: &str, maintenant: DateTime<Utc>) -> Result<RecetteImportee> {
    let texte = recette_json_ld(html)
        .map(|r| texte_depuis_json_ld(&r))
        .unwrap_or_else(|| html.to_owned());
    let mut import = importer(&texte, maintenant)?;
    let recette = &mut import.recette;
    let source = format!("Source : {url}");
    recette.notes_personnelles = Some(match recette.notes_personnelles.take() {
        Some(notes) => format!("{notes}\n\n{source}"),
        None => source,
    });
    Ok(import)
}

/// Premier objet schema.org `Recipe` trouvé dans les blocs JSON-LD de la page.
pub fn recette_json_ld(html: &str) -> Option<Value> {
    let document = Html::parse_document(html);
    let selecteur = Selector::parse(r#"script[type="application/ld+json"]"#).ok()?;
    document.select(&selecteur).find_map(|script| {
        let brut: String = script.text().collect();
        let valeur: Value = serde_json::from_str(brut.trim()).ok()?;
        chercher_recette(&valeur).cloned()
    })
}

fn est_recette(objet: &Value) -> bool {
    match objet.get("@type") {
        Some(Value::String(t)) => t == "Recipe",
        Some(Value::Array(types)) => types.iter().any(|t| t == "Recipe"),
        _ => false,
    }
}

fn chercher_recette(valeur: &Value) -> Option<&Value> {
    match valeur {
        Value::Array(elements) => elements.iter().find_map(chercher_recette),
        Value::Object(objet) => {
            if est_recette(valeur) {
                return Some(valeur);
            }
            objet.get("@graph").and_then(chercher_recette)
        }
        _ => None,
    }
}

/// Convertit un objet `Recipe` en texte lisible par [`importer_texte`].
pub fn texte_depuis_json_ld(recette: &Value) -> String {
    let mut lignes: Vec<String> = Vec::new();
    lignes.push(texte_simple(recette.get("name")).unwrap_or_else(|| "Recette importée".to_owned()));

    let mut meta: Vec<String> = Vec::new();
    if let Some(p) = recette.get("recipeYield").and_then(portions) {
        meta.push(format!("{p} portions"));
    }
    let prep = recette.get("prepTime").and_then(duree_iso_minutes);
    let cuisson = recette.get("cookTime").and_then(duree_iso_minutes);
    match (prep, cuisson) {
        (None, None) => {
            // Seul le temps total est connu: compté comme préparation.
            if let Some(total) = recette.get("totalTime").and_then(duree_iso_minutes) {
                meta.push(format!("Préparation : {total} min"));
            }
        }
        _ => {
            if let Some(p) = prep {
                meta.push(format!("Préparation : {p} min"));
            }
            if let Some(c) = cuisson {
                meta.push(format!("Cuisson : {c} min"));
            }
        }
    }
    if !meta.is_empty() {
        lignes.push(meta.join(" · "));
    }
    if let Some(description) = texte_simple(recette.get("description")) {
        lignes.push(description);
    }

    lignes.push(String::new());
    lignes.push("Ingrédients".to_owned());
    for ingredient in chaines(recette.get("recipeIngredient")) {
        lignes.push(format!("- {ingredient}"));
    }

    lignes.push(String::new());
    lignes.push("Préparation".to_owned());
    let mut etapes = Vec::new();
    if let Some(instructions) = recette.get("recipeInstructions") {
        collecter_etapes(instructions, &mut etapes);
    }
    for (i, etape) in etapes.iter().enumerate() {
        lignes.push(format!("{}. {etape}", i + 1));
    }
    lignes.join("\n")
}

/// Texte d'une valeur JSON-LD: entités HTML décodées, balises retirées,
/// espaces normalisés sur une seule ligne.
fn nettoyer(brut: &str) -> String {
    let fragment = Html::parse_fragment(brut);
    let texte: String = fragment.root_element().text().collect();
    texte.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn texte_simple(valeur: Option<&Value>) -> Option<String> {
    let texte = match valeur? {
        Value::String(s) => nettoyer(s),
        Value::Array(a) => return a.iter().find_map(|v| texte_simple(Some(v))),
        _ => return None,
    };
    (!texte.is_empty()).then_some(texte)
}

fn chaines(valeur: Option<&Value>) -> Vec<String> {
    match valeur {
        Some(Value::Array(a)) => a.iter().filter_map(|v| texte_simple(Some(v))).collect(),
        Some(v) => texte_simple(Some(v)).into_iter().collect(),
        None => Vec::new(),
    }
}

/// Étapes depuis `recipeInstructions`: chaîne (une étape par ligne), liste de
/// chaînes, `HowToStep { text }` ou `HowToSection { itemListElement }`.
fn collecter_etapes(valeur: &Value, etapes: &mut Vec<String>) {
    match valeur {
        Value::String(s) => {
            // Une chaîne unique peut contenir toutes les étapes (lignes ou <br>).
            let avec_sauts = s
                .replace("<br>", "\n")
                .replace("<br/>", "\n")
                .replace("<br />", "\n");
            etapes.extend(avec_sauts.lines().map(nettoyer).filter(|l| !l.is_empty()));
        }
        Value::Array(a) => a.iter().for_each(|v| collecter_etapes(v, etapes)),
        Value::Object(o) => {
            if let Some(elements) = o.get("itemListElement") {
                collecter_etapes(elements, etapes);
            } else if let Some(texte) =
                texte_simple(o.get("text")).or_else(|| texte_simple(o.get("name")))
            {
                etapes.push(texte);
            }
        }
        _ => {}
    }
}

/// `recipeYield`: nombre, « 4 portions », « 4-6 », ou tableau de ces formes.
fn portions(valeur: &Value) -> Option<u32> {
    match valeur {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => {
            let chiffres: String = s
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(char::is_ascii_digit)
                .collect();
            chiffres.parse().ok()
        }
        Value::Array(a) => a.iter().find_map(portions),
        _ => None,
    }
    .filter(|p| *p > 0)
}

/// Durée ISO 8601 (`PT1H30M`, `P0DT0H20M`, `PT45M`) en minutes, arrondie.
pub fn duree_iso_minutes(valeur: &Value) -> Option<u32> {
    let texte = valeur.as_str()?.trim().to_ascii_uppercase();
    let reste = texte.strip_prefix('P')?;
    let mut minutes = 0f64;
    let mut nombre = String::new();
    let mut dans_heure = false;
    let mut trouve = false;
    for c in reste.chars() {
        match c {
            'T' => dans_heure = true,
            '0'..='9' | '.' | ',' => nombre.push(if c == ',' { '.' } else { c }),
            unite => {
                let n: f64 = nombre.parse().ok()?;
                nombre.clear();
                minutes += match (unite, dans_heure) {
                    ('D', false) => n * 24.0 * 60.0,
                    ('W', false) => n * 7.0 * 24.0 * 60.0,
                    ('H', true) => n * 60.0,
                    ('M', true) => n,
                    ('S', true) => n / 60.0,
                    _ => return None,
                };
                trouve = true;
            }
        }
    }
    let minutes = minutes.round();
    (trouve && minutes > 0.0 && minutes < f64::from(u32::MAX)).then_some(minutes as u32)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PAGE: &str = r#"<html><head>
        <script type="application/ld+json">{"@context":"https://schema.org","@type":"WebSite","name":"Site"}</script>
        <script type="application/ld+json">
        {"@context":"https://schema.org","@graph":[
          {"@type":"WebPage","name":"Page"},
          {"@type":["Recipe","NewsArticle"],
           "name":"Soupe à l&#39;oignon",
           "description":"Une soupe <b>réconfortante</b>.",
           "recipeYield":["4","4 portions"],
           "prepTime":"PT20M","cookTime":"PT1H10M",
           "recipeIngredient":["4 oignons, émincés","2 c. à soupe de beurre","1 l de bouillon de bœuf"],
           "recipeInstructions":[
             {"@type":"HowToSection","name":"Soupe","itemListElement":[
               {"@type":"HowToStep","text":"Faire fondre le beurre."},
               {"@type":"HowToStep","text":"Cuire les oignons\n 40 minutes."}]},
             "Ajouter le bouillon et mijoter."]}
        ]}</script></head><body><h1>Autre chose</h1></body></html>"#;

    fn maintenant() -> DateTime<Utc> {
        "2026-11-28T12:00:00Z".parse().unwrap()
    }

    #[test]
    fn json_ld_dans_un_graph() {
        let r = importer_html(PAGE, "https://exemple.test/soupe", maintenant())
            .unwrap()
            .recette;
        assert_eq!(r.nom, "Soupe à l'oignon");
        assert_eq!(r.portions_base, 4);
        assert_eq!(r.temps_prep_min, Some(20));
        assert_eq!(r.temps_cuisson_min, Some(70));
        let noms: Vec<&str> = r.ingredients.iter().map(|i| i.nom.as_str()).collect();
        assert_eq!(noms.len(), 3);
        assert_eq!(r.ingredients[0].quantite, Some(4.0));
        let etapes: Vec<&str> = r.etapes.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(
            etapes,
            [
                "Préparer : oignons (émincés)",
                "Faire fondre le beurre.",
                "Cuire les oignons 40 minutes.",
                "Ajouter le bouillon et mijoter."
            ]
        );
        let notes = r.notes_personnelles.unwrap();
        assert!(notes.contains("Une soupe réconfortante."), "{notes}");
        assert!(
            notes.ends_with("Source : https://exemple.test/soupe"),
            "{notes}"
        );
    }

    #[test]
    fn instructions_en_chaine_unique_et_rendement_numerique() {
        let r = json!({
            "@type": "Recipe",
            "name": "Crêpes",
            "recipeYield": 6,
            "totalTime": "PT25M",
            "recipeIngredient": "2 tasses de farine",
            "recipeInstructions": "Mélanger.<br>Cuire à la poêle."
        });
        let texte = texte_depuis_json_ld(&r);
        let recette = crate::import::texte::importer_texte(&texte, maintenant()).unwrap();
        assert_eq!(recette.portions_base, 6);
        assert_eq!(recette.temps_prep_min, Some(25));
        assert_eq!(recette.ingredients.len(), 1);
        assert_eq!(recette.etapes.len(), 2);
    }

    #[test]
    fn sans_json_ld_la_page_est_lue_comme_texte() {
        let page = "<html><body><h1>Salade</h1><h2>Ingrédients</h2><ul><li>1 laitue</li></ul>\
                    <h2>Préparation</h2><ol><li>Laver la laitue.</li></ol></body></html>";
        let r = importer_html(page, "https://exemple.test/salade", maintenant())
            .unwrap()
            .recette;
        assert_eq!(r.nom, "Salade");
        assert_eq!(r.ingredients.len(), 1);
        assert_eq!(r.etapes.len(), 1);
    }

    #[test]
    fn durees_iso() {
        let d = |s: &str| duree_iso_minutes(&json!(s));
        assert_eq!(d("PT45M"), Some(45));
        assert_eq!(d("PT1H30M"), Some(90));
        assert_eq!(d("P0DT0H20M"), Some(20));
        assert_eq!(d("PT90S"), Some(2));
        assert_eq!(d("P1D"), Some(1440));
        assert_eq!(d("PT0M"), None);
        assert_eq!(d("20 minutes"), None);
        assert_eq!(d("P"), None);
    }
}
