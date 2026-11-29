// Liste des recettes: recherche, filtres (carnet, catégories, tags,
// favoris, envie) et grille de cartes.

import * as api from "../../api.js";
import type { Carnet, Categorie, FiltreRecette, RecetteSummary, Tag, Uuid } from "../../types.js";
import {
  bouton,
  boutonIcone,
  comparerNoms,
  differer,
  el,
  etoiles,
  formaterDuree,
  notifier,
  remplacer,
  tenter,
} from "../../ui.js";

export interface ActionsListe {
  ouvrir(id: Uuid | null): void;
  importer(): void;
}

export interface OptionsListe {
  /** Carnet présélectionné (ouverture depuis la vue Carnets). */
  carnetId?: Uuid | null;
}

const LIBELLE_DIFFICULTE = { facile: "Facile", moyen: "Moyen", difficile: "Difficile" } as const;

export function monterListe(conteneur: HTMLElement, actions: ActionsListe, options: OptionsListe = {}): void {
  // --- État local -------------------------------------------------------------
  const filtre: FiltreRecette = {
    categories: [],
    tags: [],
    favoris_seulement: false,
    envie_seulement: false,
    recherche: null,
  };
  let carnetId: Uuid | null = options.carnetId ?? null;
  let categories: Categorie[] = [];
  let tags: Tag[] = [];
  let carnets: Carnet[] = [];
  let requete = 0;
  // Une photo remplacée garde son nom de fichier: version par montage de la
  // liste pour ne pas afficher l'ancienne depuis le cache.
  const versionPhotos = Date.now();

  // --- Structure ----------------------------------------------------------------
  const recherche = el("input", {
    classe: "saisie recherche",
    attrs: { type: "search", placeholder: "Rechercher une recette ou un ingrédient…", "aria-label": "Recherche" },
  });
  const choixCarnet = el("select", { classe: "saisie", attrs: { "aria-label": "Carnet" } });
  const basculeFavoris = el("button", { classe: "pastille", texte: "★ Favoris", attrs: { type: "button", "aria-pressed": "false" } });
  const basculeEnvie = el("button", { classe: "pastille", texte: "Envie de cuisiner", attrs: { type: "button", "aria-pressed": "false" } });
  const zoneCategories = el("div", { classe: "pastilles" });
  const zoneTags = el("div", { classe: "pastilles" });
  const compte = el("span", { classe: "compte" });
  const grille = el("div");

  remplacer(conteneur, [
    el("div", { classe: "filtres" }, [
      el("div", { classe: "filtres-ligne" }, [recherche, choixCarnet, basculeFavoris, basculeEnvie, compte]),
      el("div", { classe: "filtres-groupe" }, [el("span", { classe: "etiquette", texte: "Catégories" }), zoneCategories]),
      el("div", { classe: "filtres-groupe" }, [el("span", { classe: "etiquette", texte: "Tags" }), zoneTags]),
    ]),
    grille,
  ]);

  // --- Rendu --------------------------------------------------------------------
  function pastilleFiltre(nom: string, actif: boolean, basculer: () => void): HTMLButtonElement {
    return el("button", {
      classe: "pastille",
      texte: nom,
      attrs: { type: "button", "aria-pressed": String(actif) },
      on: { click: basculer },
    });
  }

  function basculerDans(liste: Uuid[], id: Uuid): void {
    const i = liste.indexOf(id);
    if (i >= 0) liste.splice(i, 1);
    else liste.push(id);
  }

  function rendreFiltres(): void {
    remplacer(
      zoneCategories,
      categories.map((c) =>
        pastilleFiltre(c.nom, filtre.categories.includes(c.id), () => {
          basculerDans(filtre.categories, c.id);
          carnetId = null;
          rafraichir();
        }),
      ),
    );
    remplacer(
      zoneTags,
      tags.length === 0
        ? [el("span", { classe: "texte-discret", texte: "Aucun tag" })]
        : tags.map((t) =>
            pastilleFiltre(t.nom, filtre.tags.includes(t.id), () => {
              basculerDans(filtre.tags, t.id);
              carnetId = null;
              rafraichir();
            }),
          ),
    );
    remplacer(choixCarnet, [
      el("option", { texte: "Tous les carnets", attrs: { value: "" } }),
      ...carnets.map((c) => el("option", { texte: c.nom, attrs: { value: c.id, selected: c.id === carnetId } })),
    ]);
    basculeFavoris.setAttribute("aria-pressed", String(filtre.favoris_seulement));
    basculeEnvie.setAttribute("aria-pressed", String(filtre.envie_seulement));
  }

  function nomsDe(ids: Uuid[], source: { id: Uuid; nom: string }[]): string[] {
    return ids
      .map((id) => source.find((s) => s.id === id)?.nom)
      .filter((n): n is string => n !== undefined)
      .sort(comparerNoms);
  }

  function carte(r: RecetteSummary): HTMLElement {
    const total = (r.temps_prep_min ?? 0) + (r.temps_cuisson_min ?? 0);
    const favori = boutonIcone(
      r.est_favori ? "★" : "☆",
      r.est_favori ? "Retirer des favoris" : "Ajouter aux favoris",
      (e) => {
        e.stopPropagation();
        void basculerFavori(r);
      },
      r.est_favori ? "actif" : "",
    );
    const urlPhoto = r.photo_path ? api.urlPhoto(r.photo_path, versionPhotos) : null;
    const photo = urlPhoto
      ? el("img", {
          classe: "carte-photo",
          attrs: { src: urlPhoto, alt: "", loading: "lazy" },
          // Fichier disparu: la carte reste lisible sans image.
          on: { error: (e) => (e.currentTarget as HTMLElement).remove() },
        })
      : null;
    return el(
      "article",
      {
        classe: photo ? "carte cliquable avec-photo" : "carte cliquable",
        attrs: { tabindex: 0, role: "button", "aria-label": `Ouvrir ${r.nom}` },
        on: {
          click: () => actions.ouvrir(r.id),
          keydown: (e) => {
            if (e.key === "Enter") actions.ouvrir(r.id);
          },
        },
      },
      [
        photo,
        el("div", { classe: "carte-coin" }, [favori]),
        el("h3", { classe: "carte-titre", texte: r.nom }),
        el("div", { classe: "carte-meta" }, [
          formaterDuree(total) ? el("span", { texte: `⏱ ${formaterDuree(total)}` }) : null,
          r.difficulte ? el("span", { texte: LIBELLE_DIFFICULTE[r.difficulte] }) : null,
          el("span", { texte: `${r.portions_base} portions` }),
        ]),
        r.evaluation ? etoiles(r.evaluation) : null,
        el("div", { classe: "carte-pied" }, [
          r.envie_cuisiner ? el("span", { classe: "badge accent", texte: "Envie" }) : null,
          ...nomsDe(r.categories, categories).map((n) => el("span", { classe: "badge", texte: n })),
          ...nomsDe(r.tags, tags).map((n) => el("span", { classe: "badge", texte: `#${n}` })),
        ]),
      ],
    );
  }

  function rendreGrille(recettes: RecetteSummary[]): void {
    const filtreActif =
      filtre.categories.length > 0 ||
      filtre.tags.length > 0 ||
      filtre.favoris_seulement ||
      filtre.envie_seulement ||
      (filtre.recherche ?? "") !== "";
    compte.textContent = `${recettes.length} recette${recettes.length > 1 ? "s" : ""}`;
    if (recettes.length === 0) {
      remplacer(grille, [
        el("div", { classe: "vide-etat" }, filtreActif
          ? [el("strong", { texte: "Aucune recette ne correspond." }), el("span", { texte: "Essayez d'élargir les filtres." })]
          : [
              el("strong", { texte: "Votre carnet est vide." }),
              el("span", { texte: "Créez une recette ou collez-en une depuis un PDF GoodFood." }),
              el("div", { classe: "pastilles" }, [
                bouton("Nouvelle recette", () => actions.ouvrir(null), "principal"),
                bouton("Importer une recette", () => actions.importer()),
              ]),
            ]),
      ]);
      return;
    }
    remplacer(grille, [el("div", { classe: "grille-cartes" }, recettes.map(carte))]);
  }

  // --- Données ------------------------------------------------------------------
  function appliquerCarnet(): void {
    const carnet = carnets.find((c) => c.id === carnetId);
    if (carnet) {
      filtre.categories = [...carnet.categories];
      filtre.tags = [...carnet.tags];
    }
  }

  async function chargerRecettes(): Promise<void> {
    const numero = ++requete;
    const recettes = await tenter(() => api.listRecettes(filtre));
    // Une réponse plus ancienne ne doit pas écraser la plus récente.
    if (recettes && numero === requete) rendreGrille(recettes);
  }

  function rafraichir(): void {
    rendreFiltres();
    void chargerRecettes();
  }

  async function basculerFavori(r: RecetteSummary): Promise<void> {
    await tenter(async () => {
      const complete = await api.getRecette(r.id);
      complete.est_favori = !complete.est_favori;
      await api.saveRecette(complete);
      notifier(complete.est_favori ? `${r.nom} ajoutée aux favoris` : `${r.nom} retirée des favoris`, "succes");
      await chargerRecettes();
    });
  }

  // --- Événements ---------------------------------------------------------------
  const rechercher = differer(() => {
    const texte = recherche.value.trim();
    filtre.recherche = texte === "" ? null : texte;
    void chargerRecettes();
  }, 200);
  recherche.addEventListener("input", rechercher);
  choixCarnet.addEventListener("change", () => {
    carnetId = choixCarnet.value === "" ? null : choixCarnet.value;
    if (carnetId === null) {
      filtre.categories = [];
      filtre.tags = [];
    }
    appliquerCarnet();
    rafraichir();
  });
  basculeFavoris.addEventListener("click", () => {
    filtre.favoris_seulement = !filtre.favoris_seulement;
    rafraichir();
  });
  basculeEnvie.addEventListener("click", () => {
    filtre.envie_seulement = !filtre.envie_seulement;
    rafraichir();
  });

  void (async () => {
    const donnees = await tenter(() => Promise.all([api.listCategories(), api.listTags(), api.listCarnets()]));
    if (donnees) [categories, tags, carnets] = donnees;
    appliquerCarnet();
    rafraichir();
    recherche.focus();
  })();
}
