// Wrappers typés des commandes Tauri. Les vues n'appellent jamais `invoke`
// directement: tout passe par ce module.
//
// Les arguments sont passés en camelCase (`planId`): Tauri les convertit vers
// les paramètres snake_case des commandes Rust.

import type {
  Carnet,
  Categorie,
  ContexteTirage,
  EvenementScoring,
  FichierImport,
  FiltreRecette,
  GabaritSemaine,
  LieuMeteo,
  LecturePages,
  ListeEpicerie,
  MeteoJour,
  OptionsEpicerie,
  PlanPrep,
  PlanSemaine,
  PlanSemaineSummary,
  ProfilUtilisateur,
  Recette,
  RecetteImportee,
  RecetteSummary,
  Tag,
  Uuid,
  VetoIngredient,
  DateIso,
} from "./types.js";

type Arguments = Record<string, unknown>;

interface OptionsInvoke {
  headers?: Record<string, string>;
}

interface TauriGlobal {
  core: {
    invoke<T>(commande: string, args?: Arguments | Uint8Array, options?: OptionsInvoke): Promise<T>;
    convertFileSrc(chemin: string, protocole?: string): string;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

/** Erreur remontée par une commande (message lisible, en français). */
export class ErreurPopote extends Error {
  constructor(
    message: string,
    readonly commande: string,
  ) {
    super(message);
    this.name = "ErreurPopote";
  }
}

async function appeler<T>(
  commande: string,
  args?: Arguments | Uint8Array,
  options?: OptionsInvoke,
): Promise<T> {
  const tauri = window.__TAURI__;
  if (!tauri) {
    throw new ErreurPopote("Popote doit être lancée dans l'application (Tauri introuvable).", commande);
  }
  try {
    return await tauri.core.invoke<T>(commande, args, options);
  } catch (e) {
    const message = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    throw new ErreurPopote(message, commande);
  }
}

// --- Recettes -----------------------------------------------------------------

export const listRecettes = (filtre?: Partial<FiltreRecette>): Promise<RecetteSummary[]> =>
  appeler("popote_list_recettes", { filtre: filtre ?? null });

export const getRecette = (id: Uuid): Promise<Recette> => appeler("popote_get_recette", { id });

/** Retourne l'id de la recette (créé si `recette.id` est nul). */
export const saveRecette = (recette: Recette): Promise<Uuid> =>
  appeler("popote_save_recette", { recette });

export const deleteRecette = (id: Uuid): Promise<void> => appeler("popote_delete_recette", { id });

/**
 * Ouvre le sélecteur natif et enregistre l'image choisie comme photo de la
 * recette (déjà sauvegardée). Retourne le nouveau chemin, ou l'actuel
 * (éventuellement `null`) si l'utilisateur annule.
 */
export const choisirPhoto = (recetteId: Uuid): Promise<string | null> =>
  appeler("popote_choisir_photo", { recetteId });

/** Supprime la photo (fichier compris) et remet `photo_path` à `null`. */
export const supprimerPhoto = (recetteId: Uuid): Promise<void> =>
  appeler("popote_supprimer_photo", { recetteId });

/**
 * URL affichable d'une photo d'après son `photo_path` (`photos/<uuid>.<ext>`,
 * relatif au dossier de données): protocole `popote://` servi par le backend.
 * `version` contourne le cache quand une photo est remplacée sous le même nom.
 */
export function urlPhoto(chemin: string, version?: number): string | null {
  const tauri = window.__TAURI__;
  if (!tauri) return null;
  const url = tauri.core.convertFileSrc(chemin, "popote");
  return version === undefined ? url : `${url}?v=${version}`;
}

/** Analyse un texte (ou du HTML) collé; la recette retournée n'est pas sauvegardée. */
export const importTexte = (texte: string): Promise<RecetteImportee> =>
  appeler("popote_import_texte", { texte });

/** Traduit en français avec DeepL (clé du profil actif). */
export const traduireTexte = (texte: string): Promise<string> =>
  appeler("popote_traduire_texte", { texte });

/** Télécharge et analyse une page de recette; rien n'est sauvegardé. */
export const importUrl = (url: string): Promise<RecetteImportee> => appeler("popote_import_url", { url });

// --- Import de fichier (PDF, photo) ----------------------------------------------

/** Envoie le fichier en binaire (corps IPC brut, sans JSON). */
export const ouvrirFichier = async (fichier: File): Promise<FichierImport> =>
  appeler("popote_ouvrir_fichier", new Uint8Array(await fichier.arrayBuffer()), {
    headers: { "x-popote-nom": encodeURIComponent(fichier.name) },
  });

/** Aperçu PNG d'une page, en URL `data:`. */
export const apercuFichier = (id: string, page: number): Promise<string> =>
  appeler("popote_apercu_fichier", { id, page });

/** Texte des pages (couche texte du PDF, sinon OCR). */
export const lirePages = (id: string, debut: number, fin: number): Promise<LecturePages> =>
  appeler("popote_lire_pages", { id, debut, fin });

export const getHistoriqueRejetsRecette = (id: Uuid): Promise<EvenementScoring[]> =>
  appeler("popote_get_historique_rejets_recette", { id });

// --- Catégories et tags -------------------------------------------------------

export const listCategories = (): Promise<Categorie[]> => appeler("popote_list_categories");

/** Idempotent: un nom existant (casse et accents ignorés) retourne l'id existant. */
export const saveCategorie = (nom: string): Promise<Uuid> =>
  appeler("popote_save_categorie", { nom });

export const listTags = (): Promise<Tag[]> => appeler("popote_list_tags");

/** Idempotent: un nom existant (casse et accents ignorés) retourne l'id existant. */
export const saveTag = (nom: string): Promise<Uuid> => appeler("popote_save_tag", { nom });

// --- Carnets ------------------------------------------------------------------

export const listCarnets = (): Promise<Carnet[]> => appeler("popote_list_carnets");

export const getCarnet = (id: Uuid): Promise<Carnet> => appeler("popote_get_carnet", { id });

export const saveCarnet = (carnet: Carnet): Promise<Uuid> =>
  appeler("popote_save_carnet", { carnet });

export const deleteCarnet = (id: Uuid): Promise<void> => appeler("popote_delete_carnet", { id });

// --- Planificateur ------------------------------------------------------------

export const listGabarits = (): Promise<GabaritSemaine[]> => appeler("popote_list_gabarits");

export const saveGabarit = (gabarit: GabaritSemaine): Promise<Uuid> =>
  appeler("popote_save_gabarit", { gabarit });

export const deleteGabarit = (id: Uuid): Promise<void> => appeler("popote_delete_gabarit", { id });

/** `semaine`: n'importe quelle date de la semaine visée. */
export const getPlanSemaine = (semaine: DateIso): Promise<PlanSemaine | null> =>
  appeler("popote_get_plan_semaine", { semaine });

export const listPlansSemaine = (): Promise<PlanSemaineSummary[]> =>
  appeler("popote_list_plans_semaine");

export const savePlanSemaine = (plan: PlanSemaine): Promise<void> =>
  appeler("popote_save_plan_semaine", { plan });

/** Les vetos actifs en base et le profil actif sont appliqués côté Rust. */
export const tirerRecette = (contexte: ContexteTirage): Promise<RecetteSummary[]> =>
  appeler("popote_tirer_recette", { contexte });

export const enregistrerEvenement = (evt: EvenementScoring): Promise<void> =>
  appeler("popote_enregistrer_evenement", { evt });

// --- Vetos --------------------------------------------------------------------

export const listVetos = (): Promise<VetoIngredient[]> => appeler("popote_list_vetos");

export const saveVeto = (veto: VetoIngredient): Promise<Uuid> =>
  appeler("popote_save_veto", { veto });

export const deleteVeto = (id: Uuid): Promise<void> => appeler("popote_delete_veto", { id });

// --- Épicerie -----------------------------------------------------------------

/** Génère et sauvegarde la liste (cases cochées et items manuels conservés). */
export const genererListeEpicerie = (
  planId: Uuid,
  options?: OptionsEpicerie,
): Promise<ListeEpicerie> =>
  appeler("popote_generer_liste_epicerie", { planId, options: options ?? null });

export const getListeEpicerie = (planId: Uuid): Promise<ListeEpicerie | null> =>
  appeler("popote_get_liste_epicerie", { planId });

export const saveListeEpicerie = (liste: ListeEpicerie): Promise<void> =>
  appeler("popote_save_liste_epicerie", { liste });

export const exportTexteEpicerie = (listeId: Uuid): Promise<string> =>
  appeler("popote_export_texte_epicerie", { listeId });

// --- Préparation --------------------------------------------------------------

export const genererPlanPrep = (planId: Uuid): Promise<PlanPrep> =>
  appeler("popote_generer_plan_prep", { planId });

// --- Météo --------------------------------------------------------------------

export const getLieuMeteo = (): Promise<LieuMeteo | null> => appeler("popote_get_lieu_meteo");

/** Géocode et mémorise la ville; chaîne vide = ne plus utiliser la météo. */
export const setLieuMeteo = (ville: string): Promise<LieuMeteo | null> =>
  appeler("popote_set_lieu_meteo", { ville });

/** Météo du lundi au dimanche: température max. et pluie (vide sans lieu). */
export const meteoSemaine = (semaine: DateIso): Promise<MeteoJour[]> =>
  appeler("popote_meteo_semaine", { semaine });

// --- Profils ------------------------------------------------------------------

export const listProfils = (): Promise<ProfilUtilisateur[]> => appeler("popote_list_profils");

export const getProfilActif = (): Promise<ProfilUtilisateur> =>
  appeler("popote_get_profil_actif");

export const setProfilActif = (id: Uuid): Promise<void> =>
  appeler("popote_set_profil_actif", { id });

export const saveProfil = (profil: ProfilUtilisateur): Promise<void> =>
  appeler("popote_save_profil", { profil });
