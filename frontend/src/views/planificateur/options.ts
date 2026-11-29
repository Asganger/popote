// Options de tirage du planificateur: vetos temporaires d'ingrédients, mode
// « dépense le frigo » et lieu de la météo. Chaque option s'édite dans une
// modale ouverte depuis la barre du plan de semaine.

import * as api from "../../api.js";
import type { LieuMeteo, VetoIngredient } from "../../types.js";
import { UUID_NUL } from "../../types.js";
import { bouton, boutonIcone, el, notifier, ouvrirModale, remplacer, tenter } from "../../ui.js";
import { dateIso, decaler, lireDate, normaliser } from "./commun.js";

const FORMAT_DATE = new Intl.DateTimeFormat("fr-CA", { day: "numeric", month: "long" });

// --- Vetos ------------------------------------------------------------------------

const DUREES_VETO: [number, string][] = [
  [3, "3 jours"],
  [7, "1 semaine"],
  [14, "2 semaines"],
  [30, "1 mois"],
];

/**
 * Vetos actifs: un ingrédient dont on ne veut plus pour un temps (« pas de
 * poisson cette semaine »). Le tirage les applique côté Rust. `changement`
 * est appelé avec le nombre de vetos actifs après chaque modification.
 */
export function ouvrirVetos(changement: (nombre: number) => void): void {
  let vetos: VetoIngredient[] = [];
  const liste = el("ul", { classe: "liste-epicerie" });
  const terme = el("input", {
    classe: "saisie",
    attrs: { type: "text", placeholder: "Ex.: poisson, coriandre, champignons", maxlength: 60 },
  });
  const duree = el(
    "select",
    { classe: "saisie saisie-auto" },
    DUREES_VETO.map(([jours, libelle]) => el("option", { texte: libelle, attrs: { value: jours, selected: jours === 7 } })),
  );

  function rendre(): void {
    remplacer(
      liste,
      vetos.length === 0
        ? [el("li", { classe: "texte-discret", texte: "Aucun veto actif." })]
        : vetos.map((v) =>
            el("li", { classe: "item-epicerie" }, [
              el("span", { classe: "item-texte" }, [
                el("span", { classe: "item-nom", texte: v.terme }),
                el("small", { classe: "item-sources", texte: `jusqu'au ${FORMAT_DATE.format(lireDate(v.expire_le))} inclus` }),
              ]),
              boutonIcone("×", `Retirer le veto « ${v.terme} »`, () => void retirer(v), "danger"),
            ]),
          ),
    );
    changement(vetos.length);
  }

  async function charger(): Promise<void> {
    const resultat = await tenter(() => api.listVetos());
    if (!resultat) return;
    vetos = resultat.sort((a, b) => a.expire_le.localeCompare(b.expire_le));
    rendre();
  }

  async function ajouter(): Promise<void> {
    const texte = terme.value.trim();
    if (texte === "") {
      terme.classList.add("invalide");
      terme.focus();
      return;
    }
    const jours = Number(duree.value);
    const veto: VetoIngredient = {
      id: UUID_NUL,
      terme: texte,
      // Actif jusqu'à la veille du jour J + n: n jours complets à partir d'aujourd'hui.
      expire_le: dateIso(decaler(new Date(), jours - 1)),
      created_at: new Date().toISOString(),
    };
    const id = await tenter(() => api.saveVeto(veto));
    if (id === undefined) return;
    terme.value = "";
    terme.classList.remove("invalide");
    terme.focus();
    await charger();
  }

  async function retirer(v: VetoIngredient): Promise<void> {
    const fait = await tenter(async () => {
      await api.deleteVeto(v.id);
      return true;
    });
    if (fait) await charger();
  }

  terme.addEventListener("keydown", (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    void ajouter();
  });

  ouvrirModale(
    "Vetos d'ingrédients",
    [
      el("p", {
        classe: "texte-secondaire",
        texte: "Le tirage écarte les recettes qui contiennent un ingrédient mis en veto, jusqu'à son expiration.",
      }),
      liste,
      el("div", { classe: "ajout-manuel" }, [terme, duree, bouton("Ajouter", () => void ajouter())]),
    ],
    [{ libelle: "Fermer", action: () => true }],
  );
  terme.focus();
  void charger();
}

// --- Dépense le frigo ----------------------------------------------------------------

/**
 * Ingrédients à écouler. Le tirage privilégie les recettes qui en utilisent
 * (et d'autant plus qu'elles en utilisent plusieurs). Résout la nouvelle
 * liste, ou null si annulé.
 */
