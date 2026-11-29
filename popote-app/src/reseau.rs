//! Accès HTTP sortants (import d'URL, météo). Requêtes bloquantes avec délai
//! court: les commandes Tauri `async` s'exécutent hors du fil de l'interface.

use std::io::Read;
use std::time::Duration;

use popote_core::PopotError;

use crate::commands::Resultat;

/// Agent identifié comme navigateur: certains sites refusent les clients
/// sans User-Agent reconnaissable.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Popote/0.1";
const DELAI: Duration = Duration::from_secs(20);
/// Une page de recette dépasse rarement 2 Mo; au-delà on coupe.
const TAILLE_MAX: u64 = 8 * 1024 * 1024;

/// Accepte une URL http(s), en ajoutant `https://` si le schéma manque.
pub fn valider_url(url: &str) -> Resultat<String> {
    let url = url.trim();
    let complete = if url.contains("://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    };
    let schema_ok = complete.starts_with("https://") || complete.starts_with("http://");
    let hote = complete
        .split("://")
        .nth(1)
        .and_then(|reste| reste.split(['/', '?', '#']).next())
        .unwrap_or("");
    if !schema_ok || hote.is_empty() || hote.contains(' ') {
        return Err(PopotError::Validation(format!(
            "adresse web invalide: «{url}»"
        )));
    }
    Ok(complete)
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(DELAI)
        .user_agent(USER_AGENT)
        .build()
}

fn erreur(url: &str, e: ureq::Error) -> PopotError {
    match e {
        ureq::Error::Status(code, _) => {
            PopotError::Reseau(format!("le site a répondu {code} pour {url}"))
        }
        ureq::Error::Transport(t) => {
            PopotError::Reseau(format!("impossible de joindre {url} ({t})"))
        }
    }
}

/// Corps de la réponse en texte (lu en UTF-8; octets invalides remplacés).
pub fn telecharger_texte(url: &str) -> Resultat<String> {
    let reponse = agent()
        .get(url)
        .set("Accept", "text/html,application/xhtml+xml,*/*;q=0.8")
        .set("Accept-Language", "fr-CA,fr;q=0.9,en;q=0.7")
        .call()
        .map_err(|e| erreur(url, e))?;
    let mut octets = Vec::new();
    reponse
        .into_reader()
        .take(TAILLE_MAX)
        .read_to_end(&mut octets)?;
    Ok(String::from_utf8_lossy(&octets).into_owned())
}

/// Réponse JSON d'une API; les paramètres sont encodés dans l'URL.
pub fn telecharger_json(url: &str, parametres: &[(&str, &str)]) -> Resultat<serde_json::Value> {
    let mut requete = agent().get(url);
    for (cle, valeur) in parametres {
        requete = requete.query(cle, valeur);
    }
    let reponse = requete.call().map_err(|e| erreur(url, e))?;
    let mut texte = String::new();
    reponse
        .into_reader()
        .take(TAILLE_MAX)
        .read_to_string(&mut texte)?;
    Ok(serde_json::from_str(&texte)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            valider_url(" exemple.test/a ").unwrap(),
            "https://exemple.test/a"
        );
        assert_eq!(
            valider_url("http://exemple.test").unwrap(),
            "http://exemple.test"
        );
        assert!(valider_url("ftp://exemple.test").is_err());
        assert!(valider_url("https://").is_err());
        assert!(valider_url("pas une url").is_err());
    }
}
