//! Import d'une recette depuis un fichier: PDF (numérique ou numérisé) ou
//! photo. Trois temps, pour qu'un livre de 100 pages reste maniable:
//!
//! 1. `popote_ouvrir_fichier`: reçoit les octets bruts (corps IPC binaire,
//!    sans JSON), les dépose dans un dossier temporaire et retourne un
//!    identifiant, le type et le nombre de pages;
//! 2. `popote_apercu_fichier`: image PNG d'une page, pour la prévisualisation;
//! 3. `popote_lire_pages`: texte des pages choisies — couche texte du PDF
//!    quand elle existe, sinon OCR Windows et reconstruction de l'ordre de
//!    lecture.
//!
//! L'utilisateur relit et corrige ce texte, puis `popote_import_texte`
//! l'analyse comme un texte collé.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use base64::Engine;
use popote_core::import::mise_en_page::texte_de_page;
use popote_core::import::pdf::{a_du_texte, texte_par_pages};
use popote_core::PopotError;
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request};
use uuid::Uuid;

use super::{parse_id, Resultat};
use crate::ocr;

/// Pages lues au maximum en une fois (l'OCR prend ~0,5 s par page).
pub const PAGES_MAX_PAR_LECTURE: u32 = 12;
/// Fichiers temporaires plus vieux que ce délai: supprimés à l'ouverture suivante.
const DUREE_DE_VIE: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GenreFichier {
    Pdf,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FichierImport {
    pub id: String,
    pub nom: String,
    pub genre: GenreFichier,
    pub nb_pages: u32,
    /// Pour un PDF: pages qui ont une couche texte (pas d'OCR nécessaire).
    pub pages_avec_texte: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LecturePages {
    pub texte: String,
    /// Pages lues par OCR (les autres l'ont été par leur couche texte).
    pub pages_ocr: Vec<u32>,
}

fn dossier() -> PathBuf {
    std::env::temp_dir().join("popote-import")
}

fn chemin(id: &Uuid, genre: GenreFichier) -> PathBuf {
    let extension = match genre {
        GenreFichier::Pdf => "pdf",
        GenreFichier::Image => "img",
    };
    dossier().join(format!("{id}.{extension}"))
}

/// Retrouve le fichier d'un identifiant (l'id est un UUID validé: pas de
/// chemin arbitraire possible).
fn retrouver(id: &str) -> Resultat<(PathBuf, GenreFichier)> {
    let id = parse_id(id)?;
    for genre in [GenreFichier::Pdf, GenreFichier::Image] {
        let c = chemin(&id, genre);
        if c.exists() {
            return Ok((c, genre));
        }
    }
    Err(PopotError::Introuvable {
        entite: "fichier d'import",
        id: id.to_string(),
    })
}

fn purger_anciens() {
    let Ok(entrees) = fs::read_dir(dossier()) else {
        return;
    };
    for entree in entrees.flatten() {
        let vieux = entree
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > DUREE_DE_VIE);
        if vieux {
            let _ = fs::remove_file(entree.path());
        }
    }
}

/// Décodage des `%XX` (nom de fichier encodé par `encodeURIComponent`).
pub(crate) fn decoder_pourcents(texte: &str) -> String {
    let octets = texte.as_bytes();
    let mut sortie = Vec::with_capacity(octets.len());
    let mut i = 0;
    while i < octets.len() {
        if octets[i] == b'%' && i + 2 < octets.len() {
            let hex = std::str::from_utf8(&octets[i + 1..i + 3]).unwrap_or("");
            if let Ok(o) = u8::from_str_radix(hex, 16) {
                sortie.push(o);
                i += 3;
                continue;
            }
        }
        sortie.push(octets[i]);
        i += 1;
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

fn texte_couche_pdf(c: &Path) -> Vec<String> {
    // Une couche texte illisible n'empêche pas l'OCR: on la traite comme absente.
    fs::read(c)
        .ok()
        .and_then(|octets| texte_par_pages(&octets).ok())
        .unwrap_or_default()
}

/// Enregistre le fichier reçu et en décrit le contenu.
pub fn ouvrir(octets: &[u8], nom: &str) -> Resultat<FichierImport> {
    if octets.is_empty() {
        return Err(PopotError::Validation("fichier vide".to_owned()));
    }
    purger_anciens();
    fs::create_dir_all(dossier())?;
    let id = Uuid::new_v4();
    let genre = if octets.starts_with(b"%PDF") {
        GenreFichier::Pdf
    } else {
        GenreFichier::Image
    };
    let c = chemin(&id, genre);
    fs::write(&c, octets)?;

    let (nb_pages, pages_avec_texte) = match genre {
        GenreFichier::Image => (1, Vec::new()),
        GenreFichier::Pdf => {
            let couche = texte_couche_pdf(&c);
            let avec_texte: Vec<u32> = (1u32..)
                .zip(&couche)
                .filter(|(_, t)| a_du_texte(t))
                .map(|(n, _)| n)
                .collect();
            // Le nombre de pages vient de Windows quand c'est possible (PDF
            // que l'extracteur texte ne sait pas lire).
            let n = ocr::nb_pages_pdf(&c).unwrap_or(couche.len() as u32);
            if n == 0 {
                return Err(PopotError::Validation("PDF sans page".to_owned()));
            }
            (n, avec_texte)
        }
    };
    Ok(FichierImport {
        id: id.to_string(),
        nom: nom.to_owned(),
        genre,
        nb_pages,
        pages_avec_texte,
    })
}

/// Texte des pages `debut..=fin` (numérotées à partir de 1).
pub fn lire(id: &str, debut: u32, fin: u32) -> Resultat<LecturePages> {
    let (c, genre) = retrouver(id)?;
    if genre == GenreFichier::Image {
        let page = ocr::ocr_image(&c)?;
        return Ok(LecturePages {
            texte: texte_de_page(&page),
            pages_ocr: vec![1],
        });
    }
    let debut = debut.max(1);
    let fin = fin.max(debut);
    if fin - debut + 1 > PAGES_MAX_PAR_LECTURE {
        return Err(PopotError::Validation(format!(
            "au plus {PAGES_MAX_PAR_LECTURE} pages à la fois"
        )));
    }
    let couche = texte_couche_pdf(&c);
    let mut textes = Vec::new();
    let mut pages_ocr = Vec::new();
    for numero in debut..=fin {
        let texte = match couche.get(numero as usize - 1).filter(|t| a_du_texte(t)) {
            Some(t) => t.clone(),
            None => {
                pages_ocr.push(numero);
                texte_de_page(&ocr::ocr_page_pdf(&c, numero)?)
            }
        };
        if !texte.trim().is_empty() {
            textes.push(texte);
        }
    }
    Ok(LecturePages {
        texte: textes.join("\n\n"),
        pages_ocr,
    })
}

/// Aperçu PNG d'une page, en URL `data:` (autorisée par la CSP).
pub fn apercu(id: &str, page: u32) -> Resultat<String> {
    let (c, genre) = retrouver(id)?;
    let png = match genre {
        GenreFichier::Pdf => ocr::apercu_page_pdf(&c, page.max(1))?,
        GenreFichier::Image => ocr::apercu_image(&c)?,
    };
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

/// Corps binaire: les octets du fichier; en-tête `x-popote-nom`: son nom
/// encodé (`encodeURIComponent`).
#[tauri::command(async)]
pub fn popote_ouvrir_fichier(request: Request<'_>) -> Resultat<FichierImport> {
    let InvokeBody::Raw(octets) = request.body() else {
        return Err(PopotError::Validation(
            "le fichier doit être envoyé en binaire".to_owned(),
        ));
    };
    let nom = request
        .headers()
        .get("x-popote-nom")
        .and_then(|v| v.to_str().ok())
        .map(decoder_pourcents)
        .unwrap_or_else(|| "fichier".to_owned());
    ouvrir(octets, &nom)
}

#[tauri::command(async)]
pub fn popote_apercu_fichier(id: String, page: u32) -> Resultat<String> {
    apercu(&id, page)
}

#[tauri::command(async)]
pub fn popote_lire_pages(id: String, debut: u32, fin: u32) -> Resultat<LecturePages> {
    lire(&id, debut, fin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pourcents() {
        assert_eq!(
            decoder_pourcents("Po%C3%AAl%C3%A9e%20de%20b%C5%93uf.pdf"),
            "Poêlée de bœuf.pdf"
        );
        assert_eq!(decoder_pourcents("100%"), "100%");
        assert_eq!(decoder_pourcents("a%2"), "a%2");
    }

    #[test]
    fn identifiant_invalide_ou_inconnu() {
        assert!(lire("../../etc/passwd", 1, 1).is_err());
        assert!(matches!(
            lire(&Uuid::new_v4().to_string(), 1, 1),
            Err(PopotError::Introuvable { .. })
        ));
    }

    #[test]
    fn fichier_vide_refuse() {
        assert!(ouvrir(&[], "vide.pdf").is_err());
    }

    /// Vérification sur les fichiers du dossier `pdf/` à la racine du dépôt:
    /// `cargo test -p popote-app -- --ignored fichiers_reels --nocapture`.
    #[test]
    #[ignore = "fichiers locaux et OCR Windows"]
    fn fichiers_reels() {
        let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pdf");
        let filtre = std::env::var("POPOTE_FILTRE").unwrap_or_default();
        let mut chemins: Vec<PathBuf> = fs::read_dir(&racine)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().contains(&filtre))
            .collect();
        chemins.sort();
        for c in chemins {
            let octets = fs::read(&c).unwrap();
            let nom = c.file_name().unwrap().to_string_lossy().into_owned();
            let debut = std::time::Instant::now();
            let info = match ouvrir(&octets, &nom) {
                Ok(i) => i,
                Err(e) => {
                    println!("ÉCHEC ouverture {nom}: {e}");
                    continue;
                }
            };
            let (debut_p, fin_p) = std::env::var("POPOTE_PAGES")
                .ok()
                .and_then(|p| {
                    p.split_once('-')
                        .map(|(a, b)| (a.parse().unwrap_or(1), b.parse().unwrap_or(1)))
                })
                .unwrap_or((1, info.nb_pages.min(2)));
            match lire(&info.id, debut_p, fin_p.min(info.nb_pages)) {
                Ok(l) => {
                    let recette =
                        popote_core::import::texte::importer_texte(&l.texte, chrono::Utc::now());
                    match recette {
                        Ok(r) => println!(
                            "{nom} | {} p. | ocr {:?} | {:.1}s | « {} » {} port. {:?}/{:?} min | {} ingr. | {} étapes",
                            info.nb_pages,
                            l.pages_ocr,
                            debut.elapsed().as_secs_f32(),
                            r.nom,
                            r.portions_base,
                            r.temps_prep_min,
                            r.temps_cuisson_min,
                            r.ingredients.len(),
                            r.etapes.len()
                        ),
                        Err(e) => println!("{nom}: analyse impossible: {e}"),
                    }
                    if std::env::var("POPOTE_RECETTE").is_ok() {
                        if let Ok(r) =
                            popote_core::import::texte::importer_texte(&l.texte, chrono::Utc::now())
                        {
                            for i in &r.ingredients {
                                println!(
                                    "  • {:?} {:?} {}{}",
                                    i.quantite,
                                    i.unite,
                                    i.nom,
                                    if i.est_principal { " [principal]" } else { "" }
                                );
                            }
                            for e in &r.etapes {
                                println!("  {}. {}", e.ordre + 1, e.description);
                            }
                            println!(
                                "  NOTES: {}",
                                r.notes_personnelles
                                    .unwrap_or_default()
                                    .replace('\n', " ⏎ ")
                            );
                        }
                    }
                    if std::env::var("POPOTE_DETAIL").is_ok() {
                        println!("----- texte -----\n{}\n-----------------", l.texte);
                    }
                }
                Err(e) => println!("ÉCHEC lecture {nom}: {e}"),
            }
        }
    }
}
