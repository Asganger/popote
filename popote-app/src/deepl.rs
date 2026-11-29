//! Traduction vers le français avec l'API DeepL (texte d'une recette
//! importée dans une autre langue).
//!
//! La clé vient des préférences du profil actif. Les clés de l'offre
//! gratuite se terminent par `:fx` et utilisent `api-free.deepl.com`; une
//! clé payante utilise `api.deepl.com` (sinon DeepL la refuse).
//! La mise en forme (sauts de ligne) est conservée: le parseur d'import en
//! a besoin pour repérer sections, ingrédients et étapes.

use std::io::Read;

use popote_core::PopotError;
use serde_json::Value;

use crate::commands::Resultat;
use crate::reseau::agent;

pub const URL_GRATUITE: &str = "https://api-free.deepl.com/v2/translate";
pub const URL_PAYANTE: &str = "https://api.deepl.com/v2/translate";
/// DeepL limite une requête à 128 Kio.
const TAILLE_MAX: usize = 120 * 1024;

pub fn url_api(cle: &str) -> &'static str {
    if cle.trim().ends_with(":fx") {
        URL_GRATUITE
    } else {
        URL_PAYANTE
    }
}

/// Texte traduit d'une réponse `/v2/translate`.
pub fn traduction_depuis_reponse(reponse: &Value) -> Option<String> {
    let traductions = reponse.get("translations")?.as_array()?;
    let textes: Vec<&str> = traductions
        .iter()
        .filter_map(|t| t.get("text")?.as_str())
        .collect();
    (!textes.is_empty()).then(|| textes.join("\n"))
}

fn erreur(e: ureq::Error) -> PopotError {
    match e {
        ureq::Error::Status(403, _) => {
            PopotError::Reseau("clé DeepL refusée: vérifiez-la dans les préférences".to_owned())
        }
        ureq::Error::Status(456, _) => PopotError::Reseau("quota DeepL du mois atteint".to_owned()),
        ureq::Error::Status(413, _) => {
            PopotError::Validation("texte trop long pour DeepL".to_owned())
        }
        ureq::Error::Status(429, _) => {
            PopotError::Reseau("DeepL est surchargé, réessayez dans un instant".to_owned())
        }
        ureq::Error::Status(code, _) => PopotError::Reseau(format!("DeepL a répondu {code}")),
        ureq::Error::Transport(t) => {
            PopotError::Reseau(format!("impossible de joindre DeepL ({t})"))
        }
    }
}

/// Traduit `texte` en français.
pub fn traduire(cle: &str, texte: &str) -> Resultat<String> {
    let cle = cle.trim();
    if texte.trim().is_empty() {
        return Err(PopotError::Validation("aucun texte à traduire".to_owned()));
    }
    if texte.len() > TAILLE_MAX {
        return Err(PopotError::Validation(
            "texte trop long pour DeepL (120 Kio au plus)".to_owned(),
        ));
    }
    let reponse = agent()
        .post(url_api(cle))
        .set("Authorization", &format!("DeepL-Auth-Key {cle}"))
        .send_form(&[
            ("text", texte),
            ("target_lang", "FR"),
            ("preserve_formatting", "1"),
        ])
        .map_err(erreur)?;
    let mut corps = String::new();
    reponse
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut corps)?;
    let json: Value = serde_json::from_str(&corps)?;
    traduction_depuis_reponse(&json)
        .ok_or_else(|| PopotError::Reseau("réponse DeepL inattendue".to_owned()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn point_d_acces_selon_la_cle() {
        assert_eq!(url_api("abc-123:fx"), URL_GRATUITE);
        assert_eq!(url_api("abc-123"), URL_PAYANTE);
    }

    #[test]
    fn lecture_de_la_reponse() {
        let r = json!({"translations": [{"detected_source_language": "EN", "text": "Brownie fondant\nIngrédients"}]});
        assert_eq!(
            traduction_depuis_reponse(&r).as_deref(),
            Some("Brownie fondant\nIngrédients")
        );
        assert_eq!(
            traduction_depuis_reponse(&json!({"message": "Wrong endpoint"})),
            None
        );
        assert_eq!(
            traduction_depuis_reponse(&json!({"translations": []})),
            None
        );
    }

    #[test]
    fn texte_vide_refuse() {
        assert!(matches!(
            traduire("cle:fx", "  "),
            Err(PopotError::Validation(_))
        ));
    }
}
