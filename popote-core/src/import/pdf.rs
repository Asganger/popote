//! Texte d'un PDF numérique, page par page (couche texte, sans OCR).
//!
//! Beaucoup de fiches de recettes sont des PDF « imprimés » depuis un site:
//! leur texte s'extrait tel quel, plus fidèlement qu'un OCR. Mais l'ordre du
//! flux PDF n'est pas l'ordre de lecture (sur une fiche à étapes en grille, les
//! titres des étapes sortent tous ensemble, puis leurs textes): on récupère donc la
//! position de chaque caractère, on reforme des lignes, et la page passe par
//! la même reconstruction géométrique que l'OCR ([`mise_en_page`]).
//!
//! Les PDF numérisés (images seules) n'ont pas de couche texte:
//! [`a_du_texte`] permet à l'appelant de basculer sur l'OCR page par page.

use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};

use crate::import::mise_en_page::{texte_de_page, LigneOcr, PageOcr};
use crate::{PopotError, Result};

/// Lettres minimales pour considérer qu'une page a une vraie couche texte
/// (un PDF scanné porte parfois quelques mots: nom de fichier, tampon).
pub const LETTRES_MIN: usize = 40;

/// Texte de chaque page dans l'ordre de lecture. Les PDF mal formés font
/// parfois paniquer l'extracteur: l'erreur est alors rendue proprement.
pub fn texte_par_pages(octets: &[u8]) -> Result<Vec<String>> {
    let resultat = std::panic::catch_unwind(|| -> std::result::Result<Vec<PageOcr>, String> {
        let doc = Document::load_mem(octets).map_err(|e| e.to_string())?;
        let mut collecteur = Collecteur::default();
        for numero in doc.get_pages().keys() {
            collecteur.debut_page();
            // Une page illisible (police exotique) reste vide sans bloquer les autres.
            let _ = pdf_extract::output_doc_page(&doc, &mut collecteur, *numero);
            collecteur.fin_page();
        }
        Ok(collecteur.pages)
    });
    match resultat {
        Ok(Ok(pages)) => Ok(pages.iter().map(texte_de_page).collect()),
        Ok(Err(e)) => Err(PopotError::Validation(format!("PDF illisible: {e}"))),
        Err(_) => Err(PopotError::Validation(
            "PDF illisible (structure non prise en charge)".to_owned(),
        )),
    }
}

/// Vrai si la page porte assez de texte pour se passer d'OCR.
pub fn a_du_texte(page: &str) -> bool {
    page.chars().filter(|c| c.is_alphabetic()).count() >= LETTRES_MIN
}

/// Fragment de ligne en cours de construction (coordonnées en points,
/// origine en haut à gauche).
struct Fragment {
    texte: String,
    x: f64,
    ligne_de_base: f64,
    fin: f64,
    taille: f64,
}

impl Fragment {
    fn en_ligne(&self) -> Option<LigneOcr> {
        let texte = self.texte.trim();
        (!texte.is_empty()).then(|| {
            LigneOcr::new(
                texte,
                self.x as f32,
                (self.ligne_de_base - self.taille * 0.8) as f32,
                (self.fin - self.x) as f32,
                self.taille as f32,
            )
        })
    }
}

/// Reçoit les caractères positionnés de `pdf-extract` et forme des lignes.
#[derive(Default)]
struct Collecteur {
    pages: Vec<PageOcr>,
    largeur: f64,
    hauteur: f64,
    lignes: Vec<LigneOcr>,
    courant: Option<Fragment>,
}

impl Collecteur {
    fn debut_page(&mut self) {
        self.lignes.clear();
        self.courant = None;
        self.largeur = 0.0;
        self.hauteur = 0.0;
    }

    fn clore_fragment(&mut self) {
        if let Some(f) = self.courant.take() {
            self.lignes.extend(f.en_ligne());
        }
    }

    fn fin_page(&mut self) {
        self.clore_fragment();
        self.pages.push(PageOcr {
            largeur: self.largeur as f32,
            hauteur: self.hauteur as f32,
            lignes: std::mem::take(&mut self.lignes),
        });
    }
}

impl OutputDev for Collecteur {
    fn begin_page(
        &mut self,
        _page: u32,
        media_box: &MediaBox,
        _art_box: Option<(f64, f64, f64, f64)>,
    ) -> std::result::Result<(), OutputError> {
        self.largeur = media_box.urx - media_box.llx;
        self.hauteur = media_box.ury - media_box.lly;
        Ok(())
    }

    fn end_page(&mut self) -> std::result::Result<(), OutputError> {
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        largeur: f64,
        _espacement: f64,
        taille_police: f64,
        caractere: &str,
    ) -> std::result::Result<(), OutputError> {
        // Taille effective: côté du carré de même aire que le vecteur transformé.
        let vx = taille_police * trm.m11 + taille_police * trm.m21;
        let vy = taille_police * trm.m12 + taille_police * trm.m22;
        let taille = (vx * vy).abs().sqrt().max(1.0);
        let x = trm.m31;
        let base = self.hauteur - trm.m32;
        let fin = x + largeur * taille;

        let meme_ligne = self.courant.as_ref().is_some_and(|f| {
            (f.ligne_de_base - base).abs() < f.taille.min(taille) * 0.4
                && x > f.x - taille * 0.2
                && x - f.fin < taille * 1.2
        });
        if !meme_ligne {
            self.clore_fragment();
            self.courant = Some(Fragment {
                texte: String::new(),
                x,
                ligne_de_base: base,
                fin: x,
                taille,
            });
        }
        if let Some(f) = self.courant.as_mut() {
            if !f.texte.is_empty() && x - f.fin > taille * 0.12 && !f.texte.ends_with(' ') {
                f.texte.push(' ');
            }
            f.texte.push_str(caractere);
            f.fin = f.fin.max(fin);
            f.taille = f.taille.max(taille);
        }
        Ok(())
    }

    fn begin_word(&mut self) -> std::result::Result<(), OutputError> {
        Ok(())
    }

    fn end_word(&mut self) -> std::result::Result<(), OutputError> {
        Ok(())
    }

    fn end_line(&mut self) -> std::result::Result<(), OutputError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn octets_invalides() {
        assert!(texte_par_pages(b"pas un pdf").is_err());
    }

    #[test]
    fn seuil_de_texte() {
        assert!(!a_du_texte("Page 1"));
        assert!(a_du_texte(&"abcde ".repeat(10)));
    }
}
