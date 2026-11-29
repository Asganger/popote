// Onglet Épicerie: liste de la semaine choisie. La liste se génère depuis un
// plan validé (scaling des portions et fusion côté Rust); une régénération
// conserve les cases cochées et les items manuels.

import * as api from "../../api.js";
import type { DateIso, ListeEpicerie, PlanSemaine, Uuid } from "../../types.js";
import { bouton, el, remplacer, tenter } from "../../ui.js";
import { dateIso, lundiDe, navigationSemaine, semaineParDefaut } from "../planificateur/commun.js";
import { monterListe } from "./liste.js";

const CLE_UNIVERSELS = "popote.epicerie.exclureUniversels";

function lireExclusion(): boolean {
  try {
    return window.localStorage.getItem(CLE_UNIVERSELS) === "1";
  } catch {
    return false;
  }
}

function ecrireExclusion(valeur: boolean): void {
  try {
    window.localStorage.setItem(CLE_UNIVERSELS, valeur ? "1" : "0");
  } catch {
    // Préférence non conservée: sans conséquence.
  }
}

export function monterEpicerie(conteneur: HTMLElement): void {
  const cetteSemaine = dateIso(lundiDe(new Date()));
  let semaine: DateIso = cetteSemaine;
  let plan: PlanSemaine | null = null;
  let liste: ListeEpicerie | null = null;
  let exclureUniversels = lireExclusion();
  const nomsRecettes = new Map<Uuid, string>();
  let requete = 0;
  let generation = false;

  const barre = el("div", { classe: "barre-semaine" });
  const corps = el("div");
  remplacer(conteneur, [
    el("div", { classe: "page page-etroite" }, [
      el("div", { classe: "page-titre" }, [el("h1", { texte: "Épicerie" })]),
      barre,
      corps,
    ]),
  ]);

  async function generer(): Promise<void> {
    if (!plan || generation) return;
    generation = true;
    rendre();
    const p = plan;
    const resultat = await tenter(() => api.genererListeEpicerie(p.id, { exclure_universels: exclureUniversels }));
    generation = false;
    if (resultat) {
      // Recettes ajoutées depuis le chargement: rafraîchir les noms.
      if (resultat.items.some((i) => i.recettes_sources.some((id) => !nomsRecettes.has(id)))) await chargerNoms();
      liste = resultat;
    }
    rendre();
  }

  function rendreBarre(): void {
    const universels = el("input", {
      attrs: { type: "checkbox", checked: exclureUniversels, disabled: !plan?.valide },
      on: {
        change: () => {
          exclureUniversels = universels.checked;
          ecrireExclusion(exclureUniversels);
          if (liste) void generer();
        },
      },
    });
    remplacer(barre, [
      navigationSemaine(semaine, aller),
      plan
        ? el("div", { classe: "barre-droite" }, [
            el("label", { classe: "case", attrs: { title: "Ail, oignon, beurre, sel, poivre, huile, eau, sucre, farine, œufs" } }, [
              universels,
              el("span", { texte: "Masquer les ingrédients de base" }),
            ]),
            liste && plan.valide
              ? bouton(generation ? "Génération…" : "Régénérer", () => void generer(), "", { disabled: generation })
              : null,
          ])
        : null,
    ]);
  }

  function allerAuPlanificateur(): void {
    window.location.hash = "planificateur";
  }

  function rendreCorps(): void {
    if (!plan) {
      remplacer(corps, [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: "Aucun plan pour cette semaine." }),
          el("span", { texte: "La liste d'épicerie se génère à partir du plan de la semaine." }),
          bouton("Ouvrir le planificateur", allerAuPlanificateur, "principal"),
        ]),
      ]);
      return;
    }
    const avertissement = plan.valide
      ? null
      : el("div", { classe: "bandeau" }, [
          el("span", {
            texte: liste
              ? "Le plan a été rouvert: cette liste peut ne plus correspondre. Revalidez le plan puis régénérez la liste."
              : "Le plan de cette semaine n'est pas encore validé.",
          }),
          bouton("Ouvrir le planificateur", allerAuPlanificateur, "petit"),
        ]);
    if (!liste) {
      remplacer(corps, [
        avertissement ??
          el("div", { classe: "vide-etat" }, [
            el("strong", { texte: generation ? "Génération de la liste…" : "Pas encore de liste." }),
            generation ? null : bouton("Générer la liste", () => void generer(), "principal"),
          ]),
      ]);
      return;
    }
    const zone = el("div");
    remplacer(corps, [avertissement, zone]);
    const l = liste;
    monterListe(zone, { liste: l, nomRecette: (id) => nomsRecettes.get(id) ?? null });
  }

  function rendre(): void {
    rendreBarre();
    rendreCorps();
  }

  function aller(nouvelle: DateIso): void {
    semaine = nouvelle;
    void charger();
  }

  async function chargerNoms(): Promise<void> {
    const recettes = await tenter(() => api.listRecettes());
    for (const r of recettes ?? []) nomsRecettes.set(r.id, r.nom);
  }

  async function charger(): Promise<void> {
    const numero = ++requete;
    const p = await tenter(() => api.getPlanSemaine(semaine));
    if (numero !== requete || p === undefined) return;
    const l = p ? await tenter(() => api.getListeEpicerie(p.id)) : null;
    if (numero !== requete || l === undefined) return;
    plan = p;
    liste = l;
    rendre();
    // Plan validé sans liste: on la génère d'office.
    if (plan?.valide && !liste) await generer();
  }

  void (async () => {
    semaine = semaineParDefaut((await tenter(() => api.listPlansSemaine())) ?? [], cetteSemaine);
    await chargerNoms();
    await charger();
  })();
}
