// Thème de l'interface: sombre (défaut), clair, ou système. Le choix est
// persisté dans localStorage; en mode système, le thème suit
// prefers-color-scheme, y compris quand l'OS change pendant que l'app tourne.
// Le thème effectif est exposé par l'attribut data-theme de <html>, que
// main.css utilise pour redéfinir les variables --nc-*.

export type ChoixTheme = "sombre" | "clair" | "systeme";
type ThemeEffectif = "sombre" | "clair";

const CLE = "popote.theme"; // même clé que theme-initial.ts
const CHOIX: readonly ChoixTheme[] = ["sombre", "clair", "systeme"];
const REQUETE_CLAIR = "(prefers-color-scheme: light)";

function estChoix(valeur: string | null | undefined): valeur is ChoixTheme {
  return CHOIX.some((c) => c === valeur);
}

function lireChoix(): ChoixTheme {
  try {
    const valeur = window.localStorage.getItem(CLE);
    return estChoix(valeur) ? valeur : "sombre";
  } catch {
    return "sombre";
  }
}

function ecrireChoix(choix: ChoixTheme): void {
  try {
    window.localStorage.setItem(CLE, choix);
  } catch {
    // Stockage indisponible: le choix vaut pour la session seulement.
  }
}

function resoudre(choix: ChoixTheme, systeme: MediaQueryList): ThemeEffectif {
  if (choix === "systeme") return systeme.matches ? "clair" : "sombre";
  return choix;
}

/// Branche les boutons [data-theme-choix] de l'en-tête et applique le thème.
export function monterTheme(): void {
  const systeme = window.matchMedia(REQUETE_CLAIR);
  const boutons = [...document.querySelectorAll<HTMLButtonElement>("[data-theme-choix]")];
  let choix = lireChoix();

  const appliquer = (): void => {
    document.documentElement.dataset.theme = resoudre(choix, systeme);
    for (const bouton of boutons) {
      bouton.setAttribute("aria-pressed", String(bouton.dataset.themeChoix === choix));
    }
  };

  for (const bouton of boutons) {
    bouton.addEventListener("click", () => {
      const valeur = bouton.dataset.themeChoix;
      if (!estChoix(valeur)) return;
      choix = valeur;
      ecrireChoix(choix);
      appliquer();
    });
  }
  // Changement de thème de l'OS: seul le mode système réagit.
  systeme.addEventListener("change", () => {
    if (choix === "systeme") appliquer();
  });
  appliquer();
}
