// Petits outils d'interface partagés: construction de DOM sans innerHTML
// (aucune injection possible), notifications, modales, formatage.

import { ErreurPopote } from "./api.js";

export type Enfant = Node | string | number | null | undefined | false;

type Gestionnaires = {
  [K in keyof HTMLElementEventMap]?: (evenement: HTMLElementEventMap[K]) => void;
};

export interface OptionsElement {
  classe?: string;
  texte?: string;
  attrs?: Record<string, string | number | boolean | null | undefined>;
  on?: Gestionnaires;
}

/** Crée un élément. Les attributs `false`/`null`/`undefined` sont omis. */
export function el<K extends keyof HTMLElementTagNameMap>(
  balise: K,
  options: OptionsElement = {},
  enfants: Enfant[] = [],
): HTMLElementTagNameMap[K] {
  const noeud = document.createElement(balise);
  if (options.classe) noeud.className = options.classe;
  if (options.texte !== undefined) noeud.textContent = options.texte;
  for (const [nom, valeur] of Object.entries(options.attrs ?? {})) {
    if (valeur === false || valeur === null || valeur === undefined) continue;
    noeud.setAttribute(nom, valeur === true ? "" : String(valeur));
  }
  for (const [nom, gestionnaire] of Object.entries(options.on ?? {})) {
    if (gestionnaire) noeud.addEventListener(nom, gestionnaire as EventListener);
  }
  ajouter(noeud, enfants);
  return noeud;
}

export function ajouter(parent: Node, enfants: Enfant[]): void {
  for (const enfant of enfants) {
    if (enfant === null || enfant === undefined || enfant === false) continue;
    parent.appendChild(
      typeof enfant === "string" || typeof enfant === "number"
        ? document.createTextNode(String(enfant))
        : enfant,
    );
  }
}

export function remplacer(parent: Element, enfants: Enfant[]): void {
  parent.replaceChildren();
  ajouter(parent, enfants);
}

export function bouton(
  libelle: string,
  action: (e: MouseEvent) => void,
  classe = "",
  attrs: OptionsElement["attrs"] = {},
): HTMLButtonElement {
  return el("button", {
    classe: `bouton ${classe}`.trim(),
    texte: libelle,
    attrs: { type: "button", ...attrs },
    on: { click: action },
  });
}

export function boutonIcone(
  symbole: string,
  titre: string,
  action: (e: MouseEvent) => void,
  classe = "",
  desactive = false,
): HTMLButtonElement {
  return el("button", {
    classe: `bouton-icone ${classe}`.trim(),
    texte: symbole,
    attrs: { type: "button", title: titre, "aria-label": titre, disabled: desactive },
    on: { click: action },
  });
}

// --- Notifications ------------------------------------------------------------

export type GenreNotification = "info" | "succes" | "erreur";

export function notifier(message: string, genre: GenreNotification = "info"): void {
  const zone = document.getElementById("notifications");
  if (!zone) return;
  const note = el("div", { classe: `notification ${genre}`, texte: message, attrs: { role: "status" } });
  zone.appendChild(note);
  window.setTimeout(() => note.remove(), genre === "erreur" ? 7000 : 3500);
}

export function messageErreur(e: unknown): string {
  if (e instanceof ErreurPopote || e instanceof Error) return e.message;
  return String(e);
}

/** Exécute une action et affiche toute erreur à l'utilisateur. */
export async function tenter<T>(action: () => Promise<T>): Promise<T | undefined> {
  try {
    return await action();
  } catch (e) {
    console.error(e);
    notifier(messageErreur(e), "erreur");
    return undefined;
  }
}

// --- Modales ------------------------------------------------------------------

export interface ActionModale {
  libelle: string;
  classe?: string;
  /** Retourne `false` pour garder la modale ouverte. */
  action: () => Promise<boolean | void> | boolean | void;
}

export interface Modale {
  fermer(): void;
  element: HTMLDialogElement;
}

