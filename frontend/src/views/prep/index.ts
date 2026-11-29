// Onglet Préparation, deux sous-vues sur la semaine affichée:
// - « En avance » (ce fichier): tâches de prep d'avance de toutes les recettes
//   du plan (regroupement entre recettes et quantités sommées côté Rust);
// - « Le jour même » (`jour-meme.ts`): la recette d'un jour et d'un repas
//   choisis, avec ses ingrédients et ses étapes.
// La sous-vue choisie est mémorisée dans localStorage (`popote.prep.vue`).
//
// Les tâches arrivent dans l'ordre d'exécution (conservation décroissante);
// on les présente par tranche de conservation, dans ce même ordre: ce qui se
// conserve le plus longtemps d'abord, le plus fragile en dernier, au plus
// près du repas. Conservation inconnue à la fin.
// Les cases « fait » sont un simple confort local (localStorage par plan).

import * as api from "../../api.js";
import type { DateIso, PlanPrep, PlanSemaine, TachePrep, Uuid } from "../../types.js";
import { bouton, el, remplacer, tenter } from "../../ui.js";
import { dateIso, lundiDe, navigationSemaine, semaineParDefaut } from "../planificateur/commun.js";
import { creerJourMeme } from "./jour-meme.js";

type SousVue = "avance" | "jour";

const CLE_VUE = "popote.prep.vue";

function lireSousVue(): SousVue {
  try {
    return window.localStorage.getItem(CLE_VUE) === "jour" ? "jour" : "avance";
  } catch {
    return "avance";
  }
}

function ecrireSousVue(vue: SousVue): void {
  try {
    window.localStorage.setItem(CLE_VUE, vue);
  } catch {
    // Non conservé: sans conséquence.
  }
}

interface Tranche {
  titre: string;
  aide: string;
  contient(heures: number | null): boolean;
}

const TRANCHES: Tranche[] = [
  {
    titre: "En début de semaine",
    aide: "Se conserve plus de 3 jours.",
    contient: (h) => h !== null && h > 72,
  },
  {
    titre: "Jusqu'à 3 jours d'avance",
    aide: "Se conserve de 1 à 3 jours.",
    contient: (h) => h !== null && h > 24 && h <= 72,
  },
  {
    titre: "À faire la veille ou le jour même",
    aide: "Se conserve 24 h ou moins.",
    contient: (h) => h !== null && h <= 24,
  },
  {
    titre: "Conservation non précisée",
    aide: "Indiquez la durée de conservation dans l'étape de la recette pour mieux la placer.",
    contient: (h) => h === null,
  },
];

export function formaterConservation(heures: number | null): string {
  if (heures === null) return "conservation inconnue";
  if (heures < 48) return `se conserve ${heures} h`;
  const jours = Math.round((heures / 24) * 10) / 10;
  return `se conserve ${String(jours).replace(".", ",")} jours`;
}

// --- Cases « fait » (par plan, dans ce navigateur seulement) ---

const cleFaites = (planId: Uuid): string => `popote.prep.${planId}`;

function lireFaites(planId: Uuid): Set<string> {
  try {
    const brut = window.localStorage.getItem(cleFaites(planId));
    const valeur: unknown = brut ? JSON.parse(brut) : [];
    return new Set(Array.isArray(valeur) ? valeur.filter((v): v is string => typeof v === "string") : []);
  } catch {
    return new Set();
  }
}

function ecrireFaites(planId: Uuid, faites: Set<string>): void {
  try {
    window.localStorage.setItem(cleFaites(planId), JSON.stringify([...faites]));
  } catch {
    // Non conservé: sans conséquence.
  }
}

