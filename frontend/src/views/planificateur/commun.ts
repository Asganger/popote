// Constantes et petits outils partagés par les vues du planificateur:
// jours, moments, dates de semaine, configuration par défaut d'un slot.

import { bouton, boutonIcone, el } from "../../ui.js";
import type {
  Categorie,
  PlanSemaineSummary,
  ContenuSlot,
  DateIso,
  GabaritSemaine,
  JourSemaine,
  MomentRepas,
  SlotConfig,
  SlotPlan,
  Uuid,
} from "../../types.js";

export const JOURS: readonly JourSemaine[] = [
  "lundi",
  "mardi",
  "mercredi",
  "jeudi",
  "vendredi",
  "samedi",
  "dimanche",
];

export const MOMENTS: readonly MomentRepas[] = ["matin", "midi", "soir"];

export const NOM_JOUR: Record<JourSemaine, string> = {
  lundi: "Lundi",
  mardi: "Mardi",
  mercredi: "Mercredi",
  jeudi: "Jeudi",
  vendredi: "Vendredi",
  samedi: "Samedi",
  dimanche: "Dimanche",
};

export const NOM_MOMENT: Record<MomentRepas, string> = {
  matin: "Matin",
  midi: "Midi",
  soir: "Soir",
};

/** Catégorie proposée par défaut pour un moment (catégories du seed, par nom). */
const CATEGORIE_DU_MOMENT: Record<MomentRepas, string> = {
  matin: "dejeuner",
  midi: "diner",
  soir: "souper",
};

export function indexJour(jour: JourSemaine): number {
  return JOURS.indexOf(jour);
}

export function libelleSlot(jour: JourSemaine, moment: MomentRepas): string {
  return `${NOM_JOUR[jour]} ${NOM_MOMENT[moment].toLowerCase()}`;
}

export function memeSlot(
  a: { jour: JourSemaine; moment: MomentRepas },
  b: { jour: JourSemaine; moment: MomentRepas },
): boolean {
  return a.jour === b.jour && a.moment === b.moment;
}

/** Minuscules sans accents, pour comparer des noms saisis. */
export function normaliser(texte: string): string {
  return texte
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .trim();
}

export function categoriesParDefaut(moment: MomentRepas, categories: Categorie[]): Uuid[] {
  const cible = CATEGORIE_DU_MOMENT[moment];
  return categories.filter((c) => normaliser(c.nom) === cible).map((c) => c.id);
}

export function nouveauSlotConfig(jour: JourSemaine, moment: MomentRepas, categories: Categorie[]): SlotConfig {
  return {
    jour,
    moment,
    mode: { type: "Tirage" },
    categories_autorisees: categoriesParDefaut(moment, categories),
    tags_autorises: [],
    frequence_min_jours: null,
    frequence_max_jours: null,
  };
}

export function slotDuGabarit(
  gabarit: GabaritSemaine | null,
  jour: JourSemaine,
  moment: MomentRepas,
): SlotConfig | null {
  return gabarit?.slots.find((s) => memeSlot(s, { jour, moment })) ?? null;
}

// --- Dates ----------------------------------------------------------------------

export function dateIso(date: Date): DateIso {
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const j = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${m}-${j}`;
}

/** Date locale à midi (évite les surprises de changement d'heure). */
export function lireDate(iso: DateIso): Date {
  const [a, m, j] = iso.split("-").map(Number);
  return new Date(a ?? 1970, (m ?? 1) - 1, j ?? 1, 12);
}

export function lundiDe(date: Date): Date {
  const d = new Date(date.getFullYear(), date.getMonth(), date.getDate(), 12);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  return d;
}

export function decaler(date: Date, jours: number): Date {
  const d = new Date(date);
  d.setDate(d.getDate() + jours);
  return d;
}

export function dateDuSlot(semaine: DateIso, jour: JourSemaine): Date {
  return decaler(lireDate(semaine), indexJour(jour));
}

const FORMAT_JOUR = new Intl.DateTimeFormat("fr-CA", { day: "numeric", month: "short" });
const FORMAT_LONG = new Intl.DateTimeFormat("fr-CA", { day: "numeric", month: "long", year: "numeric" });

export function formaterJourCourt(date: Date): string {
  return FORMAT_JOUR.format(date);
}

export function formaterSemaine(semaine: DateIso): string {
  const debut = lireDate(semaine);
  return `Semaine du ${FORMAT_LONG.format(debut)}`;
}

// --- Contenu --------------------------------------------------------------------

export function recetteDuContenu(contenu: ContenuSlot): Uuid | null {
  return contenu.type === "Fixe" || contenu.type === "Propose" ? contenu.recette_id : null;
}

export function recettesDuPlan(slots: SlotPlan[]): Uuid[] {
  return [...new Set(slots.map((s) => recetteDuContenu(s.contenu)).filter((id): id is Uuid => id !== null))];
}

// --- Navigation entre semaines (Épicerie, Préparation) ----------------------------

/**
 * Semaine à ouvrir par défaut: le prochain plan validé (cette semaine ou plus
 * tard), puisqu'on fait souvent l'épicerie et la prep de la semaine à venir;
 * sinon la semaine courante.
 */
export function semaineParDefaut(plans: PlanSemaineSummary[], cetteSemaine: DateIso): DateIso {
  const prochain = plans
    .filter((p) => p.valide && p.semaine >= cetteSemaine)
    .sort((a, b) => a.semaine.localeCompare(b.semaine))[0];
  return prochain?.semaine ?? cetteSemaine;
}

/** Flèches précédente/suivante, titre de la semaine et retour à la semaine courante. */
export function navigationSemaine(semaine: DateIso, aller: (semaine: DateIso) => void): HTMLElement {
  const cetteSemaine = dateIso(lundiDe(new Date()));
  return el("div", { classe: "navigation-semaine" }, [
    boutonIcone("‹", "Semaine précédente", () => aller(dateIso(decaler(lireDate(semaine), -7)))),
    el("h2", { texte: formaterSemaine(semaine) }),
    boutonIcone("›", "Semaine suivante", () => aller(dateIso(decaler(lireDate(semaine), 7)))),
    semaine !== cetteSemaine ? bouton("Cette semaine", () => aller(cetteSemaine), "petit fantome") : null,
  ]);
}
