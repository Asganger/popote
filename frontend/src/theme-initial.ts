// Script classique (non module), chargé de façon bloquante dans <head>: pose
// data-theme sur <html> avant le premier rendu pour éviter un éclair de thème
// sombre au démarrage en thème clair. Toute la logique interactive (sélecteur,
// suivi du système) est dans theme.ts; seule la résolution est dupliquée ici.
// Garder CLE et les valeurs synchronisées avec theme.ts.

(() => {
  let choix: string | null = null;
  try {
    choix = window.localStorage.getItem("popote.theme");
  } catch {
    // Stockage indisponible: thème par défaut.
  }
  const clair =
    choix === "clair" ||
    (choix === "systeme" && window.matchMedia("(prefers-color-scheme: light)").matches);
  document.documentElement.dataset.theme = clair ? "clair" : "sombre";
})();
