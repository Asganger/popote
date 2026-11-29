# Popote — guide technique

Popote est une application de bureau (Windows) de gestion de recettes et de
planification des repas: collection de recettes (saisie, import web, PDF,
photo), plan de la semaine avec suggestions pondérées, liste d'épicerie
générée et plan de préparation d'avance. Tout fonctionne hors ligne, les
données restent sur le poste (SQLite).

Ce document s'adresse aux contributeurs: architecture, conventions, build et
publication.

---

## Stack technique

| Couche | Technologie |
|---|---|
| Framework desktop | Tauri v2 |
| Backend | Rust (édition 2021), workspace Cargo |
| Base de données | SQLite via `rusqlite` (feature `bundled`) + `rusqlite_migration` |
| Frontend | TypeScript vanilla, ES modules, sans framework ni bundler |
| Compilation TS | `tsc` seul |
| Profils | 2 profils locaux, sans authentification |
| PDF (couche texte) | `pdf-extract` (positions des caractères) |
| OCR et rendu d'images | API Windows (WinRT): `Windows.Media.Ocr`, `Windows.Data.Pdf`, `Windows.Graphics.Imaging` — aucune installation |
| Détection de langue | `whichlang` (hors ligne) |
| Traduction (optionnelle) | API DeepL (clé dans les préférences du profil) |
| Météo (optionnelle) | Open-Meteo (gratuit, sans clé) |
| Mises à jour | `tauri-plugin-updater` + GitHub Releases |

**Pas de React, Vue, Vite ni Webpack.** Chaque module TS est un ES module
autonome, compilé par `tsc` dans `frontend/dist/`.

---

## Architecture

### Accès aux données: un seul trait

Tout l'accès aux données passe par le trait `CuisineStorage`
(`popote-core/src/storage/mod.rs`), implémenté par `SqliteCuisineStorage`.
Le code métier (scoring, épicerie, prep) ne touche jamais SQLite: il reçoit
un `&dyn CuisineStorage` / `Arc<dyn CuisineStorage>`. Ajouter un autre
moteur de stockage revient à écrire une seconde implémentation du trait.

Le trait couvre: recettes, catégories, tags, carnets, plans de semaine,
gabarits, événements de scoring, vetos d'ingrédients, listes d'épicerie et
profils.

### Découpage

- `popote-core`: crate pure Rust, **aucune dépendance Tauri** (modèles,
  stockage, moteurs, analyse des imports). Testable seule.
- `popote-app`: crate Tauri (commandes, état, réseau, OCR WinRT, plugins).
- `frontend/`: interface, appelle le backend uniquement via `api.ts`.

---

## Structure du dépôt

