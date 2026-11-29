//! Import en lot des recettes PDF d'un dossier dans la base de Popote.
//!
//! ```text
//! cargo run -p popote-app --release --example popote-import -- [dossier] [--base DOSSIER] [--essai] [--backfill-photos]
//! ```
//!
//! - `dossier`: dossier des PDF (défaut: `pdf`);
//! - `--base`: dossier de données à utiliser (défaut: celui de l'application,
//!   `%APPDATA%\Popote`, avec migration de l'ancien dossier comme au
//!   lancement de l'app);
//! - `--essai`: analyse et classe sans rien enregistrer;
//! - `--backfill-photos`: n'importe rien; pour chaque PDF dont la recette
//!   (même nom) est déjà en base sans photo, extrait et enregistre la photo.
//!
//! Même chaîne que l'import de fichier de l'application: couche texte du PDF,
//! sinon OCR Windows, puis `importer_texte`. Catégories et tags proposés par
//! `import::classement` (les tags absents sont créés). Une recette dont le nom
//! existe déjà (nom exact) n'est pas réimportée. Un PDF de plus de
//! `PAGES_MAX_RECETTE` pages est un recueil: ignoré, à découper à la main.
//!
//! Photo: la plus grande image de la première page
//! (`popote_core::import::photo`), enregistrée en `photos/<uuid>.jpg` dans le
//! dossier de données. Un JPEG embarqué est copié tel quel; une image brute
//! (fréquente dans les fiches recettes) est encodée en JPEG par Windows, réduite à
//! `PHOTO_COTE_MAX` pixels. Pas d'image assez grande: pas de photo.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use chrono::Utc;
use popote_app::commands::fichiers::{lire, ouvrir, PAGES_MAX_PAR_LECTURE};
use popote_app::commands::recettes::enregistrer_photo;
use popote_app::state::AppState;
use popote_core::import::classement::classer;
use popote_core::import::photo::{plus_grande_image, ImagePdf};
use popote_core::import::texte::importer_texte;
use popote_core::models::{FiltreRecette, Recette};
use popote_core::{PopotError, Result};
use uuid::Uuid;

/// Au-delà, le PDF est un recueil de recettes et non une fiche.
const PAGES_MAX_RECETTE: u32 = 20;
/// Plus grand côté d'une photo réencodée (les JPEG embarqués restent tels quels).
const PHOTO_COTE_MAX: u32 = 1600;

struct Options {
    dossier: PathBuf,
    base: Option<PathBuf>,
    essai: bool,
    rattrapage: bool,
}

fn options() -> std::result::Result<Options, String> {
    let mut o = Options {
        dossier: PathBuf::from("pdf"),
        base: None,
        essai: false,
        rattrapage: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--essai" => o.essai = true,
            "--backfill-photos" => o.rattrapage = true,
            "--base" => o.base = Some(args.next().ok_or("--base attend un dossier")?.into()),
            _ if a.starts_with("--") => return Err(format!("option inconnue: {a}")),
            _ => o.dossier = a.into(),
        }
    }
    Ok(o)
}

/// Titre lu qui est en fait un bandeau de site web (inscription, profil…).
fn nom_parasite(nom: &str) -> bool {
    let n = popote_core::texte::normaliser(nom);
    [
        "marmiton",
        "decouvrez",
        "inscrivez",
        "abonnez",
        "connectez",
        "newsletter",
    ]
    .iter()
    .any(|m| n.contains(m))
}

/// « Poulet rôti et ses pommes de terre - Recette de … .pdf » → « Poulet rôti
/// et ses pommes de terre ».
fn titre_du_fichier(chemin: &Path) -> Option<String> {
    let tige = chemin.file_stem()?.to_string_lossy();
    let titre = tige.split(" - ").next()?.replace('_', " ");
    let titre = titre.trim();
    (!titre.is_empty()).then(|| titre.to_owned())
}

/// Photo de la recette d'après le PDF: octets JPEG, ou `None` sans image
/// exploitable.
fn photo_du_pdf(pdf: &[u8]) -> Result<Option<Vec<u8>>> {
    Ok(match plus_grande_image(pdf) {
        Some(ImagePdf::Jpeg(octets)) => Some(octets),
        Some(ImagePdf::Rvb {
            largeur,
            hauteur,
            pixels,
        }) => Some(popote_app::ocr::jpeg_depuis_rvb(
            largeur,
            hauteur,
            &pixels,
            PHOTO_COTE_MAX,
        )?),
        None => None,
    })
}

