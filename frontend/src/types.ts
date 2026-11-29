// Interfaces miroir exact des structs Rust de popote-core (même noms, mêmes
// champs en snake_case, tels que sérialisés par serde).
//
// Correspondances: Uuid → Uuid (string), DateTime<Utc> → DateHeure (ISO 8601),
// NaiveDate → DateIso (AAAA-MM-JJ), Option<T> → T | null, f32/u32/u8 → number.

export type Uuid = string;
export type DateHeure = string;
export type DateIso = string;

export const UUID_NUL: Uuid = "00000000-0000-0000-0000-000000000000";

// --- recette.rs -------------------------------------------------------------

export type Difficulte = "facile" | "moyen" | "difficile";

export interface Recette {
  id: Uuid;
  nom: string;
  portions_base: number;
  temps_prep_min: number | null;
  temps_cuisson_min: number | null;
  difficulte: Difficulte | null;
  notes_personnelles: string | null;
  evaluation: number | null;
  photo_path: string | null;
  score_fraicheur: number;
  categories: Uuid[];
  tags: Uuid[];
  carnets: Uuid[];
  ingredients: Ingredient[];
  etapes: Etape[];
  est_favori: boolean;
  envie_cuisiner: boolean;
  created_at: DateHeure;
  updated_at: DateHeure;
}

export interface RecetteSummary {
  id: Uuid;
  nom: string;
  portions_base: number;
  temps_prep_min: number | null;
  temps_cuisson_min: number | null;
  difficulte: Difficulte | null;
  evaluation: number | null;
  photo_path: string | null;
  score_fraicheur: number;
  categories: Uuid[];
  tags: Uuid[];
  est_favori: boolean;
  envie_cuisiner: boolean;
  carnets: Uuid[];
}

export interface Carnet {
  id: Uuid;
  nom: string;
  categories: Uuid[];
  tags: Uuid[];
}

export interface Ingredient {
  id: Uuid;
  recette_id: Uuid;
  nom: string;
  quantite: number | null;
  unite: string | null;
  est_principal: boolean;
  ordre: number;
}

export interface Etape {
  id: Uuid;
  recette_id: Uuid;
  ordre: number;
  description: string;
  preparable_avance: boolean;
  duree_conservation_h: number | null;
}

export interface Categorie {
  id: Uuid;
  nom: string;
}

export interface Tag {
  id: Uuid;
  nom: string;
}

export interface FiltreRecette {
  categories: Uuid[];
  tags: Uuid[];
  favoris_seulement: boolean;
  envie_seulement: boolean;
  recherche: string | null;
}

// --- planification.rs ---------------------------------------------------------

export type JourSemaine =
  | "lundi"
  | "mardi"
  | "mercredi"
  | "jeudi"
  | "vendredi"
  | "samedi"
  | "dimanche";

export type MomentRepas = "matin" | "midi" | "soir";

export interface GabaritSemaine {
  id: Uuid;
  nom: string;
  slots: SlotConfig[];
}

export interface SlotConfig {
  jour: JourSemaine;
  moment: MomentRepas;
  mode: ModeSlot;
  categories_autorisees: Uuid[];
  tags_autorises: Uuid[];
  frequence_min_jours: number | null;
  frequence_max_jours: number | null;
}

export type ModeSlot =
  | { type: "Inactif" }
  | { type: "Tirage" }
  | { type: "Batch"; slot_reference: [JourSemaine, MomentRepas] };

export interface PlanSemaine {
  id: Uuid;
  semaine: DateIso;
  gabarit_id: Uuid | null;
  slots: SlotPlan[];
  valide: boolean;
  created_at: DateHeure;
}

export interface PlanSemaineSummary {
  id: Uuid;
  semaine: DateIso;
  valide: boolean;
  nb_slots_planifies: number;
}

export interface SlotPlan {
  jour: JourSemaine;
  moment: MomentRepas;
  contenu: ContenuSlot;
  portions: number;
}

