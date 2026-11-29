// Onglet Recettes: navigation entre la liste, les carnets, l'éditeur et
// l'import de texte. L'écran courant est un état local de l'onglet.

import * as api from "../../api.js";
import type { RecetteImportee, Uuid } from "../../types.js";
import { bouton, el, notifier, ouvrirModale, remplacer, tenter } from "../../ui.js";
import { monterCarnets } from "./carnets.js";
import { monterEditeur } from "./editeur.js";
import { creerImportFichier } from "./import-fichier.js";
import { monterListe } from "./liste.js";

type Ecran =
  | { type: "liste"; carnetId: Uuid | null }
  | { type: "carnets" }
  | { type: "editeur"; id: Uuid | null; importation?: RecetteImportee };

const EXEMPLE_IMPORT = `Poulet au beurre
4 portions · Préparation : 20 min · Cuisson : 35 min

Ingrédients
- 600 g de hauts de cuisse de poulet
- 2 c. à soupe de beurre
- 1 oignon, haché
- 1 boîte (796 ml) de tomates broyées

Préparation
1. Hacher l'oignon.
2. Dorer le poulet dans le beurre…`;

export function monterRecettes(conteneur: HTMLElement): void {
  function afficher(ecran: Ecran): void {
    const zone = el("div");
    remplacer(conteneur, [zone]);

    if (ecran.type === "editeur") {
      monterEditeur(zone, {
        id: ecran.id,
        ...(ecran.importation
          ? {
              importation: ecran.importation,
              reimporter: (r: RecetteImportee) => afficher({ type: "editeur", id: null, importation: r }),
            }
          : {}),
        retour: () => afficher({ type: "liste", carnetId: null }),
      });
      return;
    }

    const contenu = el("div");
    const surCarnets = ecran.type === "carnets";
    const sousNav = el("div", { classe: "sous-nav", attrs: { role: "tablist" } }, [
      el("button", {
        texte: "Toutes les recettes",
        attrs: { type: "button", role: "tab", "aria-selected": String(!surCarnets) },
        on: { click: () => afficher({ type: "liste", carnetId: null }) },
      }),
      el("button", {
        texte: "Carnets",
        attrs: { type: "button", role: "tab", "aria-selected": String(surCarnets) },
        on: { click: () => afficher({ type: "carnets" }) },
      }),
    ]);
    const actions = surCarnets
      ? [bouton("Nouveau carnet", () => contenu.dispatchEvent(new Event("popote:nouveau-carnet")), "principal")]
      : [
          bouton("Importer", importer),
          bouton("Nouvelle recette", () => afficher({ type: "editeur", id: null }), "principal"),
        ];

    remplacer(zone, [
      el("div", { classe: "page" }, [
        el("div", { classe: "page-titre" }, [
          el("h1", { texte: "Recettes" }),
          sousNav,
          el("div", { classe: "actions" }, actions),
        ]),
        contenu,
      ]),
    ]);

    if (surCarnets) {
      monterCarnets(contenu, { ouvrirCarnet: (id) => afficher({ type: "liste", carnetId: id }) });
    } else {
      monterListe(
        contenu,
        { ouvrir: (id) => afficher({ type: "editeur", id }), importer },
        { carnetId: ecran.carnetId },
      );
    }
  }

  /** Import depuis une adresse web, un fichier (PDF, photo) ou un texte collé; ouvre l'éditeur avec le brouillon. */
  function importer(): void {
    let mode: "url" | "fichier" | "texte" = "url";
    const fichier = creerImportFichier();
    const champUrl = el("input", {
      classe: "saisie",
      attrs: { type: "url", placeholder: "https://www.exemple.com/recettes/soupe-a-l-oignon", "aria-label": "Adresse de la recette" },
    });
    const zoneTexte = el("textarea", {
      classe: "saisie zone-import",
      attrs: { placeholder: EXEMPLE_IMPORT, spellcheck: false, "aria-label": "Texte de la recette" },
    });
    const aide = el("p", { classe: "texte-secondaire" });
    const contenu = el("div");
    const onglets = el("div", { classe: "sous-nav", attrs: { role: "tablist" } });

    function rendreMode(): void {
      remplacer(
        onglets,
        ([["url", "Adresse web"], ["fichier", "Fichier (PDF, photo)"], ["texte", "Texte collé"]] as const).map(([m, libelle]) =>
          el("button", {
            texte: libelle,
            attrs: { type: "button", role: "tab", "aria-selected": String(mode === m) },
            on: { click: () => { mode = m; rendreMode(); } },
          }),
        ),
      );
      aide.textContent = {
        url: "Collez l'adresse d'une page de recette. Popote lit les données de recette publiées par le site (la plupart des sites en ont), sinon le texte de la page; vous pourrez tout vérifier avant d'enregistrer.",
        fichier: "Ouvrez un PDF ou une photo. Le texte est lu directement dans le PDF, sinon par reconnaissance de caractères (OCR Windows); relisez-le avant d'analyser.",
        texte: "Collez le texte d'une recette (copié d'un PDF GoodFood, d'un site ou d'un courriel). Popote repère le titre, les portions, les temps, les ingrédients et les étapes; vous pourrez tout vérifier avant d'enregistrer.",
      }[mode];
      remplacer(contenu, [mode === "url" ? champUrl : mode === "fichier" ? fichier.element : zoneTexte]);
      modale.element.classList.toggle("tres-large", mode === "fichier");
      if (mode === "url") champUrl.focus();
      else if (mode === "fichier") fichier.focus();
      else zoneTexte.focus();
    }

    async function analyser(): Promise<boolean> {
      if (mode === "fichier") {
        const texte = fichier.texte().trim();
        if (texte === "") {
          notifier("Ouvrez un fichier et lisez son texte avant d'analyser.", "erreur");
          return false;
        }
        const importation = await tenter(() => api.importTexte(texte));
        if (!importation) return false;
        afficher({ type: "editeur", id: null, importation });
        return true;
      }
      const champ = mode === "url" ? champUrl : zoneTexte;
      const valeur = champ.value.trim();
      if (valeur === "") {
        champ.classList.add("invalide");
        champ.focus();
        return false;
      }
      const avant = aide.textContent;
      if (mode === "url") aide.textContent = "Téléchargement et analyse de la page…";
      const importation = await tenter(() => (mode === "url" ? api.importUrl(valeur) : api.importTexte(valeur)));
      aide.textContent = avant;
      if (!importation) return false;
      afficher({ type: "editeur", id: null, importation });
      return true;
    }

    const modale = ouvrirModale(
      "Importer une recette",
      [onglets, aide, contenu],
      [
        { libelle: "Annuler", action: () => true },
        { libelle: "Analyser", classe: "principal", action: analyser },
      ],
      true,
    );
    champUrl.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void analyser().then((ok) => { if (ok) modale.fermer(); });
    });
    rendreMode();
  }

  afficher({ type: "liste", carnetId: null });
}
