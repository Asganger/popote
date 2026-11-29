// Gabarits de semaine: liste et éditeur. Un gabarit décrit, pour chaque
// slot (jour × moment), s'il est inactif, tiré au sort (avec ses filtres de
// catégories, tags et fréquence), ou cuisiné en batch avec un autre slot.
// Seuls les slots actifs sont enregistrés; un slot absent est inactif.

import * as api from "../../api.js";
import type {
  Categorie,
  GabaritSemaine,
  JourSemaine,
  ModeSlot,
  MomentRepas,
  SlotConfig,
  Tag,
  Uuid,
} from "../../types.js";
import { UUID_NUL } from "../../types.js";
import { bouton, comparerNoms, confirmer, el, lireEntier, notifier, remplacer, tenter } from "../../ui.js";
import {
  JOURS,
  MOMENTS,
  NOM_JOUR,
  NOM_MOMENT,
  libelleSlot,
  memeSlot,
  nouveauSlotConfig,
} from "./commun.js";

// --- Liste --------------------------------------------------------------------

export interface ActionsListeGabarits {
  editer(gabarit: GabaritSemaine | null): void;
}

export function resumerGabarit(g: GabaritSemaine): string {
  const tirage = g.slots.filter((s) => s.mode.type === "Tirage").length;
  const batch = g.slots.filter((s) => s.mode.type === "Batch").length;
  if (tirage + batch === 0) return "Aucun slot actif";
  const parties = [`${tirage} slot${tirage > 1 ? "s" : ""} en tirage`];
  if (batch > 0) parties.push(`${batch} en batch`);
  return parties.join(" · ");
}

export function monterListeGabarits(conteneur: HTMLElement, actions: ActionsListeGabarits): void {
  void tenter(async () => {
    const gabarits = (await api.listGabarits()).sort((a, b) => comparerNoms(a.nom, b.nom));
    if (gabarits.length === 0) {
      remplacer(conteneur, [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: "Aucun gabarit." }),
          el("span", {
            texte: "Un gabarit décrit une semaine type: quels repas tirer au sort, avec quelles catégories, et lesquels cuisiner en batch.",
          }),
          bouton("Nouveau gabarit", () => actions.editer(null), "principal"),
        ]),
      ]);
      return;
    }
    remplacer(conteneur, [
      el(
        "div",
        { classe: "grille-cartes" },
        gabarits.map((g) =>
          el("article", { classe: "carte cliquable", on: { click: () => actions.editer(g) } }, [
            el("h3", { classe: "carte-titre", texte: g.nom }),
            el("p", { classe: "carte-meta", texte: resumerGabarit(g) }),
            miniGrille(g),
          ]),
        ),
      ),
    ]);
  });
}

/** Aperçu 7 × 3 des slots actifs d'un gabarit. */
function miniGrille(g: GabaritSemaine): HTMLElement {
  return el(
    "div",
    { classe: "mini-grille", attrs: { "aria-hidden": "true" } },
    MOMENTS.flatMap((moment) =>
      JOURS.map((jour) => {
        const slot = g.slots.find((s) => memeSlot(s, { jour, moment }));
        const mode = slot?.mode.type ?? "Inactif";
        return el("span", { classe: `mini-slot ${mode.toLowerCase()}` });
      }),
    ),
  );
}

// --- Éditeur ------------------------------------------------------------------

export interface OptionsEditeurGabarit {
  gabarit: GabaritSemaine | null;
  retour(): void;
}

type Cle = `${JourSemaine}-${MomentRepas}`;
const cle = (jour: JourSemaine, moment: MomentRepas): Cle => `${jour}-${moment}`;

function copier(slot: SlotConfig): SlotConfig {
  return {
    ...slot,
    mode: slot.mode.type === "Batch" ? { type: "Batch", slot_reference: [...slot.mode.slot_reference] } : { ...slot.mode },
    categories_autorisees: [...slot.categories_autorisees],
    tags_autorises: [...slot.tags_autorises],
  };
}

