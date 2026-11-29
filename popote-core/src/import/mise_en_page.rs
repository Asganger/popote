//! Reconstruction de l'ordre de lecture d'une page OCRisée.
//!
//! Un moteur OCR renvoie des lignes avec leur position, regroupées par
//! région détectée, pas dans l'ordre de lecture: sur une fiche recette en
//! colonnes, l'étape 4 peut sortir avant l'étape 2, et sur une page web
//! imprimée les numéros « 5. » sortent à part de leur texte.
//!
//! Ce module, pur et testable sans OCR:
//! 1. retire le pied de page (bas de page: dates d'impression, numéros, URL);
//! 2. recolle sur leur ligne les marqueurs isolés (« 5. », « • ») et les
//!    valeurs d'étiquettes de métadonnées (« Cuisson » … « 27 min »);
//! 3. découpe récursivement la page selon les bandes vides (XY-cut): bandes
//!    horizontales de haut en bas, sinon colonnes de gauche à droite;
//! 4. dans chaque bloc, regroupe les fragments d'une même rangée.
//!
//! Les blocs sont séparés par une ligne vide, ce qui sert ensuite de
//! frontière de paragraphe à l'analyse de la recette.

use crate::texte::normaliser;

/// Ligne reconnue par l'OCR, coordonnées en pixels (origine en haut à gauche).
#[derive(Debug, Clone, PartialEq)]
pub struct LigneOcr {
    pub texte: String,
    pub x: f32,
    pub y: f32,
    pub largeur: f32,
    pub hauteur: f32,
}

impl LigneOcr {
    pub fn new(texte: &str, x: f32, y: f32, largeur: f32, hauteur: f32) -> Self {
        Self {
            texte: texte.to_owned(),
            x,
            y,
            largeur,
            hauteur,
        }
    }

    fn droite(&self) -> f32 {
        self.x + self.largeur
    }

    fn bas(&self) -> f32 {
        self.y + self.hauteur
    }

    fn centre_y(&self) -> f32 {
        self.y + self.hauteur / 2.0
    }
}

/// Page OCRisée: dimensions de l'image et lignes reconnues.
#[derive(Debug, Clone, PartialEq)]
pub struct PageOcr {
    pub largeur: f32,
    pub hauteur: f32,
    pub lignes: Vec<LigneOcr>,
}

/// Part basse de la page considérée comme pied de page.
const PIED_DE_PAGE: f32 = 0.93;

/// Étiquettes dont la valeur est souvent alignée dans une autre colonne.
const ETIQUETTES_META: &[&str] = &[
    "preparation",
    "temps de preparation",
    "cuisson",
    "temps de cuisson",
    "temps total",
    "portions",
    "rendement",
    "prep time",
    "cook time",
    "total time",
    "servings",
    "serves",
    "yield",
];

