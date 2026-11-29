//! Import en lot des recettes PDF d'un dossier dans la base de Popote.
//!
//! ```text
//! cargo run -p popote-app --release --example popote-import -- [dossier] [--base DOSSIER] [--essai]
//! ```
//!
//! - `dossier`: dossier des PDF (défaut: `pdf`);
//! - `--base`: dossier de données à utiliser (défaut: celui de l'application,
//!   `%APPDATA%\Popote`, avec migration de l'ancien dossier comme au
//!   lancement de l'app);
//! - `--essai`: analyse et classe sans rien enregistrer.
//!
//! Même chaîne que l'import de fichier de l'application: couche texte du PDF,
//! sinon OCR Windows, puis `importer_texte`. Catégories et tags proposés par
//! `import::classement` (les tags absents sont créés). Une recette dont le nom
//! existe déjà (nom exact) n'est pas réimportée. Un PDF de plus de
//! `PAGES_MAX_RECETTE` pages est un livre: ignoré, à découper à la main.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use chrono::Utc;
use popote_app::commands::fichiers::{lire, ouvrir, PAGES_MAX_PAR_LECTURE};
use popote_app::state::AppState;
use popote_core::import::classement::classer;
use popote_core::import::texte::importer_texte;
use popote_core::models::{FiltreRecette, Recette};
use popote_core::{PopotError, Result};
use uuid::Uuid;

/// Au-delà, le PDF est un livre de recettes et non une fiche.
const PAGES_MAX_RECETTE: u32 = 20;

struct Options {
    dossier: PathBuf,
    base: Option<PathBuf>,
    essai: bool,
}

fn options() -> std::result::Result<Options, String> {
    let mut o = Options {
        dossier: PathBuf::from("pdf"),
        base: None,
        essai: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--essai" => o.essai = true,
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
    },
    Ignoree(String),
}

struct Importeur {
    state: AppState,
    essai: bool,
    noms: HashSet<String>,
    categories: HashMap<String, Uuid>,
    tags: HashMap<&'static str, Uuid>,
}

impl Importeur {
    fn nouveau(state: AppState, essai: bool) -> Result<Self> {
        let noms = state
            .storage
            .list_recettes(&FiltreRecette::default())?
            .into_iter()
            .map(|r| r.nom.trim().to_owned())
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
            noms,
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
        if self.noms.contains(&recette.nom) {
            return Ok(Issue::Ignoree(format!(
                "déjà présente: « {} »",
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
        if !self.essai {
            self.state.storage.save_recette(&recette)?;
        }
        self.noms.insert(recette.nom.clone());
        Ok(Issue::Importee {
            nom: recette.nom,
            categories: classement.categories,
            tags: classement.tags,
            pages_ocr,
        })
    }
}

fn main() -> ExitCode {
    let o = match options() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            eprintln!("usage: popote-import [dossier] [--base DOSSIER] [--essai]");
            return ExitCode::from(2);
        }
    };
    let state = match &o.base {
        Some(base) => AppState::initialiser(base),
        None => popote_app::donnees::ouvrir_etat(),
    };
    let mut importeur = match state.and_then(|s| Importeur::nouveau(s, o.essai)) {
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
        "Import de {} vers {}{}",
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
            }) => {
                eprintln!("ok");
                importees.push(format!(
                    "{nom}  [{}]{}{}",
                    categories.join(", "),
                    tags.iter().map(|t| format!(" #{t}")).collect::<String>(),
                    if pages_ocr > 0 {
                        format!("  (OCR: {pages_ocr} p.)")
                    } else {
                        String::new()
                    }
                ));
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

    println!("\n=== Importées ({}) ===", importees.len());
    for l in &importees {
        println!("  {l}");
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
