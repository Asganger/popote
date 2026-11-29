// Préférences du profil actif: nom, variété des tirages
// (poids_chevauchement), ingrédients frais orphelins (minimiser_frais) et
// clé DeepL pour traduire les recettes importées.

import * as api from "./api.js";
import type { ProfilUtilisateur } from "./types.js";
import { el, notifier, ouvrirModale, tenter } from "./ui.js";

/** Ouvre la fenêtre des préférences; `enregistre` reçoit le profil sauvegardé. */
export function ouvrirPreferences(profil: ProfilUtilisateur, enregistre: (p: ProfilUtilisateur) => void): void {
  const nom = el("input", { classe: "saisie", attrs: { type: "text", value: profil.nom, maxlength: 40 } });

  const poids = el("input", {
    attrs: {
      type: "range",
      min: 0,
      max: 1,
      step: 0.1,
      value: profil.prefs.poids_chevauchement,
      "aria-label": "Variété ou ingrédients partagés",
    },
  });
  const valeurPoids = el("span", { classe: "texte-discret" });
  const majPoids = (): void => {
    valeurPoids.textContent = Number(poids.value).toLocaleString("fr-CA", { minimumFractionDigits: 1 });
  };
  poids.addEventListener("input", majPoids);
  majPoids();

  // Absent d'un profil enregistré avant l'option: désactivé.
  const frais = el("input", { attrs: { type: "checkbox", checked: profil.prefs.minimiser_frais === true } });

  const cle = el("input", {
    classe: "saisie",
    attrs: {
      type: "password",
      value: profil.prefs.deepl_api_key ?? "",
      placeholder: "Ex.: 1a2b3c4d-…:fx",
      autocomplete: "off",
      spellcheck: false,
      "aria-label": "Clé de l'API DeepL",
    },
  });
  const afficher = el("input", { attrs: { type: "checkbox" } });
  afficher.addEventListener("change", () => {
    cle.type = afficher.checked ? "text" : "password";
  });

  ouvrirModale(
    "Préférences du profil",
    [
      el("label", { classe: "champ" }, [el("span", { texte: "Nom" }), nom]),
      el("label", { classe: "champ espace-haut" }, [
        el("span", { texte: "Tirage : variété ↔ ingrédients partagés" }),
        el("div", { classe: "ligne-curseur" }, [poids, valeurPoids]),
        el("small", {
          classe: "texte-discret",
          texte: "0 : des repas les plus variés possible. 1 : favoriser les recettes qui partagent des ingrédients (moins de gaspillage).",
        }),
      ]),
      el("div", { classe: "champ espace-haut" }, [
        el("label", { classe: "case" }, [frais, el("span", { texte: "Minimiser les ingrédients frais orphelins" })]),
        el("small", {
          classe: "texte-discret",
          texte: "Au tirage, favorise les recettes qui réutilisent les légumes, fruits, herbes et produits laitiers frais déjà prévus dans la semaine (pas les conserves, surgelés ni produits secs), pour ne pas laisser de restes se perdre.",
        }),
      ]),
      el("label", { classe: "champ espace-haut" }, [
        el("span", { texte: "Clé de l'API DeepL" }),
        cle,
        el("small", {
          classe: "texte-discret",
          texte: "Sert à traduire en français les recettes importées dans une autre langue. Clé gratuite sur deepl.com (offre « DeepL API Free »). Elle est enregistrée dans la base locale de Popote, et le texte à traduire est envoyé à DeepL.",
        }),
      ]),
      el("label", { classe: "case" }, [afficher, el("span", { texte: "Afficher la clé" })]),
    ],
    [
      { libelle: "Annuler", action: () => true },
      {
        libelle: "Enregistrer",
        classe: "principal",
        action: async () => {
          const nomSaisi = nom.value.trim();
          if (nomSaisi === "") {
            nom.classList.add("invalide");
            nom.focus();
            return false;
          }
          const cleSaisie = cle.value.trim();
          const maj: ProfilUtilisateur = {
            ...profil,
            nom: nomSaisi,
            prefs: {
              ...profil.prefs,
              poids_chevauchement: Number(poids.value),
              deepl_api_key: cleSaisie === "" ? null : cleSaisie,
              minimiser_frais: frais.checked,
            },
          };
          const ok = await tenter(async () => {
            await api.saveProfil(maj);
            return true;
          });
          if (!ok) return false;
          notifier("Préférences enregistrées", "succes");
          enregistre(maj);
          return true;
        },
      },
    ],
  );
  nom.focus();
}
