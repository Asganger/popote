# État du projet

Mis à jour: 2026-11-29. Version: **0.1.3** (`popote-app/tauri.conf.json`
et `popote-app/Cargo.toml`).

Guide technique: [`CLAUDE.md`](CLAUDE.md). Décisions:
[`docs/adr/`](docs/adr/README.md).

## Fonctionnel

- **Recettes**: liste, éditeur, carnets (vues filtrées), photo de recette;
  import par texte collé, adresse web (JSON-LD schema.org, sinon texte), PDF
  (couche texte, sinon OCR Windows) et photo; relecture du texte avant
  analyse; classement proposé; préparable d'avance détecté (français);
  détection de langue et traduction DeepL optionnelle.
- **Import en lot**: `examples/popote-import.rs` (`--essai`,
  `--backfill-photos`).
- **Planificateur**: gabarits de semaine (tirage, batch, inactif, filtres
  et fréquences par slot), plan de semaine, tirage pondéré (top 3), vetos
  d'ingrédients, « dépense le frigo », « minimiser les frais orphelins »,
  bruit de variété, météo Open-Meteo (température, pluie) ou saisie manuelle,
  aperçu d'une recette, réinitialisation de la semaine.
- **Épicerie**: liste générée (mise à l'échelle des portions, fusion,
  conversion d'unités), items manuels, cases cochées conservées, export
  texte.
- **Préparation**: « En avance » (tâches de la semaine, par conservation
  décroissante) et « Le jour même » (recette d'un jour et d'un repas).
- **Interface**: thèmes sombre, clair et système; deux profils locaux avec
  préférences.
- **Distribution**: installateur NSIS par utilisateur, données de départ
  au premier install, mises à jour automatiques par GitHub Releases, script
  `scripts/release.ps1` (installateurs complet et léger signés).

Qualité au dernier passage: tests Rust verts (tests réseau et corpus local
ignorés par défaut), clippy sans avertissement, `tsc` sans erreur.

## Non vérifié de bout en bout

- Aucune release publiée: build signé, `latest.json` et mise à jour
  automatique jamais exercés ensemble.
- Extraction des données de départ par une vraie installation.
- Appel réel à DeepL (pas de clé de test).
- Dialogue natif de choix de photo, affichage météo du planificateur et
  vue « Le jour même »: vérifiés dans un navigateur avec un faux backend,
  pas dans la vraie fenêtre.

## Limites connues

- Impressions de pages web très mises en page et OCR: texte à corriger à la
  main; classement automatique parfois erroné.
- Sous-titres de liste (« Pour servir ») importés comme ingrédients sans
  quantité.
- Lacunes JSON-LD: `@type` en IRI, `mainEntity`, nom des `HowToSection`,
  JSON mal formé, ancienne propriété `ingredients`, jeu de caractères autre
  qu'UTF-8.
- `ureq` 2.x: migration vers 3.x à planifier.

## Prochaines étapes envisagées

1. Première release signée (0.1.3 ou suivante) et vérification de
   l'endpoint `latest.json`.
2. Combler les lacunes JSON-LD de l'import web.
3. Import depuis YouTube ([ADR 0022](docs/adr/0022-import-url-youtube.md),
   proposée).
4. Ingrédient surgelable par recette: colonne booléenne
   `peut_etre_surgele` sur les ingrédients de recette; le moteur ignore ces
   ingrédients pour l'optimisation des frais orphelins
   (`minimiser_frais`); case à cocher dans l'éditeur.

Hors périmètre V1: voir [ADR 0021](docs/adr/0021-perimetre-v1.md).
