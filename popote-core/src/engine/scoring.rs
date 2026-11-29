//! Moteur de scoring: choisit les meilleures recettes candidates pour un slot.
//!
//! ```text
//! score_final = score_base (1.0)
//!             + bonus_jour + bonus_meteo + bonus_chevauchement + bonus_fraicheur
//!             + bonus_frigo + bonus_frais
//!             - malus_repetition - malus_ingredient - malus_rejet - malus_veto
//! score_tirage = score_final × (1 + bruit)      // bruit ∈ [-a, +a], voir plus bas
//! ```
//!
//! # Interprétations retenues
//!
//! - **Historique**: un événement `Accepte` vaut « recette cuisinée à cette
//!   date »; un événement `Refuse` alimente le malus de rejet.
//! - **Répétition**: malus maximal si la recette a été acceptée il y a 3 jours
//!   ou moins, puis décroissance exponentielle (demi-vie 4 jours) au-delà.
//! - **Rejet**: malus maximal au moment du refus le plus récent, demi-vie
//!   7 jours. Toutes les raisons de rejet pèsent pareil.
//! - **Fraîcheur**: calculée depuis `created_at` (demi-vie 14 jours), pas
//!   depuis le champ stocké `score_fraicheur`, qui peut être périmé.
//! - **Jour**: lundi/mardi favorisent les recettes rapides (≤ 30 min au
//!   total, ou difficulté « facile » si les temps sont inconnus); vendredi
//!   favorise les recettes élaborées (≥ 60 min, ou « difficile »).
//! - **Météo**: sous 5 °C → tags `chaud`, `mijoté`, `soupe`, `comfort`;
//!   au-dessus de 25 °C → tags `froid`, `léger`, `salade`, `frais`; pluie
//!   prévue → tags `comfort`, `mijoté` (cumulable avec le froid).
//! - **Chevauchement**: nombre d'ingrédients secondaires (ni principaux, ni
//!   universels) partagés avec les recettes déjà planifiées ×
//!   `poids_chevauchement`, plafonné à 1.5. Un poids de 0 annule le bonus.
//! - **Ingrédient récent**: malus fixe si un ingrédient principal de la
//!   candidate est principal dans une recette acceptée il y a 5 jours ou
//!   moins, ou dans une recette déjà planifiée.
//! - **Veto**: malus de 10 (la recette passe derrière toutes les autres sans
//!   disparaître) si un terme de veto apparaît comme suite de mots dans un
//!   de ses ingrédients (« ail » ne bloque pas « volaille »).
//! - **Fréquence min**: une recette acceptée il y a moins de N jours est
//!   exclue. **Fréquence max**: les recettes « en retard » (jamais acceptées
//!   ou acceptées il y a N jours ou plus) sont tirées en priorité; s'il n'y
//!   en a aucune, tous les candidats restent.
//! - **Frais** (option `ProfilPrefs::minimiser_frais`): +0.3 par aliment frais
//!   ([`crate::engine::frais`]) partagé avec les recettes déjà planifiées,
//!   plafonné à 0.9.
//! - **Bruit** (variété sans historique): tant que moins de 20 repas ont été
//!   planifiés (acceptés) dans les 30 derniers jours, le total est multiplié
//!   par `1 + U(-0.15, +0.15)`; l'amplitude décroît linéairement de 0.15 à 0
//!   entre 20 et 50 repas, et vaut 0 au-delà. Tirage uniforme dérivé d'une
//!   graine et de l'id de la recette: le tirage de l'app passe une graine
//!   aléatoire, les tests une graine fixe (ou aucune: pas de bruit).
//! - Les recettes déjà planifiées sont exclues des candidats.
//! - Les ingrédients sont comparés par [`cle_ingredient`] (minuscules, sans
//!   accents, singulier basique).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::charger_recettes;
use crate::engine::frais::aliments_frais;
use crate::models::{
    ContexteTirage, Difficulte, EvenementScoring, FiltreRecette, ProfilPrefs, Recette,
    RecetteSummary, ResultatScoring, Tag,
};
use crate::storage::CuisineStorage;
use crate::texte::{cle_ingredient, contient_sequence, mots_cles, normaliser, singulier};
use crate::Result;

pub const SCORE_BASE: f32 = 1.0;
pub const MALUS_REPETITION_MAX: f32 = 3.0;
pub const MALUS_REPETITION_PLATEAU_JOURS: f32 = 3.0;
/// Après le plateau, demi-vie de 4 jours: ~4 % du maximum à 3 semaines.
pub const MALUS_REPETITION_HALFLIFE: f32 = 4.0;
pub const BONUS_JOUR_LUNDI_MARDI: f32 = 0.3;
pub const BONUS_JOUR_VENDREDI: f32 = 0.4;
pub const SEUIL_RAPIDE_MIN: u32 = 30;
pub const SEUIL_ELABOREE_MIN: u32 = 60;
pub const BONUS_METEO_FROID: f32 = 0.5;
pub const BONUS_METEO_CHAUD: f32 = 0.5;
/// Jour de pluie prévu: s'ajoute au bonus de température.
pub const BONUS_METEO_PLUIE: f32 = 0.3;
pub const SEUIL_FROID_C: f32 = 5.0;
pub const SEUIL_CHAUD_C: f32 = 25.0;
pub const BONUS_FRAICHEUR_MAX: f32 = 1.0;
pub const BONUS_FRAICHEUR_HALFLIFE: f32 = 14.0;
pub const MALUS_INGREDIENT_FENETRE: u32 = 5;
pub const MALUS_INGREDIENT_MAX: f32 = 1.5;
pub const MALUS_REJET_MAX: f32 = 2.0;
pub const MALUS_REJET_HALFLIFE: f32 = 7.0;
pub const BONUS_PAR_INGREDIENT_PARTAGE: f32 = 1.0;
pub const CHEVAUCHEMENT_PLAFOND: f32 = 1.5;
pub const MALUS_VETO: f32 = 10.0;
/// Mode « dépense le frigo »: bonus par ingrédient à écouler présent dans la
/// recette, plafonné.
pub const BONUS_FRIGO_PAR_INGREDIENT: f32 = 1.0;
pub const BONUS_FRIGO_PLAFOND: f32 = 2.0;
/// Option « minimiser les ingrédients frais orphelins »: bonus par aliment
/// frais partagé avec la semaine planifiée, plafonné.
pub const BONUS_FRAIS_PAR_INGREDIENT: f32 = 0.3;
pub const BONUS_FRAIS_PLAFOND: f32 = 0.9;
/// Bruit de variété: amplitude maximale (±15 %) tant que l'historique est
/// court, nulle à partir de `BRUIT_SEUIL_NUL` repas sur la fenêtre.
pub const BRUIT_AMPLITUDE_MAX: f32 = 0.15;
pub const BRUIT_SEUIL_PLEIN: usize = 20;
pub const BRUIT_SEUIL_NUL: usize = 50;
pub const BRUIT_FENETRE_JOURS: f32 = 30.0;
/// Profondeur d'historique chargée (au-delà, les malus sont négligeables).
pub const FENETRE_HISTORIQUE_JOURS: u32 = 90;
pub const TOP_N_DEFAUT: u32 = 3;

