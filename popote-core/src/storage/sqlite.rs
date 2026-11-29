//! Implémentation SQLite de [`CuisineStorage`].
//!
//! - UUID stockés en `TEXT` (format hyphenated);
//! - horodatages en `TEXT` ISO 8601 UTC à largeur fixe (microsecondes, `Z`),
//!   ce qui rend la comparaison de chaînes équivalente à la comparaison de dates;
//! - dates seules en `TEXT` `AAAA-MM-JJ`;
//! - structs complexes en JSON.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Mutex, MutexGuard};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, SecondsFormat, TimeDelta, Utc};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Type;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::models::{
    Carnet, Categorie, ContenuSlot, Difficulte, Etape, EvenementScoring, FiltreRecette,
    GabaritSemaine, Ingredient, ListeEpicerie, PlanSemaine, PlanSemaineSummary, ProfilUtilisateur,
    RaisonRejet, Recette, RecetteSummary, ResultatScoring, SlotPlan, Tag, ValeurInconnue,
    VetoIngredient,
};
use crate::storage::{migrations, CuisineStorage};
use crate::texte::normaliser;
use crate::{PopotError, Result};

const FORMAT_DATE: &str = "%Y-%m-%d";

/// Stockage SQLite. La connexion est protégée par un `Mutex` (usage
/// desktop mono-processus, 2 utilisateurs: aucune contention réelle).
pub struct SqliteCuisineStorage {
    conn: Mutex<Connection>,
}

impl SqliteCuisineStorage {
    /// Ouvre (ou crée) la base au chemin donné et applique les migrations.
    pub fn open(chemin: impl AsRef<Path>) -> Result<Self> {
        Self::initialiser(Connection::open(chemin)?)
    }

    /// Base en mémoire, pour les tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::initialiser(Connection::open_in_memory()?)
    }

    fn initialiser(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.create_scalar_function(
            "popote_normaliser",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let texte: Option<String> = ctx.get(0)?;
                Ok(texte.map(|t| normaliser(&t)))
            },
        )?;
        migrations::migrations().to_latest(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| PopotError::Verrou)
    }
}

// ---------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------

fn horodatage(dt: &DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Micros, true)
}

fn date_texte(d: &NaiveDate) -> String {
    d.format(FORMAT_DATE).to_string()
}

fn aujourdhui() -> NaiveDate {
    Local::now().date_naive()
}

fn lundi_de(d: NaiveDate) -> Result<NaiveDate> {
    let decalage = u64::from(d.weekday().num_days_from_monday());
    d.checked_sub_days(Days::new(decalage))
        .ok_or_else(|| PopotError::validation(format!("date hors limites: {d}")))
}

/// Horodatage `jours` jours avant maintenant, au format stocké.
fn seuil_jours(jours: u32) -> String {
    let seuil = TimeDelta::try_days(i64::from(jours))
        .and_then(|delta| Utc::now().checked_sub_signed(delta))
        .unwrap_or(DateTime::<Utc>::MIN_UTC);
    horodatage(&seuil)
}

fn id_ou_nouveau(id: Uuid) -> Uuid {
    if id.is_nil() {
        Uuid::new_v4()
    } else {
        id
    }
}

fn erreur_conversion<E>(idx: usize, e: E) -> rusqlite::Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, Box::new(e))
}

fn col_uuid(row: &Row<'_>, idx: usize) -> rusqlite::Result<Uuid> {
    let s: String = row.get(idx)?;
    Uuid::parse_str(&s).map_err(|e| erreur_conversion(idx, e))
}

