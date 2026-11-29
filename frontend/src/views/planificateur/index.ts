// Onglet Planificateur: plan de la semaine (grille 7 jours × 3 moments) et
// gabarits. Le plan est enregistré à chaque modification.
//
// Cycle d'un repas: vide → proposé (tirage automatique) ou fixé (choisi par
// l'utilisateur, ou proposition gardée) → note libre possible à la place.
// Valider le plan fixe toutes les propositions et enregistre les
// acceptations pour le scoring; un plan validé n'est plus modifiable tant
// qu'il n'est pas rouvert.

import * as api from "../../api.js";
import type {
  Categorie,
  ContenuSlot,
  ContexteTirage,
  DateIso,
  GabaritSemaine,
  JourSemaine,
  LieuMeteo,
  MeteoJour,
  MomentRepas,
  PlanSemaine,
  RecetteSummary,
  SlotPlan,
  Uuid,
} from "../../types.js";
import {
  bouton,
  boutonIcone,
  confirmer,
  el,
  lireEntier,
  lireNombre,
  nouvelId,
  notifier,
  remplacer,
  tenter,
} from "../../ui.js";
import {
  JOURS,
  MOMENTS,
  NOM_JOUR,
  NOM_MOMENT,
  dateDuSlot,
  dateIso,
  decaler,
  formaterJourCourt,
  formaterSemaine,
  libelleSlot,
  lireDate,
  lundiDe,
  memeSlot,
  recetteDuContenu,
  recettesDuPlan,
  slotDuGabarit,
} from "./commun.js";
import { ouvrirApercu } from "./apercu.js";
import { monterEditeurGabarit, monterListeGabarits, resumerGabarit } from "./gabarits.js";
import { formaterTemperature, ouvrirFrigo, ouvrirMeteo, ouvrirVetos } from "./options.js";
import {
  choisirRecette,
  contexteTirage,
  demanderRaison,
  evenement,
  metaRecette,
  ouvrirCandidats,
  saisirNote,
  type SlotVise,
} from "./tirage.js";

type Ecran =
  | { type: "semaine" }
  | { type: "gabarits" }
  | { type: "editeur-gabarit"; gabarit: GabaritSemaine | null };

export function monterPlanificateur(conteneur: HTMLElement): void {
  // Semaine affichée: conservée en passant par les gabarits.
  let semaine: DateIso = dateIso(lundiDe(new Date()));

  function afficher(ecran: Ecran): void {
    const zone = el("div");
    remplacer(conteneur, [zone]);

    if (ecran.type === "editeur-gabarit") {
      monterEditeurGabarit(zone, { gabarit: ecran.gabarit, retour: () => afficher({ type: "gabarits" }) });
      return;
    }

    const surGabarits = ecran.type === "gabarits";
    const contenu = el("div");
    const sousNav = el("div", { classe: "sous-nav", attrs: { role: "tablist" } }, [
      el("button", {
        texte: "Semaine",
        attrs: { type: "button", role: "tab", "aria-selected": String(!surGabarits) },
        on: { click: () => afficher({ type: "semaine" }) },
      }),
      el("button", {
        texte: "Gabarits",
        attrs: { type: "button", role: "tab", "aria-selected": String(surGabarits) },
        on: { click: () => afficher({ type: "gabarits" }) },
      }),
    ]);
    remplacer(zone, [
      el("div", { classe: `page${surGabarits ? "" : " page-large"}` }, [
        el("div", { classe: "page-titre" }, [
          el("h1", { texte: "Planificateur" }),
          sousNav,
          el("div", { classe: "actions" }, surGabarits
            ? [bouton("Nouveau gabarit", () => afficher({ type: "editeur-gabarit", gabarit: null }), "principal")]
            : []),
        ]),
        contenu,
      ]),
    ]);

    if (surGabarits) {
      monterListeGabarits(contenu, { editer: (gabarit) => afficher({ type: "editeur-gabarit", gabarit }) });
    } else {
      monterSemaine(contenu, {
        semaine,
        changerSemaine: (s) => { semaine = s; },
        gererGabarits: () => afficher({ type: "gabarits" }),
      });
    }
  }

  afficher({ type: "semaine" });
}

// --- Plan de la semaine ------------------------------------------------------------

interface OptionsSemaine {
  semaine: DateIso;
  changerSemaine(semaine: DateIso): void;
  gererGabarits(): void;
}

