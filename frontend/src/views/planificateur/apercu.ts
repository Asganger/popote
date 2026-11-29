// Aperçu d'une recette depuis le planificateur: photo, nom, temps de
// préparation et portions. Fenêtre fermable (croix, clic en dehors, Échap).

import * as api from "../../api.js";
import type { Recette, Uuid } from "../../types.js";
import { el, formaterDuree, ouvrirModale, rendreFermable, tenter } from "../../ui.js";

function ligne(libelle: string, valeur: string): HTMLElement {
  return el("div", { classe: "apercu-ligne" }, [
    el("span", { classe: "texte-secondaire", texte: libelle }),
    el("strong", { texte: valeur }),
  ]);
}

/** Contenu de l'aperçu (exporté pour être testable sans backend). */
export function contenuApercu(recette: Recette, portionsPrevues: number | null): HTMLElement[] {
  const url = recette.photo_path ? api.urlPhoto(recette.photo_path) : null;
  const photo = url
    ? el("img", {
        classe: "apercu-photo",
        attrs: { src: url, alt: `Photo de ${recette.nom}` },
        // Fichier disparu: l'aperçu reste lisible sans image.
        on: { error: (e) => (e.currentTarget as HTMLElement).remove() },
      })
    : el("div", { classe: "apercu-sans-photo texte-discret", texte: "Pas de photo" });
  const portions =
    portionsPrevues && portionsPrevues !== recette.portions_base
      ? `${portionsPrevues} prévues (recette pour ${recette.portions_base})`
      : `${recette.portions_base}`;
  return [
    photo,
    el("div", { classe: "apercu-details" }, [
      ligne("Préparation", formaterDuree(recette.temps_prep_min) ?? "non précisée"),
      recette.temps_cuisson_min ? ligne("Cuisson", formaterDuree(recette.temps_cuisson_min) ?? "") : null,
      ligne("Portions", portions),
    ]),
  ];
}

/** Ouvre l'aperçu de la recette `id` (relue en base pour être à jour). */
export async function ouvrirApercu(id: Uuid, portionsPrevues: number | null): Promise<void> {
  const recette = await tenter(() => api.getRecette(id));
  if (!recette) return;
  const modale = ouvrirModale(recette.nom, contenuApercu(recette, portionsPrevues), [
    { libelle: "Fermer", action: () => true },
  ]);
  modale.element.classList.add("apercu-recette");
  rendreFermable(modale);
}
