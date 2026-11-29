// Import depuis un fichier (PDF numérique ou numérisé, photo): choix du
// fichier, aperçu de page, choix des pages à lire, texte extrait modifiable.
// Le texte final est analysé comme un texte collé (popote_import_texte).

import * as api from "../../api.js";
import type { FichierImport } from "../../types.js";
import { bouton, boutonIcone, el, lireEntier, messageErreur, remplacer } from "../../ui.js";

/** Au-delà, un PDF est traité comme un recueil: on lit une page à la fois. */
const PAGES_PETIT_DOCUMENT = 4;
/** Doit correspondre à PAGES_MAX_PAR_LECTURE côté Rust. */
const PAGES_MAX_PAR_LECTURE = 12;

export interface ImportFichier {
  element: HTMLElement;
  /** Texte à analyser (vide tant que rien n'a été lu). */
  texte(): string;
  focus(): void;
}

export function creerImportFichier(): ImportFichier {
  let fichier: FichierImport | null = null;
  let pageApercu = 1;
  let requeteApercu = 0;

  const choix = el("input", {
    attrs: { type: "file", accept: ".pdf,image/*,.heic,.heif", "aria-label": "Fichier de la recette" },
  });
  const etat = el("p", { classe: "texte-discret", texte: "PDF (fiche GoodFood, livre, page web imprimée) ou photo d'une recette." });
  const apercu = el("div", { classe: "apercu-page" });
  const navigation = el("div", { classe: "navigation-apercu" });
  const debut = el("input", { classe: "saisie saisie-courte", attrs: { type: "number", min: 1, value: 1, "aria-label": "Première page" } });
  const fin = el("input", { classe: "saisie saisie-courte", attrs: { type: "number", min: 1, value: 1, "aria-label": "Dernière page" } });
  const lire = bouton("Lire le texte", () => void lireTexte(), "principal");
  const plage = el("div", { classe: "plage-pages" }, [
    el("span", { texte: "Pages" }),
    debut,
    el("span", { texte: "à" }),
    fin,
    lire,
  ]);
  const info = el("p", { classe: "texte-discret" });
  const zone = el("textarea", {
    classe: "saisie zone-import",
    attrs: {
      spellcheck: false,
      placeholder: "Le texte extrait apparaîtra ici. Corrigez-le au besoin avant d'analyser.",
      "aria-label": "Texte extrait",
    },
  });
  const cote = el("div", { classe: "import-fichier-texte" }, [plage, info, zone]);
  const corps = el("div", { classe: "import-fichier" }, [el("div", { classe: "import-fichier-apercu" }, [navigation, apercu]), cote]);
  corps.hidden = true;

  const depot = el("label", { classe: "depot-fichier" }, [
    choix,
    el("strong", { texte: "Choisir un fichier" }),
    el("span", { texte: "ou le glisser ici" }),
  ]);

  async function afficherApercu(): Promise<void> {
    if (!fichier) return;
    const numero = ++requeteApercu;
    const f = fichier;
    remplacer(navigation, f.genre === "pdf"
      ? [
          boutonIcone("‹", "Page précédente", () => changerPage(-1), "", pageApercu <= 1),
          el("span", { texte: `Page ${pageApercu} / ${f.nb_pages}` }),
          boutonIcone("›", "Page suivante", () => changerPage(1), "", pageApercu >= f.nb_pages),
          f.pages_avec_texte.includes(pageApercu)
            ? el("span", { classe: "badge succes", texte: "texte" })
            : el("span", { classe: "badge", texte: "OCR", attrs: { title: "Page sans texte: elle sera lue par reconnaissance de caractères" } }),
        ]
      : [el("span", { texte: f.nom })]);
    remplacer(apercu, [el("span", { classe: "texte-discret", texte: "Aperçu…" })]);
    try {
      const src = await api.apercuFichier(f.id, pageApercu);
      if (numero !== requeteApercu) return;
      remplacer(apercu, [el("img", { attrs: { src, alt: `Page ${pageApercu}` } })]);
    } catch (e) {
      if (numero === requeteApercu) remplacer(apercu, [el("p", { classe: "texte-discret", texte: messageErreur(e) })]);
    }
  }

  function changerPage(delta: number): void {
    if (!fichier) return;
    pageApercu = Math.min(fichier.nb_pages, Math.max(1, pageApercu + delta));
    // Dans un recueil, la plage suit la page affichée.
    if (fichier.nb_pages > PAGES_PETIT_DOCUMENT) {
      debut.value = String(pageApercu);
      fin.value = String(pageApercu);
    }
    void afficherApercu();
  }

  async function lireTexte(): Promise<void> {
    if (!fichier) return;
    const a = Math.max(1, lireEntier(debut.value) ?? 1);
    const b = Math.min(fichier.nb_pages, Math.max(a, lireEntier(fin.value) ?? a));
    if (b - a + 1 > PAGES_MAX_PAR_LECTURE) {
      info.textContent = `Au plus ${PAGES_MAX_PAR_LECTURE} pages à la fois.`;
      return;
    }
    const ocr = fichier.genre === "image" || [...Array(b - a + 1).keys()].some((i) => !fichier?.pages_avec_texte.includes(a + i));
    lire.disabled = true;
    info.textContent = ocr ? "Lecture en cours (reconnaissance de caractères)…" : "Lecture en cours…";
    try {
      const resultat = await api.lirePages(fichier.id, a, b);
      zone.value = resultat.texte;
      info.textContent =
        resultat.texte.trim() === ""
          ? "Aucun texte trouvé sur ces pages."
          : resultat.pages_ocr.length > 0
            ? `Lu par reconnaissance de caractères (${fichier.genre === "pdf" ? `page${resultat.pages_ocr.length > 1 ? "s" : ""} ${resultat.pages_ocr.join(", ")}` : "photo"}): relisez les nombres et les accents.`
            : "Texte extrait du PDF. Corrigez-le au besoin, puis analysez.";
    } catch (e) {
      info.textContent = messageErreur(e);
    } finally {
      lire.disabled = false;
    }
  }

  async function ouvrir(f: File): Promise<void> {
    etat.textContent = `Ouverture de « ${f.name} »…`;
    corps.hidden = true;
    zone.value = "";
    try {
      fichier = await api.ouvrirFichier(f);
    } catch (e) {
      etat.textContent = messageErreur(e);
      return;
    }
    const n = fichier.nb_pages;
    etat.textContent = fichier.genre === "pdf" ? `${fichier.nom} — ${n} page${n > 1 ? "s" : ""}` : fichier.nom;
    pageApercu = 1;
    debut.value = "1";
    fin.value = String(n > PAGES_PETIT_DOCUMENT ? 1 : n);
    plage.hidden = fichier.genre === "image";
    info.textContent = n > PAGES_PETIT_DOCUMENT
      ? "Document long: affichez la page de la recette, puis lisez-la."
      : "";
    corps.hidden = false;
    void afficherApercu();
    // Fiche courte ou photo: lecture immédiate.
    if (n <= PAGES_PETIT_DOCUMENT) await lireTexte();
  }

  choix.addEventListener("change", () => {
    const f = choix.files?.[0];
    if (f) void ouvrir(f);
  });
  depot.addEventListener("dragover", (e) => {
    e.preventDefault();
    depot.classList.add("survol");
  });
  depot.addEventListener("dragleave", () => depot.classList.remove("survol"));
  depot.addEventListener("drop", (e) => {
    e.preventDefault();
    depot.classList.remove("survol");
    const f = e.dataTransfer?.files[0];
    if (f) void ouvrir(f);
  });

  return {
    element: el("div", { classe: "import-fichier-conteneur" }, [depot, etat, corps]),
    texte: () => zone.value,
    focus: () => choix.focus(),
  };
}
