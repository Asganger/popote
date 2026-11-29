// Liste d'épicerie: items générés (cases à cocher), items manuels, export
// texte. Chaque modification est enregistrée aussitôt, dans l'ordre.

import * as api from "../../api.js";
import type { ItemEpicerie, ItemManuel, ListeEpicerie, Uuid } from "../../types.js";
import { bouton, boutonIcone, el, formaterNombre, nouvelId, notifier, ouvrirModale, remplacer, tenter } from "../../ui.js";

export interface OptionsListe {
  liste: ListeEpicerie;
  /** Nom des recettes, pour afficher la provenance des items. */
  nomRecette(id: Uuid): string | null;
}

export function formaterQuantiteItem(item: ItemEpicerie): string {
  if (item.quantite_totale <= 0) return "au besoin";
  return [formaterNombre(item.quantite_totale), item.unite].filter(Boolean).join(" ");
}

export function monterListe(conteneur: HTMLElement, options: OptionsListe): void {
  const liste = options.liste;
  // Enregistrements chaînés: une sauvegarde lente ne peut pas écraser une plus récente.
  let file: Promise<unknown> = Promise.resolve();
  const enregistrer = (): void => {
    file = file.then(() => tenter(() => api.saveListeEpicerie(liste)));
  };

  const changer = (): void => {
    enregistrer();
    rendre();
  };

  function ligneItem(item: ItemEpicerie): HTMLElement {
    const sources = item.recettes_sources
      .map((id) => options.nomRecette(id))
      .filter((n): n is string => n !== null)
      .join(", ");
    return el("li", { classe: `item-epicerie${item.coche ? " coche" : ""}` }, [
      el("label", { classe: "item-case" }, [
        el("input", {
          attrs: { type: "checkbox", checked: item.coche },
          on: { change: () => { item.coche = !item.coche; changer(); } },
        }),
        el("span", { classe: "item-texte" }, [
          el("span", { classe: "item-nom", texte: item.ingredient_nom }),
          sources ? el("small", { classe: "item-sources", texte: sources }) : null,
        ]),
      ]),
      item.fusion_suggeree
        ? el("span", {
            classe: "badge alerte",
            texte: "unités différentes",
            attrs: { title: "Même ingrédient dans des unités non convertibles: à additionner à la main." },
          })
        : null,
      el("span", { classe: "item-quantite", texte: formaterQuantiteItem(item) }),
    ]);
  }

  function ligneManuelle(item: ItemManuel): HTMLElement {
    return el("li", { classe: `item-epicerie${item.coche ? " coche" : ""}` }, [
      el("label", { classe: "item-case" }, [
        el("input", {
          attrs: { type: "checkbox", checked: item.coche },
          on: { change: () => { item.coche = !item.coche; changer(); } },
        }),
        el("span", { classe: "item-texte" }, [el("span", { classe: "item-nom", texte: item.texte })]),
      ]),
      boutonIcone("×", `Retirer « ${item.texte} »`, () => {
        liste.items_manuels = liste.items_manuels.filter((m) => m !== item);
        changer();
      }, "danger"),
    ]);
  }

  function ajoutManuel(): HTMLElement {
    const saisie = el("input", {
      classe: "saisie",
      attrs: { type: "text", placeholder: "Ajouter un article (papier essuie-tout, lait…)", maxlength: 120 },
    });
    const ajouter = (): void => {
      const texte = saisie.value.trim();
      if (texte === "") return;
      liste.items_manuels.push({ id: nouvelId(), texte, coche: false });
      changer();
      // Le rendu recrée le champ: on remet le focus pour enchaîner les ajouts.
      conteneur.querySelector<HTMLInputElement>(".ajout-manuel input")?.focus();
    };
    saisie.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      ajouter();
    });
    return el("div", { classe: "ajout-manuel" }, [saisie, bouton("Ajouter", ajouter)]);
  }

  async function exporter(): Promise<void> {
    await file;
    const texte = await tenter(() => api.exportTexteEpicerie(liste.id));
    if (texte === undefined) return;
    const zone = el("textarea", { classe: "saisie zone-export", attrs: { readonly: true, rows: 16 } });
    zone.value = texte;
    ouvrirModale("Liste en texte", [zone], [
      { libelle: "Fermer", action: () => true },
      {
        libelle: "Copier",
        classe: "principal",
        action: async () => {
          try {
            await navigator.clipboard.writeText(texte);
            notifier("Liste copiée dans le presse-papiers", "succes");
            return true;
          } catch {
            zone.select();
            notifier("Copie automatique impossible: le texte est sélectionné, faites Ctrl+C.", "erreur");
            return false;
          }
        },
      },
    ], true);
    zone.select();
  }

  function rendre(): void {
    const aAcheter = liste.items.filter((i) => !i.coche);
    const dansPanier = liste.items.filter((i) => i.coche);
    const manuels = liste.items_manuels;
    const total = liste.items.length + manuels.length;
    const coches = dansPanier.length + manuels.filter((m) => m.coche).length;

    remplacer(conteneur, [
      el("div", { classe: "barre-liste" }, [
        el("span", { classe: "compte", texte: total === 0 ? "Liste vide" : `${coches} / ${total} dans le panier` }),
        el("div", { classe: "actions" }, [
          coches > 0
            ? bouton("Tout décocher", () => {
                for (const i of liste.items) i.coche = false;
                for (const m of manuels) m.coche = false;
                changer();
              }, "fantome")
            : null,
          bouton("Exporter en texte", () => void exporter()),
        ]),
      ]),
      el("section", { classe: "panneau" }, [
        el("div", { classe: "panneau-titre" }, [el("h2", { texte: "À acheter" })]),
        liste.items.length === 0
          ? el("p", { classe: "texte-discret", texte: "Aucun ingrédient: les recettes du plan n'en ont pas, ou ils sont tous exclus." })
          : aAcheter.length === 0
            ? el("p", { classe: "texte-secondaire", texte: "Tout est dans le panier." })
            : el("ul", { classe: "liste-epicerie" }, aAcheter.map(ligneItem)),
      ]),
      el("section", { classe: "panneau" }, [
        el("div", { classe: "panneau-titre" }, [el("h2", { texte: "Autres articles" })]),
        manuels.length > 0 ? el("ul", { classe: "liste-epicerie" }, manuels.map(ligneManuelle)) : null,
        ajoutManuel(),
      ]),
      dansPanier.length > 0
        ? el("section", { classe: "panneau panier" }, [
            el("div", { classe: "panneau-titre" }, [el("h2", { texte: `Dans le panier (${dansPanier.length})` })]),
            el("ul", { classe: "liste-epicerie" }, dansPanier.map(ligneItem)),
          ])
        : null,
    ]);
  }

  rendre();
}