export type ContenuSlot =
  | { type: "Vide" }
  | { type: "Fixe"; recette_id: Uuid }
  | { type: "Propose"; recette_id: Uuid }
  | { type: "Note"; texte: string };

// --- scoring.rs ---------------------------------------------------------------

export type ResultatScoring = "accepte" | "refuse";

export type RaisonRejet = "type" | "duree" | "ingredient" | "repetition" | "autre";

export interface EvenementScoring {
  id: Uuid;
  recette_id: Uuid;
  timestamp: DateHeure;
  jour_semaine: number;
  moment: MomentRepas;
  semaine_mois: number;
  mois: number;
  temperature_c: number | null;
  resultat: ResultatScoring;
  raison_rejet: RaisonRejet | null;
}

export interface VetoIngredient {
  id: Uuid;
  terme: string;
  expire_le: DateIso;
  created_at: DateHeure;
}

export interface ContexteScoring {
  jour_semaine: number;
  moment: MomentRepas;
  temperature_c: number | null;
  semaine_mois: number;
  mois: number;
}

export interface ContexteTirage {
  slot_jour: number;
  slot_moment: MomentRepas;
  categories_autorisees: Uuid[];
  tags_autorises: Uuid[];
  frequence_min_jours: number | null;
  frequence_max_jours: number | null;
  recettes_deja_planifiees: Uuid[];
  temperature_c: number | null;
  /** Pluie prévue ce jour-là (bonus aux recettes « comfort » et « mijoté »). */
  pluie: boolean;
  vetos_actifs: string[];
  ingredients_frigo: string[];
  top_n: number;
}

// --- epicerie.rs --------------------------------------------------------------

export interface ListeEpicerie {
  id: Uuid;
  plan_id: Uuid;
  items: ItemEpicerie[];
  items_manuels: ItemManuel[];
  generated_at: DateHeure;
}

export interface ItemEpicerie {
  ingredient_nom: string;
  quantite_totale: number;
  unite: string | null;
  recettes_sources: Uuid[];
  coche: boolean;
  fusion_suggeree: boolean;
}

export interface ItemManuel {
  id: Uuid;
  texte: string;
  coche: boolean;
}

export interface ProfilUtilisateur {
  id: Uuid;
  nom: string;
  prefs: ProfilPrefs;
}

export interface ProfilPrefs {
  poids_chevauchement: number;
  /** Clé de l'API DeepL (traduction des recettes importées). */
  deepl_api_key: string | null;
  /** Favorise les recettes qui partagent des ingrédients frais avec la semaine. */
  minimiser_frais: boolean;
}

/** Recette importée (import/texte.rs), avec la langue détectée. */
export interface RecetteImportee {
  recette: Recette;
  /** Code ISO 639-1 (« fr », « en »…); null si le texte est trop court. */
  langue: string | null;
  /** Texte effectivement analysé (HTML réduit), à traduire au besoin. */
  texte_source: string;
}

// --- engine/ ------------------------------------------------------------------

export interface OptionsEpicerie {
  exclure_universels: boolean;
}

export interface PlanPrep {
  taches: TachePrep[];
}

export interface TachePrep {
  description: string;
  recettes_concernees: Uuid[];
  duree_conservation_h: number | null;
  ordre: number;
}

// --- météo (popote-app) -------------------------------------------------------

export interface LieuMeteo {
  nom: string;
  latitude: number;
  longitude: number;
}

/** Météo d'un jour (popote-app/src/meteo.rs). */
export interface MeteoJour {
  /** Température maximale prévue; `null` hors de l'horizon des prévisions. */
  temperature_c: number | null;
  pluie: boolean;
}

// --- import de fichier (popote-app) ---------------------------------------------

export type GenreFichier = "pdf" | "image";

export interface FichierImport {
  id: string;
  nom: string;
  genre: GenreFichier;
  nb_pages: number;
  /** Pages d'un PDF qui ont une couche texte (lues sans OCR). */
  pages_avec_texte: number[];
}

export interface LecturePages {
  texte: string;
  /** Pages lues par OCR. */
  pages_ocr: number[];
}