/// Tags (normalisés) favorisés par temps froid.
pub const TAGS_FROID: &[&str] = &["chaud", "mijote", "soupe", "comfort"];
/// Tags (normalisés) favorisés par temps chaud.
pub const TAGS_CHAUD: &[&str] = &["froid", "leger", "salade", "frais"];
/// Tags (normalisés) favorisés par temps de pluie.
pub const TAGS_PLUIE: &[&str] = &["comfort", "mijote"];

/// Ingrédients universels: exclus du chevauchement et du malus ingrédient.
pub const INGREDIENTS_UNIVERSELS: &[&str] = &[
    "ail", "oignon", "beurre", "sel", "poivre", "huile", "eau", "sucre", "farine", "oeuf", "oeufs",
];

/// Vrai si un des mots de l'ingrédient est un ingrédient universel
/// (« gousses d'ail », « huile d'olive », « oignons verts »).
pub fn est_universel(nom: &str) -> bool {
    mots_cles(nom)
        .iter()
        .any(|m| INGREDIENTS_UNIVERSELS.iter().any(|u| singulier(u) == *m))
}

/// Détail du score d'une candidate (tous les termes sont positifs; les
/// malus sont soustraits dans `total`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailScore {
    pub base: f32,
    pub bonus_jour: f32,
    pub bonus_meteo: f32,
    pub bonus_chevauchement: f32,
    pub bonus_fraicheur: f32,
    pub bonus_frigo: f32,
    pub bonus_frais: f32,
    pub malus_repetition: f32,
    pub malus_ingredient: f32,
    pub malus_rejet: f32,
    pub malus_veto: f32,
    /// Facteur de bruit appliqué au total (0 = aucun; 0.1 = +10 %).
    pub bruit: f32,
    pub total: f32,
}

/// Recette candidate retournée par le tirage, avec son score détaillé.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidatTirage {
    pub recette: RecetteSummary,
    pub score: DetailScore,
}

/// Données d'historique et de plan précalculées pour scorer les candidates.
#[derive(Debug, Clone, Default)]
pub struct DonneesScoring {
    derniere_acceptation: HashMap<Uuid, DateTime<Utc>>,
    dernier_rejet: HashMap<Uuid, DateTime<Utc>>,
    principaux_recents: HashSet<String>,
    secondaires_planifies: HashSet<String>,
    frais_planifies: HashSet<String>,
    tags_normalises: HashMap<Uuid, String>,
    /// Repas acceptés dans les `BRUIT_FENETRE_JOURS` derniers jours (ou à
    /// venir: une acceptation est datée du repas).
    repas_recents: usize,
    /// Graine du bruit de variété; `None`: pas de bruit.
    graine: Option<u64>,
}

impl DonneesScoring {
    /// - `evenements`: historique de scoring (toutes recettes);
    /// - `recettes_connues`: au moins les recettes acceptées dans la fenêtre
    ///   du malus ingrédient (pour lire leurs ingrédients principaux);
    /// - `recettes_planifiees`: recettes déjà placées dans le plan en cours;
    /// - `tags`: tous les tags (pour matcher les tags météo par nom).
    pub fn construire(
        evenements: &[EvenementScoring],
        recettes_connues: &HashMap<Uuid, Recette>,
        recettes_planifiees: &[Recette],
        tags: &[Tag],
        maintenant: DateTime<Utc>,
    ) -> Self {
        let mut donnees = Self::default();

        for evt in evenements {
            let table = match evt.resultat {
                ResultatScoring::Accepte => &mut donnees.derniere_acceptation,
                ResultatScoring::Refuse => &mut donnees.dernier_rejet,
            };
            let entree = table.entry(evt.recette_id).or_insert(evt.timestamp);
            if evt.timestamp > *entree {
                *entree = evt.timestamp;
            }

            if evt.resultat == ResultatScoring::Accepte
                && jours_entre(evt.timestamp, maintenant) <= BRUIT_FENETRE_JOURS
            {
                donnees.repas_recents += 1;
            }
            if evt.resultat == ResultatScoring::Accepte
                && jours_entre(evt.timestamp, maintenant) <= MALUS_INGREDIENT_FENETRE as f32
            {
                if let Some(recette) = recettes_connues.get(&evt.recette_id) {
                    donnees.principaux_recents.extend(cles_principales(recette));
                }
            }
        }

        for recette in recettes_planifiees {
            donnees.principaux_recents.extend(cles_principales(recette));
            donnees
                .secondaires_planifies
                .extend(cles_secondaires(recette));
            donnees.frais_planifies.extend(aliments_frais(recette));
        }

        donnees.tags_normalises = tags.iter().map(|t| (t.id, normaliser(&t.nom))).collect();
        donnees
    }

    /// Active le bruit de variété avec cette graine.
    pub fn avec_graine(mut self, graine: u64) -> Self {
        self.graine = Some(graine);
        self
    }

    /// Nombre de repas acceptés récents (pilote l'amplitude du bruit).
    pub fn repas_recents(&self) -> usize {
        self.repas_recents
    }
}

/// Amplitude du bruit de variété selon le nombre de repas récents: 0.15
/// sous 20, décroissance linéaire jusqu'à 0 à 50, nulle au-delà.
pub fn amplitude_bruit(repas_recents: usize) -> f32 {
    if repas_recents < BRUIT_SEUIL_PLEIN {
        BRUIT_AMPLITUDE_MAX
    } else if repas_recents >= BRUIT_SEUIL_NUL {
        0.0
    } else {
        let restant = (BRUIT_SEUIL_NUL - repas_recents) as f32;
        BRUIT_AMPLITUDE_MAX * restant / (BRUIT_SEUIL_NUL - BRUIT_SEUIL_PLEIN) as f32
    }
}

/// Tirage uniforme dans [0, 1), reproductible pour une graine et une recette.
fn uniforme(graine: u64, id: Uuid) -> f32 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    graine.hash(&mut h);
    id.hash(&mut h);
    (h.finish() >> 40) as f32 / (1u64 << 24) as f32
}

/// Vrai si `evt` est une acceptation déjà présente dans `historique`: même
/// recette, même date de repas et même moment (donc le même slot). Évite de
/// compter deux fois un repas quand un plan est rouvert puis revalidé.
pub fn est_doublon_acceptation(evt: &EvenementScoring, historique: &[EvenementScoring]) -> bool {
    evt.resultat == ResultatScoring::Accepte
        && historique.iter().any(|e| {
            e.resultat == ResultatScoring::Accepte
                && e.recette_id == evt.recette_id
                && e.moment == evt.moment
                && e.timestamp.date_naive() == evt.timestamp.date_naive()
        })
}

/// Fraîcheur d'une recette dans [0, 1]: 1.0 à l'ajout, demi-vie de 14 jours.
pub fn score_fraicheur(created_at: DateTime<Utc>, maintenant: DateTime<Utc>) -> f32 {
    decroissance(
        jours_entre(created_at, maintenant),
        BONUS_FRAICHEUR_HALFLIFE,
    )
}