/// Texte de plusieurs pages dans l'ordre de lecture, blocs séparés par une
/// ligne vide.
pub fn texte_des_pages(pages: &[PageOcr]) -> String {
    pages
        .iter()
        .map(texte_de_page)
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn texte_de_page(page: &PageOcr) -> String {
    let mut lignes: Vec<LigneOcr> = page
        .lignes
        .iter()
        .filter(|l| !l.texte.trim().is_empty())
        .filter(|l| page.hauteur <= 0.0 || l.centre_y() < page.hauteur * PIED_DE_PAGE)
        .cloned()
        .collect();
    if lignes.is_empty() {
        return String::new();
    }
    recoller(&mut lignes, est_marqueur, |_, _| true);
    recoller(&mut lignes, est_etiquette_meta, |_, droite| {
        est_valeur_meta(&droite.texte)
    });

    let hauteur_type = hauteur_mediane(&lignes);
    let (etapes, reste) = zones_d_etapes(lignes, hauteur_type);
    let mut blocs: Vec<Vec<LigneOcr>> = Vec::new();
    decouper(reste, hauteur_type, &mut blocs);
    // Chaque zone garde ses paragraphes (une étape par paragraphe).
    for zone in etapes {
        decouper(zone, hauteur_type, &mut blocs);
    }
    blocs
        .iter()
        .map(|b| rangees(b, hauteur_type).join("\n"))
        .filter(|b| !b.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Numéro d'un titre d'étape en capitales: « 2. FAIRE LA SAUCE » → 2.
fn numero_de_titre(texte: &str) -> Option<u32> {
    let t = texte.trim();
    let chiffres: String = t.chars().take_while(char::is_ascii_digit).collect();
    let reste = t[chiffres.len()..].strip_prefix(['.', ')'])?;
    (!chiffres.is_empty() && chiffres.len() <= 2 && est_titre(reste))
        .then(|| chiffres.parse().ok())?
}

/// En-têtes de section reconnus comme ancres de colonne (texte normalisé).
const ENTETES_SECTION: &[&str] = &[
    "ingredients",
    "ingredient",
    "preparation",
    "instructions",
    "directions",
    "method",
    "methode",
    "etapes",
    "notes",
];

fn est_entete_section(texte: &str) -> bool {
    ENTETES_SECTION.contains(&normaliser(texte.trim().trim_end_matches(':')).as_str())
}

/// Ancres de zones, dans l'ordre de sortie:
/// - fiches à étapes titrées en grille: titres « N. TITRE », dans
///   l'ordre des numéros;
/// - sinon, mises en page où des en-têtes de section se partagent une
///   rangée (« Ingrédients » | « Préparation » au-dessus de deux colonnes):
///   les en-têtes, colonne par colonne de gauche à droite.
fn ancres(lignes: &[LigneOcr], hauteur_type: f32) -> Vec<LigneOcr> {
    let mut titres: Vec<(u32, LigneOcr)> = lignes
        .iter()
        .filter_map(|l| numero_de_titre(&l.texte).map(|n| (n, l.clone())))
        .collect();
    if titres.len() >= 2 {
        titres.sort_by_key(|(n, _)| *n);
        return titres.into_iter().map(|(_, l)| l).collect();
    }
    let entetes: Vec<&LigneOcr> = lignes
        .iter()
        .filter(|l| est_entete_section(&l.texte))
        .collect();
    let cote_a_cote = entetes.iter().any(|a| {
        entetes.iter().any(|b| {
            (a.centre_y() - b.centre_y()).abs() < hauteur_type
                && (a.x - b.x).abs() > hauteur_type * 4.0
        })
    });
    if !cote_a_cote {
        return Vec::new();
    }
    let mut entetes: Vec<LigneOcr> = entetes.into_iter().cloned().collect();
    entetes.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    // Regroupe par colonne (abscisses proches), colonnes de gauche à droite.
    let mut colonnes: Vec<Vec<LigneOcr>> = Vec::new();
    for e in entetes {
        match colonnes.last_mut() {
            Some(c) if (c[0].x - e.x).abs() < hauteur_type * 2.0 => c.push(e),
            _ => colonnes.push(vec![e]),
        }
    }
    colonnes
        .into_iter()
        .flat_map(|mut c| {
            c.sort_by(|a, b| a.y.total_cmp(&b.y));
            c
        })
        .collect()
}

/// Chaque ancre délimite une zone — sa colonne, de sa hauteur jusqu'à
/// l'ancre suivante de la même colonne. Les lignes d'une zone sortent
/// ensemble, dans l'ordre des ancres, après le reste de la page.
/// Sans au moins deux ancres, rien n'est fait.
fn zones_d_etapes(lignes: Vec<LigneOcr>, hauteur_type: f32) -> (Vec<Vec<LigneOcr>>, Vec<LigneOcr>) {
    let titres = ancres(&lignes, hauteur_type);
    if titres.len() < 2 {
        return (Vec::new(), lignes);
    }
    let tolerance = hauteur_type;
    // Débuts de colonnes: abscisses distinctes des ancres.
    let mut colonnes: Vec<f32> = titres.iter().map(|t| t.x).collect();
    colonnes.sort_by(f32::total_cmp);
    colonnes.dedup_by(|a, b| (*a - *b).abs() < tolerance * 2.0);

    let zone_de = |l: &LigneOcr| -> Option<usize> {
        titres.iter().position(|t| {
            let debut = t.x - tolerance;
            let fin = colonnes
                .iter()
                .copied()
                .find(|&c| c > t.x + tolerance * 2.0)
                .map_or(f32::INFINITY, |c| c - tolerance);
            let bas = titres
                .iter()
                .filter(|autre| {
                    (autre.x - t.x).abs() < tolerance * 2.0 && autre.y > t.y + tolerance
                })
                .map(|autre| autre.y - tolerance * 0.5)
                .fold(f32::INFINITY, f32::min);
            l.x >= debut && l.x < fin && l.y >= t.y - tolerance * 0.5 && l.y < bas
        })
    };

    let mut zones: Vec<Vec<LigneOcr>> = vec![Vec::new(); titres.len()];
    let mut reste = Vec::new();
    for l in lignes {
        match zone_de(&l) {
            Some(i) => zones[i].push(l),
            None => reste.push(l),
        }
    }
    (zones.into_iter().filter(|z| !z.is_empty()).collect(), reste)
}

fn hauteur_mediane(lignes: &[LigneOcr]) -> f32 {
    let mut h: Vec<f32> = lignes.iter().map(|l| l.hauteur.max(1.0)).collect();
    h.sort_by(f32::total_cmp);
    h[h.len() / 2]
}

/// « 5. », « 12) », « • », « - »: début de ligne détaché par l'OCR.
fn est_marqueur(ligne: &LigneOcr) -> bool {
    let t = ligne.texte.trim();
    let chiffres = t.chars().take_while(char::is_ascii_digit).count();
    (chiffres > 0 && chiffres <= 2 && matches!(&t[chiffres..], "." | ")"))
        || matches!(t, "•" | "-" | "–" | "*" | "·")
}

fn est_etiquette_meta(ligne: &LigneOcr) -> bool {
    let t = normaliser(ligne.texte.trim().trim_end_matches(':'));
    ETIQUETTES_META.contains(&t.as_str())
}

/// Valeur courte d'une métadonnée: « 27 min », « 4 », « 1 h 30 ».
fn est_valeur_meta(texte: &str) -> bool {
    texte.split_whitespace().count() <= 4 && texte.chars().any(|c| c.is_ascii_digit())
}

/// Colle à chaque ligne `gauche` (selon `selection`) la ligne la plus proche
/// à sa droite sur la même rangée, si `accepte` et si rien ne s'intercale.
fn recoller(
    lignes: &mut Vec<LigneOcr>,
    selection: fn(&LigneOcr) -> bool,
    accepte: fn(&LigneOcr, &LigneOcr) -> bool,
) {
    let mut i = 0;
    while i < lignes.len() {
        if !selection(&lignes[i]) {
            i += 1;
            continue;
        }
        let gauche = lignes[i].clone();
        let tolerance = gauche.hauteur.max(1.0) * 0.6;
        let voisine = lignes
            .iter()
            .enumerate()
            .filter(|(j, l)| {
                *j != i
                    && l.x >= gauche.droite() - tolerance
                    && (l.centre_y() - gauche.centre_y()).abs() < tolerance
            })
            .min_by(|(_, a), (_, b)| a.x.total_cmp(&b.x))
            .map(|(j, _)| j);
        let Some(j) = voisine else {
            i += 1;
            continue;
        };
        let droite = lignes[j].clone();
        // Une ligne qui chevauche l'intervalle horizontal (autre colonne) bloque.
        let bloquee = lignes.iter().enumerate().any(|(k, l)| {
            k != i
                && k != j
                && l.x < droite.x
                && l.droite() > gauche.droite()
                && l.bas() > gauche.y.min(droite.y)
                && l.y < gauche.bas().max(droite.bas())
        });
        if bloquee || !accepte(&gauche, &droite) {
            i += 1;
            continue;
        }
        let fusion = LigneOcr {
            texte: format!("{} {}", gauche.texte.trim(), droite.texte.trim()),
            x: gauche.x,
            y: gauche.y.min(droite.y),
            largeur: droite.droite() - gauche.x,
            hauteur: gauche.bas().max(droite.bas()) - gauche.y.min(droite.y),
        };
        lignes[i] = fusion;
        lignes.remove(j);
        if j < i {
            i -= 1;
        }
    }
}

/// XY-cut récursif. Coupe d'abord aux bandes horizontales vides (lecture de
/// haut en bas), sinon aux bandes verticales (colonnes de gauche à droite).
fn decouper(lignes: Vec<LigneOcr>, hauteur_type: f32, blocs: &mut Vec<Vec<LigneOcr>>) {
    if lignes.len() <= 1 {
        if !lignes.is_empty() {
            blocs.push(lignes);
        }
        return;
    }
    // Bandes horizontales d'abord (lecture de haut en bas), sinon colonnes.
    // Les étapes en grille ont déjà été extraites par `zones_d_etapes`.
    let (horiz, _) = couper(&lignes, true, hauteur_type * 0.9);
    let parts = if horiz.len() > 1 {
        horiz
    } else {
        let (vert, _) = couper(&lignes, false, hauteur_type * 1.5);
        if vert.len() <= 1 {
            blocs.push(lignes);
            return;
        }
        vert
    };
    for p in parts {
        decouper(p, hauteur_type, blocs);
    }
}

/// Sépare les lignes aux intervalles vides d'au moins `ecart_min` le long
/// d'un axe (`horizontal`: bandes horizontales, donc axe y). Retourne les
/// groupes et la plus large bande vide trouvée.
fn couper(lignes: &[LigneOcr], horizontal: bool, ecart_min: f32) -> (Vec<Vec<LigneOcr>>, f32) {
    let intervalle = |l: &LigneOcr| {
        if horizontal {
            (l.y, l.bas())
        } else if est_titre(&l.texte) {
            // Un titre en capitales peut déborder sur la gouttière voisine
            // (« 2. FAIRE LA SAUCE BANG BANG ET LA SALADE DE CHOU »): seule
            // sa moitié gauche compte pour trouver les colonnes.
            (l.x, l.x + l.largeur * 0.5)
        } else {
            (l.x, l.droite())
        }
    };
    let mut triees: Vec<LigneOcr> = lignes.to_vec();
    triees.sort_by(|a, b| intervalle(a).0.total_cmp(&intervalle(b).0));
    let mut groupes: Vec<Vec<LigneOcr>> = Vec::new();
    let mut fin_courante = f32::NEG_INFINITY;
    let mut plus_large = 0.0f32;
    for ligne in triees {
        let (debut, fin) = intervalle(&ligne);
        match groupes.last_mut() {
            Some(groupe) if debut - fin_courante < ecart_min => {
                groupe.push(ligne);
                fin_courante = fin_courante.max(fin);
            }
            _ => {
                if !groupes.is_empty() {
                    plus_large = plus_large.max(debut - fin_courante);
                }
                groupes.push(vec![ligne]);
                fin_courante = fin;
            }
        }
    }
    (groupes, plus_large)
}

/// Titre en capitales (au moins 8 lettres, 80 % en majuscules).
fn est_titre(texte: &str) -> bool {
    let lettres: Vec<char> = texte.chars().filter(|c| c.is_alphabetic()).collect();
    lettres.len() >= 8
        && lettres.iter().filter(|c| c.is_uppercase()).count() * 5 >= lettres.len() * 4
}

/// Lignes d'un bloc, fragments d'une même rangée réunis de gauche à droite.
fn rangees(bloc: &[LigneOcr], hauteur_type: f32) -> Vec<String> {
    let mut triees: Vec<&LigneOcr> = bloc.iter().collect();
    triees.sort_by(|a, b| a.centre_y().total_cmp(&b.centre_y()));
    let mut rangs: Vec<Vec<&LigneOcr>> = Vec::new();
    for ligne in triees {
        match rangs.last_mut() {
            Some(rang)
                if (ligne.centre_y() - rang[0].centre_y()).abs()
                    < hauteur_type.min(ligne.hauteur) * 0.5 =>
            {
                rang.push(ligne);
            }
            _ => rangs.push(vec![ligne]),
        }
    }
    rangs
        .into_iter()
        .map(|mut rang| {
            rang.sort_by(|a, b| a.x.total_cmp(&b.x));
            rang.iter()
                .map(|l| l.texte.trim())
                .filter(|t| !est_bruit(t))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// Fragment parasite: pictogramme reconnu comme « [2 », « Û », « C] ».
fn est_bruit(texte: &str) -> bool {
    let visibles = texte.chars().filter(|c| !c.is_whitespace()).count();
    let lettres = texte.chars().filter(|c| c.is_alphabetic()).count();
    let chiffres = texte.chars().filter(char::is_ascii_digit).count();
    visibles <= 2 && chiffres == 0 && !matches!(texte, "•" | "-" | "–" | "*" | "·") && lettres < 2
        || (visibles <= 2 && lettres == 0 && chiffres > 0 && texte.contains(['[', ']']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(texte: &str, x: f32, y: f32, largeur: f32) -> LigneOcr {
        LigneOcr::new(texte, x, y, largeur, 18.0)
    }

    /// Verso d'une fiche à étapes en grille: colonne latérale, puis trois colonnes
    /// d'étapes; l'étape 4 est sous l'étape 1.
    #[test]
    fn colonnes_goodfood() {
        let page = PageOcr {
            largeur: 2000.0,
            hauteur: 1545.0,
            lignes: vec![
                l("IL VOUS FAUDRA", 149.0, 375.0, 150.0),
                l("• Casserole moyenne", 150.0, 404.0, 180.0),
                l("Lavez nos", 222.0, 843.0, 90.0),
                l("1. CUIRE LES PÂTES", 401.0, 346.0, 200.0),
                l(
                    "Porter une casserole moyenne d'eau salée à ébullition.",
                    422.0,
                    382.0,
                    440.0,
                ),
                l("4. DRESSER LES PLATS", 401.0, 945.0, 200.0),
                l("[2", 400.0, 980.0, 15.0),
                l("Répartir les pâtes entre les bols.", 422.0, 980.0, 300.0),
                l("2. CUIRE LE PORC", 895.0, 346.0, 200.0),
                l(
                    "Dans une grande poêle, chauffer un filet d'huile à feu moyen-",
                    916.0,
                    411.0,
                    440.0,
                ),
                l("vif.", 916.0, 433.0, 30.0),
                l("3. FINIR LA SAUCE", 1389.0, 346.0, 200.0),
                l("Û", 1388.0, 534.0, 10.0),
                l("À la poêle, ajouter la crème.", 1409.0, 378.0, 300.0),
                l("2026-11-18 22:45", 1739.0, 1461.0, 150.0),
                l("Page 2 sur 2", 1789.0, 1482.0, 100.0),
            ],
        };
        let texte = texte_de_page(&page);
        let pos = |motif: &str| {
            texte
                .find(motif)
                .unwrap_or_else(|| panic!("« {motif} » absent de:\n{texte}"))
        };
        assert!(pos("IL VOUS FAUDRA") < pos("1. CUIRE"));
        assert!(pos("1. CUIRE") < pos("2. CUIRE"));
        assert!(pos("2. CUIRE") < pos("3. FINIR"));
        assert!(pos("3. FINIR") < pos("4. DRESSER"));
        assert!(pos("Lavez nos") < pos("4. DRESSER"));
        assert!(texte.contains("feu moyen-\nvif."));
        assert!(texte.contains("\nRépartir les pâtes"), "{texte}");
        assert!(!texte.contains("[2") && !texte.contains('Û'));
        assert!(!texte.contains("Page 2 sur 2") && !texte.contains("2026-11-18"));
    }

    /// Page web imprimée: numéros d'étapes détachés de leur texte.
    #[test]
    fn marqueurs_recolles() {
        let page = PageOcr {
            largeur: 2000.0,
            hauteur: 2600.0,
            lignes: vec![
                l("5.", 208.0, 211.0, 20.0),
                l("Après 3 heures, ouvrir le couvercle.", 261.0, 209.0, 600.0),
                l("6.", 207.0, 333.0, 20.0),
                l("Badigeonner encore.", 263.0, 333.0, 300.0),
            ],
        };
        assert_eq!(
            texte_de_page(&page),
            "5. Après 3 heures, ouvrir le couvercle.\n\n6. Badigeonner encore."
        );
    }

    /// Recueil: tableau « Préparation / Cuisson » avec valeurs alignées à droite.
    #[test]
    fn etiquettes_et_valeurs() {
        let page = PageOcr {
            largeur: 2000.0,
            hauteur: 1294.0,
            lignes: vec![
                l("Velouté de maïs", 1118.0, 57.0, 300.0),
                l("au yogourt", 1119.0, 134.0, 200.0),
                l("Préparation", 1119.0, 236.0, 110.0),
                l("Cuisson", 1118.0, 265.0, 80.0),
                l("Congélation", 1118.0, 323.0, 110.0),
                l("15 min", 1723.0, 237.0, 60.0),
                l("27 min", 1723.0, 266.0, 60.0),
                l("Oui", 1723.0, 323.0, 40.0),
                l("Ingrédients", 1142.0, 403.0, 120.0),
                l("2 c. à soupe (30 ml) de beurre", 1140.0, 469.0, 300.0),
                l("Préparation", 1553.0, 403.0, 110.0),
                l(
                    "Dans une casserole, faire fondre le beurre.",
                    1552.0,
                    468.0,
                    400.0,
                ),
                l("Bouchées et entrées", 1119.0, 1242.0, 200.0),
                l("59", 1925.0, 1243.0, 20.0),
            ],
        };
        let texte = texte_de_page(&page);
        assert!(
            texte.contains("Préparation 15 min\nCuisson 27 min"),
            "{texte}"
        );
        assert!(texte.find("Velouté").unwrap() < texte.find("Ingrédients").unwrap());
        assert!(
            texte.find("2 c. à soupe").unwrap() < texte.find("Dans une casserole").unwrap(),
            "{texte}"
        );
        assert!(!texte.contains("Bouchées et entrées") && !texte.contains("59"));
    }

    #[test]
    fn page_vide() {
        let page = PageOcr {
            largeur: 100.0,
            hauteur: 100.0,
            lignes: vec![],
        };
        assert_eq!(texte_des_pages(&[page]), "");
    }
}
