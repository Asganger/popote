// Éditeur de recette: création, modification, suppression. Sert aussi à
// relire une recette importée (brouillon non sauvegardé).

import * as api from "../../api.js";
import type {
  Carnet,
  Categorie,
  Difficulte,
  Etape,
  EvenementScoring,
  Ingredient,
  RaisonRejet,
  Recette,
  RecetteImportee,
  Tag,
  Uuid,
} from "../../types.js";
import { UUID_NUL } from "../../types.js";
import {
  bouton,
  boutonIcone,
  comparerNoms,
  confirmer,
  el,
  lireEntier,
  lireNombre,
  notifier,
  remplacer,
  tenter,
} from "../../ui.js";
import { carnetContient } from "./carnets.js";

export interface OptionsEditeur {
  /** Recette existante à charger; `null` pour une nouvelle recette. */
  id: Uuid | null;
  /** Recette importée (brouillon non sauvegardé), avec sa langue. */
  importation?: RecetteImportee;
  /** Remplace le brouillon par un nouvel import (texte traduit). */
  reimporter?(importation: RecetteImportee): void;
  retour(): void;
}

const NOMS_LANGUES: Record<string, string> = {
  en: "anglais",
  es: "espagnol",
  de: "allemand",
  it: "italien",
  pt: "portugais",
  nl: "néerlandais",
  sv: "suédois",
  tr: "turc",
  ru: "russe",
};

/** Ligne « Source : … » des notes d'un import par URL, à reporter sur la traduction. */
function ligneSource(notes: string | null): string | null {
  return notes?.split("\n").find((l) => l.startsWith("Source : ")) ?? null;
}

/**
 * Reporte sur un nouvel import le classement choisi dans le brouillon. Le
 * parseur ne remplit jamais ces champs: les reprendre ne perd rien de la
 * traduction.
 */
export function reporterClassement(depuis: Recette, vers: Recette): void {
  vers.categories = [...depuis.categories];
  vers.tags = [...depuis.tags];
  vers.evaluation = depuis.evaluation;
  vers.est_favori = depuis.est_favori;
  vers.envie_cuisiner = depuis.envie_cuisiner;
}

const UNITES_COURANTES = [
  "g", "kg", "ml", "l", "c. à soupe", "c. à thé", "tasse", "lb", "oz", "pincée", "gousse", "boîte", "paquet",
  "cup", "tbsp", "tsp",
];

const LIBELLES_REJET: Record<RaisonRejet, string> = {
  type: "Pas le bon type de repas",
  duree: "Trop long",
  ingredient: "Ingrédient",
  repetition: "Trop souvent",
  autre: "Autre",
};

export function nouvelleRecette(): Recette {
  const maintenant = new Date().toISOString();
  return {
    id: UUID_NUL,
    nom: "",
    portions_base: 4,
    temps_prep_min: null,
    temps_cuisson_min: null,
    difficulte: null,
    notes_personnelles: null,
    evaluation: null,
    photo_path: null,
    score_fraicheur: 1,
    categories: [],
    tags: [],
    carnets: [],
    ingredients: [],
    etapes: [],
    est_favori: false,
    envie_cuisiner: false,
    created_at: maintenant,
    updated_at: maintenant,
  };
}

function nouvelIngredient(ordre: number): Ingredient {
  return { id: UUID_NUL, recette_id: UUID_NUL, nom: "", quantite: null, unite: null, est_principal: false, ordre };
}

function nouvelleEtape(ordre: number): Etape {
  return {
    id: UUID_NUL,
    recette_id: UUID_NUL,
    ordre,
    description: "",
    preparable_avance: false,
    duree_conservation_h: null,
  };
}

function deplacer<T>(liste: T[], depuis: number, vers: number): void {
  if (vers < 0 || vers >= liste.length) return;
  const [element] = liste.splice(depuis, 1);
  if (element !== undefined) liste.splice(vers, 0, element);
}