/// Calcule le score détaillé d'une recette pour un slot.
pub fn scorer_recette(
    recette: &Recette,
    contexte: &ContexteTirage,
    prefs: &ProfilPrefs,
    donnees: &DonneesScoring,
    maintenant: DateTime<Utc>,
) -> DetailScore {
    let mut s = DetailScore {
        base: SCORE_BASE,
        ..DetailScore::default()
    };

    // Jour de la semaine.
    s.bonus_jour = match contexte.slot_jour {
        0 | 1 if est_rapide(recette) => BONUS_JOUR_LUNDI_MARDI,
        4 if est_elaboree(recette) => BONUS_JOUR_VENDREDI,
        _ => 0.0,
    };

    // Météo: température, puis pluie (cumulable: froid et pluvieux renforce
    // le réconfort).
    if let Some(t) = contexte.temperature_c {
        if t < SEUIL_FROID_C && a_un_tag(recette, donnees, TAGS_FROID) {
            s.bonus_meteo = BONUS_METEO_FROID;
        } else if t > SEUIL_CHAUD_C && a_un_tag(recette, donnees, TAGS_CHAUD) {
            s.bonus_meteo = BONUS_METEO_CHAUD;
        }
    }
    if contexte.pluie && a_un_tag(recette, donnees, TAGS_PLUIE) {
        s.bonus_meteo += BONUS_METEO_PLUIE;
    }

    // Chevauchement avec le plan en cours.
    let partages = cles_secondaires(recette)
        .intersection(&donnees.secondaires_planifies)
        .count();
    let poids = prefs.poids_chevauchement.clamp(0.0, 1.0);
    s.bonus_chevauchement =
        (partages as f32 * BONUS_PAR_INGREDIENT_PARTAGE * poids).min(CHEVAUCHEMENT_PLAFOND);

    // Fraîcheur.
    s.bonus_fraicheur = BONUS_FRAICHEUR_MAX * score_fraicheur(recette.created_at, maintenant);

    // Répétition de la recette.
    if let Some(&derniere) = donnees.derniere_acceptation.get(&recette.id) {
        let jours = jours_entre(derniere, maintenant);
        s.malus_repetition = MALUS_REPETITION_MAX
            * decroissance(
                (jours - MALUS_REPETITION_PLATEAU_JOURS).max(0.0),
                MALUS_REPETITION_HALFLIFE,
            );
    }

    // Ingrédient principal récent.
    if cles_principales(recette).any(|c| donnees.principaux_recents.contains(&c)) {
        s.malus_ingredient = MALUS_INGREDIENT_MAX;
    }

    // Rejet récent.
    if let Some(&rejet) = donnees.dernier_rejet.get(&recette.id) {
        s.malus_rejet =
            MALUS_REJET_MAX * decroissance(jours_entre(rejet, maintenant), MALUS_REJET_HALFLIFE);
    }

    // Veto.
    if est_vetoee(recette, &contexte.vetos_actifs) {
        s.malus_veto = MALUS_VETO;
    }

    // Dépense le frigo.
    s.bonus_frigo = (nb_ingredients_frigo(recette, &contexte.ingredients_frigo) as f32
        * BONUS_FRIGO_PAR_INGREDIENT)
        .min(BONUS_FRIGO_PLAFOND);

    // Ingrédients frais orphelins (option du profil).
    if prefs.minimiser_frais {
        let partages = aliments_frais(recette)
            .intersection(&donnees.frais_planifies)
            .count();
        s.bonus_frais = (partages as f32 * BONUS_FRAIS_PAR_INGREDIENT).min(BONUS_FRAIS_PLAFOND);
    }

    s.total = s.base
        + s.bonus_jour
        + s.bonus_meteo
        + s.bonus_chevauchement
        + s.bonus_fraicheur
        + s.bonus_frigo
        + s.bonus_frais
        - s.malus_repetition
        - s.malus_ingredient
        - s.malus_rejet
        - s.malus_veto;
    s
}

/// Filtre les candidates selon les contraintes du slot, les score et
/// retourne les `top_n` meilleures (score décroissant, puis nom).
pub fn selectionner_candidats(
    recettes: &[Recette],
    contexte: &ContexteTirage,
    prefs: &ProfilPrefs,
    donnees: &DonneesScoring,
    maintenant: DateTime<Utc>,
) -> Vec<CandidatTirage> {
    let jours_depuis = |r: &Recette| {
        donnees
            .derniere_acceptation
            .get(&r.id)
            .map(|&ts| jours_entre(ts, maintenant))
    };

    let mut eligibles: Vec<&Recette> = recettes
        .iter()
        .filter(|r| !contexte.recettes_deja_planifiees.contains(&r.id))
        .filter(|r| {
            contexte.categories_autorisees.is_empty()
                || r.categories
                    .iter()
                    .any(|c| contexte.categories_autorisees.contains(c))
        })
        .filter(|r| {
            contexte.tags_autorises.is_empty()
                || r.tags.iter().any(|t| contexte.tags_autorises.contains(t))
        })
        .filter(|r| match (contexte.frequence_min_jours, jours_depuis(r)) {
            (Some(min), Some(jours)) => jours >= min as f32,
            _ => true,
        })
        .collect();

    if let Some(max) = contexte.frequence_max_jours {
        let en_retard = |r: &&Recette| jours_depuis(r).is_none_or(|j| j >= max as f32);
        if eligibles.iter().any(en_retard) {
            eligibles.retain(en_retard);
        }
    }

    // Dépense le frigo: priorité aux recettes qui utilisent au moins un des
    // ingrédients à écouler (repli sur toutes si aucune).
    if !contexte.ingredients_frigo.is_empty() {
        let utilise = |r: &&Recette| nb_ingredients_frigo(r, &contexte.ingredients_frigo) > 0;
        if eligibles.iter().any(utilise) {
            eligibles.retain(utilise);
        }
    }

    let amplitude = amplitude_bruit(donnees.repas_recents);
    let mut candidats: Vec<CandidatTirage> = eligibles
        .into_iter()
        .map(|r| {
            let mut score = scorer_recette(r, contexte, prefs, donnees, maintenant);
            if let Some(graine) = donnees.graine.filter(|_| amplitude > 0.0) {
                score.bruit = amplitude * (2.0 * uniforme(graine, r.id) - 1.0);
                score.total *= 1.0 + score.bruit;
            }
            CandidatTirage {
                recette: RecetteSummary::from(r),
                score,
            }
        })
        .collect();

    candidats.sort_by(|a, b| {
        b.score
            .total
            .total_cmp(&a.score.total)
            .then_with(|| normaliser(&a.recette.nom).cmp(&normaliser(&b.recette.nom)))
            .then_with(|| a.recette.id.cmp(&b.recette.id))
    });

    let top_n = if contexte.top_n == 0 {
        TOP_N_DEFAUT
    } else {
        contexte.top_n
    };
    candidats.truncate(top_n as usize);
    candidats
}