export function ouvrirFrigo(actuels: string[]): Promise<string[] | null> {
  return new Promise((resoudre) => {
    let resultat: string[] | null = null;
    const termes = [...actuels];
    const pastilles = el("div", { classe: "pastilles" });
    const saisie = el("input", {
      classe: "saisie",
      attrs: { type: "text", placeholder: "Ex.: courgettes, crème, poulet (Entrée pour ajouter)", maxlength: 120 },
    });

    function rendre(): void {
      remplacer(
        pastilles,
        termes.length === 0
          ? [el("span", { classe: "texte-discret", texte: "Rien pour l'instant." })]
          : termes.map((t) =>
              el("button", {
                classe: "pastille",
                texte: `${t} ×`,
                attrs: { type: "button", "aria-pressed": "true", title: `Retirer « ${t} »` },
                on: { click: () => { termes.splice(termes.indexOf(t), 1); rendre(); } },
              }),
            ),
      );
    }

    function ajouter(): void {
      for (const brut of saisie.value.split(",")) {
        const t = brut.trim();
        if (t !== "" && !termes.some((x) => normaliser(x) === normaliser(t))) termes.push(t);
      }
      saisie.value = "";
      rendre();
    }

    saisie.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      ajouter();
    });

    const modale = ouvrirModale(
      "Dépense le frigo",
      [
        el("p", {
          classe: "texte-secondaire",
          texte: "Indiquez ce qu'il faut écouler: le tirage propose d'abord les recettes qui l'utilisent.",
        }),
        el("div", { classe: "ajout-manuel" }, [saisie, bouton("Ajouter", ajouter)]),
        el("div", { classe: "espace-haut" }, [pastilles]),
      ],
      [
        { libelle: "Annuler", action: () => true },
        {
          libelle: "Tout retirer",
          classe: "fantome",
          action: () => {
            termes.splice(0);
            rendre();
            return false;
          },
        },
        {
          libelle: "Appliquer",
          classe: "principal",
          action: () => {
            ajouter(); // Saisie en cours non validée par Entrée.
            resultat = [...termes];
            return true;
          },
        },
      ],
    );
    modale.element.addEventListener("close", () => resoudre(resultat));
    rendre();
    saisie.focus();
  });
}

// --- Météo -------------------------------------------------------------------------

/**
 * Choix de la ville des prévisions. Résout le nouveau lieu (null: météo
 * désactivée), ou undefined si rien n'a changé.
 */
export function ouvrirMeteo(lieu: LieuMeteo | null): Promise<LieuMeteo | null | undefined> {
  return new Promise((resoudre) => {
    let resultat: LieuMeteo | null | undefined;
    const ville = el("input", {
      classe: "saisie",
      attrs: { type: "text", value: lieu?.nom.split(",")[0] ?? "", placeholder: "Ex.: Sherbrooke", maxlength: 80 },
    });
    const enregistrer = async (): Promise<boolean> => {
      if (ville.value.trim() === "") {
        ville.classList.add("invalide");
        ville.focus();
        return false;
      }
      const nouveau = await tenter(() => api.setLieuMeteo(ville.value));
      if (nouveau === undefined) return false;
      resultat = nouveau;
      if (nouveau) notifier(`Météo: ${nouveau.nom}`, "succes");
      return true;
    };
    const modale = ouvrirModale(
      "Météo du tirage",
      [
        el("p", {
          classe: "texte-secondaire",
          texte: "Avec une ville, le tirage utilise la température maximale prévue de chaque jour (plats réconfortants par temps froid, repas légers par temps chaud). Sans ville, ou au-delà de 16 jours, il utilise la température saisie à la main.",
        }),
        el("label", { classe: "champ" }, [el("span", { texte: "Ville" }), ville]),
        el("p", {
          classe: "texte-discret espace-haut",
          texte: "Le nom de la ville, puis ses coordonnées, sont envoyés à Open-Meteo (service gratuit, sans compte) pour obtenir les prévisions.",
        }),
      ],
      [
        ...(lieu
          ? [{
              libelle: "Ne plus utiliser la météo",
              classe: "danger",
              action: async (): Promise<boolean> => {
                const fait = await tenter(() => api.setLieuMeteo(""));
                if (fait === undefined) return false;
                resultat = null;
                return true;
              },
            }]
          : []),
        { libelle: "Annuler", action: () => true },
        { libelle: "Enregistrer", classe: "principal", action: enregistrer },
      ],
    );
    ville.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void enregistrer().then((ok) => { if (ok) modale.fermer(); });
    });
    modale.element.addEventListener("close", () => resoudre(resultat));
    ville.focus();
    ville.select();
  });
}

/** « -3° » pour l'en-tête d'un jour. */
export function formaterTemperature(t: number): string {
  return `${Math.round(t)}°`;
}
