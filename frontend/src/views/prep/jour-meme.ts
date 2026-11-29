// Préparation, sous-vue « Le jour même »: l'utilisateur choisit un jour et un
// repas de la semaine affichée; on montre la recette prévue à ce slot du plan
// (ingrédients aux portions du slot, toutes les étapes dans l'ordre). Les
// étapes préparables d'avance sont signalées: elles figurent aussi dans la
// sous-vue « En avance ».
//
// Sélection par défaut: aujourd'hui si la semaine affichée est la semaine en
// cours (le prochain repas prévu de la journée), sinon le premier repas
// planifié de la semaine. Les cases « fait » des étapes sont un confort local
// (localStorage par plan et par slot), comme celles de « En avance ».

import * as api from "../../api.js";
import type { DateIso, Ingredient, JourSemaine, MomentRepas, PlanSemaine, Recette, SlotPlan, Uuid } from "../../types.js";
import { bouton, el, formaterDuree, formaterNombre, tenter, type Enfant } from "../../ui.js";
import {
  JOURS,
  MOMENTS,
  NOM_JOUR,
  NOM_MOMENT,
  dateDuSlot,
  dateIso,
  formaterJourCourt,
  libelleSlot,
  lundiDe,
  memeSlot,
  recetteDuContenu,
} from "../planificateur/commun.js";
import { formaterConservation } from "./index.js";

export interface Selection {
  jour: JourSemaine;
  moment: MomentRepas;
}

/** Slot planifié (recette ou note) d'un jour et d'un moment. */
function slotDe(plan: PlanSemaine, sel: Selection): SlotPlan | null {
  return plan.slots.find((s) => memeSlot(s, sel) && s.contenu.type !== "Vide") ?? null;
}

function momentActuel(maintenant: Date): MomentRepas {
  const h = maintenant.getHours();
  return h < 10 ? "matin" : h < 15 ? "midi" : "soir";
}

/**
 * Sélection par défaut. Semaine en cours: aujourd'hui, le premier repas
 * prévu à partir du moment actuel (sinon le premier de la journée). Sinon, ou
 * si rien n'est prévu aujourd'hui: le premier repas planifié de la semaine.
 * Exportée pour les tests.
 */
export function selectionParDefaut(plan: PlanSemaine | null, semaine: DateIso, maintenant = new Date()): Selection {
  const planifies = (jour: JourSemaine): MomentRepas[] =>
    plan ? MOMENTS.filter((moment) => slotDe(plan, { jour, moment }) !== null) : [];
  if (semaine === dateIso(lundiDe(maintenant))) {
    const jour = JOURS[(maintenant.getDay() + 6) % 7] ?? "lundi";
    const moments = planifies(jour);
    const apres = MOMENTS.indexOf(momentActuel(maintenant));
    const moment = moments.find((m) => MOMENTS.indexOf(m) >= apres) ?? moments[0];
    if (moment) return { jour, moment };
    if (!plan) return { jour, moment: "soir" };
  }
  for (const jour of JOURS) {
    const moment = planifies(jour)[0];
    if (moment) return { jour, moment };
  }
  return { jour: "lundi", moment: "soir" };
}

/** « 2 tasses farine », quantités mises à l'échelle des portions du slot. */
export function texteIngredient(ingredient: Ingredient, ratio: number): string {
  const quantite = ingredient.quantite !== null ? formaterNombre(ingredient.quantite * ratio) : null;
  return [quantite, ingredient.unite, ingredient.nom].filter((p): p is string => !!p).join(" ");
}

// --- Cases « fait » (par plan et slot, dans ce navigateur seulement) ---

const cleFaites = (planId: Uuid, sel: Selection): string => `popote.prep.jour.${planId}.${sel.jour}.${sel.moment}`;

function lireFaites(cle: string): Set<string> {
  try {
    const brut = window.localStorage.getItem(cle);
    const valeur: unknown = brut ? JSON.parse(brut) : [];
    return new Set(Array.isArray(valeur) ? valeur.filter((v): v is string => typeof v === "string") : []);
  } catch {
    return new Set();
  }
}

