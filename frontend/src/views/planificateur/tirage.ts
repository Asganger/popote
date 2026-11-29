// Tirage de recettes pour un slot: construction du contexte envoyé au moteur
// de scoring, événements de scoring (acceptation, refus), et modales de
// choix (candidats du tirage, choix manuel, raison d'un refus).

import * as api from "../../api.js";
import type {
  ContexteTirage,
  DateIso,
  EvenementScoring,
  JourSemaine,
  MomentRepas,
  RaisonRejet,
  RecetteSummary,
  ResultatScoring,
  SlotConfig,
  Uuid,
} from "../../types.js";
import { bouton, differer, el, etoiles, formaterDuree, nouvelId, ouvrirModale, remplacer, tenter } from "../../ui.js";
import { categoriesParDefaut, dateDuSlot, indexJour, libelleSlot } from "./commun.js";
import type { Categorie } from "../../types.js";

export const NB_CANDIDATS = 3;

export interface SlotVise {
  semaine: DateIso;
  jour: JourSemaine;
  moment: MomentRepas;
}

/**
 * Contexte de tirage d'un slot. Sans configuration de gabarit, le slot tire
 * dans la catégorie usuelle de son moment (Souper le soir, etc.).
 */
export function contexteTirage(
  slot: SlotVise,
  config: SlotConfig | null,
  categories: Categorie[],
  dejaPlanifiees: Uuid[],
  temperature: number | null,
  frigo: string[] = [],
  pluie = false,
): ContexteTirage {
  return {
    slot_jour: indexJour(slot.jour),
    slot_moment: slot.moment,
    categories_autorisees: config ? config.categories_autorisees : categoriesParDefaut(slot.moment, categories),
    tags_autorises: config?.tags_autorises ?? [],
    frequence_min_jours: config?.frequence_min_jours ?? null,
    frequence_max_jours: config?.frequence_max_jours ?? null,
    recettes_deja_planifiees: dejaPlanifiees,
    temperature_c: temperature,
    pluie,
    // Les vetos actifs en base sont ajoutés côté Rust.
    vetos_actifs: [],
    ingredients_frigo: frigo,
    top_n: NB_CANDIDATS,
  };
}

const HEURE_DU_MOMENT: Record<MomentRepas, number> = { matin: 8, midi: 12, soir: 18 };

/**
 * Événement de scoring pour un slot. Une acceptation est datée du repas
 * prévu (le moteur la lit comme « cuisinée à cette date »); un refus est
 * daté de maintenant.
 */
export function evenement(
  recetteId: Uuid,
  slot: SlotVise,
  resultat: ResultatScoring,
  raison: RaisonRejet | null,
  temperature: number | null,
): EvenementScoring {
  const date = dateDuSlot(slot.semaine, slot.jour);
  date.setHours(HEURE_DU_MOMENT[slot.moment], 0, 0, 0);
  return {
    id: nouvelId(),
    recette_id: recetteId,
    timestamp: (resultat === "accepte" ? date : new Date()).toISOString(),
    jour_semaine: indexJour(slot.jour),
    moment: slot.moment,
    semaine_mois: Math.min(5, Math.ceil(date.getDate() / 7)),
    mois: date.getMonth() + 1,
    temperature_c: temperature,
    resultat,
    raison_rejet: resultat === "refuse" ? raison ?? "autre" : null,
  };
}

// --- Présentation d'une recette ---------------------------------------------------

export function metaRecette(r: RecetteSummary): string {
  const total = (r.temps_prep_min ?? 0) + (r.temps_cuisson_min ?? 0);
  return [formaterDuree(total), r.difficulte, `${r.portions_base} portions`].filter(Boolean).join(" · ");
}

// --- Raison d'un refus ------------------------------------------------------------

export const RAISONS: [RaisonRejet, string][] = [
  ["type", "Pas envie de ce genre de plat"],
  ["duree", "Trop long à préparer"],
  ["ingredient", "Un ingrédient ne convient pas"],
  ["repetition", "Mangé trop récemment"],
  ["autre", "Autre raison"],
];

/** Demande pourquoi une recette est refusée; null si annulé. */
export function demanderRaison(nomRecette: string): Promise<RaisonRejet | null> {
  return new Promise((resoudre) => {
    let choisie: RaisonRejet | null = null;
    const modale = ouvrirModale(
      `Pourquoi pas « ${nomRecette} » ?`,
      [
        el("p", { classe: "texte-secondaire", texte: "La raison aide le tirage à mieux viser la prochaine fois." }),
        el(
          "div",
          { classe: "liste-raisons" },
          RAISONS.map(([raison, libelle]) =>
            bouton(libelle, () => {
              choisie = raison;
              modale.fermer();
            }),
          ),
        ),
      ],
      [{ libelle: "Annuler", action: () => true }],
    );
    modale.element.addEventListener("close", () => resoudre(choisie));
  });
}

// --- Candidats du tirage -----------------------------------------------------------

export interface OptionsCandidats {
  slot: SlotVise;
  contexte: ContexteTirage;
  temperature: number | null;
}

/**
 * Tire et affiche les meilleurs candidats d'un slot. L'utilisateur en choisit
 * un, en écarte (refus enregistré avec sa raison), ou relance pour voir les
 * suivants. Résout la recette choisie, ou null.
 */