export function monterEditeurGabarit(conteneur: HTMLElement, options: OptionsEditeurGabarit): void {
  const existant = options.gabarit;
  const slots = new Map<Cle, SlotConfig>();
  for (const s of existant?.slots ?? []) {
    if (s.mode.type !== "Inactif") slots.set(cle(s.jour, s.moment), copier(s));
  }
  let selection: { jour: JourSemaine; moment: MomentRepas } = { jour: "lundi", moment: "soir" };
  let categories: Categorie[] = [];
  let tags: Tag[] = [];
  let modifie = false;

  const nom = el("input", {
    classe: "saisie",
    attrs: { type: "text", value: existant?.nom ?? "", placeholder: "Ex.: Semaine de travail" },
    on: { input: () => { modifie = true; nom.classList.remove("invalide"); } },
  });
  const grille = el("div", { classe: "grille-semaine gabarit" });
  const panneau = el("section", { classe: "panneau" });

  const toucher = (): void => {
    modifie = true;
    rendre();
  };

  /** Slots actifs en tirage, cibles possibles d'un batch. */
  const slotsTirage = (): SlotConfig[] =>
    [...slots.values()]
      .filter((s) => s.mode.type === "Tirage")
      .sort((a, b) => JOURS.indexOf(a.jour) - JOURS.indexOf(b.jour) || MOMENTS.indexOf(a.moment) - MOMENTS.indexOf(b.moment));

  /**
   * Cible proposée pour un nouveau batch: le même moment de la veille (ex.:
   * souper de lundi pour mardi soir), sinon le repas en tirage le plus proche
   * avant celui-ci, sinon le premier disponible.
   */
  function cibleBatchParDefaut(jour: JourSemaine, moment: MomentRepas): SlotConfig | undefined {
    const rang = (s: { jour: JourSemaine; moment: MomentRepas }): number =>
      JOURS.indexOf(s.jour) * MOMENTS.length + MOMENTS.indexOf(s.moment);
    const ici = rang({ jour, moment });
    const cibles = slotsTirage().filter((s) => !memeSlot(s, { jour, moment }));
    const veille = JOURS[JOURS.indexOf(jour) - 1];
    return (
      cibles.find((s) => veille !== undefined && memeSlot(s, { jour: veille, moment })) ??
      [...cibles].reverse().find((s) => rang(s) < ici) ??
      cibles[0]
    );
  }

  function nomsCategories(ids: Uuid[]): string {
    return ids
      .map((id) => categories.find((c) => c.id === id)?.nom)
      .filter((n): n is string => n !== undefined)
      .join(", ");
  }

  function changerMode(jour: JourSemaine, moment: MomentRepas, mode: ModeSlot["type"]): void {
    const k = cle(jour, moment);
    if (mode === "Inactif") {
      slots.delete(k);
    } else {
      const slot = slots.get(k) ?? nouveauSlotConfig(jour, moment, categories);
      if (mode === "Tirage") {
        slot.mode = { type: "Tirage" };
      } else {
        const cible = cibleBatchParDefaut(jour, moment);
        if (!cible) {
          notifier("Un batch suit un autre slot en tirage: activez-en un d'abord.", "erreur");
          return;
        }
        slot.mode = { type: "Batch", slot_reference: [cible.jour, cible.moment] };
      }
      slots.set(k, slot);
    }
    toucher();
  }

  /** Clic sur l'en-tête d'un moment: active toute la ligne en tirage, ou la vide si elle l'est déjà. */
  function basculerLigne(moment: MomentRepas): void {
    const toutActif = JOURS.every((j) => slots.has(cle(j, moment)));
    for (const jour of JOURS) {
      if (toutActif) slots.delete(cle(jour, moment));
      else if (!slots.has(cle(jour, moment))) slots.set(cle(jour, moment), nouveauSlotConfig(jour, moment, categories));
    }
    toucher();
  }

  function contenuCellule(slot: SlotConfig | undefined): HTMLElement[] {
    if (!slot) return [el("span", { classe: "texte-discret", texte: "Inactif" })];
    if (slot.mode.type === "Batch") {
      const [j, m] = slot.mode.slot_reference;
      return [
        el("span", { classe: "badge", texte: "Batch" }),
        el("span", { classe: "cellule-detail", texte: `avec ${libelleSlot(j, m).toLowerCase()}` }),
      ];
    }
    const filtres = nomsCategories(slot.categories_autorisees) || "Toutes catégories";
    const extra = slot.tags_autorises.length > 0 ? ` · ${slot.tags_autorises.length} tag${slot.tags_autorises.length > 1 ? "s" : ""}` : "";
    return [
      el("span", { classe: "badge accent", texte: "Tirage" }),
      el("span", { classe: "cellule-detail", texte: filtres + extra }),
    ];
  }

  function rendreGrille(): void {
    remplacer(grille, [
      el("span", { classe: "grille-coin" }),
      ...JOURS.map((j) => el("span", { classe: "grille-jour", texte: NOM_JOUR[j] })),
      ...MOMENTS.flatMap((moment) => [
        el("button", {
          classe: "grille-moment",
          texte: NOM_MOMENT[moment],
          attrs: { type: "button", title: "Activer ou désactiver toute la ligne" },
          on: { click: () => basculerLigne(moment) },
        }),
        ...JOURS.map((jour) => {
          const slot = slots.get(cle(jour, moment));
          const choisi = memeSlot(selection, { jour, moment });
          return el(
            "button",
            {
              classe: `cellule ${slot ? slot.mode.type.toLowerCase() : "inactif"}${choisi ? " selection" : ""}`,
              attrs: { type: "button", "aria-pressed": String(choisi), "aria-label": libelleSlot(jour, moment) },
              on: { click: () => { selection = { jour, moment }; rendre(); } },
            },
            contenuCellule(slot),
          );
        }),
      ]),
    ]);
  }

  function pastilles(source: { id: Uuid; nom: string }[], choisis: Uuid[], prefixe: string): HTMLElement {
    return el(
      "div",
      { classe: "pastilles" },
      source.length === 0
        ? [el("span", { classe: "texte-discret", texte: "Aucun" })]
        : source.map((o) =>
            el("button", {
              classe: "pastille",
              texte: `${prefixe}${o.nom}`,
              attrs: { type: "button", "aria-pressed": String(choisis.includes(o.id)) },
              on: {
                click: () => {
                  const i = choisis.indexOf(o.id);
                  if (i >= 0) choisis.splice(i, 1);
                  else choisis.push(o.id);
                  toucher();
                },
              },
            }),
          ),
    );
  }

  function champFrequence(libelle: string, aide: string, valeur: number | null, ecrire: (v: number | null) => void): HTMLElement {
    const saisie = el("input", {
      classe: "saisie",
      attrs: { type: "number", min: 0, step: 1, value: valeur ?? "", placeholder: "—" },
      on: {
        change: () => {
          const n = lireEntier(saisie.value);
          ecrire(n === 0 ? null : n);
          modifie = true;
          rendreGrille();
        },
      },
    });
    return el("label", { classe: "champ" }, [el("span", { texte: libelle }), saisie, el("small", { classe: "texte-discret", texte: aide })]);
  }

  function rendrePanneau(): void {
    const { jour, moment } = selection;
    const slot = slots.get(cle(jour, moment));
    const mode = slot?.mode.type ?? "Inactif";
    const modes: [ModeSlot["type"], string][] = [
      ["Inactif", "Inactif"],
      ["Tirage", "Tirage"],
      ["Batch", "Batch"],
    ];
    const corps: HTMLElement[] = [
      el("div", { classe: "sous-nav", attrs: { role: "radiogroup", "aria-label": "Mode du slot" } },
        modes.map(([m, libelle]) =>
          el("button", {
            texte: libelle,
            attrs: { type: "button", role: "radio", "aria-checked": String(m === mode), "aria-selected": String(m === mode) },
            on: { click: () => changerMode(jour, moment, m) },
          }),
        ),
      ),
    ];

    if (!slot) {
      corps.push(el("p", { classe: "texte-secondaire", texte: "Ce repas n'est pas planifié: il n'apparaîtra pas dans les plans créés depuis ce gabarit." }));
    } else if (slot.mode.type === "Batch") {
      const mode = slot.mode;
      const cibles = slotsTirage().filter((s) => !memeSlot(s, slot));
      const valeur = `${mode.slot_reference[0]}-${mode.slot_reference[1]}`;
      const select = el(
        "select",
        {
          classe: "saisie",
          on: {
            change: () => {
              const [j, m] = select.value.split("-") as [JourSemaine, MomentRepas];
              mode.slot_reference = [j, m];
              toucher();
            },
          },
        },
        cibles.map((c) =>
          el("option", { texte: libelleSlot(c.jour, c.moment), attrs: { value: cle(c.jour, c.moment), selected: cle(c.jour, c.moment) === valeur } }),
        ),
      );
      corps.push(
        el("p", { classe: "texte-secondaire", texte: "Ce repas reprend la recette d'un autre slot (cuisinée en plus grande quantité). L'épicerie compte les portions des deux." }),
        el("label", { classe: "champ" }, [el("span", { texte: "Même recette que" }), select]),
      );
    } else {
      corps.push(
        el("div", { classe: "champ" }, [el("span", { texte: "Catégories autorisées (aucune = toutes)" }), pastilles(categories, slot.categories_autorisees, "")]),
        el("div", { classe: "champ" }, [el("span", { texte: "Tags autorisés (aucun = tous)" }), pastilles(tags, slot.tags_autorises, "#")]),
        el("div", { classe: "grille-champs" }, [
          champFrequence(
            "Délai minimum (jours)",
            "Exclut les recettes cuisinées plus récemment.",
            slot.frequence_min_jours,
            (v) => { slot.frequence_min_jours = v; },
          ),
          champFrequence(
            "Revenir après (jours)",
            "Priorise les recettes pas cuisinées depuis ce délai.",
            slot.frequence_max_jours,
            (v) => { slot.frequence_max_jours = v; },
          ),
        ]),
      );
    }

    remplacer(panneau, [
      el("div", { classe: "panneau-titre" }, [el("h2", { texte: libelleSlot(jour, moment) })]),
      ...corps,
    ]);
  }

  function rendre(): void {
    rendreGrille();
    rendrePanneau();
  }

  function valider(): string | null {
    for (const s of slots.values()) {
      if (s.mode.type !== "Batch") continue;
      const [j, m] = s.mode.slot_reference;
      const cible = slots.get(cle(j, m));
      if (!cible || cible.mode.type !== "Tirage") {
        return `${libelleSlot(s.jour, s.moment)} est en batch avec ${libelleSlot(j, m).toLowerCase()}, qui n'est plus en tirage.`;
      }
    }
    return null;
  }

  async function enregistrer(): Promise<void> {
    const gabarit: GabaritSemaine = {
      id: existant?.id ?? UUID_NUL,
      nom: nom.value.trim(),
      slots: [...slots.values()],
    };
    if (gabarit.nom === "") {
      nom.classList.add("invalide");
      nom.focus();
      notifier("Donnez un nom au gabarit.", "erreur");
      return;
    }
    const erreur = valider();
    if (erreur) {
      notifier(erreur, "erreur");
      return;
    }
    const id = await tenter(() => api.saveGabarit(gabarit));
    if (id === undefined) return;
    modifie = false;
    notifier(`Gabarit « ${gabarit.nom} » enregistré`, "succes");
    options.retour();
  }

  async function quitter(): Promise<void> {
    if (modifie && !(await confirmer("Quitter sans enregistrer ?", "Les modifications du gabarit seront perdues.", "Quitter"))) return;
    options.retour();
  }

  async function supprimer(): Promise<void> {
    if (!existant) return;
    const ok = await confirmer(
      "Supprimer le gabarit ?",
      `« ${existant.nom} » sera supprimé. Les plans déjà créés avec ce gabarit sont conservés.`,
      "Supprimer",
    );
    if (!ok) return;
    const fait = await tenter(async () => {
      await api.deleteGabarit(existant.id);
      return true;
    });
    if (fait) {
      notifier("Gabarit supprimé", "succes");
      options.retour();
    }
  }

  remplacer(conteneur, [
    el("div", { classe: "page" }, [
      el("div", { classe: "page-titre" }, [
        bouton("← Gabarits", () => void quitter(), "fantome"),
        el("h1", { texte: existant ? "Modifier le gabarit" : "Nouveau gabarit" }),
        el("div", { classe: "actions" }, [
          existant ? bouton("Supprimer", () => void supprimer(), "danger") : null,
          bouton("Enregistrer", () => void enregistrer(), "principal"),
        ]),
      ]),
      el("label", { classe: "champ champ-nom" }, [el("span", { texte: "Nom" }), nom]),
      el("p", { classe: "texte-discret espace-haut", texte: "Cliquez un repas pour le configurer; cliquez un moment (Matin, Midi, Soir) pour activer toute la ligne." }),
      grille,
      panneau,
    ]),
  ]);

  void tenter(async () => {
    [categories, tags] = await Promise.all([api.listCategories(), api.listTags()]);
    tags.sort((a, b) => comparerNoms(a.nom, b.nom));
    // Nouveau gabarit: tous les soupers en tirage, point de départ courant.
    if (!existant) for (const jour of JOURS) slots.set(cle(jour, "soir"), nouveauSlotConfig(jour, "soir", categories));
    rendre();
  });
  rendre();
}