function ecrireFaites(cle: string, faites: Set<string>): void {
  try {
    window.localStorage.setItem(cle, JSON.stringify([...faites]));
  } catch {
    // Non conservé: sans conséquence.
  }
}

export interface JourMeme {
  /** Contenu de la sous-vue pour le plan de la semaine affichée. */
  rendre(plan: PlanSemaine, semaine: DateIso): Enfant[];
}

/** `rafraichir` redemande un rendu (recette chargée, sélection changée). */
export function creerJourMeme(rafraichir: () => void): JourMeme {
  let selection: Selection | null = null;
  let semaineSelection: DateIso | null = null;
  const recettes = new Map<Uuid, Recette>();
  const enCours = new Set<Uuid>();
  const introuvables = new Set<Uuid>();

  function choisir(sel: Selection): void {
    selection = sel;
    rafraichir();
  }

  function charger(id: Uuid): void {
    if (enCours.has(id) || introuvables.has(id)) return;
    enCours.add(id);
    void (async () => {
      const recette = await tenter(() => api.getRecette(id));
      enCours.delete(id);
      if (recette) recettes.set(id, recette);
      else introuvables.add(id);
      rafraichir();
    })();
  }

  function selecteur(plan: PlanSemaine, semaine: DateIso, sel: Selection): HTMLElement {
    const jours = JOURS.map((jour) => {
      const prevus = MOMENTS.filter((moment) => slotDe(plan, { jour, moment }) !== null);
      return el("button", {
        classe: `pastille choix-jour${prevus.length === 0 ? " sans-repas" : ""}`,
        attrs: {
          type: "button",
          "aria-pressed": String(jour === sel.jour),
          title: prevus.length === 0 ? "Rien de prévu" : prevus.map((m) => NOM_MOMENT[m]).join(", "),
        },
        on: {
          click: () => {
            // Même moment si un repas y est prévu, sinon le premier du jour.
            const moment = prevus.includes(sel.moment) ? sel.moment : (prevus[0] ?? sel.moment);
            choisir({ jour, moment });
          },
        },
      }, [
        el("strong", { texte: NOM_JOUR[jour] }),
        el("span", { texte: formaterJourCourt(dateDuSlot(semaine, jour)) }),
      ]);
    });
    const moments = MOMENTS.map((moment) => {
      const vide = slotDe(plan, { jour: sel.jour, moment }) === null;
      return el("button", {
        classe: `pastille${vide ? " sans-repas" : ""}`,
        texte: NOM_MOMENT[moment],
        attrs: { type: "button", "aria-pressed": String(moment === sel.moment), title: vide ? "Rien de prévu" : null },
        on: { click: () => choisir({ jour: sel.jour, moment }) },
      });
    });
    return el("div", { classe: "selecteur-repas" }, [
      el("div", { classe: "pastilles", attrs: { role: "group", "aria-label": "Jour" } }, jours),
      el("div", { classe: "pastilles", attrs: { role: "group", "aria-label": "Repas" } }, moments),
    ]);
  }

  function vueRecette(plan: PlanSemaine, sel: Selection, slot: SlotPlan, recette: Recette): Enfant[] {
    const ratio = recette.portions_base > 0 ? slot.portions / recette.portions_base : 1;
    const cle = cleFaites(plan.id, sel);
    const faites = lireFaites(cle);
    const etapes = [...recette.etapes].sort((a, b) => a.ordre - b.ordre);
    const ingredients = [...recette.ingredients].sort((a, b) => a.ordre - b.ordre);
    const nbAvance = etapes.filter((e) => e.preparable_avance).length;
    const temps = [
      formaterDuree(recette.temps_prep_min) ? `préparation ${formaterDuree(recette.temps_prep_min) ?? ""}` : null,
      formaterDuree(recette.temps_cuisson_min) ? `cuisson ${formaterDuree(recette.temps_cuisson_min) ?? ""}` : null,
      slot.portions !== recette.portions_base
        ? `${slot.portions} portions (recette pour ${recette.portions_base})`
        : `${slot.portions} portions`,
    ].filter((t): t is string => t !== null);

    const ligneEtape = (etape: Recette["etapes"][number], numero: number): HTMLElement => {
      const faite = faites.has(etape.id);
      return el("li", { classe: `tache-prep${faite ? " faite" : ""}` }, [
        el("label", { classe: "item-case" }, [
          el("input", {
            attrs: { type: "checkbox", checked: faite },
            on: {
              change: () => {
                if (faite) faites.delete(etape.id);
                else faites.add(etape.id);
                ecrireFaites(cle, faites);
                rafraichir();
              },
            },
          }),
          el("span", { classe: "numero-etape", texte: String(numero) }),
          el("span", { classe: "item-texte" }, [el("span", { classe: "item-nom", texte: etape.description })]),
        ]),
        etape.preparable_avance
          ? el("span", {
              classe: "badge",
              texte: `d'avance · ${formaterConservation(etape.duree_conservation_h)}`,
              attrs: { title: "Étape préparable d'avance: elle figure aussi dans « En avance »." },
            })
          : null,
      ]);
    };

    return [
      el("section", { classe: "panneau" }, [
        el("div", { classe: "panneau-titre" }, [el("h2", { texte: recette.nom })]),
        el("p", { classe: "texte-discret", texte: temps.join(" · ") }),
      ]),
      ingredients.length > 0
        ? el("section", { classe: "panneau" }, [
            el("div", { classe: "panneau-titre" }, [el("h2", { texte: "Ingrédients" })]),
            el("ul", { classe: "liste-simple" }, ingredients.map((i) => el("li", { texte: texteIngredient(i, ratio) }))),
          ])
        : null,
      el("section", { classe: "panneau" }, [
        el("div", { classe: "panneau-titre" }, [
          el("h2", { texte: "Étapes" }),
          el("span", { classe: "compte", texte: `Faites : ${etapes.filter((e) => faites.has(e.id)).length} / ${etapes.length}` }),
        ]),
        nbAvance > 0
          ? el("p", {
              classe: "texte-discret",
              texte:
                nbAvance === 1
                  ? "1 étape est préparable d'avance: si elle est déjà faite (onglet « En avance »), cochez-la."
                  : `${nbAvance} étapes sont préparables d'avance: si elles sont déjà faites (onglet « En avance »), cochez-les.`,
            })
          : null,
        etapes.length > 0
          ? el("ul", { classe: "liste-epicerie" }, etapes.map((e, i) => ligneEtape(e, i + 1)))
          : el("p", { classe: "texte-discret", texte: "Cette recette n'a aucune étape." }),
      ]),
    ];
  }

  function contenuSlot(plan: PlanSemaine, sel: Selection): Enfant[] {
    const slot = slotDe(plan, sel);
    const libelle = libelleSlot(sel.jour, sel.moment);
    if (!slot) {
      return [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: `Rien de prévu ${libelle.toLowerCase()}.` }),
          el("span", { texte: "Choisissez un autre repas, ou planifiez celui-ci dans le planificateur." }),
          bouton("Ouvrir le planificateur", () => (window.location.hash = "planificateur"), "principal"),
        ]),
      ];
    }
    if (slot.contenu.type === "Note") {
      return [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: slot.contenu.texte }),
          el("span", { texte: `Note au plan pour ${libelle.toLowerCase()}: aucune recette à préparer.` }),
        ]),
      ];
    }
    const id = recetteDuContenu(slot.contenu);
    if (id === null) return [];
    const recette = recettes.get(id);
    if (recette) return vueRecette(plan, sel, slot, recette);
    if (introuvables.has(id)) {
      return [el("div", { classe: "vide-etat" }, [el("strong", { texte: "Recette introuvable (supprimée ?)." })])];
    }
    charger(id);
    return [el("p", { classe: "texte-discret", texte: "Chargement de la recette…" })];
  }

  return {
    rendre(plan, semaine) {
      if (!selection || semaineSelection !== semaine) {
        selection = selectionParDefaut(plan, semaine);
        semaineSelection = semaine;
      }
      return [selecteur(plan, semaine, selection), ...contenuSlot(plan, selection)];
    },
  };
}