fn col_opt_uuid(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<Uuid>> {
    let s: Option<String> = row.get(idx)?;
    s.map(|s| Uuid::parse_str(&s).map_err(|e| erreur_conversion(idx, e)))
        .transpose()
}

fn col_horodatage(row: &Row<'_>, idx: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = row.get(idx)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| erreur_conversion(idx, e))
}

fn col_date(row: &Row<'_>, idx: usize) -> rusqlite::Result<NaiveDate> {
    let s: String = row.get(idx)?;
    NaiveDate::parse_from_str(&s, FORMAT_DATE).map_err(|e| erreur_conversion(idx, e))
}

fn col_enum<T>(row: &Row<'_>, idx: usize) -> rusqlite::Result<T>
where
    T: FromStr<Err = ValeurInconnue>,
{
    let s: String = row.get(idx)?;
    s.parse().map_err(|e| erreur_conversion(idx, e))
}

fn col_opt_enum<T>(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<T>>
where
    T: FromStr<Err = ValeurInconnue>,
{
    let s: Option<String> = row.get(idx)?;
    s.map(|s| s.parse().map_err(|e| erreur_conversion(idx, e)))
        .transpose()
}

fn col_json<T: DeserializeOwned>(row: &Row<'_>, idx: usize) -> rusqlite::Result<T> {
    let s: String = row.get(idx)?;
    serde_json::from_str(&s).map_err(|e| erreur_conversion(idx, e))
}

/// Échappe `%`, `_` et `\` pour un motif `LIKE … ESCAPE '\'`.
fn echapper_like(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    for c in texte.chars() {
        if matches!(c, '%' | '_' | '\\') {
            sortie.push('\\');
        }
        sortie.push(c);
    }
    sortie
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

fn sans_doublons(ids: &[Uuid]) -> Vec<Uuid> {
    let mut vus = Vec::with_capacity(ids.len());
    for id in ids {
        if !vus.contains(id) {
            vus.push(*id);
        }
    }
    vus
}

// ---------------------------------------------------------------------------
// Lecture de lignes
// ---------------------------------------------------------------------------

const COLONNES_RECETTE: &str = "id, nom, portions_base, temps_prep_min, temps_cuisson_min, \
     difficulte, notes_personnelles, evaluation, photo_path, score_fraicheur, est_favori, envie_cuisiner, \
     created_at, updated_at";

fn lire_recette(row: &Row<'_>) -> rusqlite::Result<Recette> {
    Ok(Recette {
        id: col_uuid(row, 0)?,
        nom: row.get(1)?,
        portions_base: row.get(2)?,
        temps_prep_min: row.get(3)?,
        temps_cuisson_min: row.get(4)?,
        difficulte: col_opt_enum::<Difficulte>(row, 5)?,
        notes_personnelles: row.get(6)?,
        evaluation: row.get(7)?,
        photo_path: row.get(8)?,
        score_fraicheur: row.get(9)?,
        est_favori: row.get(10)?,
        envie_cuisiner: row.get(11)?,
        created_at: col_horodatage(row, 12)?,
        updated_at: col_horodatage(row, 13)?,
        categories: Vec::new(),
        tags: Vec::new(),
        carnets: Vec::new(),
        ingredients: Vec::new(),
        etapes: Vec::new(),
    })
}

const COLONNES_RECETTE_SUMMARY: &str = "id, nom, portions_base, temps_prep_min, \
     temps_cuisson_min, difficulte, evaluation, photo_path, score_fraicheur, est_favori, \
     envie_cuisiner";

fn lire_recette_summary(row: &Row<'_>) -> rusqlite::Result<RecetteSummary> {
    Ok(RecetteSummary {
        id: col_uuid(row, 0)?,
        nom: row.get(1)?,
        portions_base: row.get(2)?,
        temps_prep_min: row.get(3)?,
        temps_cuisson_min: row.get(4)?,
        difficulte: col_opt_enum::<Difficulte>(row, 5)?,
        evaluation: row.get(6)?,
        photo_path: row.get(7)?,
        score_fraicheur: row.get(8)?,
        est_favori: row.get(9)?,
        envie_cuisiner: row.get(10)?,
        categories: Vec::new(),
        tags: Vec::new(),
        carnets: Vec::new(),
    })
}

fn lire_ingredient(row: &Row<'_>) -> rusqlite::Result<Ingredient> {
    Ok(Ingredient {
        id: col_uuid(row, 0)?,
        recette_id: col_uuid(row, 1)?,
        nom: row.get(2)?,
        quantite: row.get(3)?,
        unite: row.get(4)?,
        est_principal: row.get(5)?,
        ordre: row.get(6)?,
    })
}

fn lire_etape(row: &Row<'_>) -> rusqlite::Result<Etape> {
    Ok(Etape {
        id: col_uuid(row, 0)?,
        recette_id: col_uuid(row, 1)?,
        ordre: row.get(2)?,
        description: row.get(3)?,
        preparable_avance: row.get(4)?,
        duree_conservation_h: row.get(5)?,
    })
}

const COLONNES_PLAN: &str = "id, semaine, gabarit_id, slots, valide, created_at";

fn lire_plan(row: &Row<'_>) -> rusqlite::Result<PlanSemaine> {
    Ok(PlanSemaine {
        id: col_uuid(row, 0)?,
        semaine: col_date(row, 1)?,
        gabarit_id: col_opt_uuid(row, 2)?,
        slots: col_json(row, 3)?,
        valide: row.get(4)?,
        created_at: col_horodatage(row, 5)?,
    })
}

fn lire_gabarit(row: &Row<'_>) -> rusqlite::Result<GabaritSemaine> {
    Ok(GabaritSemaine {
        id: col_uuid(row, 0)?,
        nom: row.get(1)?,
        slots: col_json(row, 2)?,
    })
}

const COLONNES_EVENEMENT: &str = "id, recette_id, timestamp, jour_semaine, moment, \
     semaine_mois, mois, temperature_c, resultat, raison_rejet";

fn lire_evenement(row: &Row<'_>) -> rusqlite::Result<EvenementScoring> {
    Ok(EvenementScoring {
        id: col_uuid(row, 0)?,
        recette_id: col_uuid(row, 1)?,
        timestamp: col_horodatage(row, 2)?,
        jour_semaine: row.get(3)?,
        moment: row.get(4)?,
        semaine_mois: row.get(5)?,
        mois: row.get(6)?,
        temperature_c: row.get(7)?,
        resultat: col_enum::<ResultatScoring>(row, 8)?,
        raison_rejet: col_opt_enum::<RaisonRejet>(row, 9)?,
    })
}

fn lire_veto(row: &Row<'_>) -> rusqlite::Result<VetoIngredient> {
    Ok(VetoIngredient {
        id: col_uuid(row, 0)?,
        terme: row.get(1)?,
        expire_le: col_date(row, 2)?,
        created_at: col_horodatage(row, 3)?,
    })
}

fn lire_liste_epicerie(row: &Row<'_>) -> rusqlite::Result<ListeEpicerie> {
    Ok(ListeEpicerie {
        id: col_uuid(row, 0)?,
        plan_id: col_uuid(row, 1)?,
        items: col_json(row, 2)?,
        items_manuels: col_json(row, 3)?,
        generated_at: col_horodatage(row, 4)?,
    })
}

fn lire_profil(row: &Row<'_>) -> rusqlite::Result<ProfilUtilisateur> {
    Ok(ProfilUtilisateur {
        id: col_uuid(row, 0)?,
        nom: row.get(1)?,
        prefs: col_json(row, 2)?,
    })
}

/// Charge une liste d'UUID (colonne 0) pour un paramètre unique.
fn charger_ids(conn: &Connection, sql: &str, parametre: &str) -> Result<Vec<Uuid>> {
    let mut stmt = conn.prepare(sql)?;
    let ids = stmt
        .query_map([parametre], |r| col_uuid(r, 0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// Charge une table d'association `(recette_id, autre_id)` en dictionnaire.
fn charger_associations(conn: &Connection, sql: &str) -> Result<HashMap<Uuid, Vec<Uuid>>> {
    let mut stmt = conn.prepare(sql)?;
    let paires = stmt.query_map([], |r| Ok((col_uuid(r, 0)?, col_uuid(r, 1)?)))?;
    let mut map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for paire in paires {
        let (recette_id, autre_id) = paire?;
        map.entry(recette_id).or_default().push(autre_id);
    }
    Ok(map)
}

/// Charge tous les carnets avec leurs catégories et tags, triés par nom.
fn charger_carnets(conn: &Connection) -> Result<Vec<Carnet>> {
    let mut stmt =
        conn.prepare("SELECT id, nom FROM carnets ORDER BY popote_normaliser(nom), id")?;
    let mut carnets = stmt
        .query_map([], |r| {
            Ok(Carnet {
                id: col_uuid(r, 0)?,
                nom: r.get(1)?,
                categories: Vec::new(),
                tags: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut categories = charger_associations(
        conn,
        "SELECT carnet_id, categorie_id FROM carnets_categories",
    )?;
    let mut tags = charger_associations(conn, "SELECT carnet_id, tag_id FROM carnets_tags")?;
    for carnet in &mut carnets {
        carnet.categories = categories.remove(&carnet.id).unwrap_or_default();
        carnet.tags = tags.remove(&carnet.id).unwrap_or_default();
    }
    Ok(carnets)
}

/// Ids des carnets qui retiennent une recette portant ces catégories et tags.
fn carnets_de(carnets: &[Carnet], categories: &[Uuid], tags: &[Uuid]) -> Vec<Uuid> {
    carnets
        .iter()
        .filter(|c| c.contient(categories, tags))
        .map(|c| c.id)
        .collect()
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn valider_recette(r: &Recette) -> Result<()> {
    if r.nom.trim().is_empty() {
        return Err(PopotError::validation("le nom de la recette est vide"));
    }
    if r.portions_base == 0 {
        return Err(PopotError::validation("portions_base doit être au moins 1"));
    }
    if let Some(note) = r.evaluation {
        if !(1..=5).contains(&note) {
            return Err(PopotError::validation(format!(
                "évaluation hors de l'intervalle 1-5: {note}"
            )));
        }
    }
    if r.ingredients.iter().any(|i| i.nom.trim().is_empty()) {
        return Err(PopotError::validation("un ingrédient n'a pas de nom"));
    }
    if r.etapes.iter().any(|e| e.description.trim().is_empty()) {
        return Err(PopotError::validation("une étape n'a pas de description"));
    }
    Ok(())
}

fn valider_evenement(e: &EvenementScoring) -> Result<()> {
    if e.jour_semaine > 6 {
        return Err(PopotError::validation(format!(
            "jour_semaine hors de l'intervalle 0-6: {}",
            e.jour_semaine
        )));
    }
    if !matches!(e.moment.as_str(), "matin" | "midi" | "soir") {
        return Err(PopotError::validation(format!(
            "moment inconnu: {}",
            e.moment
        )));
    }
    if !(1..=5).contains(&e.semaine_mois) {
        return Err(PopotError::validation(format!(
            "semaine_mois hors de l'intervalle 1-5: {}",
            e.semaine_mois
        )));
    }
    if !(1..=12).contains(&e.mois) {
        return Err(PopotError::validation(format!(
            "mois hors de l'intervalle 1-12: {}",
            e.mois
        )));
    }
    Ok(())
}

fn nom_non_vide<'a>(nom: &'a str, entite: &str) -> Result<&'a str> {
    let nom = nom.trim();
    if nom.is_empty() {
        return Err(PopotError::validation(format!(
            "le nom du/de la {entite} est vide"
        )));
    }
    Ok(nom)
}

// ---------------------------------------------------------------------------
// Opérations partagées
// ---------------------------------------------------------------------------

impl SqliteCuisineStorage {
    /// Insère un nom dans `categories` ou `tags` s'il n'existe pas déjà
    /// (comparaison normalisée) et retourne l'id.
    fn save_nom_unique(&self, table: &'static str, nom: &str) -> Result<Uuid> {
        let conn = self.conn()?;
        let existant = conn
            .query_row(
                &format!(
                    "SELECT id FROM {table} WHERE popote_normaliser(nom) = popote_normaliser(?1)"
                ),
                [nom],
                |r| col_uuid(r, 0),
            )
            .optional()?;
        if let Some(id) = existant {
            return Ok(id);
        }
        let id = Uuid::new_v4();
        conn.execute(
            &format!("INSERT INTO {table} (id, nom) VALUES (?1, ?2)"),
            params![id.to_string(), nom],
        )?;
        Ok(id)
    }

    fn list_evenements(&self, sql: &str, parametres: &[String]) -> Result<Vec<EvenementScoring>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(sql)?;
        let evenements = stmt
            .query_map(params_from_iter(parametres.iter()), lire_evenement)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(evenements)
    }
}

// ---------------------------------------------------------------------------
// Implémentation du trait
// ---------------------------------------------------------------------------

impl CuisineStorage for SqliteCuisineStorage {
    // --- Recettes ---------------------------------------------------------

    fn get_recette(&self, id: Uuid) -> Result<Recette> {
        let conn = self.conn()?;
        let id_texte = id.to_string();
        let mut recette = conn
            .query_row(
                &format!("SELECT {COLONNES_RECETTE} FROM recettes WHERE id = ?1"),
                [&id_texte],
                lire_recette,
            )
            .optional()?
            .ok_or_else(|| PopotError::introuvable("recette", id))?;

        recette.categories = charger_ids(
            &conn,
            "SELECT categorie_id FROM recettes_categories WHERE recette_id = ?1",
            &id_texte,
        )?;
        recette.tags = charger_ids(
            &conn,
            "SELECT tag_id FROM recettes_tags WHERE recette_id = ?1",
            &id_texte,
        )?;
        recette.carnets = carnets_de(&charger_carnets(&conn)?, &recette.categories, &recette.tags);

        let mut stmt = conn.prepare(
            "SELECT id, recette_id, nom, quantite, unite, est_principal, ordre \
             FROM ingredients WHERE recette_id = ?1 ORDER BY ordre, rowid",
        )?;
        recette.ingredients = stmt
            .query_map([&id_texte], lire_ingredient)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut stmt = conn.prepare(
            "SELECT id, recette_id, ordre, description, preparable_avance, duree_conservation_h \
             FROM etapes WHERE recette_id = ?1 ORDER BY ordre, rowid",
        )?;
        recette.etapes = stmt
            .query_map([&id_texte], lire_etape)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(recette)
    }

    fn list_recettes(&self, filtre: &FiltreRecette) -> Result<Vec<RecetteSummary>> {
        let mut sql = format!("SELECT {COLONNES_RECETTE_SUMMARY} FROM recettes r WHERE 1 = 1");
        let mut parametres: Vec<String> = Vec::new();

        if filtre.favoris_seulement {
            sql.push_str(" AND r.est_favori = 1");
        }
        if filtre.envie_seulement {
            sql.push_str(" AND r.envie_cuisiner = 1");
        }
        if !filtre.categories.is_empty() {
            sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM recettes_categories rc \
                 WHERE rc.recette_id = r.id AND rc.categorie_id IN ({}))",
                placeholders(filtre.categories.len())
            ));
            parametres.extend(filtre.categories.iter().map(Uuid::to_string));
        }
        if !filtre.tags.is_empty() {
            sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM recettes_tags rt \
                 WHERE rt.recette_id = r.id AND rt.tag_id IN ({}))",
                placeholders(filtre.tags.len())
            ));
            parametres.extend(filtre.tags.iter().map(Uuid::to_string));
        }
        if let Some(recherche) = filtre.recherche.as_deref() {
            let recherche = normaliser(recherche);
            if !recherche.is_empty() {
                let motif = format!("%{}%", echapper_like(&recherche));
                sql.push_str(
                    " AND (popote_normaliser(r.nom) LIKE ? ESCAPE '\\' \
                     OR EXISTS (SELECT 1 FROM ingredients i WHERE i.recette_id = r.id \
                     AND popote_normaliser(i.nom) LIKE ? ESCAPE '\\'))",
                );
                parametres.push(motif.clone());
                parametres.push(motif);
            }
        }
        sql.push_str(" ORDER BY popote_normaliser(r.nom), r.id");

        let conn = self.conn()?;
        let mut stmt = conn.prepare(&sql)?;
        let mut recettes = stmt
            .query_map(params_from_iter(parametres.iter()), lire_recette_summary)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut categories = charger_associations(
            &conn,
            "SELECT recette_id, categorie_id FROM recettes_categories",
        )?;
        let mut tags = charger_associations(&conn, "SELECT recette_id, tag_id FROM recettes_tags")?;
        let carnets = charger_carnets(&conn)?;
        for recette in &mut recettes {
            recette.categories = categories.remove(&recette.id).unwrap_or_default();
            recette.tags = tags.remove(&recette.id).unwrap_or_default();
            recette.carnets = carnets_de(&carnets, &recette.categories, &recette.tags);
        }
        Ok(recettes)
    }

    fn save_recette(&self, recette: &Recette) -> Result<Uuid> {
        valider_recette(recette)?;
        let id = id_ou_nouveau(recette.id);
        let id_texte = id.to_string();

        let mut conn = self.conn()?;
        let tx = conn.transaction()?;

        // created_at n'est jamais écrasé lors d'une mise à jour.
        tx.execute(
            "INSERT INTO recettes (id, nom, portions_base, temps_prep_min, temps_cuisson_min, \
                 difficulte, notes_personnelles, evaluation, photo_path, score_fraicheur, est_favori, \
                 envie_cuisiner, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14) \
             ON CONFLICT(id) DO UPDATE SET \
                 nom = excluded.nom, \
                 portions_base = excluded.portions_base, \
                 temps_prep_min = excluded.temps_prep_min, \
                 temps_cuisson_min = excluded.temps_cuisson_min, \
                 difficulte = excluded.difficulte, \
                 notes_personnelles = excluded.notes_personnelles, \
                 evaluation = excluded.evaluation, \
                 photo_path = excluded.photo_path, \
                 score_fraicheur = excluded.score_fraicheur, \
                 est_favori = excluded.est_favori, \
                 envie_cuisiner = excluded.envie_cuisiner, \
                 updated_at = excluded.updated_at",
            params![
                id_texte,
                recette.nom.trim(),
                recette.portions_base,
                recette.temps_prep_min,
                recette.temps_cuisson_min,
                recette.difficulte.map(|d| d.as_str()),
                recette.notes_personnelles,
                recette.evaluation,
                recette.photo_path,
                recette.score_fraicheur,
                recette.est_favori,
                recette.envie_cuisiner,
                horodatage(&recette.created_at),
                horodatage(&Utc::now()),
            ],
        )?;

        // Les enfants sont remplacés en bloc.
        tx.execute(
            "DELETE FROM recettes_categories WHERE recette_id = ?1",
            [&id_texte],
        )?;
        tx.execute(
            "DELETE FROM recettes_tags WHERE recette_id = ?1",
            [&id_texte],
        )?;
        tx.execute("DELETE FROM ingredients WHERE recette_id = ?1", [&id_texte])?;
        tx.execute("DELETE FROM etapes WHERE recette_id = ?1", [&id_texte])?;

        for categorie_id in sans_doublons(&recette.categories) {
            tx.execute(
                "INSERT INTO recettes_categories (recette_id, categorie_id) VALUES (?1, ?2)",
                params![id_texte, categorie_id.to_string()],
            )?;
        }
        for tag_id in sans_doublons(&recette.tags) {
            tx.execute(
                "INSERT INTO recettes_tags (recette_id, tag_id) VALUES (?1, ?2)",
                params![id_texte, tag_id.to_string()],
            )?;
        }
        for ingredient in &recette.ingredients {
            tx.execute(
                "INSERT INTO ingredients (id, recette_id, nom, quantite, unite, est_principal, ordre) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id_ou_nouveau(ingredient.id).to_string(),
                    id_texte,
                    ingredient.nom.trim(),
                    ingredient.quantite,
                    ingredient.unite,
                    ingredient.est_principal,
                    ingredient.ordre,
                ],
            )?;
        }
        for etape in &recette.etapes {
            tx.execute(
                "INSERT INTO etapes (id, recette_id, ordre, description, preparable_avance, \
                     duree_conservation_h) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id_ou_nouveau(etape.id).to_string(),
                    id_texte,
                    etape.ordre,
                    etape.description,
                    etape.preparable_avance,
                    etape.duree_conservation_h,
                ],
            )?;
        }

        tx.commit()?;
        Ok(id)
    }

    fn delete_recette(&self, id: Uuid) -> Result<()> {
        let conn = self.conn()?;
        let supprimees = conn.execute("DELETE FROM recettes WHERE id = ?1", [id.to_string()])?;
        if supprimees == 0 {
            return Err(PopotError::introuvable("recette", id));
        }
        Ok(())
    }

    // --- Catégories et tags -----------------------------------------------

    fn list_categories(&self) -> Result<Vec<Categorie>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT id, nom FROM categories ORDER BY popote_normaliser(nom)")?;
        let categories = stmt
            .query_map([], |r| {
                Ok(Categorie {
                    id: col_uuid(r, 0)?,
                    nom: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(categories)
    }

    fn save_categorie(&self, nom: &str) -> Result<Uuid> {
        let nom = nom_non_vide(nom, "catégorie")?;
        self.save_nom_unique("categories", nom)
    }

    fn list_tags(&self) -> Result<Vec<Tag>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id, nom FROM tags ORDER BY popote_normaliser(nom)")?;
        let tags = stmt
            .query_map([], |r| {
                Ok(Tag {
                    id: col_uuid(r, 0)?,
                    nom: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(tags)
    }

    fn save_tag(&self, nom: &str) -> Result<Uuid> {
        let nom = nom_non_vide(nom, "tag")?;
        self.save_nom_unique("tags", nom)
    }

    fn list_carnets(&self) -> Result<Vec<Carnet>> {
        let conn = self.conn()?;
        charger_carnets(&conn)
    }

    fn get_carnet(&self, id: Uuid) -> Result<Carnet> {
        let conn = self.conn()?;
        let id_texte = id.to_string();
        let mut carnet = conn
            .query_row(
                "SELECT id, nom FROM carnets WHERE id = ?1",
                [&id_texte],
                |r| {
                    Ok(Carnet {
                        id: col_uuid(r, 0)?,
                        nom: r.get(1)?,
                        categories: Vec::new(),
                        tags: Vec::new(),
                    })
                },
            )
            .optional()?
            .ok_or_else(|| PopotError::introuvable("carnet", id))?;
        carnet.categories = charger_ids(
            &conn,
            "SELECT categorie_id FROM carnets_categories WHERE carnet_id = ?1",
            &id_texte,
        )?;
        carnet.tags = charger_ids(
            &conn,
            "SELECT tag_id FROM carnets_tags WHERE carnet_id = ?1",
            &id_texte,
        )?;
        Ok(carnet)
    }

    fn save_carnet(&self, carnet: &Carnet) -> Result<Uuid> {
        let nom = nom_non_vide(&carnet.nom, "carnet")?;
        let id = id_ou_nouveau(carnet.id);
        let id_texte = id.to_string();

        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO carnets (id, nom) VALUES (?1, ?2) \
             ON CONFLICT(id) DO UPDATE SET nom = excluded.nom",
            params![id_texte, nom],
        )?;
        tx.execute(
            "DELETE FROM carnets_categories WHERE carnet_id = ?1",
            [&id_texte],
        )?;
        tx.execute("DELETE FROM carnets_tags WHERE carnet_id = ?1", [&id_texte])?;
        for categorie_id in sans_doublons(&carnet.categories) {
            tx.execute(
                "INSERT INTO carnets_categories (carnet_id, categorie_id) VALUES (?1, ?2)",
                params![id_texte, categorie_id.to_string()],
            )?;
        }
        for tag_id in sans_doublons(&carnet.tags) {
            tx.execute(
                "INSERT INTO carnets_tags (carnet_id, tag_id) VALUES (?1, ?2)",
                params![id_texte, tag_id.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    fn delete_carnet(&self, id: Uuid) -> Result<()> {
        let conn = self.conn()?;
        let supprimes = conn.execute("DELETE FROM carnets WHERE id = ?1", [id.to_string()])?;
        if supprimes == 0 {
            return Err(PopotError::introuvable("carnet", id));
        }
        Ok(())
    }

    // --- Plan de semaine --------------------------------------------------

    /// Accepte n'importe quel jour de la semaine visée: la date est ramenée
    /// au lundi correspondant.
    fn get_plan_semaine(&self, semaine: NaiveDate) -> Result<Option<PlanSemaine>> {
        let lundi = lundi_de(semaine)?;
        let conn = self.conn()?;
        let plan = conn
            .query_row(
                &format!("SELECT {COLONNES_PLAN} FROM plans_semaine WHERE semaine = ?1"),
                [date_texte(&lundi)],
                lire_plan,
            )
            .optional()?;
        Ok(plan)
    }

    fn list_plans_semaine(&self) -> Result<Vec<PlanSemaineSummary>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, semaine, valide, slots FROM plans_semaine ORDER BY semaine DESC",
        )?;
        let plans = stmt
            .query_map([], |r| {
                let slots: Vec<SlotPlan> = col_json(r, 3)?;
                let planifies = slots
                    .iter()
                    .filter(|s| s.contenu != ContenuSlot::Vide)
                    .count();
                Ok(PlanSemaineSummary {
                    id: col_uuid(r, 0)?,
                    semaine: col_date(r, 1)?,
                    valide: r.get(2)?,
                    nb_slots_planifies: u32::try_from(planifies)
                        .map_err(|e| erreur_conversion(3, e))?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(plans)
    }

    /// `plan.semaine` doit être un lundi. Un seul plan par semaine: sauver un
    /// plan d'id différent pour une semaine déjà planifiée est refusé.
    fn save_plan_semaine(&self, plan: &PlanSemaine) -> Result<()> {
        if lundi_de(plan.semaine)? != plan.semaine {
            return Err(PopotError::validation(format!(
                "la semaine d'un plan doit être un lundi: {}",
                plan.semaine
            )));
        }
        if plan.id.is_nil() {
            return Err(PopotError::validation(
                "un plan de semaine doit avoir un id",
            ));
        }
        let id_texte = plan.id.to_string();
        let semaine_texte = date_texte(&plan.semaine);

        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let autre: Option<String> = tx
            .query_row(
                "SELECT id FROM plans_semaine WHERE semaine = ?1 AND id <> ?2",
                [&semaine_texte, &id_texte],
                |r| r.get(0),
            )
            .optional()?;
        if autre.is_some() {
            return Err(PopotError::validation(format!(
                "un autre plan existe déjà pour la semaine du {semaine_texte}"
            )));
        }
        tx.execute(
            "INSERT INTO plans_semaine (id, semaine, gabarit_id, slots, valide, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT(id) DO UPDATE SET \
                 semaine = excluded.semaine, \
                 gabarit_id = excluded.gabarit_id, \
                 slots = excluded.slots, \
                 valide = excluded.valide",
            params![
                id_texte,
                semaine_texte,
                plan.gabarit_id.map(|g| g.to_string()),
                serde_json::to_string(&plan.slots)?,
                plan.valide,
                horodatage(&plan.created_at),
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    // --- Gabarits ---------------------------------------------------------

    fn list_gabarits(&self) -> Result<Vec<GabaritSemaine>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, nom, slots FROM gabarits_semaine ORDER BY popote_normaliser(nom)",
        )?;
        let gabarits = stmt
            .query_map([], lire_gabarit)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(gabarits)
    }

    fn get_gabarit(&self, id: Uuid) -> Result<GabaritSemaine> {
        let conn = self.conn()?;
        conn.query_row(
            "SELECT id, nom, slots FROM gabarits_semaine WHERE id = ?1",
            [id.to_string()],
            lire_gabarit,
        )
        .optional()?
        .ok_or_else(|| PopotError::introuvable("gabarit", id))
    }

    fn save_gabarit(&self, gabarit: &GabaritSemaine) -> Result<Uuid> {
        let nom = nom_non_vide(&gabarit.nom, "gabarit")?;
        let id = id_ou_nouveau(gabarit.id);
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO gabarits_semaine (id, nom, slots) VALUES (?1, ?2, ?3) \
             ON CONFLICT(id) DO UPDATE SET nom = excluded.nom, slots = excluded.slots",
            params![id.to_string(), nom, serde_json::to_string(&gabarit.slots)?],
        )?;
        Ok(id)
    }

    /// Les plans issus de ce gabarit sont conservés; leur `gabarit_id` est
    /// remis à `NULL`.
    fn delete_gabarit(&self, id: Uuid) -> Result<()> {
        let id_texte = id.to_string();
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE plans_semaine SET gabarit_id = NULL WHERE gabarit_id = ?1",
            [&id_texte],
        )?;
        let supprimes = tx.execute("DELETE FROM gabarits_semaine WHERE id = ?1", [&id_texte])?;
        if supprimes == 0 {
            return Err(PopotError::introuvable("gabarit", id));
        }
        tx.commit()?;
        Ok(())
    }

    // --- Scoring et historique --------------------------------------------

    fn save_evenement_scoring(&self, evt: &EvenementScoring) -> Result<()> {
        valider_evenement(evt)?;
        let conn = self.conn()?;
        conn.execute(
            &format!(
                "INSERT INTO evenements_scoring ({COLONNES_EVENEMENT}) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
            ),
            params![
                id_ou_nouveau(evt.id).to_string(),
                evt.recette_id.to_string(),
                horodatage(&evt.timestamp),
                evt.jour_semaine,
                evt.moment,
                evt.semaine_mois,
                evt.mois,
                evt.temperature_c,
                evt.resultat.as_str(),
                evt.raison_rejet.map(|r| r.as_str()),
            ],
        )?;
        Ok(())
    }

    /// Événements de la recette des `jours` derniers jours, du plus récent au
    /// plus ancien.
    fn get_historique_recette(
        &self,
        recette_id: Uuid,
        jours: u32,
    ) -> Result<Vec<EvenementScoring>> {
        self.list_evenements(
            &format!(
                "SELECT {COLONNES_EVENEMENT} FROM evenements_scoring \
                 WHERE recette_id = ?1 AND timestamp >= ?2 ORDER BY timestamp DESC"
            ),
            &[recette_id.to_string(), seuil_jours(jours)],
        )
    }

    /// Tous les événements des `jours` derniers jours, du plus récent au plus
    /// ancien.
    fn get_evenements_scoring_recents(&self, jours: u32) -> Result<Vec<EvenementScoring>> {
        self.list_evenements(
            &format!(
                "SELECT {COLONNES_EVENEMENT} FROM evenements_scoring \
                 WHERE timestamp >= ?1 ORDER BY timestamp DESC"
            ),
            &[seuil_jours(jours)],
        )
    }

    // --- Vetos ------------------------------------------------------------

    /// Vetos dont la date d'expiration (incluse) n'est pas passée, en date
    /// locale.
    fn list_vetos_actifs(&self) -> Result<Vec<VetoIngredient>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, terme, expire_le, created_at FROM vetos_ingredients \
             WHERE expire_le >= ?1 ORDER BY expire_le, terme",
        )?;
        let vetos = stmt
            .query_map([date_texte(&aujourdhui())], lire_veto)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(vetos)
    }

    fn save_veto(&self, veto: &VetoIngredient) -> Result<Uuid> {
        let terme = veto.terme.trim();
        if terme.is_empty() {
            return Err(PopotError::validation("le terme du veto est vide"));
        }
        let id = id_ou_nouveau(veto.id);
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO vetos_ingredients (id, terme, expire_le, created_at) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(id) DO UPDATE SET terme = excluded.terme, expire_le = excluded.expire_le",
            params![
                id.to_string(),
                terme,
                date_texte(&veto.expire_le),
                horodatage(&veto.created_at),
            ],
        )?;
        Ok(id)
    }

    fn delete_veto(&self, id: Uuid) -> Result<()> {
        let conn = self.conn()?;
        let supprimes = conn.execute(
            "DELETE FROM vetos_ingredients WHERE id = ?1",
            [id.to_string()],
        )?;
        if supprimes == 0 {
            return Err(PopotError::introuvable("veto", id));
        }
        Ok(())
    }

    fn purge_vetos_expires(&self) -> Result<u32> {
        let conn = self.conn()?;
        let purges = conn.execute(
            "DELETE FROM vetos_ingredients WHERE expire_le < ?1",
            [date_texte(&aujourdhui())],
        )?;
        u32::try_from(purges).map_err(|_| PopotError::validation("trop de vetos purgés"))
    }

    // --- Épicerie ---------------------------------------------------------

    fn get_liste_epicerie(&self, plan_id: Uuid) -> Result<Option<ListeEpicerie>> {
        let conn = self.conn()?;
        let liste = conn
            .query_row(
                "SELECT id, plan_id, items, items_manuels, generated_at \
                 FROM listes_epicerie WHERE plan_id = ?1",
                [plan_id.to_string()],
                lire_liste_epicerie,
            )
            .optional()?;
        Ok(liste)
    }

    /// Une seule liste par plan: sauver une liste pour un plan qui en a déjà
    /// une la remplace.
    fn save_liste_epicerie(&self, liste: &ListeEpicerie) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO listes_epicerie (id, plan_id, items, items_manuels, generated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(plan_id) DO UPDATE SET \
                 id = excluded.id, \
                 items = excluded.items, \
                 items_manuels = excluded.items_manuels, \
                 generated_at = excluded.generated_at",
            params![
                id_ou_nouveau(liste.id).to_string(),
                liste.plan_id.to_string(),
                serde_json::to_string(&liste.items)?,
                serde_json::to_string(&liste.items_manuels)?,
                horodatage(&liste.generated_at),
            ],
        )?;
        Ok(())
    }

    // --- Profils utilisateurs ---------------------------------------------

    fn list_profils(&self) -> Result<Vec<ProfilUtilisateur>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT id, nom, prefs FROM profils_utilisateurs ORDER BY id")?;
        let profils = stmt
            .query_map([], lire_profil)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(profils)
    }

    fn get_profil(&self, id: Uuid) -> Result<ProfilUtilisateur> {
        let conn = self.conn()?;
        conn.query_row(
            "SELECT id, nom, prefs FROM profils_utilisateurs WHERE id = ?1",
            [id.to_string()],
            lire_profil,
        )
        .optional()?
        .ok_or_else(|| PopotError::introuvable("profil", id))
    }

    fn save_profil(&self, profil: &ProfilUtilisateur) -> Result<Uuid> {
        let nom = nom_non_vide(&profil.nom, "profil")?;
        let id = id_ou_nouveau(profil.id);
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO profils_utilisateurs (id, nom, prefs) VALUES (?1, ?2, ?3) \
             ON CONFLICT(id) DO UPDATE SET nom = excluded.nom, prefs = excluded.prefs",
            params![id.to_string(), nom, serde_json::to_string(&profil.prefs)?],
        )?;
        Ok(id)
    }
}