export function ouvrirModale(
  titre: string,
  contenu: Enfant[],
  actions: ActionModale[],
  large = false,
): Modale {
  const dialogue = el("dialog", { classe: `modale ${large ? "large" : ""}`.trim() });
  const fermer = (): void => {
    dialogue.close();
    dialogue.remove();
  };
  const pied = el(
    "div",
    { classe: "modale-pied" },
    actions.map((a) =>
      bouton(a.libelle, async () => {
        const resultat = await a.action();
        if (resultat !== false) fermer();
      }, a.classe ?? ""),
    ),
  );
  ajouter(dialogue, [
    el("h2", { classe: "modale-entete", texte: titre }),
    el("div", { classe: "modale-corps" }, contenu),
    pied,
  ]);
  dialogue.addEventListener("cancel", (e) => {
    e.preventDefault();
    fermer();
  });
  document.body.appendChild(dialogue);
  dialogue.showModal();
  return { fermer, element: dialogue };
}

/**
 * Ajoute à une modale une croix de fermeture dans l'en-tête et la fermeture
 * par clic en dehors de la boîte (sur le fond assombri).
 */
export function rendreFermable(modale: Modale): void {
  const dialogue = modale.element;
  dialogue.querySelector(".modale-entete")?.append(
    boutonIcone("×", "Fermer", () => modale.fermer(), "modale-fermer"),
  );
  dialogue.addEventListener("click", (e) => {
    const r = dialogue.getBoundingClientRect();
    const dehors = e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    // Un clic clavier (Entrée sur un bouton) a des coordonnées nulles: ignoré.
    if (dehors && (e.clientX !== 0 || e.clientY !== 0)) modale.fermer();
  });
}

export function confirmer(titre: string, message: string, libelle = "Confirmer"): Promise<boolean> {
  return new Promise((resoudre) => {
    ouvrirModale(titre, [el("p", { classe: "texte-secondaire", texte: message })], [
      { libelle: "Annuler", action: () => resoudre(false) },
      { libelle, classe: "danger", action: () => resoudre(true) },
    ]).element.addEventListener("close", () => resoudre(false));
  });
}

// --- Formatage ----------------------------------------------------------------

export function formaterDuree(minutes: number | null): string | null {
  if (minutes === null || minutes <= 0) return null;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${String(m).padStart(2, "0")}`;
}

export function formaterNombre(n: number): string {
  return Number(n.toFixed(2)).toLocaleString("fr-CA");
}

/** Lit un nombre saisi (virgule acceptée); vide ou invalide → null. */
export function lireNombre(texte: string): number | null {
  const propre = texte.trim().replace(",", ".");
  if (propre === "") return null;
  const n = Number(propre);
  return Number.isFinite(n) ? n : null;
}

export function lireEntier(texte: string): number | null {
  const n = lireNombre(texte);
  return n === null ? null : Math.max(0, Math.round(n));
}

export function etoiles(note: number | null): HTMLElement {
  const n = note ?? 0;
  return el("span", { classe: "etoiles", attrs: { title: note ? `${note}/5` : "Non évaluée" } }, [
    "★".repeat(n),
    el("span", { classe: "vide", texte: "★".repeat(5 - n) }),
  ]);
}

/** Exécute `action` après `delai` ms sans nouvel appel. */
export function differer<A extends unknown[]>(action: (...args: A) => void, delai: number): (...args: A) => void {
  let minuterie: number | undefined;
  return (...args: A) => {
    window.clearTimeout(minuterie);
    minuterie = window.setTimeout(() => action(...args), delai);
  };
}

/** UUID v4 (crypto.getRandomValues: disponible même hors contexte sécurisé). */
export function nouvelId(): string {
  const o = crypto.getRandomValues(new Uint8Array(16));
  o[6] = ((o[6] ?? 0) & 0x0f) | 0x40;
  o[8] = ((o[8] ?? 0) & 0x3f) | 0x80;
  const h = [...o].map((b) => b.toString(16).padStart(2, "0")).join("");
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export function comparerNoms(a: string, b: string): number {
  return a.localeCompare(b, "fr-CA", { sensitivity: "base" });
}