```
popote/
├── Cargo.toml                 ← workspace (popote-core, popote-app)
├── package.json               ← scripts: tsc, tauri dev, tauri build
├── tsconfig.json
├── LICENSE                    ← MIT
├── scripts/release.ps1        ← build de release signé (installateurs complet et léger)
├── migrations/                ← SQL numérotés (001_init, 002_scoring, 003_tags_meteo)
├── tests/                     ← tests d'intégration (scoring, stockage)
│
├── popote-core/src/
│   ├── lib.rs                 ← PopotError (Sqlite, Migration, Json, Io,
│   │                            Introuvable, Validation, Verrou, Reseau)
│   ├── models/                ← recette, planification, epicerie, scoring
│   ├── storage/               ← trait CuisineStorage, SQLite, migrations
│   ├── engine/                ← scoring, epicerie, prep, frais (logique pure)
│   ├── import/
│   │   ├── texte.rs           ← parseur commun: texte, HTML, PDF, OCR
│   │   ├── url.rs             ← page web: JSON-LD schema.org, sinon texte
│   │   ├── pdf.rs             ← couche texte d'un PDF, caractères positionnés
│   │   ├── mise_en_page.rs    ← ordre de lecture (XY-cut, zones d'étapes)
│   │   ├── langue.rs          ← détection de la langue
│   │   ├── avance.rs          ← détection du « préparable d'avance »
│   │   ├── classement.rs      ← catégories et tags proposés
│   │   └── photo.rs           ← plus grande image d'un PDF
│   └── texte.rs               ← normalisation (accents, singulier, mots-clés)
│
├── popote-app/
│   ├── tauri.conf.json
│   ├── capabilities/default.json
│   ├── windows/hooks.nsh      ← hook NSIS: données de départ au 1er install
│   ├── examples/popote-import.rs ← import en lot de PDF (ligne de commande)
│   └── src/
│       ├── main.rs            ← lance popote_app::run()
│       ├── lib.rs             ← builder Tauri, plugins (dialog, updater), commandes,
│       │                        protocole popote:// (photos), vérif. de mise à jour
│       ├── donnees.rs         ← dossier %APPDATA%\Popote, migration d'un ancien dossier
│       ├── state.rs           ← AppState (storage, profil actif, lieu météo, photos)
│       ├── reseau.rs          ← HTTP sortant (ureq): import d'URL, météo
│       ├── meteo.rs           ← réponses Open-Meteo
│       ├── ocr.rs             ← OCR et rendu PDF/images via WinRT
│       ├── deepl.rs           ← traduction DeepL
│       └── commands/          ← #[tauri::command]: recettes, planificateur,
│                                epicerie, prep, profils, meteo, fichiers
│
└── frontend/
    ├── index.html             ← shell avec les 4 onglets
    ├── styles/                ← main.css (variables, thèmes), components.css
    └── src/
        ├── main.ts            ← routage par hash entre onglets
        ├── api.ts             ← wrappers invoke() typés (seul point d'appel au backend)
        ├── types.ts           ← interfaces miroir des structs Rust
        ├── ui.ts              ← DOM sans innerHTML, modales, notifications
        ├── theme-initial.ts, theme.ts, preferences.ts
        └── views/
            ├── recettes/      ← liste, éditeur, carnets, import (URL, fichier, texte)
            ├── planificateur/ ← plan de semaine, gabarits, tirage, aperçu, options
            ├── epicerie/      ← liste, items manuels, export texte
            └── prep/          ← « En avance » (index.ts), « Le jour même » (jour-meme.ts)
```