export function ouvrirCandidats(options: OptionsCandidats): Promise<RecetteSummary | null> {
  return new Promise((resoudre) => {
    let choisie: RecetteSummary | null = null;
    let candidats: RecetteSummary[] = [];
    // Recettes déjà vues dans cette modale: exclues des relances.
    const vues: Uuid[] = [];
    const zone = el("div", { classe: "candidats" });

    async function tirer(): Promise<void> {
      remplacer(zone, [el("p", { classe: "texte-discret", texte: "Tirage en cours…" })]);
      const resultat = await tenter(() =>
        api.tirerRecette({
          ...options.contexte,
          recettes_deja_planifiees: [...options.contexte.recettes_deja_planifiees, ...vues],
        }),
      );
      candidats = resultat ?? [];
      vues.push(...candidats.map((c) => c.id));
      rendre();
    }

    async function ecarter(c: RecetteSummary): Promise<void> {
      const raison = await demanderRaison(c.nom);
      if (!raison) return;
      await tenter(() => api.enregistrerEvenement(evenement(c.id, options.slot, "refuse", raison, options.temperature)));
      candidats = candidats.filter((x) => x.id !== c.id);
      rendre();
    }

    function rendre(): void {
      if (candidats.length === 0) {
        remplacer(zone, [
          el("div", { classe: "vide-etat" }, [
            el("strong", { texte: "Aucun candidat." }),
            el("span", {
              texte: vues.length > 0
                ? "Toutes les recettes admissibles ont été proposées. Élargissez les filtres du gabarit ou choisissez une recette."
                : "Aucune recette ne respecte les filtres de ce slot.",
            }),
          ]),
        ]);
        return;
      }
      remplacer(
        zone,
        candidats.map((c, i) =>
          el("article", { classe: "candidat" }, [
            el("span", { classe: "candidat-rang", texte: String(i + 1) }),
            el("div", { classe: "candidat-texte" }, [
              el("strong", { texte: c.nom }),
              el("span", { classe: "texte-discret", texte: metaRecette(c) }),
              el("div", { classe: "candidat-badges" }, [
                etoiles(c.evaluation),
                c.est_favori ? el("span", { classe: "badge accent", texte: "Favori" }) : null,
                c.envie_cuisiner ? el("span", { classe: "badge accent", texte: "Envie" }) : null,
              ]),
            ]),
            el("div", { classe: "candidat-actions" }, [
              bouton("Pas ça", () => void ecarter(c), "petit fantome"),
              bouton("Choisir", () => {
                choisie = c;
                modale.fermer();
              }, "petit principal"),
            ]),
          ]),
        ),
      );
    }

    const modale = ouvrirModale(
      `Tirage — ${libelleSlot(options.slot.jour, options.slot.moment)}`,
      [zone],
      [
        { libelle: "Annuler", action: () => true },
        {
          libelle: "Relancer",
          action: async () => {
            await tirer();
            return false;
          },
        },
      ],
      true,
    );
    modale.element.addEventListener("close", () => resoudre(choisie));
    void tirer();
  });
}

// --- Choix manuel --------------------------------------------------------------------

/** Recherche et choix d'une recette dans tout le catalogue; null si annulé. */
export function choisirRecette(titre: string): Promise<RecetteSummary | null> {
  return new Promise((resoudre) => {
    let choisie: RecetteSummary | null = null;
    const liste = el("ul", { classe: "liste-choix" });
    const recherche = el("input", {
      classe: "saisie",
      attrs: { type: "search", placeholder: "Rechercher une recette ou un ingrédient…" },
    });
    let requete = 0;

    async function chercher(): Promise<void> {
      const numero = ++requete;
      const texte = recherche.value.trim();
      const recettes = await tenter(() => api.listRecettes({ recherche: texte === "" ? null : texte }));
      if (numero !== requete || !recettes) return;
      remplacer(
        liste,
        recettes.length === 0
          ? [el("li", { classe: "texte-discret", texte: "Aucune recette trouvée." })]
          : recettes.map((r) =>
              el("li", {}, [
                el(
                  "button",
                  {
                    classe: "choix-recette",
                    attrs: { type: "button" },
                    on: {
                      click: () => {
                        choisie = r;
                        modale.fermer();
                      },
                    },
                  },
                  [el("strong", { texte: r.nom }), el("span", { classe: "texte-discret", texte: metaRecette(r) })],
                ),
              ]),
            ),
      );
    }

    recherche.addEventListener("input", differer(() => void chercher(), 200));
    const modale = ouvrirModale(titre, [recherche, liste], [{ libelle: "Annuler", action: () => true }], true);
    modale.element.addEventListener("close", () => resoudre(choisie));
    recherche.focus();
    void chercher();
  });
}

// --- Note libre ----------------------------------------------------------------------

/** Saisie d'une note (restes, restaurant…); null si annulé. */
export function saisirNote(titre: string, valeur: string): Promise<string | null> {
  return new Promise((resoudre) => {
    let resultat: string | null = null;
    const saisie = el("input", {
      classe: "saisie",
      attrs: { type: "text", value: valeur, placeholder: "Ex.: Restes, restaurant, commande…", maxlength: 120 },
    });
    const valider = (): boolean => {
      const texte = saisie.value.trim();
      if (texte === "") {
        saisie.classList.add("invalide");
        return false;
      }
      resultat = texte;
      return true;
    };
    const modale = ouvrirModale(titre, [saisie], [
      { libelle: "Annuler", action: () => true },
      { libelle: "Enregistrer", classe: "principal", action: valider },
    ]);
    saisie.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      // Sans preventDefault, la touche « clique » le bouton qui reprend le
      // focus à la fermeture et rouvre aussitôt la modale.
      e.preventDefault();
      if (valider()) modale.fermer();
    });
    modale.element.addEventListener("close", () => resoudre(resultat));
    saisie.focus();
  });
}