/// Texte de toutes les pages, par tranches de lecture.
fn texte_du_pdf(id: &str, nb_pages: u32) -> Result<(String, usize)> {
    let mut textes = Vec::new();
    let mut pages_ocr = 0;
    let mut debut = 1;
    while debut <= nb_pages {
        let fin = (debut + PAGES_MAX_PAR_LECTURE - 1).min(nb_pages);
        let l = lire(id, debut, fin)?;
        pages_ocr += l.pages_ocr.len();
        if !l.texte.trim().is_empty() {
            textes.push(l.texte);
        }
        debut = fin + 1;
    }
    Ok((textes.join("\n\n"), pages_ocr))
}

enum Issue {
    Importee {
        nom: String,
        categories: Vec<&'static str>,
        tags: Vec<&'static str>,
        pages_ocr: usize,
        photo: bool,
    },
    PhotoAjoutee(String),
    Ignoree(String),
}

struct Importeur {
    state: AppState,
    essai: bool,
    rattrapage: bool,
    /// Recettes en base par nom exact: id et présence d'une photo.
    recettes: HashMap<String, (Uuid, bool)>,
    categories: HashMap<String, Uuid>,
    tags: HashMap<&'static str, Uuid>,
}

impl Importeur {
    fn nouveau(state: AppState, essai: bool, rattrapage: bool) -> Result<Self> {
        let recettes = state
            .storage
            .list_recettes(&FiltreRecette::default())?
            .into_iter()
            .map(|r| (r.nom.trim().to_owned(), (r.id, r.photo_path.is_some())))
            .collect();
        let categories = state
            .storage
            .list_categories()?
            .into_iter()
            .map(|c| (c.nom, c.id))
            .collect();
        Ok(Self {
            state,
            essai,
            rattrapage,
            recettes,
            categories,
            tags: HashMap::new(),
        })
    }

    /// Id du tag (créé s'il manque; rien n'est créé en mode essai).
    fn tag(&mut self, nom: &'static str) -> Result<Uuid> {
        if let Some(id) = self.tags.get(nom) {
            return Ok(*id);
        }
        let id = if self.essai {
            Uuid::nil()
        } else {
            self.state.storage.save_tag(nom)?
        };
        self.tags.insert(nom, id);
        Ok(id)
    }

    fn importer(&mut self, chemin: &Path) -> Result<Issue> {
        let nom_fichier = chemin.file_name().unwrap_or_default().to_string_lossy();
        let est_pdf = chemin
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !est_pdf {
            return Ok(Issue::Ignoree("pas un PDF".to_owned()));
        }
        let octets = fs::read(chemin)?;
        let info = ouvrir(&octets, &nom_fichier)?;
        if info.nb_pages > PAGES_MAX_RECETTE {
            return Ok(Issue::Ignoree(format!(
                "livre, à découper manuellement ({} pages)",
                info.nb_pages
            )));
        }
        let (texte, pages_ocr) = texte_du_pdf(&info.id, info.nb_pages)?;
        let mut recette: Recette = importer_texte(&texte, Utc::now())?;
        recette.nom = recette.nom.trim().to_owned();
        if nom_parasite(&recette.nom) {
            // Page web imprimée: le titre lu est un bandeau du site; le nom
            // du fichier (« Titre - Recette de … ») est plus fiable.
            if let Some(titre) = titre_du_fichier(chemin) {
                recette.nom = titre;
            }
        }
        if recette.nom.is_empty() {
            return Err(PopotError::Validation(
                "nom de recette introuvable".to_owned(),
            ));
        }
        if recette.ingredients.is_empty() && recette.etapes.is_empty() {
            return Err(PopotError::Validation(
                "aucun ingrédient ni étape reconnu".to_owned(),
            ));
        }
        if let Some(&(id, a_photo)) = self.recettes.get(&recette.nom) {
            if !self.rattrapage {
                return Ok(Issue::Ignoree(format!(
                    "déjà présente: « {} »",
                    recette.nom
                )));
            }
            if a_photo {
                return Ok(Issue::Ignoree(format!(
                    "a déjà une photo: « {} »",
                    recette.nom
                )));
            }
            let Some(photo) = photo_du_pdf(&octets)? else {
                return Ok(Issue::Ignoree(format!(
                    "aucune photo dans le PDF: « {} »",
                    recette.nom
                )));
            };
            if !self.essai {
                enregistrer_photo(&self.state, id, Some(&photo), "jpg")?;
            }
            self.recettes.insert(recette.nom.clone(), (id, true));
            return Ok(Issue::PhotoAjoutee(recette.nom));
        }
        if self.rattrapage {
            return Ok(Issue::Ignoree(format!(
                "absente de la base (--backfill-photos n'importe pas): « {} »",
                recette.nom
            )));
        }

        let classement = classer(&recette);
        for c in &classement.categories {
            if let Some(id) = self.categories.get(*c) {
                recette.categories.push(*id);
            }
        }
        for t in &classement.tags {
            let id = self.tag(t)?;
            recette.tags.push(id);
        }
        let photo = photo_du_pdf(&octets)?;
        let mut id = Uuid::nil();
        if !self.essai {
            id = self.state.storage.save_recette(&recette)?;
            if let Some(photo) = &photo {
                enregistrer_photo(&self.state, id, Some(photo), "jpg")?;
            }
        }
        self.recettes
            .insert(recette.nom.clone(), (id, photo.is_some()));
        Ok(Issue::Importee {
            nom: recette.nom,
            categories: classement.categories,
            tags: classement.tags,
            pages_ocr,
            photo: photo.is_some(),
        })
    }
}