const ORDRE_MOMENT: Record<MomentRepas, number> = { matin: 0, midi: 1, soir: 2 };

function trierSlots(slots: SlotPlan[]): SlotPlan[] {
  return [...slots].sort(
    (a, b) => JOURS.indexOf(a.jour) - JOURS.indexOf(b.jour) || ORDRE_MOMENT[a.moment] - ORDRE_MOMENT[b.moment],
  );
}

// Ingrédients « dépense le frigo »: conservés d'une visite à l'autre (ce qui
// est dans le frigo ne change pas en changeant d'onglet).
const CLE_FRIGO = "popote.frigo";

function lireFrigo(): string[] {
  try {
    const valeur: unknown = JSON.parse(window.localStorage.getItem(CLE_FRIGO) ?? "[]");
    return Array.isArray(valeur) ? valeur.filter((v): v is string => typeof v === "string") : [];
  } catch {
    return [];
  }
}

function ecrireFrigo(termes: string[]): void {
  try {
    window.localStorage.setItem(CLE_FRIGO, JSON.stringify(termes));
  } catch {
    // Non conservé: sans conséquence.
  }
}

function monterSemaine(conteneur: HTMLElement, options: OptionsSemaine): void {
  let semaine = options.semaine;
  let plan: PlanSemaine | null = null;
  let gabarits: GabaritSemaine[] = [];
  let categories: Categorie[] = [];
  const recettes = new Map<Uuid, RecetteSummary>();
  // Température saisie à la main: repli quand la météo n'a pas de prévision.
  let temperature: number | null = null;
  let lieu: LieuMeteo | null = null;
  /** Météo prévue, lundi → dimanche (vide sans lieu). */
  let meteo: MeteoJour[] = [];
  let meteoIndisponible = false;
  let frigo: string[] = lireFrigo();
  let nbVetos = 0;
  let occupe = false;
  let requete = 0;

  const barre = el("div", { classe: "barre-semaine" });
  const corps = el("div");
  remplacer(conteneur, [barre, corps]);

  const gabaritDuPlan = (): GabaritSemaine | null =>
    plan?.gabarit_id ? gabarits.find((g) => g.id === plan?.gabarit_id) ?? null : null;

  const viser = (jour: JourSemaine, moment: MomentRepas): SlotVise => ({ semaine, jour, moment });

  /** Température du jour: prévision si disponible, sinon saisie manuelle. */
  const temperatureDu = (jour: JourSemaine): number | null =>
    meteo[JOURS.indexOf(jour)]?.temperature_c ?? temperature;

  /** Pluie prévue ce jour-là (jamais en saisie manuelle). */
  const pluieDu = (jour: JourSemaine): boolean => meteo[JOURS.indexOf(jour)]?.pluie ?? false;

  /** Contexte de tirage d'un slot avec les options courantes (météo, frigo). */
  const contexte = (slot: { jour: JourSemaine; moment: MomentRepas }, deja: Uuid[]): ContexteTirage =>
    contexteTirage(
      viser(slot.jour, slot.moment),
      slotDuGabarit(gabaritDuPlan(), slot.jour, slot.moment),
      categories,
      deja,
      temperatureDu(slot.jour),
      frigo,
      pluieDu(slot.jour),
    );

  /** Slot de référence si ce slot est cuisiné en batch avec un autre. */
  function referenceBatch(slot: { jour: JourSemaine; moment: MomentRepas }): [JourSemaine, MomentRepas] | null {
    const config = slotDuGabarit(gabaritDuPlan(), slot.jour, slot.moment);
    return config?.mode.type === "Batch" ? config.mode.slot_reference : null;
  }

  /** Les slots en batch reprennent la recette de leur slot de référence. */
  function synchroniserBatch(p: PlanSemaine): void {
    for (const slot of p.slots) {
      const ref = referenceBatch(slot);
      if (!ref) continue;
      const source = p.slots.find((s) => memeSlot(s, { jour: ref[0], moment: ref[1] }));
      const id = source ? recetteDuContenu(source.contenu) : null;
      const avant = recetteDuContenu(slot.contenu);
      if (id === null || !source) {
        if (slot.contenu.type !== "Note") slot.contenu = { type: "Vide" };
      } else if (avant !== id || slot.contenu.type !== source.contenu.type) {
        slot.contenu = source.contenu.type === "Fixe" ? { type: "Fixe", recette_id: id } : { type: "Propose", recette_id: id };
        if (avant !== id) slot.portions = recettes.get(id)?.portions_base ?? slot.portions;
      }
    }
  }

  async function enregistrer(): Promise<boolean> {
    if (!plan) return false;
    synchroniserBatch(plan);
    const ok = await tenter(async () => {
      if (plan) await api.savePlanSemaine(plan);
      return true;
    });
    if (!ok) await charger();
    else rendre();
    return ok === true;
  }

  function placer(slot: SlotPlan, recette: RecetteSummary, type: "Fixe" | "Propose"): void {
    recettes.set(recette.id, recette);
    slot.contenu = { type, recette_id: recette.id };
    slot.portions = recette.portions_base;
  }

  function trouverSlot(jour: JourSemaine, moment: MomentRepas): SlotPlan | undefined {
    return plan?.slots.find((s) => memeSlot(s, { jour, moment }));
  }

  /** Recettes du plan sauf celle du slot visé (qu'on remplace). */
  function autresRecettes(jour: JourSemaine, moment: MomentRepas): Uuid[] {
    return recettesDuPlan((plan?.slots ?? []).filter((s) => !memeSlot(s, { jour, moment }) && !referenceBatch(s)));
  }

  // --- Actions sur un slot ---

  async function tirerSlot(slot: SlotPlan): Promise<void> {
    const choisie = await ouvrirCandidats({
      slot: viser(slot.jour, slot.moment),
      contexte: contexte(slot, autresRecettes(slot.jour, slot.moment)),
      temperature: temperatureDu(slot.jour),
    });
    if (!choisie) return;
    placer(slot, choisie, "Fixe");
    await enregistrer();
  }

  async function choisirSlot(slot: SlotPlan): Promise<void> {
    const choisie = await choisirRecette(`Choisir — ${libelleSlot(slot.jour, slot.moment)}`);
    if (!choisie) return;
    placer(slot, choisie, "Fixe");
    await enregistrer();
  }

  async function noterSlot(slot: SlotPlan): Promise<void> {
    const actuelle = slot.contenu.type === "Note" ? slot.contenu.texte : "";
    const texte = await saisirNote(`Note — ${libelleSlot(slot.jour, slot.moment)}`, actuelle);
    if (texte === null) return;
    slot.contenu = { type: "Note", texte };
    slot.portions = 0;
    await enregistrer();
  }

  async function vider(slot: SlotPlan): Promise<void> {
    slot.contenu = { type: "Vide" };
    slot.portions = 0;
    await enregistrer();
  }

  async function garder(slot: SlotPlan): Promise<void> {
    const id = recetteDuContenu(slot.contenu);
    if (id === null) return;
    slot.contenu = { type: "Fixe", recette_id: id };
    await enregistrer();
  }

  /** Refus d'une proposition: enregistré avec sa raison, puis nouveau tirage du slot. */
  async function refuser(slot: SlotPlan): Promise<void> {
    const id = recetteDuContenu(slot.contenu);
    if (id === null) return;
    const raison = await demanderRaison(recettes.get(id)?.nom ?? "cette recette");
    if (!raison) return;
    const vise = viser(slot.jour, slot.moment);
    await tenter(() => api.enregistrerEvenement(evenement(id, vise, "refuse", raison, temperatureDu(slot.jour))));
    const candidats = await tenter(() => api.tirerRecette(contexte(slot, [...autresRecettes(slot.jour, slot.moment), id])));
    const suivant = candidats?.[0];
    if (suivant) placer(slot, suivant, "Propose");
    else {
      slot.contenu = { type: "Vide" };
      notifier("Plus de candidat pour ce repas: choisissez une recette.", "info");
    }
    await enregistrer();
  }

  async function ajouterSlot(jour: JourSemaine, moment: MomentRepas): Promise<void> {
    if (!plan) return;
    plan.slots = trierSlots([...plan.slots, { jour, moment, contenu: { type: "Vide" }, portions: 0 }]);
    await enregistrer();
  }

  async function retirerSlot(slot: SlotPlan): Promise<void> {
    if (!plan) return;
    plan.slots = plan.slots.filter((s) => s !== slot);
    await enregistrer();
  }

  async function changerPortions(slot: SlotPlan, valeur: string): Promise<void> {
    const n = lireEntier(valeur);
    if (n === null || n < 1) {
      rendre();
      return;
    }
    slot.portions = n;
    await enregistrer();
  }

  // --- Actions sur le plan ---

  /** Planification partielle: les repas fixés restent, les vides sont tirés. */
  async function tirerVides(): Promise<void> {
    if (!plan || occupe) return;
    const vides = trierSlots(plan.slots).filter((s) => s.contenu.type === "Vide" && !referenceBatch(s));
    if (vides.length === 0) return;
    occupe = true;
    rendre();
    let places = 0;
    try {
      for (const slot of vides) {
        const candidats = await tenter(() => api.tirerRecette(contexte(slot, autresRecettes(slot.jour, slot.moment))));
        if (candidats === undefined) break;
        const premier = candidats[0];
        if (premier) {
          placer(slot, premier, "Propose");
          places++;
        }
      }
    } finally {
      occupe = false;
    }
    if (places < vides.length) {
      notifier(`${vides.length - places} repas sans candidat: élargissez les filtres ou choisissez une recette.`, "info");
    }
    await enregistrer();
  }

  async function valider(): Promise<void> {
    if (!plan) return;
    // Un batch suit sa référence: il n'est pas compté à part.
    const propres = plan.slots.filter((s) => !referenceBatch(s));
    const proposes = propres.filter((s) => s.contenu.type === "Propose").length;
    const vides = propres.filter((s) => s.contenu.type === "Vide").length;
    const avertissements: string[] = [];
    if (proposes > 0) avertissements.push(`${proposes} proposition${proposes > 1 ? "s seront gardées" : " sera gardée"}`);
    if (vides > 0) avertissements.push(`${vides} repas ${vides > 1 ? "restent vides" : "reste vide"}`);
    if (avertissements.length > 0) {
      const ok = await confirmer("Valider le plan ?", `${avertissements.join(" et ")}.`, "Valider");
      if (!ok) return;
    }
    for (const slot of plan.slots) {
      const id = recetteDuContenu(slot.contenu);
      if (id !== null) slot.contenu = { type: "Fixe", recette_id: id };
    }
    plan.valide = true;
    if (!(await enregistrer())) return;
    // Acceptations pour le scoring: une par repas cuisiné (un batch compte avec sa
    // référence). Le backend ignore celles déjà enregistrées (plan rouvert puis revalidé).
    const p = plan;
    await tenter(async () => {
      for (const slot of p.slots) {
        const id = recetteDuContenu(slot.contenu);
        if (id === null || referenceBatch(slot)) continue;
        await api.enregistrerEvenement(evenement(id, viser(slot.jour, slot.moment), "accepte", null, temperatureDu(slot.jour)));
      }
    });
    notifier("Plan validé: la liste d'épicerie peut être générée.", "succes");
  }

  /**
   * Vide tous les repas de la semaine (recettes, propositions, notes). Les
   * slots du gabarit restent; les recettes ne sont pas touchées. Un plan
   * validé est rouvert. L'historique de scoring (acceptations déjà
   * enregistrées) n'est pas effacé.
   */
  async function reinitialiser(): Promise<void> {
    if (!plan) return;
    const ok = await confirmer(
      "Réinitialiser la semaine ?",
      `Tous les repas de la ${formaterSemaine(semaine).toLowerCase()} seront vidés (recettes, propositions et notes). Les recettes elles-mêmes ne sont pas supprimées.`,
      "Réinitialiser",
    );
    if (!ok) return;
    for (const slot of plan.slots) {
      slot.contenu = { type: "Vide" };
      slot.portions = 0;
    }
    plan.valide = false;
    if (await enregistrer()) notifier("Semaine réinitialisée", "succes");
  }

  async function rouvrir(): Promise<void> {
    if (!plan) return;
    plan.valide = false;
    await enregistrer();
  }

  async function creer(gabaritId: Uuid | null): Promise<void> {
    const gabarit = gabarits.find((g) => g.id === gabaritId) ?? null;
    const nouveau: PlanSemaine = {
      id: nouvelId(),
      semaine,
      gabarit_id: gabarit?.id ?? null,
      slots: trierSlots(
        (gabarit?.slots ?? [])
          .filter((s) => s.mode.type !== "Inactif")
          .map((s) => ({ jour: s.jour, moment: s.moment, contenu: { type: "Vide" } as ContenuSlot, portions: 0 })),
      ),
      valide: false,
      created_at: new Date().toISOString(),
    };
    plan = nouveau;
    if (!(await enregistrer())) plan = null;
  }

  // --- Rendu ---

  function rendreBarre(): void {
    const aujourdhui = dateIso(lundiDe(new Date()));
    const champTemperature = el("input", {
      classe: "saisie saisie-courte",
      attrs: {
        type: "number",
        step: 1,
        value: temperature ?? "",
        placeholder: "—",
        title: lieu ? "Utilisée pour les jours sans prévision" : "Température prévue, utilisée par le tirage",
      },
      on: { change: () => { temperature = lireNombre(champTemperature.value); } },
    });
    const gabarit = gabaritDuPlan();
    const nomLieu = lieu?.nom.split(",")[0];
    remplacer(barre, [
      el("div", { classe: "navigation-semaine" }, [
        boutonIcone("‹", "Semaine précédente", () => changer(-7)),
        el("h2", { texte: formaterSemaine(semaine) }),
        boutonIcone("›", "Semaine suivante", () => changer(7)),
        semaine !== aujourdhui ? bouton("Cette semaine", () => aller(aujourdhui), "petit fantome") : null,
        plan?.valide ? el("span", { classe: "badge succes", texte: "Validé" }) : null,
      ]),
      el("div", { classe: "barre-droite" }, [
        plan
          ? bouton("Réinitialiser la semaine", () => void reinitialiser(), "fantome", {
              disabled: occupe || plan.slots.every((s) => s.contenu.type === "Vide"),
              title: "Vider tous les repas de cette semaine",
            })
          : null,
        plan && !plan.valide
          ? bouton(occupe ? "Tirage…" : "Tirer les repas vides", () => void tirerVides(), "", {
              disabled: occupe || !plan.slots.some((s) => s.contenu.type === "Vide" && !referenceBatch(s)),
            })
          : null,
        plan
          ? plan.valide
            ? bouton("Rouvrir le plan", () => void rouvrir())
            : bouton("Valider le plan", () => void valider(), "principal", { disabled: occupe })
          : null,
      ]),
      el("div", { classe: "barre-options" }, [
        bouton(
          nomLieu ? `Météo : ${nomLieu}${meteoIndisponible ? " (indisponible)" : ""}` : "Météo : manuelle",
          () => void changerMeteo(),
          `petit option-tirage${lieu ? " active" : ""}`,
          { title: lieu ? `Prévisions pour ${lieu.nom}` : "Choisir une ville pour les prévisions" },
        ),
        el("label", { classe: "champ-en-ligne" }, [el("span", { texte: lieu ? "Sinon (°C)" : "Temp. (°C)" }), champTemperature]),
        bouton(
          frigo.length > 0 ? `Dépense le frigo (${frigo.length})` : "Dépense le frigo",
          () => void changerFrigo(),
          `petit option-tirage${frigo.length > 0 ? " active" : ""}`,
          { title: frigo.length > 0 ? `Priorité aux recettes avec : ${frigo.join(", ")}` : "Écouler des ingrédients en priorité" },
        ),
        bouton(
          nbVetos > 0 ? `Vetos (${nbVetos})` : "Vetos",
          () => ouvrirVetos((n) => { nbVetos = n; rendreBarre(); }),
          `petit option-tirage${nbVetos > 0 ? " active" : ""}`,
          { title: "Ingrédients écartés du tirage pour un temps" },
        ),
        gabarit ? el("span", { classe: "texte-discret barre-gabarit", texte: `Gabarit : ${gabarit.nom}` }) : null,
      ]),
    ]);
  }

  async function changerMeteo(): Promise<void> {
    const nouveau = await ouvrirMeteo(lieu);
    if (nouveau === undefined) return;
    lieu = nouveau;
    await chargerMeteo();
    rendre();
  }

  async function changerFrigo(): Promise<void> {
    const nouveau = await ouvrirFrigo(frigo);
    if (nouveau === null) return;
    frigo = nouveau;
    ecrireFrigo(frigo);
    rendreBarre();
  }

  /** Prévisions de la semaine affichée; une panne réseau n'empêche pas de planifier. */
  async function chargerMeteo(): Promise<void> {
    meteo = [];
    meteoIndisponible = false;
    if (!lieu) return;
    try {
      meteo = await api.meteoSemaine(semaine);
    } catch (e) {
      console.warn("Météo indisponible", e);
      meteoIndisponible = true;
    }
  }

  function rendreVide(): void {
    const choix = el(
      "select",
      { classe: "saisie" },
      [
        ...gabarits.map((g, i) => el("option", { texte: `${g.nom} — ${resumerGabarit(g)}`, attrs: { value: g.id, selected: i === 0 } })),
        el("option", { texte: "Semaine vide (ajouter les repas à la main)", attrs: { value: "" } }),
      ],
    );
    remplacer(corps, [
      el("div", { classe: "vide-etat" }, [
        el("strong", { texte: "Aucun plan pour cette semaine." }),
        el("span", {
          texte: gabarits.length > 0
            ? "Partez d'un gabarit: ses repas actifs sont créés vides, prêts à tirer."
            : "Créez un gabarit pour décrire votre semaine type, ou partez d'une semaine vide.",
        }),
        el("div", { classe: "ligne-actions" }, [
          choix,
          bouton("Créer le plan", () => void creer(choix.value === "" ? null : choix.value), "principal"),
        ]),
        gabarits.length === 0 ? bouton("Gérer les gabarits", options.gererGabarits, "fantome") : null,
      ]),
    ]);
  }

  function celluleRecette(slot: SlotPlan, id: Uuid, propose: boolean, batch: string | null, fige: boolean): HTMLElement[] {
    const recette = recettes.get(id);
    const portions = el("input", {
      classe: "saisie saisie-portions",
      attrs: { type: "number", min: 1, step: 1, value: slot.portions || recette?.portions_base || "", disabled: fige, "aria-label": "Portions" },
      on: { change: () => void changerPortions(slot, portions.value) },
    });
    const actions: (HTMLElement | null)[] = fige || batch
      ? []
      : propose
        ? [
            bouton("Garder", () => void garder(slot), "petit"),
            bouton("Refuser", () => void refuser(slot), "petit fantome"),
          ]
        : [
            boutonIcone("⟳", "Tirer une autre recette", () => void tirerSlot(slot)),
            boutonIcone("☰", "Choisir une autre recette", () => void choisirSlot(slot)),
            boutonIcone("×", "Vider ce repas", () => void vider(slot), "danger"),
          ];
    return [
      el("div", { classe: "cellule-entete" }, [
        propose ? el("span", { classe: "badge accent", texte: "Proposé" }) : null,
        batch ? el("span", { classe: "badge", texte: "Batch" }) : null,
      ]),
      recette
        ? el("button", {
            classe: "cellule-titre lien-recette",
            texte: recette.nom,
            attrs: { type: "button", title: "Aperçu de la recette" },
            on: { click: () => void ouvrirApercu(id, slot.portions || null) },
          })
        : el("strong", { classe: "cellule-titre", texte: "Recette supprimée" }),
      recette ? el("span", { classe: "cellule-detail", texte: metaRecette(recette) }) : null,
      batch ? el("span", { classe: "cellule-detail", texte: `Cuisinée avec ${batch}` }) : null,
      el("div", { classe: "cellule-pied" }, [
        el("label", { classe: "portions" }, [portions, el("span", { texte: "port." })]),
        el("div", { classe: "cellule-actions" }, actions),
      ]),
    ].filter((n): n is HTMLElement => n !== null);
  }

  function cellule(jour: JourSemaine, moment: MomentRepas): HTMLElement {
    const slot = trouverSlot(jour, moment);
    const fige = plan?.valide === true || occupe;
    if (!slot) {
      return el("div", { classe: "cellule inactif" }, fige ? [] : [
        boutonIcone("+", `Ajouter un repas: ${libelleSlot(jour, moment).toLowerCase()}`, () => void ajouterSlot(jour, moment), "ajout-slot"),
      ]);
    }
    const ref = referenceBatch(slot);
    const batch = ref ? libelleSlot(ref[0], ref[1]).toLowerCase() : null;
    const contenu = slot.contenu;
    let enfants: HTMLElement[];
    switch (contenu.type) {
      case "Fixe":
      case "Propose":
        enfants = celluleRecette(slot, contenu.recette_id, contenu.type === "Propose", batch, fige);
        break;
      case "Note":
        enfants = [
          el("div", { classe: "cellule-entete" }, [el("span", { classe: "badge", texte: "Note" })]),
          el("span", { classe: "cellule-note", texte: contenu.texte }),
          fige ? null : el("div", { classe: "cellule-pied" }, [
            el("span"),
            el("div", { classe: "cellule-actions" }, [
              boutonIcone("✎", "Modifier la note", () => void noterSlot(slot)),
              boutonIcone("×", "Vider ce repas", () => void vider(slot), "danger"),
            ]),
          ]),
        ].filter((n): n is HTMLElement => n !== null);
        break;
      case "Vide":
        enfants = batch
          ? [
              el("div", { classe: "cellule-entete" }, [el("span", { classe: "badge", texte: "Batch" })]),
              el("span", { classe: "cellule-detail", texte: `Reprendra la recette de ${batch}.` }),
            ]
          : fige
            ? [el("span", { classe: "texte-discret", texte: "Rien de prévu" })]
            : [
                el("div", { classe: "cellule-vide" }, [
                  bouton("Tirer", () => void tirerSlot(slot), "petit principal"),
                  bouton("Choisir", () => void choisirSlot(slot), "petit"),
                  bouton("Note", () => void noterSlot(slot), "petit fantome"),
                ]),
              ];
        break;
    }
    const retrait = fige || contenu.type !== "Vide"
      ? null
      : boutonIcone("×", "Retirer ce repas du plan", () => void retirerSlot(slot), "retirer-slot");
    return el("div", { classe: `cellule ${contenu.type.toLowerCase()}` }, [retrait, ...enfants]);
  }

  function rendreGrille(): void {
    const aujourdhui = dateIso(new Date());
    remplacer(corps, [
      el("div", { classe: "grille-semaine plan" }, [
        el("span", { classe: "grille-coin" }),
        ...JOURS.map((jour) => {
          const date = dateDuSlot(semaine, jour);
          const prevision = meteo[JOURS.indexOf(jour)];
          const t = prevision?.temperature_c ?? null;
          return el("div", { classe: `grille-jour${dateIso(date) === aujourdhui ? " aujourdhui" : ""}` }, [
            el("span", { texte: NOM_JOUR[jour] }),
            el("small", { texte: formaterJourCourt(date) }),
            t !== null
              ? el("small", {
                  classe: "temperature-jour",
                  texte: `${formaterTemperature(t)}${prevision?.pluie ? " · 🌧" : ""}`,
                  attrs: {
                    title: prevision?.pluie
                      ? "Température maximale prévue · pluie prévue (favorise les plats réconfortants)"
                      : "Température maximale prévue",
                  },
                })
              : null,
          ]);
        }),
        ...MOMENTS.flatMap((moment) => [
          el("span", { classe: "grille-moment", texte: NOM_MOMENT[moment] }),
          ...JOURS.map((jour) => cellule(jour, moment)),
        ]),
      ]),
    ]);
  }

  function rendre(): void {
    rendreBarre();
    if (plan) rendreGrille();
    else rendreVide();
  }

  // --- Chargement ---

  function aller(nouvelle: DateIso): void {
    semaine = nouvelle;
    options.changerSemaine(nouvelle);
    void charger();
  }

  function changer(jours: number): void {
    aller(dateIso(decaler(lireDate(semaine), jours)));
  }

  async function charger(): Promise<void> {
    const numero = ++requete;
    const [resultat] = await Promise.all([tenter(() => api.getPlanSemaine(semaine)), chargerMeteo()]);
    if (numero !== requete || resultat === undefined) return;
    plan = resultat;
    // Noms des recettes du plan absentes du cache (ex.: ajoutées depuis).
    if (plan && recettesDuPlan(plan.slots).some((id) => !recettes.has(id))) {
      const toutes = await tenter(() => api.listRecettes());
      for (const r of toutes ?? []) recettes.set(r.id, r);
    }
    if (numero === requete) rendre();
  }

  void (async () => {
    const donnees = await tenter(() =>
      Promise.all([api.listGabarits(), api.listCategories(), api.listRecettes(), api.getLieuMeteo(), api.listVetos()]),
    );
    if (donnees) {
      [gabarits, categories, , lieu] = donnees;
      for (const r of donnees[2]) recettes.set(r.id, r);
      nbVetos = donnees[4].length;
    }
    await charger();
  })();
}