Dossiers ignorés par git: `target/`, `node_modules/`, `frontend/dist/`,
`popote-app/gen/`, `bundle-data/` (données de départ de l'installateur),
`pdf/` et `output/` (corpus de test local).

---

## Développement

Prérequis: Windows 10/11, Rust stable, Node.js. La CLI Tauri vient de
`node_modules` (`cargo tauri` n'est pas nécessaire).

```powershell
npm install
npm run dev                      # tauri dev + tsc --watch
cargo test --workspace           # tests Rust
cargo clippy --workspace --all-targets
npx tsc -p .                     # vérification TypeScript
```

Avant une contribution: tests Rust verts, clippy sans avertissement, `tsc`
sans erreur.

Tests ignorés par défaut (réseau, corpus local de PDF dans `pdf/`):
`cargo test -p popote-app --release -- --ignored fichiers_reels --nocapture`
(variables `POPOTE_FILTRE`, `POPOTE_PAGES=30-31`, `POPOTE_DETAIL`,
`POPOTE_RECETTE` pour cibler un fichier).

Import en lot des PDF d'un dossier:

```powershell
cargo run -p popote-app --release --example popote-import -- [dossier] [--base DOSSIER] [--essai] [--backfill-photos]
```

Même chaîne que l'import de fichier de l'app; `--essai` analyse sans rien
écrire; `--backfill-photos` ajoute seulement la photo extraite aux recettes
existantes (même nom) qui n'en ont pas. Un PDF de plus de 20 pages est
ignoré; une recette dont le nom existe déjà n'est pas réimportée.

---

## Données

- Dossier: `%APPDATA%\Popote` — `popote.db`, `profil_actif.txt`,
  `meteo.json`, `photos/`. Créé au premier lancement; migrations SQL
  appliquées à l'ouverture. Un ancien dossier `%APPDATA%\local.popote.desktop`
  (identifiant Tauri) est copié s'il a une base et que le nouveau n'en a pas.
- SQLite est compilé dans l'exécutable (`bundled`); migrations incluses par
  `include_str!`.
- Conventions de stockage: UUID en `TEXT` (hyphenated), dates en `TEXT`
  ISO 8601 UTC, structures complexes (slots de plan et de gabarit, items
  d'épicerie, préférences) en JSON.
- Photos: `photo_path` = `photos/<uuid>.<ext>`, **relatif** au dossier de
  données. Servies par le protocole `popote://` (`servir_photo` dans
  `lib.rs`; côté frontend `convertFileSrc(photo_path, "popote")` via
  `api.urlPhoto`), uniquement pour les fichiers directement dans `photos/`.
  Seuls ces fichiers sont supprimés avec leur recette.

### Modèles (`popote-core/src/models/`)

Les structs font foi; points non évidents:

- **Carnet**: vue filtrée sauvegardée (catégories et tags), pas une
  catégorie. Une recette y figure si elle a au moins une de ses catégories
  ET au moins un de ses tags; une liste vide ne filtre rien.
  `Recette.carnets` est calculé à la lecture et ignoré par `save_recette`.
- **Gabarit de semaine**: `SlotConfig` par jour × moment (matin, midi, soir),
  `ModeSlot` = `Inactif` | `Tirage` | `Batch { slot_reference }`, catégories
  et tags autorisés, `frequence_min_jours` (« pas plus d'une fois par N
  jours ») et `frequence_max_jours` (« revenir après N jours »).
- **Plan de semaine**: `semaine` = lundi ISO; `ContenuSlot` = `Vide` |
  `Fixe` | `Propose` | `Note { texte }`; portions par slot.
- **Étape**: `preparable_avance` et `duree_conservation_h`. Les tâches de
  préparation sont calculées à la demande, jamais stockées.

---

## Moteurs (`popote-core/src/engine/`)

### Scoring et tirage (`scoring.rs`)

```
score_final = 1.0
            + bonus_jour + bonus_meteo + bonus_chevauchement_ingredients
            + bonus_fraicheur + bonus_frigo + bonus_frais
            - malus_repetition_recette - malus_ingredient_recent
            - malus_rejet_recent - malus_veto

score_tirage = score_final × (1 + bruit)
```

Candidates: recettes qui respectent les filtres du slot (catégories, tags,
fréquences). Tri décroissant, top-N retourné (défaut 3).

- **Dépense le frigo** (`ContexteTirage.ingredients_frigo`): seules les
  recettes utilisant au moins un de ces ingrédients sont candidates (repli
  sur toutes sinon), plus un bonus par ingrédient utilisé.
- **Minimiser les frais orphelins** (`ProfilPrefs.minimiser_frais`):
  +0,3 par aliment frais (`engine/frais.rs`) déjà présent dans la semaine,
  plafonné à +0,9.
- **Variété**: bruit uniforme ±a; a = 0,15 sous 20 repas acceptés sur 30
  jours, décroissance linéaire jusqu'à 0 à 50 repas. Avec une graine fixe le
  tirage est reproductible; sans graine (tests), pas de bruit.

| Constante | Défaut | Rôle |
|---|---|---|
| `MALUS_REPETITION_MAX` | 3.0 | Malus max (plateau 3 jours, puis demi-vie 4 jours) |
| `BONUS_JOUR_LUNDI_MARDI` | 0.3 | Favorise les recettes rapides |
| `BONUS_JOUR_VENDREDI` | 0.4 | Favorise les recettes élaborées |
| `BONUS_METEO_FROID` / `_CHAUD` | 0.5 | Sous 5 °C / sur 25 °C |
| `BONUS_METEO_PLUIE` | 0.3 | Jour de pluie, cumulable avec le froid |
| `BONUS_FRAICHEUR_MAX` | 1.0 | Recette récente, demi-vie 14 jours |
| `MALUS_INGREDIENT_MAX` | 1.5 | Ingrédient principal répété (fenêtre 5 jours) |
| `MALUS_REJET_MAX` | 2.0 | Rejet récent, demi-vie 7 jours |
| `POIDS_CHEVAUCHEMENT` | 0.5 | Depuis `ProfilPrefs`; bonus plafonné à 1.5 |
| `MALUS_VETO` | 10.0 | Ingrédient en veto |
| `BONUS_FRIGO_PAR_INGREDIENT` | 1.0 | Plafond 2.0 |
| `BRUIT_AMPLITUDE_MAX` | 0.15 | Seuils `BRUIT_SEUIL_PLEIN` 20, `BRUIT_SEUIL_NUL` 50 |

Ingrédients universels, exclus du chevauchement et du malus ingrédient: ail,
oignon, beurre, sel, poivre, huile, eau, sucre, farine, œuf(s).

Priors météo (tags du seed, comparés en minuscules sans accents): froid →
`chaud`, `mijoté`, `soupe`, `comfort`; chaud → `froid`, `léger`, `salade`,
`frais`; pluie → `comfort`, `mijoté`.

Météo (`popote-app`): ville géocodée une fois (`meteo.json`), prévisions
quotidiennes `temperature_2m_max`, `precipitation_sum`, `weather_code`. Jour
pluvieux: code WMO bruine/pluie/averse/orage (51-57, 61-67, 80-82, 95-99)
avec au moins 1 mm, ou, sans code, 2 mm. Sans ville, aucun appel réseau;
saisie manuelle de la température possible.

### Épicerie (`epicerie.rs`)

1. Ingrédients des recettes du plan, mis à l'échelle des portions du slot
   (`quantite × slot.portions / recette.portions_base`).
2. Fusion par nom normalisé (minuscules, sans accents, singulier basique).
3. Unités convertibles additionnées: masses g/kg/lb/oz; volumes ml/cl/dl/l
   et mesures de cuisine (c. à thé = 5 ml, c. à soupe = 15 ml, tasse =
   250 ml). Unités incompatibles: lignes séparées, `fusion_suggeree`.
4. Universels exclus seulement si l'option est activée.
5. Cases cochées et items manuels conservés à la régénération.

### Préparation d'avance (`prep.rs`)

Étapes `preparable_avance` des recettes du plan → action reconnue (couper,
hacher, émincer, râper, éplucher, laver, mariner, cuire, préparer) ×
ingrédient nommé, fusionnées entre recettes avec quantités sommées
(« Hacher 2 kg d'oignons »). Ordre d'exécution: conservation décroissante,
conservation inconnue à la fin.

Onglet Préparation: « En avance » (ces tâches pour la semaine) et « Le jour
même » (recette d'un jour et d'un repas choisis: ingrédients aux portions du
slot, étapes dans l'ordre, étapes d'avance signalées).

---

## Import de recettes (`popote-core/src/import/`)

Chaîne: page (couche texte positionnée ou lignes OCR) → `mise_en_page`
(pied de page retiré, zones ancrées sur les titres d'étapes, XY-cut) →
texte relu par l'utilisateur → `importer_texte`. Les impressions de pages
web très mises en page et l'OCR demandent une relecture.

- URL: JSON-LD schema.org (`scraper`), sinon texte de la page.
- Photo extraite d'un PDF: plus grande image de la première page, au moins
  200 000 pixels; JPEG copié tel quel, image brute convertie en JPEG par
  Windows (1600 px max).
- Classement proposé (`classement.rs`): catégories et tags par mots-clés du
  plat principal, temps et ingrédients (`rapide`, `végétarien`, `batch`…).
- Préparable d'avance (`avance.rs`, texte en français seulement):
  participes de préparation dans les ingrédients (« coupé », « émincé »…) →
  étape « Préparer : … » (24 h); « la veille », « d'avance »… → étape
  entière; sinon clauses extraites en étapes d'avance.
- Langue (`langue.rs`): détectée sur le texte brut; hors français, l'éditeur
  propose la traduction DeepL (clé `:fx` → `api-free.deepl.com`, sinon
  `api.deepl.com`; `target_lang=FR`, `preserve_formatting=1`). Les unités
  restent telles qu'écrites.

---

## Commandes Tauri

Toutes préfixées `popote_`; signatures dans `popote-app/src/commands/` et
wrappers dans `frontend/src/api.ts`.

- Recettes: `list_recettes`, `get_recette`, `save_recette`,
  `delete_recette`, `choisir_photo`, `supprimer_photo`, `import_url`,
  `import_texte`, `traduire_texte`, `ouvrir_fichier`, `apercu_fichier`,
  `lire_pages`, `get_historique_rejets_recette`
- Catégories, tags (idempotents), carnets: `list_*`, `save_*`,
  `get_carnet`, `delete_carnet`
- Planificateur: `list_gabarits`, `save_gabarit`, `delete_gabarit`,
  `get_plan_semaine`, `list_plans_semaine`, `save_plan_semaine`,
  `tirer_recette`, `enregistrer_evenement`, vetos (`list_vetos`,
  `save_veto`, `delete_veto`)
- Épicerie: `generer_liste_epicerie`, `get_liste_epicerie`,
  `save_liste_epicerie`, `export_texte_epicerie`
- Préparation: `generer_plan_prep`
- Météo: `get_lieu_meteo`, `set_lieu_meteo` (chaîne vide = désactiver),
  `meteo_semaine`
- Profils: `list_profils`, `get_profil_actif`, `set_profil_actif`,
  `save_profil`

---

## Interface

- Thèmes **sombre** (défaut), **clair** et **système**, persistés dans
  `localStorage` (`popote.theme`), appliqués sur `<html data-theme>` avant
  le premier rendu (`theme-initial.ts`).
- Couleurs uniquement via les variables CSS `--nc-*` de `main.css`
  (redéfinies sous `:root[data-theme="clair"]`); aucune couleur codée en dur
  dans les composants.
- DOM construit avec `ui.el()`, jamais `innerHTML`.
- CSP stricte (`tauri.conf.json`): images `self`, `data:` et `popote:`.

---

## Conventions de code

### Rust
- `Result<T, PopotError>` partout.
- Pas de `unwrap()` ni `expect()` hors des tests.
- Le code métier ne dépend que du trait `CuisineStorage`.

### TypeScript
- Pas de `any` explicite; les interfaces de `types.ts` reflètent exactement
  les structs Rust et portent le même nom.
- Toutes les erreurs du backend sont attrapées et affichées (`ui.tenter`).
- Pas d'état global mutable: chaque vue gère son état.
- Appels au backend uniquement via `api.ts`, jamais `invoke` dans les vues.

### Nommage
- Rust: snake_case. TypeScript: camelCase (variables, fonctions),
  PascalCase (interfaces).
- Code, commentaires et interface en français.

---

## Installateur Windows

```powershell
npm run build
```

Bundler **NSIS** seulement, en français, installation par utilisateur
(`%LOCALAPPDATA%\Popote`, sans droits administrateur). Produit
`target/release/bundle/nsis/Popote_<version>_x64-setup.exe` (+ `.sig`).
`bundle.createUpdaterArtifacts` étant actif, le build exige la clé de
signature (voir plus bas).

- WebView2: `downloadBootstrapper` (téléchargé seulement s'il manque).
- Raccourci menu Démarrer; raccourci bureau proposé (coché par défaut).
- Désinstallation par Paramètres > Applications; `%APPDATA%\Popote` est
  conservé.
- **Données de départ** (`bundle-data/`, ignoré par git): si présent, le
  hook `popote-app/windows/hooks.nsh` (`NSIS_HOOK_POSTINSTALL`) l'embarque et
  l'extrait dans `%APPDATA%\Popote` **seulement si ce dossier n'existe pas**.
  Sans `bundle-data/popote.db`, le build réussit avec un avertissement et
  l'installateur ne livre aucune donnée. Le chemin est figé par un
  `!define` au niveau du fichier: dans une macro, `${__FILEDIR__}` serait
  évalué à l'insertion (dossier du `installer.nsi` généré).

À chaque distribution, augmenter `version` dans `popote-app/tauri.conf.json`
et `popote-app/Cargo.toml` (même numéro): l'installateur reconnaît alors une
mise à jour. Une réinstallation par-dessus conserve les données; les
nouvelles migrations s'appliquent à l'ouverture.

---

## Mises à jour automatiques

`tauri-plugin-updater`, configuré dans `plugins.updater` de
`tauri.conf.json`:

- endpoint `https://github.com/Asganger/popote/releases/latest/download/latest.json`
  (dépôt public: les fichiers de release sont accessibles sans
  authentification);
- clé publique minisign dans `plugins.updater.pubkey`; la clé privée reste
  **hors du dépôt**;
- `windows.installMode: passive`.

Comportement (build release seulement, fil séparé, `verifier_mise_a_jour`
dans `lib.rs`): au démarrage, si `latest.json` annonce une version plus
récente, une boîte « Mise à jour disponible » propose Installer / Plus tard.
« Installer » télécharge l'installateur, vérifie sa signature, l'installe
puis redémarre l'app. Hors ligne ou en cas d'échec: rien ne s'affiche.

En Tauri v2, `bundle.updater` et l'option `dialog` de v1 n'existent plus: la
configuration va dans `plugins.updater` et la boîte de dialogue est codée
côté Rust.

### Workflow de release

1. **Version**: augmenter `version` dans `popote-app/tauri.conf.json` et
   `popote-app/Cargo.toml`, commiter et pousser.
2. **Variables d'environnement**, dans le shell de build seulement, jamais
   dans le code ni dans le dépôt:
   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY_PATH = "<chemin de la clé privée>"
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<mot de passe>"
   ```
3. **Builds**:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\release.ps1
   ```
   Le script vérifie les variables (et que la clé existe) et
   `bundle-data\popote.db`, puis lance deux `npm run build` signés:
   - **complet**, avec `bundle-data/`: première installation;
   - **léger**, sans `bundle-data/`: mises à jour automatiques.
     `bundle-data/` est déplacé dans `%TEMP%` le temps du build et toujours
     remis en place (`try/finally`).

   Les deux builds produisent le même nom de fichier; le script range tout
   dans `target\release-v<version>\`:
   - `Popote_<version>_x64-setup.exe` (+ `.sig`): **léger**, celui que
     référence `latest.json`;
   - `Popote_<version>_x64-setup-complet.exe` (+ `.sig`): complet.

   Le fichier est en UTF-8 avec BOM (Windows PowerShell 5.1 lit sinon les
   accents en ANSI).
4. **`latest.json`**, rédigé à la main dans `target\release-v<version>\`:
   `signature` = contenu du `.sig` de l'installateur **léger**, `url` = son
   adresse dans la release, `pub_date` en RFC 3339.
   ```json
   {
     "version": "0.1.3",
     "notes": "Description des changements",
     "pub_date": "2026-11-29T00:00:00Z",
     "platforms": {
       "windows-x86_64": {
         "signature": "<contenu du fichier .sig>",
         "url": "https://github.com/Asganger/popote/releases/download/v0.1.3/Popote_0.1.3_x64-setup.exe"
       }
     }
   }
   ```
5. **Release GitHub** `v<version>`, non préliminaire, avec les trois
   fichiers:
   ```powershell
   gh release create v0.1.3 target\release-v0.1.3\Popote_0.1.3_x64-setup.exe target\release-v0.1.3\Popote_0.1.3_x64-setup-complet.exe target\release-v0.1.3\latest.json --title "Popote 0.1.3" --notes "…"
   ```
   L'endpoint `releases/latest/download/latest.json` désigne la dernière
   release non préliminaire: vérifier qu'il répond.
6. Les installations existantes proposent la mise à jour au démarrage
   suivant; une nouvelle machine s'installe avec l'installateur complet.

---

## Hors périmètre actuel

Application mobile, vue calendrier mensuelle, import depuis d'autres
gestionnaires de recettes, partage public, listes d'épicerie multiples,
rayons d'épicerie, garde-manger, import par IA (vidéo, audio), profils de
santé, coût par portion, export Google Tasks (OAuth), export PDF/HTML, veto
par catégorie, photos par étape.

---

## Licence

MIT, voir `LICENSE`.