fn main() -> ExitCode {
    let o = match options() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            eprintln!(
                "usage: popote-import [dossier] [--base DOSSIER] [--essai] [--backfill-photos]"
            );
            return ExitCode::from(2);
        }
    };
    let state = match &o.base {
        Some(base) => AppState::initialiser(base),
        None => popote_app::donnees::ouvrir_etat(),
    };
    let mut importeur = match state.and_then(|s| Importeur::nouveau(s, o.essai, o.rattrapage)) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("Base de données inaccessible: {e}");
            return ExitCode::FAILURE;
        }
    };
    let base = o
        .base
        .clone()
        .or_else(|| popote_app::donnees::dossier_donnees().ok())
        .unwrap_or_default();
    println!(
        "{} de {} vers {}{}",
        if o.rattrapage {
            "Photos manquantes"
        } else {
            "Import"
        },
        o.dossier.display(),
        base.display(),
        if o.essai {
            " (essai: rien n'est enregistré)"
        } else {
            ""
        }
    );

    let mut chemins: Vec<PathBuf> = match fs::read_dir(&o.dossier) {
        Ok(entrees) => entrees
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect(),
        Err(e) => {
            eprintln!("Dossier illisible {}: {e}", o.dossier.display());
            return ExitCode::FAILURE;
        }
    };
    chemins.sort();

    let (mut importees, mut ignorees, mut echecs) = (Vec::new(), Vec::new(), Vec::new());
    let mut photos = Vec::new();
    for (i, chemin) in chemins.iter().enumerate() {
        let fichier = chemin
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        eprint!("[{}/{}] {fichier}… ", i + 1, chemins.len());
        match importeur.importer(chemin) {
            Ok(Issue::Importee {
                nom,
                categories,
                tags,
                pages_ocr,
                photo,
            }) => {
                eprintln!("ok");
                importees.push(format!(
                    "{nom}  [{}]{}{}{}",
                    categories.join(", "),
                    tags.iter().map(|t| format!(" #{t}")).collect::<String>(),
                    if photo { "  (photo)" } else { "  (sans photo)" },
                    if pages_ocr > 0 {
                        format!("  (OCR: {pages_ocr} p.)")
                    } else {
                        String::new()
                    }
                ));
            }
            Ok(Issue::PhotoAjoutee(nom)) => {
                eprintln!("photo");
                photos.push(nom);
            }
            Ok(Issue::Ignoree(raison)) => {
                eprintln!("ignoré");
                ignorees.push(format!("{fichier}: {raison}"));
            }
            Err(e) => {
                eprintln!("échec");
                echecs.push(format!("{fichier}: {e}"));
            }
        }
    }

    if o.rattrapage {
        println!("\n=== Photos ajoutées ({}) ===", photos.len());
        for l in &photos {
            println!("  {l}");
        }
    } else {
        println!("\n=== Importées ({}) ===", importees.len());
        for l in &importees {
            println!("  {l}");
        }
    }
    println!("\n=== Ignorées ({}) ===", ignorees.len());
    for l in &ignorees {
        println!("  {l}");
    }
    println!("\n=== Échecs ({}) ===", echecs.len());
    for l in &echecs {
        println!("  {l}");
    }
    if echecs.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