export function monterPrep(conteneur: HTMLElement): void {
  const cetteSemaine = dateIso(lundiDe(new Date()));
  let semaine: DateIso = cetteSemaine;
  let plan: PlanSemaine | null = null;
  let prep: PlanPrep | null = null;
  let faites = new Set<string>();
  const nomsRecettes = new Map<Uuid, string>();
  let requete = 0;
  let sousVue: SousVue = lireSousVue();
  const jourMeme = creerJourMeme(() => {
    if (sousVue === "jour") rendreCorps();
  });

  const barre = el("div", { classe: "barre-semaine" });
  const choixVue = el("div", { classe: "sous-nav", attrs: { role: "tablist", "aria-label": "Vue" } });
  const corps = el("div");
  remplacer(conteneur, [
    el("div", { classe: "page page-etroite" }, [
      el("div", { classe: "page-titre" }, [el("h1", { texte: "Préparation" }), choixVue]),
      barre,
      corps,
    ]),
  ]);

  function rendreChoixVue(): void {
    const onglet = (vue: SousVue, libelle: string): HTMLElement =>
      el("button", {
        texte: libelle,
        attrs: { type: "button", role: "tab", "aria-selected": String(vue === sousVue) },
        on: {
          click: () => {
            if (vue === sousVue) return;
            sousVue = vue;
            ecrireSousVue(vue);
            rendreChoixVue();
            rendreCorps();
          },
        },
      });
    remplacer(choixVue, [onglet("avance", "En avance"), onglet("jour", "Le jour même")]);
  }

  const allerAuPlanificateur = (): void => {
    window.location.hash = "planificateur";
  };

  function ligneTache(tache: TachePrep): HTMLElement {
    const faite = faites.has(tache.description);
    const recettes = tache.recettes_concernees
      .map((id) => nomsRecettes.get(id))
      .filter((n): n is string => n !== undefined)
      .join(", ");
    return el("li", { classe: `tache-prep${faite ? " faite" : ""}` }, [
      el("label", { classe: "item-case" }, [
        el("input", {
          attrs: { type: "checkbox", checked: faite },
          on: {
            change: () => {
              if (faite) faites.delete(tache.description);
              else faites.add(tache.description);
              if (plan) ecrireFaites(plan.id, faites);
              rendreCorps();
            },
          },
        }),
        el("span", { classe: "numero-etape", texte: String(tache.ordre) }),
        el("span", { classe: "item-texte" }, [
          el("span", { classe: "item-nom", texte: tache.description }),
          recettes ? el("small", { classe: "item-sources", texte: recettes }) : null,
        ]),
      ]),
      el("span", {
        classe: `badge${tache.duree_conservation_h !== null && tache.duree_conservation_h <= 24 ? " alerte" : ""}`,
        texte: formaterConservation(tache.duree_conservation_h),
      }),
    ]);
  }

  function rendreCorps(): void {
    if (!plan) {
      remplacer(corps, [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: "Aucun plan pour cette semaine." }),
          el("span", {
            texte:
              sousVue === "jour"
                ? "Les repas du jour se choisissent parmi ceux du plan de la semaine."
                : "La préparation d'avance se calcule à partir du plan de la semaine.",
          }),
          bouton("Ouvrir le planificateur", allerAuPlanificateur, "principal"),
        ]),
      ]);
      return;
    }
    if (sousVue === "jour") {
      remplacer(corps, jourMeme.rendre(plan, semaine));
      return;
    }
    const avertissement = plan.valide
      ? null
      : el("div", { classe: "bandeau" }, [
          el("span", { texte: "Le plan n'est pas validé: les tâches peuvent encore changer." }),
          bouton("Ouvrir le planificateur", allerAuPlanificateur, "petit"),
        ]);
    if (!prep) {
      remplacer(corps, [avertissement, el("p", { classe: "texte-discret", texte: "Calcul des tâches…" })]);
      return;
    }
    if (prep.taches.length === 0) {
      remplacer(corps, [
        avertissement,
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: "Rien à préparer d'avance." }),
          el("span", {
            texte: "Aucune étape des recettes de ce plan n'est marquée « préparable d'avance ». Cochez-la dans l'éditeur de recette, avec sa durée de conservation.",
          }),
        ]),
      ]);
      return;
    }
    const taches = prep.taches;
    const nbFaites = taches.filter((t) => faites.has(t.description)).length;
    remplacer(corps, [
      avertissement,
      el("div", { classe: "barre-liste" }, [
        el("span", { classe: "compte", texte: `Faites : ${nbFaites} / ${taches.length}` }),
      ]),
      el("p", {
        classe: "texte-secondaire espace-bas",
        texte: "Dans l'ordre où les faire: ce qui se conserve longtemps d'abord, le plus fragile en dernier, au plus près du repas.",
      }),
      ...TRANCHES.map((tranche) => {
        const contenu = taches.filter((t) => tranche.contient(t.duree_conservation_h));
        if (contenu.length === 0) return null;
        return el("section", { classe: "panneau" }, [
          el("div", { classe: "panneau-titre" }, [el("h2", { texte: tranche.titre })]),
          el("p", { classe: "texte-discret", texte: tranche.aide }),
          el("ul", { classe: "liste-epicerie" }, contenu.map(ligneTache)),
        ]);
      }),
    ]);
  }

  function rendre(): void {
    remplacer(barre, [navigationSemaine(semaine, aller)]);
    rendreChoixVue();
    rendreCorps();
  }

  function aller(nouvelle: DateIso): void {
    semaine = nouvelle;
    void charger();
  }

  async function charger(): Promise<void> {
    const numero = ++requete;
    plan = null;
    prep = null;
    const p = await tenter(() => api.getPlanSemaine(semaine));
    if (numero !== requete || p === undefined) return;
    plan = p;
    faites = p ? lireFaites(p.id) : new Set();
    rendre();
    if (!p) return;
    const resultat = await tenter(() => api.genererPlanPrep(p.id));
    if (numero !== requete) return;
    prep = resultat ?? { taches: [] };
    if (prep.taches.some((t) => t.recettes_concernees.some((id) => !nomsRecettes.has(id)))) await chargerNoms();
    if (numero === requete) rendreCorps();
  }

  async function chargerNoms(): Promise<void> {
    const recettes = await tenter(() => api.listRecettes());
    for (const r of recettes ?? []) nomsRecettes.set(r.id, r.nom);
  }

  void (async () => {
    semaine = semaineParDefaut((await tenter(() => api.listPlansSemaine())) ?? [], cetteSemaine);
    await chargerNoms();
    await charger();
  })();
}