export function monterEditeur(conteneur: HTMLElement, options: OptionsEditeur): void {
  // --- État local -------------------------------------------------------------
  const brouillon = options.importation?.recette;
  let recette: Recette = brouillon ?? nouvelleRecette();
  let categories: Categorie[] = [];
  let tags: Tag[] = [];
  let carnets: Carnet[] = [];
  let rejets: EvenementScoring[] = [];
  let modifie = brouillon !== undefined;
  let enregistrement = false;
  const estImport = brouillon !== undefined;
  const nbAvance = brouillon?.etapes.filter((e) => e.preparable_avance).length ?? 0;
  const langue = options.importation?.langue ?? null;
  // Bandeau de langue: rempli une fois le profil actif connu (clé DeepL).
  const bandeauLangue = el("div", { classe: "bandeau" });
  const etrangere = langue !== null && langue !== "fr";
  // Bandeaux d'un brouillon importé, retirés au premier enregistrement. Un
  // brouillon n'a d'étapes « préparables d'avance » que si la détection
  // automatique les a marquées.
  const bandeauxImport: HTMLElement[] = estImport
    ? [
        el("div", { classe: "bandeau" }, [
          el("strong", { texte: "Recette importée." }),
          el("span", { texte: "Vérifiez les ingrédients et les étapes, puis enregistrez." }),
        ]),
        ...(etrangere ? [bandeauLangue] : []),
        ...(nbAvance > 0
          ? [
              el("div", { classe: "bandeau" }, [
                el("strong", {
                  texte: `${nbAvance} élément${nbAvance > 1 ? "s" : ""} préparable${nbAvance > 1 ? "s" : ""} d'avance détecté${nbAvance > 1 ? "s" : ""} automatiquement.`,
                }),
                el("span", { texte: "Vérifiez avant d'enregistrer." }),
              ]),
            ]
          : []),
      ]
    : [];

  // Retouche du contenu (nom, quantités, ingrédients, étapes, notes…) par
  // l'utilisateur: la traduction la remplacerait. Le classement (catégories,
  // tags, évaluation, favori, envie) n'en fait pas partie: il est reporté.
  let contenuRetouche = false;
  const marquerModifie = (contenu = true): void => {
    modifie = true;
    if (contenu) contenuRetouche = true;
  };

  async function traduire(declencheur: HTMLButtonElement): Promise<void> {
    const importation = options.importation;
    if (!importation || !options.reimporter) return;
    if (
      contenuRetouche &&
      !(await confirmer(
        "Remplacer vos corrections ?",
        "La traduction repart du texte importé : vos modifications du nom, des ingrédients, des étapes et des notes seront perdues. Les catégories, tags, évaluation et favoris sont conservés.",
        "Traduire quand même",
      ))
    ) {
      return;
    }
    declencheur.disabled = true;
    declencheur.textContent = "Traduction…";
    const traduction = await tenter(async () => {
      const texte = await api.traduireTexte(importation.texte_source);
      return api.importTexte(texte);
    });
    if (!traduction) {
      declencheur.disabled = false;
      declencheur.textContent = "Traduire avec DeepL";
      return;
    }
    const source = ligneSource(importation.recette.notes_personnelles);
    if (source && !ligneSource(traduction.recette.notes_personnelles)) {
      const notes = traduction.recette.notes_personnelles;
      traduction.recette.notes_personnelles = notes ? `${notes}\n\n${source}` : source;
    }
    reporterClassement(recette, traduction.recette);
    notifier("Recette traduite avec DeepL", "succes");
    options.reimporter(traduction);
  }

  async function rendreBandeauLangue(): Promise<void> {
    if (!etrangere || langue === null) return;
    const nom = NOMS_LANGUES[langue] ?? `langue « ${langue} »`;
    const profil = await tenter(() => api.getProfilActif());
    const cle = profil?.prefs.deepl_api_key?.trim();
    if (cle && options.reimporter) {
      const traduire_ = bouton("Traduire avec DeepL", () => void traduire(traduire_), "petit principal");
      remplacer(bandeauLangue, [el("strong", { texte: `Recette en ${nom} détectée.` }), traduire_]);
    } else {
      remplacer(bandeauLangue, [
        el("strong", { texte: `Recette en ${nom} détectée.` }),
        el("span", { texte: "Configurez une clé DeepL dans les préférences pour traduire automatiquement." }),
      ]);
    }
  }
  void rendreBandeauLangue();

  // --- Structure ----------------------------------------------------------------
  const titre = el("h1");
  const actionsTitre = el("div", { classe: "actions" });
  const colonne = el("div");
  const cote = el("aside", { classe: "editeur-cote" });
  const listeIngredients = el("div");
  const listeEtapes = el("ol");
  const zoneCategories = el("div", { classe: "pastilles" });
  const zoneTags = el("div", { classe: "pastilles" });
  const zoneCarnets = el("div");
  const zoneRejets = el("div");
  const zonePhoto = el("div", { classe: "zone-photo" });
  // Remplacée sous le même nom de fichier, une photo serait servie depuis le cache.
  let versionPhoto = Date.now();

  remplacer(conteneur, [
    el("div", { classe: "page" }, [
      el("div", { classe: "page-titre" }, [
        boutonIcone("←", "Retour aux recettes", () => void quitter()),
        titre,
        actionsTitre,
      ]),
      ...bandeauxImport,
      el("div", { classe: "editeur" }, [colonne, cote]),
    ]),
  ]);

  // --- Champs simples ---------------------------------------------------------
  function champTexte(
    libelle: string,
    valeur: string,
    maj: (v: string) => void,
    attrs: Record<string, string | number | boolean> = {},
    classe = "champ",
  ): HTMLLabelElement {
    const saisie = el("input", { classe: "saisie", attrs: { type: "text", value: valeur, ...attrs } });
    saisie.addEventListener("input", () => {
      maj(saisie.value);
      marquerModifie();
    });
    return el("label", { classe }, [el("span", { texte: libelle }), saisie]);
  }

  function champNombre(libelle: string, valeur: number | null, maj: (v: number | null) => void, min = 0): HTMLLabelElement {
    return champTexte(libelle, valeur === null ? "" : String(valeur), (v) => maj(lireEntier(v)), {
      inputmode: "numeric",
      placeholder: "—",
      "data-min": min,
    });
  }

  function rendreTitre(): void {
    titre.textContent = recette.nom.trim() || (recette.id === UUID_NUL ? "Nouvelle recette" : "Sans nom");
    remplacer(actionsTitre, [
      recette.id !== UUID_NUL ? bouton("Supprimer", () => void supprimer(), "danger") : null,
      bouton("Annuler", () => void quitter()),
      bouton(enregistrement ? "Enregistrement…" : "Enregistrer", () => void enregistrer(), "principal", {
        disabled: enregistrement,
      }),
    ]);
  }

  // --- Ingrédients ------------------------------------------------------------
  function rendreIngredients(focusIndex?: number): void {
    const lignes = recette.ingredients.map((ing, i) => {
      const quantite = el("input", {
        classe: "saisie",
        attrs: { type: "text", inputmode: "decimal", placeholder: "Qté", value: ing.quantite ?? "", "aria-label": "Quantité" },
      });
      quantite.addEventListener("input", () => {
        ing.quantite = lireNombre(quantite.value);
        quantite.classList.toggle("invalide", quantite.value.trim() !== "" && ing.quantite === null);
        marquerModifie();
      });
      const unite = el("input", {
        classe: "saisie",
        attrs: { type: "text", list: "unites-courantes", placeholder: "Unité", value: ing.unite ?? "", "aria-label": "Unité" },
      });
      unite.addEventListener("input", () => {
        ing.unite = unite.value.trim() === "" ? null : unite.value;
        marquerModifie();
      });
      const nom = el("input", {
        classe: "saisie",
        attrs: { type: "text", placeholder: "Ingrédient", value: ing.nom, "aria-label": "Ingrédient" },
      });
      nom.addEventListener("input", () => {
        ing.nom = nom.value;
        marquerModifie();
      });
      nom.addEventListener("keydown", (e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          ajouterIngredient(i + 1);
        }
      });
      const principal = el("input", { attrs: { type: "checkbox", checked: ing.est_principal } });
      principal.addEventListener("change", () => {
        ing.est_principal = principal.checked;
        marquerModifie();
      });
      if (i === focusIndex) window.setTimeout(() => nom.focus(), 0);
      return el("div", { classe: "ligne-ingredient" }, [
        quantite,
        unite,
        nom,
        el("label", { classe: "case", attrs: { title: "Ingrédient principal (sert au scoring)" } }, [principal, "Principal"]),
        el("div", { classe: "deplacer" }, [
          boutonIcone("↑", "Monter", () => bougerIngredient(i, i - 1), "", i === 0),
          boutonIcone("↓", "Descendre", () => bougerIngredient(i, i + 1), "", i === recette.ingredients.length - 1),
          boutonIcone("✕", "Retirer l'ingrédient", () => {
            recette.ingredients.splice(i, 1);
            marquerModifie();
            rendreIngredients();
          }, "danger"),
        ]),
      ]);
    });
    remplacer(listeIngredients, [
      recette.ingredients.length > 0
        ? el("div", { classe: "entete-colonnes" }, [
            el("span", { texte: "Qté" }),
            el("span", { texte: "Unité" }),
            el("span", { texte: "Ingrédient" }),
            el("span"),
            el("span"),
          ])
        : el("p", { classe: "texte-discret", texte: "Aucun ingrédient pour l'instant." }),
      ...lignes,
    ]);
  }

  function ajouterIngredient(position = recette.ingredients.length): void {
    recette.ingredients.splice(position, 0, nouvelIngredient(position));
    marquerModifie();
    rendreIngredients(position);
  }

  function bougerIngredient(depuis: number, vers: number): void {
    deplacer(recette.ingredients, depuis, vers);
    marquerModifie();
    rendreIngredients();
  }

  // --- Étapes -----------------------------------------------------------------
  function rendreEtapes(focusIndex?: number): void {
    if (recette.etapes.length === 0) {
      remplacer(listeEtapes, [el("li", { classe: "texte-discret", texte: "Aucune étape pour l'instant." })]);
      return;
    }
    remplacer(
      listeEtapes,
      recette.etapes.map((etape, i) => {
        const description = el("textarea", {
          classe: "saisie",
          attrs: { rows: 2, placeholder: "Décrivez l'étape…", "aria-label": `Étape ${i + 1}` },
        });
        description.value = etape.description;
        description.addEventListener("input", () => {
          etape.description = description.value;
          marquerModifie();
        });
        const conservation = el("input", {
          classe: "saisie",
          attrs: {
            type: "text",
            inputmode: "numeric",
            placeholder: "h",
            value: etape.duree_conservation_h ?? "",
            disabled: !etape.preparable_avance,
            "aria-label": "Conservation en heures",
          },
        });
        conservation.addEventListener("input", () => {
          etape.duree_conservation_h = lireEntier(conservation.value);
          marquerModifie();
        });
        const preparable = el("input", { attrs: { type: "checkbox", checked: etape.preparable_avance } });
        preparable.addEventListener("change", () => {
          etape.preparable_avance = preparable.checked;
          conservation.disabled = !preparable.checked;
          if (!preparable.checked) {
            etape.duree_conservation_h = null;
            conservation.value = "";
          }
          marquerModifie();
        });
        if (i === focusIndex) window.setTimeout(() => description.focus(), 0);
        return el("li", { classe: "ligne-etape" }, [
          el("span", { classe: "numero-etape", texte: String(i + 1) }),
          el("div", {}, [
            description,
            el("div", { classe: "etape-options" }, [
              el("label", { classe: "case" }, [preparable, "Préparable d'avance"]),
              el("label", { classe: "case" }, ["Se conserve", conservation, "h"]),
            ]),
          ]),
          el("div", { classe: "deplacer" }, [
            boutonIcone("↑", "Monter", () => bougerEtape(i, i - 1), "", i === 0),
            boutonIcone("↓", "Descendre", () => bougerEtape(i, i + 1), "", i === recette.etapes.length - 1),
            boutonIcone("✕", "Retirer l'étape", () => {
              recette.etapes.splice(i, 1);
              marquerModifie();
              rendreEtapes();
            }, "danger"),
          ]),
        ]);
      }),
    );
  }

  function ajouterEtape(): void {
    recette.etapes.push(nouvelleEtape(recette.etapes.length));
    marquerModifie();
    rendreEtapes(recette.etapes.length - 1);
  }

  function bougerEtape(depuis: number, vers: number): void {
    deplacer(recette.etapes, depuis, vers);
    marquerModifie();
    rendreEtapes();
  }

  // --- Classement (catégories, tags, carnets) ---------------------------------
  function zoneChoix(
    zone: HTMLElement,
    options: { id: Uuid; nom: string }[],
    choisis: Uuid[],
    creer: (nom: string) => Promise<Uuid>,
    recharger: () => Promise<void>,
    prefixe = "",
  ): void {
    const ajout = el("input", {
      classe: "pastille-ajout",
      attrs: { type: "text", placeholder: "+ Ajouter…", "aria-label": "Ajouter" },
    });
    ajout.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      const nom = ajout.value.trim();
      if (nom === "") return;
      void tenter(async () => {
        const id = await creer(nom);
        if (!choisis.includes(id)) choisis.push(id);
        marquerModifie(false);
        await recharger();
      });
    });
    remplacer(zone, [
      ...[...options].sort((a, b) => comparerNoms(a.nom, b.nom)).map((o) =>
        el("button", {
          classe: "pastille",
          texte: `${prefixe}${o.nom}`,
          attrs: { type: "button", "aria-pressed": String(choisis.includes(o.id)) },
          on: {
            click: () => {
              const i = choisis.indexOf(o.id);
              if (i >= 0) choisis.splice(i, 1);
              else choisis.push(o.id);
              marquerModifie(false);
              rendreClassement();
            },
          },
        }),
      ),
      ajout,
    ]);
  }

  function rendreClassement(): void {
    zoneChoix(zoneCategories, categories, recette.categories, api.saveCategorie, async () => {
      categories = await api.listCategories();
      rendreClassement();
    });
    zoneChoix(zoneTags, tags, recette.tags, api.saveTag, async () => {
      tags = await api.listTags();
      rendreClassement();
    }, "#");
    // Appartenance calculée en direct, comme le fait le stockage à la lecture.
    const dans = carnets.filter((c) => carnetContient(c, recette.categories, recette.tags));
    remplacer(zoneCarnets, [
      carnets.length === 0
        ? el("p", { classe: "texte-discret", texte: "Aucun carnet créé." })
        : dans.length === 0
          ? el("p", { classe: "texte-discret", texte: "Dans aucun carnet." })
          : el("div", { classe: "pastilles" }, dans.map((c) => el("span", { classe: "pastille statique", texte: c.nom }))),
    ]);
  }

  function selecteurEtoiles(): HTMLElement {
    const conteneurEtoiles = el("div", { classe: "selecteur-etoiles", attrs: { role: "radiogroup", "aria-label": "Évaluation" } });
    const rendre = (): void => {
      remplacer(
        conteneurEtoiles,
        [1, 2, 3, 4, 5].map((n) =>
          el("button", {
            classe: (recette.evaluation ?? 0) >= n ? "pleine" : "",
            texte: "★",
            attrs: { type: "button", title: `${n}/5`, "aria-label": `${n} sur 5` },
            on: {
              click: () => {
                recette.evaluation = recette.evaluation === n ? null : n;
                marquerModifie(false);
                rendre();
              },
            },
          }),
        ),
      );
    };
    rendre();
    return conteneurEtoiles;
  }

  function bascule(libelle: string, valeur: boolean, maj: (v: boolean) => void): HTMLLabelElement {
    const caseACocher = el("input", { attrs: { type: "checkbox", checked: valeur } });
    caseACocher.addEventListener("change", () => {
      // Seules bascules: favori et envie de cuisiner (classement).
      maj(caseACocher.checked);
      marquerModifie(false);
    });
    return el("label", { classe: "case" }, [caseACocher, libelle]);
  }

  // --- Photo ------------------------------------------------------------------
  // Choisie ou supprimée, la photo est enregistrée tout de suite côté Rust:
  // elle ne compte pas comme une modification en attente.
  function rendrePhoto(): void {
    if (recette.id === UUID_NUL) {
      remplacer(zonePhoto, [
        el("p", { classe: "texte-discret", texte: "Enregistrez la recette pour lui ajouter une photo." }),
      ]);
      return;
    }
    const url = recette.photo_path ? api.urlPhoto(recette.photo_path, versionPhoto) : null;
    remplacer(zonePhoto, [
      url
        ? el("img", {
            classe: "photo-recette",
            attrs: { src: url, alt: `Photo de ${recette.nom}` },
            on: { error: (e) => (e.currentTarget as HTMLElement).replaceWith(el("p", { classe: "texte-discret", texte: "Fichier de la photo introuvable." })) },
          })
        : null,
      el("div", { classe: "actions" }, [
        bouton(recette.photo_path ? "Changer de photo" : "Choisir une photo", () => void choisirPhoto(), "petit"),
        recette.photo_path ? bouton("Supprimer", () => void supprimerPhoto(), "petit danger") : null,
      ]),
    ]);
  }

  async function choisirPhoto(): Promise<void> {
    const chemin = await tenter(() => api.choisirPhoto(recette.id));
    if (chemin === undefined) return;
    // Annulation: même chemin. Remplacement: parfois aussi (même extension).
    recette.photo_path = chemin;
    versionPhoto = Date.now();
    rendrePhoto();
  }

  async function supprimerPhoto(): Promise<void> {
    if (!(await confirmer("Supprimer la photo ?", "Le fichier de la photo sera supprimé de Popote.", "Supprimer"))) return;
    const fait = await tenter(async () => {
      await api.supprimerPhoto(recette.id);
      return true;
    });
    if (!fait) return;
    recette.photo_path = null;
    rendrePhoto();
    notifier("Photo supprimée", "succes");
  }

  function rendreRejets(): void {
    if (rejets.length === 0) {
      remplacer(zoneRejets, []);
      return;
    }
    const format = new Intl.DateTimeFormat("fr-CA", { day: "numeric", month: "short", year: "numeric" });
    remplacer(zoneRejets, [
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre", texte: `Refusée ${rejets.length} fois` }),
        el(
          "ul",
          { classe: "liste-simple" },
          rejets.slice(0, 6).map((r) =>
            el("li", {}, [
              el("span", { classe: "texte-secondaire", texte: `${format.format(new Date(r.timestamp))} — ` }),
              r.raison_rejet ? LIBELLES_REJET[r.raison_rejet] : "Sans raison",
            ]),
          ),
        ),
      ]),
    ]);
  }

  // --- Mise en page -----------------------------------------------------------
  function rendreTout(): void {
    rendreTitre();
    const difficulte = el("select", { classe: "saisie" }, [
      el("option", { texte: "—", attrs: { value: "" } }),
      ...(["facile", "moyen", "difficile"] as const).map((d) =>
        el("option", { texte: d[0]?.toUpperCase() + d.slice(1), attrs: { value: d, selected: recette.difficulte === d } }),
      ),
    ]);
    difficulte.addEventListener("change", () => {
      recette.difficulte = difficulte.value === "" ? null : (difficulte.value as Difficulte);
      marquerModifie();
    });
    const notes = el("textarea", { classe: "saisie", attrs: { rows: 4, placeholder: "Variantes, accords, souvenirs…" } });
    notes.value = recette.notes_personnelles ?? "";
    notes.addEventListener("input", () => {
      recette.notes_personnelles = notes.value.trim() === "" ? null : notes.value;
      marquerModifie();
    });

    remplacer(colonne, [
      el("section", { classe: "panneau" }, [
        champTexte("Nom", recette.nom, (v) => {
          recette.nom = v;
          rendreTitre();
        }, { placeholder: "Ex.: Poulet au beurre", autofocus: recette.id === UUID_NUL }, "champ champ-nom"),
        el("div", { classe: "grille-champs espace-haut" }, [
          champNombre("Portions", recette.portions_base, (v) => {
            recette.portions_base = v !== null && v > 0 ? v : 1;
          }),
          champNombre("Préparation (min)", recette.temps_prep_min, (v) => {
            recette.temps_prep_min = v;
          }),
          champNombre("Cuisson (min)", recette.temps_cuisson_min, (v) => {
            recette.temps_cuisson_min = v;
          }),
          el("label", { classe: "champ" }, [el("span", { texte: "Difficulté" }), difficulte]),
        ]),
      ]),
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre" }, [
          "Ingrédients",
          el("div", { classe: "actions" }, [bouton("+ Ingrédient", () => ajouterIngredient(), "petit")]),
        ]),
        listeIngredients,
      ]),
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre" }, [
          "Étapes",
          el("div", { classe: "actions" }, [bouton("+ Étape", ajouterEtape, "petit")]),
        ]),
        listeEtapes,
      ]),
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre", texte: "Notes personnelles" }),
        notes,
      ]),
      el("datalist", { attrs: { id: "unites-courantes" } }, UNITES_COURANTES.map((u) => el("option", { attrs: { value: u } }))),
    ]);

    remplacer(cote, [
      el("section", { classe: "panneau" }, [el("h2", { classe: "panneau-titre", texte: "Photo" }), zonePhoto]),
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre", texte: "Appréciation" }),
        el("div", { classe: "bascules" }, [
          selecteurEtoiles(),
          bascule("Favori", recette.est_favori, (v) => {
            recette.est_favori = v;
          }),
          bascule("Envie de la cuisiner", recette.envie_cuisiner, (v) => {
            recette.envie_cuisiner = v;
          }),
        ]),
      ]),
      el("section", { classe: "panneau" }, [
        el("h2", { classe: "panneau-titre", texte: "Catégories" }),
        zoneCategories,
      ]),
      el("section", { classe: "panneau" }, [el("h2", { classe: "panneau-titre", texte: "Tags" }), zoneTags]),
      el("section", { classe: "panneau" }, [el("h2", { classe: "panneau-titre", texte: "Carnets" }), zoneCarnets]),
      zoneRejets,
    ]);

    rendreIngredients();
    rendreEtapes();
    rendreClassement();
    rendreRejets();
    rendrePhoto();
  }

  // --- Actions ----------------------------------------------------------------
  function preparerPourSauvegarde(): Recette | null {
    if (recette.nom.trim() === "") {
      notifier("Donnez un nom à la recette.", "erreur");
      return null;
    }
    const ingredients = recette.ingredients
      .filter((i) => i.nom.trim() !== "")
      .map((i, ordre) => ({ ...i, nom: i.nom.trim(), recette_id: recette.id, ordre }));
    const etapes = recette.etapes
      .filter((e) => e.description.trim() !== "")
      .map((e, ordre) => ({ ...e, description: e.description.trim(), recette_id: recette.id, ordre }));
    return { ...recette, nom: recette.nom.trim(), ingredients, etapes };
  }

  async function enregistrer(): Promise<void> {
    const aSauver = preparerPourSauvegarde();
    if (!aSauver || enregistrement) return;
    enregistrement = true;
    rendreTitre();
    const id = await tenter(() => api.saveRecette(aSauver));
    enregistrement = false;
    if (id === undefined) {
      rendreTitre();
      return;
    }
    notifier(`« ${aSauver.nom} » enregistrée`, "succes");
    for (const b of bandeauxImport) b.remove();
    await charger(id);
  }

  async function supprimer(): Promise<void> {
    const ok = await confirmer(
      "Supprimer la recette ?",
      `« ${recette.nom} » et son historique de tirage seront supprimés définitivement.`,
      "Supprimer",
    );
    if (!ok) return;
    const fait = await tenter(async () => {
      await api.deleteRecette(recette.id);
      return true;
    });
    if (fait) {
      notifier("Recette supprimée", "succes");
      options.retour();
    }
  }

  async function quitter(): Promise<void> {
    if (modifie && !(await confirmer("Abandonner les modifications ?", "Les changements non enregistrés seront perdus.", "Abandonner"))) {
      return;
    }
    options.retour();
  }

  async function charger(id: Uuid | null): Promise<void> {
    const donnees = await tenter(() =>
      Promise.all([
        id ? api.getRecette(id) : Promise.resolve(recette),
        api.listCategories(),
        api.listTags(),
        api.listCarnets(),
        id ? api.getHistoriqueRejetsRecette(id) : Promise.resolve([]),
      ]),
    );
    if (!donnees) {
      if (id) options.retour();
      return;
    }
    [recette, categories, tags, carnets, rejets] = donnees;
    if (id) modifie = false;
    rendreTout();
  }

  rendreTitre();
  void charger(options.id);
}
