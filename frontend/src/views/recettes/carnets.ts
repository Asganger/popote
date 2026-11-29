// Carnets (Cookbooks): vues filtrées sauvegardées. Liste + éditeur de filtre.

import * as api from "../../api.js";
import type { Carnet, Categorie, RecetteSummary, Tag, Uuid } from "../../types.js";
import { UUID_NUL } from "../../types.js";
import { bouton, comparerNoms, confirmer, el, notifier, ouvrirModale, remplacer, tenter } from "../../ui.js";

export interface ActionsCarnets {
  /** Affiche la liste des recettes filtrée par ce carnet. */
  ouvrirCarnet(id: Uuid): void;
}

/**
 * Même règle que `Carnet::contient` côté Rust: au moins une des catégories
 * du carnet (ou aucune exigée) ET au moins un de ses tags (ou aucun exigé).
 */
export function carnetContient(carnet: Carnet, categories: Uuid[], tags: Uuid[]): boolean {
  const categorieOk = carnet.categories.length === 0 || carnet.categories.some((c) => categories.includes(c));
  const tagOk = carnet.tags.length === 0 || carnet.tags.some((t) => tags.includes(t));
  return categorieOk && tagOk;
}

function noms(ids: Uuid[], source: { id: Uuid; nom: string }[]): string {
  return ids
    .map((id) => source.find((s) => s.id === id)?.nom)
    .filter((n): n is string => n !== undefined)
    .sort(comparerNoms)
    .join(", ");
}

export function monterCarnets(conteneur: HTMLElement, actions: ActionsCarnets): void {
  let carnets: Carnet[] = [];
  let categories: Categorie[] = [];
  let tags: Tag[] = [];
  let recettes: RecetteSummary[] = [];

  const compter = (c: Carnet): number => recettes.filter((r) => carnetContient(c, r.categories, r.tags)).length;

  function description(c: Carnet): string {
    const parties: string[] = [];
    if (c.categories.length > 0) parties.push(`Catégories : ${noms(c.categories, categories)}`);
    if (c.tags.length > 0) parties.push(`Tags : ${noms(c.tags, tags).replace(/(^|, )/g, "$1#")}`);
    return parties.length === 0 ? "Toutes les recettes" : parties.join(" · ");
  }

  function rendre(): void {
    if (carnets.length === 0) {
      remplacer(conteneur, [
        el("div", { classe: "vide-etat" }, [
          el("strong", { texte: "Aucun carnet." }),
          el("span", { texte: "Un carnet regroupe les recettes d'une combinaison de catégories et de tags." }),
          bouton("Nouveau carnet", () => editer(null), "principal"),
        ]),
      ]);
      return;
    }
    remplacer(conteneur, [
      el(
        "div",
        { classe: "grille-cartes" },
        carnets.map((c) => {
          const n = compter(c);
          return el("article", { classe: "carte" }, [
            el("h3", { classe: "carte-titre", texte: c.nom }),
            el("p", { classe: "carte-meta", texte: description(c) }),
            el("span", { classe: "badge accent", texte: `${n} recette${n > 1 ? "s" : ""}` }),
            el("div", { classe: "carte-pied" }, [
              bouton("Ouvrir", () => actions.ouvrirCarnet(c.id), "petit"),
              bouton("Modifier", () => editer(c), "petit fantome"),
            ]),
          ]);
        }),
      ),
    ]);
  }

  function editer(existant: Carnet | null): void {
    const carnet: Carnet = existant
      ? { ...existant, categories: [...existant.categories], tags: [...existant.tags] }
      : { id: UUID_NUL, nom: "", categories: [], tags: [] };
    const nom = el("input", { classe: "saisie", attrs: { type: "text", value: carnet.nom, placeholder: "Ex.: Soupers rapides" } });
    const zoneCategories = el("div", { classe: "pastilles" });
    const zoneTags = el("div", { classe: "pastilles" });
    const apercu = el("p", { classe: "texte-secondaire" });

    const choix = (zone: HTMLElement, options: { id: Uuid; nom: string }[], choisis: Uuid[], prefixe: string): void => {
      remplacer(
        zone,
        options.length === 0
          ? [el("span", { classe: "texte-discret", texte: "Aucun" })]
          : options.map((o) =>
              el("button", {
                classe: "pastille",
                texte: `${prefixe}${o.nom}`,
                attrs: { type: "button", "aria-pressed": String(choisis.includes(o.id)) },
                on: {
                  click: () => {
                    const i = choisis.indexOf(o.id);
                    if (i >= 0) choisis.splice(i, 1);
                    else choisis.push(o.id);
                    rendreChoix();
                  },
                },
              }),
            ),
      );
    };
    const rendreChoix = (): void => {
      choix(zoneCategories, categories, carnet.categories, "");
      choix(zoneTags, tags, carnet.tags, "#");
      const n = compter(carnet);
      apercu.textContent = `${description(carnet)} — ${n} recette${n > 1 ? "s" : ""} actuellement.`;
    };
    rendreChoix();

    const actionsModale = [
      ...(existant
        ? [
            {
              libelle: "Supprimer",
              classe: "danger",
              action: async (): Promise<boolean> => {
                const ok = await confirmer(
                  "Supprimer le carnet ?",
                  `« ${existant.nom} » sera supprimé. Les recettes ne sont pas touchées.`,
                  "Supprimer",
                );
                if (!ok) return false;
                const fait = await tenter(async () => {
                  await api.deleteCarnet(existant.id);
                  return true;
                });
                if (fait) {
                  notifier("Carnet supprimé", "succes");
                  await charger();
                }
                return fait === true;
              },
            },
          ]
        : []),
      { libelle: "Annuler", action: () => true },
      {
        libelle: "Enregistrer",
        classe: "principal",
        action: async (): Promise<boolean> => {
          carnet.nom = nom.value.trim();
          if (carnet.nom === "") {
            nom.classList.add("invalide");
            nom.focus();
            return false;
          }
          const id = await tenter(() => api.saveCarnet(carnet));
          if (id === undefined) return false;
          notifier(`Carnet « ${carnet.nom} » enregistré`, "succes");
          await charger();
          return true;
        },
      },
    ];

    ouvrirModale(existant ? "Modifier le carnet" : "Nouveau carnet", [
      el("label", { classe: "champ" }, [el("span", { texte: "Nom" }), nom]),
      el("div", { classe: "champ" }, [el("span", { texte: "Catégories (au moins une)" }), zoneCategories]),
      el("div", { classe: "champ" }, [el("span", { texte: "Tags (au moins un)" }), zoneTags]),
      apercu,
    ], actionsModale);
    nom.focus();
  }

  async function charger(): Promise<void> {
    const donnees = await tenter(() =>
      Promise.all([api.listCarnets(), api.listCategories(), api.listTags(), api.listRecettes()]),
    );
    if (!donnees) return;
    [carnets, categories, tags, recettes] = donnees;
    rendre();
  }

  // Exposé pour le bouton « Nouveau carnet » de l'en-tête.
  conteneur.addEventListener("popote:nouveau-carnet", () => editer(null));
  void charger();
}
