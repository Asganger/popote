// Point d'entrée: navigation entre onglets (par l'ancre de l'URL) et sélecteur
// de profil. Chaque onglet est une vue montée dans #vue, qui gère son état
// localement; changer d'onglet la démonte entièrement.

import * as api from "./api.js";
import { el, notifier, tenter } from "./ui.js";
import { monterRecettes } from "./views/recettes/index.js";
import { monterPlanificateur } from "./views/planificateur/index.js";
import { monterEpicerie } from "./views/epicerie/index.js";
import { monterPrep } from "./views/prep/index.js";
import { monterTheme } from "./theme.js";
import { ouvrirPreferences } from "./preferences.js";

type NomOnglet = "recettes" | "planificateur" | "epicerie" | "prep";

const VUES: Record<NomOnglet, (conteneur: HTMLElement) => void> = {
  recettes: monterRecettes,
  planificateur: monterPlanificateur,
  epicerie: monterEpicerie,
  prep: monterPrep,
};

function ongletDepuisAncre(): NomOnglet {
  const nom = window.location.hash.replace(/^#/, "");
  return nom in VUES ? (nom as NomOnglet) : "recettes";
}

function afficherOnglet(): void {
  const actif = ongletDepuisAncre();
  for (const onglet of document.querySelectorAll<HTMLButtonElement>(".onglet")) {
    onglet.setAttribute("aria-selected", String(onglet.dataset.onglet === actif));
  }
  const conteneur = document.getElementById("vue");
  if (!conteneur) return;
  // Un nouveau conteneur à chaque montage: les écouteurs de l'ancienne vue
  // disparaissent avec lui.
  const neuf = el("div");
  conteneur.replaceChildren(neuf);
  conteneur.scrollTop = 0;
  VUES[actif](neuf);
}

async function monterProfils(): Promise<void> {
  const selecteur = document.getElementById("profil-actif");
  if (!(selecteur instanceof HTMLSelectElement)) return;
  await tenter(async () => {
    const [profils, actif] = await Promise.all([api.listProfils(), api.getProfilActif()]);
    selecteur.replaceChildren(
      ...profils.map((p) => el("option", { texte: p.nom, attrs: { value: p.id, selected: p.id === actif.id } })),
    );
  });
  document.getElementById("preferences-profil")?.addEventListener("click", () => {
    void tenter(async () => {
      const profil = await api.getProfilActif();
      ouvrirPreferences(profil, (maj) => {
        const option = [...selecteur.options].find((o) => o.value === maj.id);
        if (option) option.textContent = maj.nom;
      });
    });
  });
  selecteur.addEventListener("change", () => {
    void tenter(async () => {
      await api.setProfilActif(selecteur.value);
      notifier(`Profil actif: ${selecteur.selectedOptions[0]?.textContent ?? ""}`, "succes");
    });
  });
}

function demarrer(): void {
  for (const onglet of document.querySelectorAll<HTMLButtonElement>(".onglet")) {
    onglet.addEventListener("click", () => {
      window.location.hash = onglet.dataset.onglet ?? "recettes";
    });
  }
  window.addEventListener("hashchange", afficherOnglet);
  afficherOnglet();
  monterTheme();
  void monterProfils();
}

demarrer();