/// Tirage complet: charge les données via le storage puis sélectionne.
///
/// L'historique est lu relativement à l'heure système; `maintenant` doit donc
/// être l'heure courante (il n'est paramétrable que pour la partie pure).
/// `graine`: active le bruit de variété (l'app passe une valeur aléatoire à
/// chaque tirage); `None` donne un classement déterministe.
pub fn tirer_recettes(
    storage: &dyn CuisineStorage,
    contexte: &ContexteTirage,
    prefs: &ProfilPrefs,
    maintenant: DateTime<Utc>,
    graine: Option<u64>,
) -> Result<Vec<CandidatTirage>> {
    let filtre = FiltreRecette {
        categories: contexte.categories_autorisees.clone(),
        tags: contexte.tags_autorises.clone(),
        ..FiltreRecette::default()
    };
    let ids_candidats: Vec<Uuid> = storage
        .list_recettes(&filtre)?
        .into_iter()
        .map(|r| r.id)
        .filter(|id| !contexte.recettes_deja_planifiees.contains(id))
        .collect();

    let fenetre = FENETRE_HISTORIQUE_JOURS
        .max(contexte.frequence_min_jours.unwrap_or(0))
        .max(contexte.frequence_max_jours.unwrap_or(0));
    let evenements = storage.get_evenements_scoring_recents(fenetre)?;

    let acceptees_recentes = evenements.iter().filter(|e| {
        e.resultat == ResultatScoring::Accepte
            && jours_entre(e.timestamp, maintenant) <= MALUS_INGREDIENT_FENETRE as f32
    });
    let recettes = charger_recettes(
        storage,
        ids_candidats
            .iter()
            .copied()
            .chain(contexte.recettes_deja_planifiees.iter().copied())
            .chain(acceptees_recentes.map(|e| e.recette_id))
            .collect::<Vec<_>>(),
    )?;

    let planifiees: Vec<Recette> = contexte
        .recettes_deja_planifiees
        .iter()
        .filter_map(|id| recettes.get(id).cloned())
        .collect();
    let candidates: Vec<Recette> = ids_candidats
        .iter()
        .filter_map(|id| recettes.get(id).cloned())
        .collect();

    let tags = storage.list_tags()?;
    let mut donnees =
        DonneesScoring::construire(&evenements, &recettes, &planifiees, &tags, maintenant);
    if let Some(g) = graine {
        donnees = donnees.avec_graine(g);
    }
    Ok(selectionner_candidats(
        &candidates,
        contexte,
        prefs,
        &donnees,
        maintenant,
    ))
}

// ---------------------------------------------------------------------------
// Utilitaires
// ---------------------------------------------------------------------------

/// Jours (fractionnaires, ≥ 0) écoulés de `depuis` à `jusqua`.
fn jours_entre(depuis: DateTime<Utc>, jusqua: DateTime<Utc>) -> f32 {
    ((jusqua - depuis).num_seconds() as f32 / 86_400.0).max(0.0)
}

/// 1.0 à 0 jour, 0.5 à une demi-vie, etc.
fn decroissance(jours: f32, demi_vie: f32) -> f32 {
    0.5_f32.powf(jours / demi_vie)
}

fn temps_total(r: &Recette) -> Option<u32> {
    match (r.temps_prep_min, r.temps_cuisson_min) {
        (None, None) => None,
        (p, c) => Some(p.unwrap_or(0) + c.unwrap_or(0)),
    }
}

fn est_rapide(r: &Recette) -> bool {
    match temps_total(r) {
        Some(t) => t <= SEUIL_RAPIDE_MIN,
        None => r.difficulte == Some(Difficulte::Facile),
    }
}

fn est_elaboree(r: &Recette) -> bool {
    match temps_total(r) {
        Some(t) => t >= SEUIL_ELABOREE_MIN,
        None => r.difficulte == Some(Difficulte::Difficile),
    }
}

fn a_un_tag(r: &Recette, donnees: &DonneesScoring, noms: &[&str]) -> bool {
    r.tags.iter().any(|id| {
        donnees
            .tags_normalises
            .get(id)
            .is_some_and(|nom| noms.contains(&nom.as_str()))
    })
}

fn cles_principales(r: &Recette) -> impl Iterator<Item = String> + '_ {
    r.ingredients
        .iter()
        .filter(|i| i.est_principal && !est_universel(&i.nom))
        .map(|i| cle_ingredient(&i.nom))
        .filter(|c| !c.is_empty())
}

fn cles_secondaires(r: &Recette) -> HashSet<String> {
    r.ingredients
        .iter()
        .filter(|i| !i.est_principal && !est_universel(&i.nom))
        .map(|i| cle_ingredient(&i.nom))
        .filter(|c| !c.is_empty())
        .collect()
}

/// Nombre de termes de `termes` (ingrédients du frigo) présents dans la
/// recette, appariés comme les vetos (mots-clés normalisés, en séquence).
pub fn nb_ingredients_frigo(r: &Recette, termes: &[String]) -> usize {
    let noms: Vec<Vec<String>> = r.ingredients.iter().map(|i| mots_cles(&i.nom)).collect();
    termes
        .iter()
        .map(|t| mots_cles(t))
        .filter(|t| !t.is_empty())
        .filter(|t| noms.iter().any(|mots| contient_sequence(mots, t)))
        .count()
}

fn est_vetoee(r: &Recette, vetos: &[String]) -> bool {
    let vetos: Vec<Vec<String>> = vetos
        .iter()
        .map(|v| mots_cles(v))
        .filter(|v| !v.is_empty())
        .collect();
    r.ingredients.iter().any(|i| {
        let mots = mots_cles(&i.nom);
        vetos.iter().any(|v| contient_sequence(&mots, v))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fixtures::*;
    use crate::models::RaisonRejet;

    fn contexte() -> ContexteTirage {
        ContexteTirage {
            slot_jour: 2, // mercredi: aucun bonus de jour
            slot_moment: "soir".into(),
            categories_autorisees: vec![],
            tags_autorises: vec![],
            frequence_min_jours: None,
            frequence_max_jours: None,
            recettes_deja_planifiees: vec![],
            temperature_c: None,
            pluie: false,
            vetos_actifs: vec![],
            ingredients_frigo: vec![],
            top_n: 3,
        }
    }

    fn prefs(poids: f32) -> ProfilPrefs {
        ProfilPrefs {
            poids_chevauchement: poids,
            ..ProfilPrefs::default()
        }
    }

    fn evt(recette: &Recette, il_y_a_jours: f32, resultat: ResultatScoring) -> EvenementScoring {
        EvenementScoring {
            id: Uuid::new_v4(),
            recette_id: recette.id,
            timestamp: il_y_a(il_y_a_jours),
            jour_semaine: 2,
            moment: "soir".into(),
            semaine_mois: 4,
            mois: 11,
            temperature_c: None,
            resultat,
            raison_rejet: (resultat == ResultatScoring::Refuse).then_some(RaisonRejet::Autre),
        }
    }

    fn donnees_evenements(evts: &[EvenementScoring], connues: &[&Recette]) -> DonneesScoring {
        let connues = connues.iter().map(|r| (r.id, (*r).clone())).collect();
        DonneesScoring::construire(evts, &connues, &[], &[], maintenant())
    }

    fn score(r: &Recette, ctx: &ContexteTirage, donnees: &DonneesScoring) -> DetailScore {
        scorer_recette(r, ctx, &prefs(0.5), donnees, maintenant())
    }

    fn tag(nom: &str) -> Tag {
        Tag {
            id: Uuid::new_v4(),
            nom: nom.into(),
        }
    }

    #[test]
    fn recette_neutre_vaut_le_score_de_base() {
        let s = score(&recette("Neutre"), &contexte(), &DonneesScoring::default());
        assert!(approx(s.total, SCORE_BASE));
        assert!(approx(s.bonus_fraicheur, 0.0));
    }

    #[test]
    fn universels_detectes_par_mot() {
        assert!(est_universel("Gousses d'ail"));
        assert!(est_universel("Huile d'olive"));
        assert!(est_universel("Œufs"));
        assert!(est_universel("oignons verts"));
        assert!(!est_universel("Bouillon de volaille"));
        assert!(!est_universel("Poivron rouge"));
    }

    #[test]
    fn bonus_jour_lundi_mardi_recettes_rapides() {
        let mut rapide = recette("Omelette");
        rapide.temps_prep_min = Some(10);
        rapide.temps_cuisson_min = Some(10);
        let mut longue = recette("Braisé");
        longue.temps_cuisson_min = Some(180);
        let mut facile_sans_temps = recette("Sandwich");
        facile_sans_temps.difficulte = Some(Difficulte::Facile);

        let d = DonneesScoring::default();
        for jour in [0, 1] {
            let ctx = ContexteTirage {
                slot_jour: jour,
                ..contexte()
            };
            assert!(approx(
                score(&rapide, &ctx, &d).bonus_jour,
                BONUS_JOUR_LUNDI_MARDI
            ));
            assert!(approx(
                score(&facile_sans_temps, &ctx, &d).bonus_jour,
                BONUS_JOUR_LUNDI_MARDI
            ));
            assert!(approx(score(&longue, &ctx, &d).bonus_jour, 0.0));
        }
        // Mercredi: rien.
        assert!(approx(score(&rapide, &contexte(), &d).bonus_jour, 0.0));
    }

    #[test]
    fn bonus_jour_vendredi_recettes_elaborees() {
        let mut longue = recette("Bourguignon");
        longue.temps_prep_min = Some(30);
        longue.temps_cuisson_min = Some(150);
        let mut difficile = recette("Wellington");
        difficile.difficulte = Some(Difficulte::Difficile);
        let mut rapide = recette("Quesadilla");
        rapide.temps_prep_min = Some(15);

        let ctx = ContexteTirage {
            slot_jour: 4,
            ..contexte()
        };
        let d = DonneesScoring::default();
        assert!(approx(
            score(&longue, &ctx, &d).bonus_jour,
            BONUS_JOUR_VENDREDI
        ));
        assert!(approx(
            score(&difficile, &ctx, &d).bonus_jour,
            BONUS_JOUR_VENDREDI
        ));
        assert!(approx(score(&rapide, &ctx, &d).bonus_jour, 0.0));
    }

    #[test]
    fn bonus_meteo_par_tags_normalises() {
        let mijote = tag("Mijoté");
        let salade = tag("salade");
        let tags = [mijote.clone(), salade.clone()];
        let d = DonneesScoring::construire(&[], &HashMap::new(), &[], &tags, maintenant());

        let mut ragout = recette("Ragoût");
        ragout.tags = vec![mijote.id];
        let mut cesar = recette("César");
        cesar.tags = vec![salade.id];

        let a = |t: f32| ContexteTirage {
            temperature_c: Some(t),
            ..contexte()
        };
        assert!(approx(
            score(&ragout, &a(-10.0), &d).bonus_meteo,
            BONUS_METEO_FROID
        ));
        assert!(approx(score(&cesar, &a(-10.0), &d).bonus_meteo, 0.0));
        assert!(approx(
            score(&cesar, &a(30.0), &d).bonus_meteo,
            BONUS_METEO_CHAUD
        ));
        assert!(approx(score(&ragout, &a(30.0), &d).bonus_meteo, 0.0));
        // Zone neutre et température inconnue.
        assert!(approx(score(&ragout, &a(15.0), &d).bonus_meteo, 0.0));
        assert!(approx(score(&ragout, &a(5.0), &d).bonus_meteo, 0.0));
        assert!(approx(score(&ragout, &contexte(), &d).bonus_meteo, 0.0));
    }

    #[test]
    fn bonus_pluie_cumulable_avec_le_froid() {
        let comfort = tag("Comfort");
        let salade = tag("salade");
        let tags = [comfort.clone(), salade.clone()];
        let d = DonneesScoring::construire(&[], &HashMap::new(), &[], &tags, maintenant());
        let mut gratin = recette("Gratin");
        gratin.tags = vec![comfort.id];
        let mut cesar = recette("César");
        cesar.tags = vec![salade.id];

        let pluie = |t: Option<f32>| ContexteTirage {
            temperature_c: t,
            pluie: true,
            ..contexte()
        };
        // Pluie seule (température inconnue ou neutre).
        assert!(approx(
            score(&gratin, &pluie(None), &d).bonus_meteo,
            BONUS_METEO_PLUIE
        ));
        assert!(approx(
            score(&gratin, &pluie(Some(15.0)), &d).bonus_meteo,
            BONUS_METEO_PLUIE
        ));
        // Froid et pluie se cumulent.
        assert!(approx(
            score(&gratin, &pluie(Some(-3.0)), &d).bonus_meteo,
            BONUS_METEO_FROID + BONUS_METEO_PLUIE
        ));
        // Recette non concernée, ou pas de pluie.
        assert!(approx(
            score(&cesar, &pluie(Some(15.0)), &d).bonus_meteo,
            0.0
        ));
        assert!(approx(score(&gratin, &contexte(), &d).bonus_meteo, 0.0));
    }

    #[test]
    fn bonus_fraicheur_decroit_avec_demi_vie() {
        let mut nouvelle = recette("Nouvelle");
        nouvelle.created_at = maintenant();
        let mut deux_semaines = recette("Deux semaines");
        deux_semaines.created_at = il_y_a(14.0);
        let d = DonneesScoring::default();
        assert!(approx(
            score(&nouvelle, &contexte(), &d).bonus_fraicheur,
            1.0
        ));
        assert!(approx(
            score(&deux_semaines, &contexte(), &d).bonus_fraicheur,
            0.5
        ));
        assert!(approx(score_fraicheur(il_y_a(28.0), maintenant()), 0.25));
        // Date future (horloge décalée): bornée à 1.
        assert!(approx(score_fraicheur(il_y_a(-2.0), maintenant()), 1.0));
    }

    #[test]
    fn malus_repetition_plateau_puis_decroissance() {
        let r = recette("Spaghetti");
        let malus = |jours: f32| {
            let d = donnees_evenements(&[evt(&r, jours, ResultatScoring::Accepte)], &[]);
            score(&r, &contexte(), &d).malus_repetition
        };
        assert!(approx(malus(0.5), MALUS_REPETITION_MAX));
        assert!(approx(malus(3.0), MALUS_REPETITION_MAX));
        assert!(approx(malus(7.0), MALUS_REPETITION_MAX / 2.0));
        assert!(approx(malus(11.0), MALUS_REPETITION_MAX / 4.0));
        // Quasi nul après 3 semaines (cahier des charges).
        assert!(malus(21.0) < 0.05 * MALUS_REPETITION_MAX);
        // Jamais cuisinée: aucun malus.
        assert!(approx(
            score(&r, &contexte(), &DonneesScoring::default()).malus_repetition,
            0.0
        ));
    }

    #[test]
    fn malus_repetition_utilise_la_plus_recente() {
        let r = recette("Pizza");
        let d = donnees_evenements(
            &[
                evt(&r, 40.0, ResultatScoring::Accepte),
                evt(&r, 2.0, ResultatScoring::Accepte),
                evt(&r, 20.0, ResultatScoring::Accepte),
            ],
            &[],
        );
        assert!(approx(
            score(&r, &contexte(), &d).malus_repetition,
            MALUS_REPETITION_MAX
        ));
    }

    #[test]
    fn malus_rejet_decroit_avec_demi_vie() {
        let r = recette("Foie");
        let malus = |jours: f32| {
            let d = donnees_evenements(&[evt(&r, jours, ResultatScoring::Refuse)], &[]);
            score(&r, &contexte(), &d).malus_rejet
        };
        assert!(approx(malus(0.0), MALUS_REJET_MAX));
        assert!(approx(malus(7.0), MALUS_REJET_MAX / 2.0));
        assert!(approx(malus(14.0), MALUS_REJET_MAX / 4.0));
        // Un refus ne compte pas comme répétition.
        let d = donnees_evenements(&[evt(&r, 0.0, ResultatScoring::Refuse)], &[]);
        assert!(approx(score(&r, &contexte(), &d).malus_repetition, 0.0));
    }

    #[test]
    fn malus_ingredient_principal_recent() {
        let mut hier = recette("Poulet au beurre");
        hier.ingredients = vec![ingredient("Poulet", Some(500.0), Some("g"), true)];
        let mut candidate = recette("Poulet général Tao");
        candidate.ingredients = vec![ingredient("poulets", Some(400.0), Some("g"), true)];
        let mut sans_poulet = recette("Tofu");
        sans_poulet.ingredients = vec![ingredient("Tofu", Some(400.0), Some("g"), true)];

        let d = donnees_evenements(&[evt(&hier, 2.0, ResultatScoring::Accepte)], &[&hier]);
        assert!(approx(
            score(&candidate, &contexte(), &d).malus_ingredient,
            MALUS_INGREDIENT_MAX
        ));
        assert!(approx(
            score(&sans_poulet, &contexte(), &d).malus_ingredient,
            0.0
        ));

        // Hors fenêtre de 5 jours: plus de malus.
        let d = donnees_evenements(&[evt(&hier, 6.0, ResultatScoring::Accepte)], &[&hier]);
        assert!(approx(
            score(&candidate, &contexte(), &d).malus_ingredient,
            0.0
        ));
    }

    #[test]
    fn malus_ingredient_ignore_universels_et_secondaires() {
        let mut hier = recette("Soupe à l'oignon");
        hier.ingredients = vec![
            ingredient("Oignons", Some(1.0), Some("kg"), true),
            ingredient("Gruyère", Some(100.0), Some("g"), false),
        ];
        let mut candidate = recette("Tarte à l'oignon");
        candidate.ingredients = vec![
            ingredient("oignon", Some(3.0), None, true),
            ingredient("Gruyère", Some(100.0), Some("g"), true),
        ];
        let d = donnees_evenements(&[evt(&hier, 1.0, ResultatScoring::Accepte)], &[&hier]);
        // « oignon » est universel, « gruyère » était secondaire hier.
        assert!(approx(
            score(&candidate, &contexte(), &d).malus_ingredient,
            0.0
        ));
    }

    #[test]
    fn malus_ingredient_inclut_le_plan_en_cours() {
        let mut planifiee = recette("Saumon teriyaki");
        planifiee.ingredients = vec![ingredient("Saumon", Some(400.0), Some("g"), true)];
        let mut candidate = recette("Saumon en croûte");
        candidate.ingredients = vec![ingredient("Saumon", Some(600.0), Some("g"), true)];
        let d = DonneesScoring::construire(&[], &HashMap::new(), &[planifiee], &[], maintenant());
        assert!(approx(
            score(&candidate, &contexte(), &d).malus_ingredient,
            MALUS_INGREDIENT_MAX
        ));
    }

    #[test]
    fn bonus_frais_option_du_profil() {
        let mut planifiee = recette("Tacos");
        planifiee.ingredients = vec![
            ingredient("Boeuf haché", Some(450.0), Some("g"), true),
            ingredient("Coriandre", None, None, false),
            ingredient("Limes", Some(2.0), None, false),
            ingredient("Crème sure", Some(125.0), Some("ml"), false),
            ingredient("Concombre", Some(1.0), None, false),
            ingredient("Tomates en dés", Some(1.0), Some("boîte"), false),
        ];
        let mut deux = recette("Bol burrito");
        deux.ingredients = vec![
            ingredient("Poulet", Some(400.0), Some("g"), true),
            ingredient("coriandre fraîche", None, None, false),
            ingredient("Jus de lime", Some(1.0), None, false),
            ingredient("Tomates en dés", Some(1.0), Some("boîte"), false), // conserve: ne compte pas
        ];
        let mut quatre = recette("Salade");
        quatre.ingredients = vec![
            ingredient("Coriandre", None, None, false),
            ingredient("Lime", None, None, false),
            ingredient("Crème sure", None, None, false),
            ingredient("Concombres", None, None, false),
        ];
        let d = DonneesScoring::construire(&[], &HashMap::new(), &[planifiee], &[], maintenant());
        let bonus = |r: &Recette, actif: bool| {
            let p = ProfilPrefs {
                minimiser_frais: actif,
                ..ProfilPrefs::default()
            };
            scorer_recette(r, &contexte(), &p, &d, maintenant()).bonus_frais
        };
        assert!(approx(bonus(&deux, false), 0.0));
        assert!(approx(bonus(&deux, true), 2.0 * BONUS_FRAIS_PAR_INGREDIENT));
        // 4 partagés × 0.3 = 1.2, plafonné à 0.9.
        assert!(approx(bonus(&quatre, true), BONUS_FRAIS_PLAFOND));
        let s = scorer_recette(
            &deux,
            &contexte(),
            &ProfilPrefs {
                minimiser_frais: true,
                ..ProfilPrefs::default()
            },
            &d,
            maintenant(),
        );
        assert!(approx(
            s.total,
            SCORE_BASE + s.bonus_fraicheur + s.bonus_chevauchement + s.bonus_frais
        ));
    }

    #[test]
    fn amplitude_du_bruit_selon_l_historique() {
        assert!(approx(amplitude_bruit(0), 0.15));
        assert!(approx(amplitude_bruit(19), 0.15));
        assert!(approx(amplitude_bruit(20), 0.15));
        assert!(approx(amplitude_bruit(35), 0.075));
        assert!(approx(amplitude_bruit(49), 0.005));
        assert!(approx(amplitude_bruit(50), 0.0));
        assert!(approx(amplitude_bruit(200), 0.0));
    }

    #[test]
    fn bruit_de_variete_sans_historique() {
        // Dix recettes identiques: sans bruit, l'ordre est toujours le même.
        let recettes: Vec<Recette> = (0..10).map(|i| recette(&format!("R{i}"))).collect();
        let ctx = ContexteTirage {
            top_n: 10,
            ..contexte()
        };
        let tete = |d: &DonneesScoring| {
            selectionner_candidats(&recettes, &ctx, &prefs(0.5), d, maintenant())
        };
        let sans = tete(&DonneesScoring::default());
        assert!(sans.iter().all(|c| c.score.bruit == 0.0));
        assert_eq!(sans[0].recette.nom, "R0");

        // Avec graine: facteur dans [-15 %, +15 %], reproductible, et la tête
        // change d'une graine à l'autre.
        let avec = tete(&DonneesScoring::default().avec_graine(1));
        for c in &avec {
            assert!(c.score.bruit.abs() <= BRUIT_AMPLITUDE_MAX);
            let base = scorer_recette(
                recettes.iter().find(|r| r.id == c.recette.id).unwrap(),
                &ctx,
                &prefs(0.5),
                &DonneesScoring::default(),
                maintenant(),
            )
            .total;
            assert!(approx(c.score.total, base * (1.0 + c.score.bruit)));
        }
        let ids = |v: &[CandidatTirage]| v.iter().map(|c| c.recette.id).collect::<Vec<_>>();
        assert_eq!(
            ids(&avec),
            ids(&tete(&DonneesScoring::default().avec_graine(1)))
        );
        let tetes: HashSet<Uuid> = (0..20u64)
            .map(|g| {
                tete(&DonneesScoring::default().avec_graine(g))[0]
                    .recette
                    .id
            })
            .collect();
        assert!(tetes.len() > 3, "la tête doit varier: {tetes:?}");
    }

    #[test]
    fn bruit_absent_avec_un_historique_suffisant() {
        let r = recette("Pâtes");
        let evts: Vec<EvenementScoring> = (0..50)
            .map(|i| evt(&r, (i % 30) as f32, ResultatScoring::Accepte))
            .collect();
        let d = donnees_evenements(&evts, &[]).avec_graine(7);
        assert_eq!(d.repas_recents(), 50);
        let autre = recette("Autre");
        let c = selectionner_candidats(&[autre], &contexte(), &prefs(0.5), &d, maintenant());
        assert_eq!(c[0].score.bruit, 0.0);
        // Les acceptations de plus de 30 jours ne comptent pas.
        let vieux = [evt(&r, 45.0, ResultatScoring::Accepte)];
        assert_eq!(donnees_evenements(&vieux, &[]).repas_recents(), 0);
    }

    #[test]
    fn bonus_chevauchement_pondere_et_plafonne() {
        let mut planifiee = recette("Tacos");
        planifiee.ingredients = vec![
            ingredient("Boeuf haché", Some(450.0), Some("g"), true),
            ingredient("Coriandre", None, None, false),
            ingredient("Lime", Some(2.0), None, false),
            ingredient("Crème sure", Some(125.0), Some("ml"), false),
            ingredient("Oignon", Some(1.0), None, false),
        ];
        let mut candidate = recette("Bol burrito");
        candidate.ingredients = vec![
            ingredient("Poulet", Some(400.0), Some("g"), true),
            ingredient("coriandre", None, None, false),
            ingredient("Limes", Some(1.0), None, false),
            ingredient("crème sure", Some(60.0), Some("ml"), false),
            ingredient("Oignons", Some(1.0), None, false), // universel: ne compte pas
        ];
        let d = DonneesScoring::construire(&[], &HashMap::new(), &[planifiee], &[], maintenant());

        let bonus = |poids: f32| {
            scorer_recette(&candidate, &contexte(), &prefs(poids), &d, maintenant())
                .bonus_chevauchement
        };
        // 3 partagés × 0.5 = 1.5 (plafond atteint pile).
        assert!(approx(bonus(0.5), 1.5));
        assert!(approx(bonus(0.25), 0.75));
        assert!(approx(bonus(1.0), CHEVAUCHEMENT_PLAFOND));
        assert!(approx(bonus(0.0), 0.0));
        assert!(approx(bonus(7.0), CHEVAUCHEMENT_PLAFOND)); // poids borné à [0, 1]
    }

    #[test]
    fn malus_veto_par_suite_de_mots() {
        let mut champignons = recette("Risotto");
        champignons.ingredients = vec![ingredient(
            "Champignons de Paris",
            Some(250.0),
            Some("g"),
            true,
        )];
        let mut volaille = recette("Soupe");
        volaille.ingredients = vec![ingredient(
            "Bouillon de volaille",
            Some(1.0),
            Some("l"),
            false,
        )];
        let mut patates = recette("Gratin");
        patates.ingredients = vec![ingredient("Pommes de terre", Some(1.0), Some("kg"), true)];

        let ctx = ContexteTirage {
            vetos_actifs: vec![
                "champignon".into(),
                "ail".into(),
                "Pomme de terre".into(),
                "  ".into(),
            ],
            ..contexte()
        };
        let d = DonneesScoring::default();
        assert!(approx(score(&champignons, &ctx, &d).malus_veto, MALUS_VETO));
        assert!(approx(score(&patates, &ctx, &d).malus_veto, MALUS_VETO));
        assert!(approx(score(&volaille, &ctx, &d).malus_veto, 0.0));
    }

    #[test]
    fn total_additionne_bonus_et_soustrait_malus() {
        let mut r = recette("Soupe repas");
        r.created_at = maintenant();
        let d = donnees_evenements(&[evt(&r, 0.0, ResultatScoring::Refuse)], &[]);
        let s = score(&r, &contexte(), &d);
        let attendu =
            s.base + s.bonus_jour + s.bonus_meteo + s.bonus_chevauchement + s.bonus_fraicheur
                - s.malus_repetition
                - s.malus_ingredient
                - s.malus_rejet
                - s.malus_veto;
        assert!(approx(s.total, attendu));
        assert!(approx(s.total, 1.0 + 1.0 - 2.0));
    }

    #[test]
    fn selection_trie_par_score_puis_nom_et_tronque() {
        let mut fraiche = recette("Zucchini farcis");
        fraiche.created_at = maintenant();
        let b = recette("Bravas");
        let a = recette("Aubergine");
        let mut refusee = recette("Choucroute");
        let d = donnees_evenements(&[evt(&refusee, 1.0, ResultatScoring::Refuse)], &[]);
        refusee.nom = "Choucroute".into();

        let toutes = [b.clone(), refusee.clone(), a.clone(), fraiche.clone()];
        let noms =
            |c: &[CandidatTirage]| c.iter().map(|c| c.recette.nom.clone()).collect::<Vec<_>>();

        let res = selectionner_candidats(&toutes, &contexte(), &prefs(0.5), &d, maintenant());
        assert_eq!(noms(&res), ["Zucchini farcis", "Aubergine", "Bravas"]);

        let ctx = ContexteTirage {
            top_n: 10,
            ..contexte()
        };
        let res = selectionner_candidats(&toutes, &ctx, &prefs(0.5), &d, maintenant());
        assert_eq!(
            noms(&res),
            ["Zucchini farcis", "Aubergine", "Bravas", "Choucroute"]
        );

        // top_n à 0: valeur par défaut.
        let ctx = ContexteTirage {
            top_n: 0,
            ..contexte()
        };
        assert_eq!(
            selectionner_candidats(&toutes, &ctx, &prefs(0.5), &d, maintenant()).len(),
            TOP_N_DEFAUT as usize
        );
    }

    #[test]
    fn selection_filtre_categories_tags_et_plan() {
        let souper = Uuid::new_v4();
        let vege = Uuid::new_v4();
        let mut a = recette("A");
        a.categories = vec![souper];
        a.tags = vec![vege];
        let mut b = recette("B");
        b.categories = vec![souper];
        let mut c = recette("C");
        c.tags = vec![vege];
        let toutes = [a.clone(), b.clone(), c.clone()];
        let d = DonneesScoring::default();
        let ids = |ctx: ContexteTirage| {
            selectionner_candidats(
                &toutes,
                &ContexteTirage { top_n: 10, ..ctx },
                &prefs(0.5),
                &d,
                maintenant(),
            )
            .into_iter()
            .map(|c| c.recette.id)
            .collect::<Vec<_>>()
        };

        assert_eq!(
            ids(ContexteTirage {
                categories_autorisees: vec![souper],
                ..contexte()
            }),
            [a.id, b.id]
        );
        assert_eq!(
            ids(ContexteTirage {
                tags_autorises: vec![vege],
                ..contexte()
            }),
            [a.id, c.id]
        );
        assert_eq!(
            ids(ContexteTirage {
                categories_autorisees: vec![souper],
                tags_autorises: vec![vege],
                ..contexte()
            }),
            [a.id]
        );
        assert_eq!(
            ids(ContexteTirage {
                recettes_deja_planifiees: vec![a.id],
                ..contexte()
            }),
            [b.id, c.id]
        );
    }

    #[test]
    fn selection_frequence_min_exclut_les_recentes() {
        let recente = recette("Récente");
        let ancienne = recette("Ancienne");
        let jamais = recette("Jamais");
        let d = donnees_evenements(
            &[
                evt(&recente, 3.0, ResultatScoring::Accepte),
                evt(&ancienne, 10.0, ResultatScoring::Accepte),
            ],
            &[],
        );
        let ctx = ContexteTirage {
            frequence_min_jours: Some(7),
            top_n: 10,
            ..contexte()
        };
        let res = selectionner_candidats(
            &[recente, ancienne.clone(), jamais.clone()],
            &ctx,
            &prefs(0.5),
            &d,
            maintenant(),
        );
        let ids: Vec<Uuid> = res.iter().map(|c| c.recette.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&ancienne.id) && ids.contains(&jamais.id));
    }

    #[test]
    fn selection_frequence_max_priorise_les_retards() {
        let a_jour = recette("À jour");
        let en_retard = recette("En retard");
        let d = donnees_evenements(
            &[
                evt(&a_jour, 4.0, ResultatScoring::Accepte),
                evt(&en_retard, 20.0, ResultatScoring::Accepte),
            ],
            &[],
        );
        let ctx = ContexteTirage {
            frequence_max_jours: Some(14),
            top_n: 10,
            ..contexte()
        };
        let res = selectionner_candidats(
            &[a_jour.clone(), en_retard.clone()],
            &ctx,
            &prefs(0.5),
            &d,
            maintenant(),
        );
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].recette.id, en_retard.id);

        // Aucune en retard: tout le monde reste.
        let res = selectionner_candidats(
            std::slice::from_ref(&a_jour),
            &ctx,
            &prefs(0.5),
            &d,
            maintenant(),
        );
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].recette.id, a_jour.id);
    }

    #[test]
    fn selection_vide_si_aucune_recette() {
        assert!(selectionner_candidats(
            &[],
            &contexte(),
            &prefs(0.5),
            &DonneesScoring::default(),
            maintenant()
        )
        .is_empty());
    }

    #[test]
    fn veto_fait_passer_derniere_sans_exclure() {
        let mut vetoee = recette("Aaa crevettes");
        vetoee.created_at = maintenant(); // la plus fraîche…
        vetoee.ingredients = vec![ingredient("Crevettes", Some(300.0), Some("g"), true)];
        let autre = recette("Bbb");
        let ctx = ContexteTirage {
            vetos_actifs: vec!["crevette".into()],
            ingredients_frigo: vec![],
            ..contexte()
        };
        let res = selectionner_candidats(
            &[vetoee.clone(), autre.clone()],
            &ctx,
            &prefs(0.5),
            &DonneesScoring::default(),
            maintenant(),
        );
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].recette.id, autre.id);
        assert_eq!(res[1].recette.id, vetoee.id);
    }

    #[test]
    fn doublon_acceptation_meme_recette_meme_slot() {
        let r = Uuid::new_v4();
        let base = evt_brut(r, "2026-11-23T23:00:00Z", "soir", ResultatScoring::Accepte);
        let historique = vec![base.clone()];
        // Même slot, autre id: doublon.
        assert!(est_doublon_acceptation(
            &evt_brut(r, "2026-11-23T23:00:00Z", "soir", ResultatScoring::Accepte),
            &historique
        ));
        // Autre moment, autre jour, autre recette: pas un doublon.
        assert!(!est_doublon_acceptation(
            &evt_brut(r, "2026-11-23T17:00:00Z", "midi", ResultatScoring::Accepte),
            &historique
        ));
        assert!(!est_doublon_acceptation(
            &evt_brut(r, "2026-11-24T23:00:00Z", "soir", ResultatScoring::Accepte),
            &historique
        ));
        assert!(!est_doublon_acceptation(
            &evt_brut(
                Uuid::new_v4(),
                "2026-11-23T23:00:00Z",
                "soir",
                ResultatScoring::Accepte
            ),
            &historique
        ));
        // Les refus ne sont jamais dédoublonnés, et un refus ne bloque pas une acceptation.
        assert!(!est_doublon_acceptation(
            &evt_brut(r, "2026-11-23T23:00:00Z", "soir", ResultatScoring::Refuse),
            &historique
        ));
        let refus = vec![evt_brut(
            r,
            "2026-11-23T23:00:00Z",
            "soir",
            ResultatScoring::Refuse,
        )];
        assert!(!est_doublon_acceptation(&base, &refus));
    }

    fn evt_brut(
        recette_id: Uuid,
        ts: &str,
        moment: &str,
        resultat: ResultatScoring,
    ) -> EvenementScoring {
        EvenementScoring {
            id: Uuid::new_v4(),
            recette_id,
            timestamp: ts.parse().unwrap(),
            jour_semaine: 0,
            moment: moment.into(),
            semaine_mois: 4,
            mois: 11,
            temperature_c: None,
            raison_rejet: (resultat == ResultatScoring::Refuse).then_some(RaisonRejet::Autre),
            resultat,
        }
    }

    #[test]
    fn frigo_priorise_et_bonifie() {
        let mut poulet = recette("Poulet rôti");
        poulet.ingredients = vec![
            ingredient("Poulet entier", None, None, false),
            ingredient("Carottes", None, None, false),
        ];
        let mut tofu = recette("Tofu sauté");
        tofu.ingredients = vec![ingredient("Tofu ferme", None, None, false)];
        let mut soupe = recette("Soupe");
        soupe.ingredients = vec![
            ingredient("Carotte", None, None, false),
            ingredient("Céleri", None, None, false),
        ];
        let recettes = vec![poulet, tofu, soupe];
        let donnees = DonneesScoring::default();
        let ctx = ContexteTirage {
            ingredients_frigo: vec!["carottes".into(), "poulet".into()],
            top_n: 10,
            ..contexte()
        };
        let c = selectionner_candidats(&recettes, &ctx, &prefs(0.5), &donnees, maintenant());
        let noms: Vec<&str> = c.iter().map(|c| c.recette.nom.as_str()).collect();
        // Le tofu n'utilise rien du frigo: écarté tant que d'autres le font.
        assert_eq!(noms, ["Poulet rôti", "Soupe"]);
        assert!((c[0].score.bonus_frigo - 2.0).abs() < 1e-6);
        assert!((c[1].score.bonus_frigo - 1.0).abs() < 1e-6);

        // Rien du frigo nulle part: repli sur toutes les recettes, sans bonus.
        let ctx = ContexteTirage {
            ingredients_frigo: vec!["kale".into()],
            top_n: 10,
            ..contexte()
        };
        let c = selectionner_candidats(&recettes, &ctx, &prefs(0.5), &donnees, maintenant());
        assert_eq!(c.len(), 3);
        assert!(c.iter().all(|c| c.score.bonus_frigo == 0.0));
    }
}
