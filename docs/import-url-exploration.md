# Import de recette depuis une URL (site web ou YouTube) — exploration

Statut: exploration, aucun code écrit. Date: 2026-11-29.

Objectif: importer une recette en collant une adresse, qu'il s'agisse de la
page d'un site de recettes ou d'une vidéo YouTube. Pour une vidéo, on lit sa
description, on y cherche un lien vers la recette écrite et on importe ce
lien. Sans lien exploitable, on présente la description brute pour
relecture.

---

## 1. Ce qui existe déjà

L'import d'une page web fonctionne de bout en bout.

| Élément | Fichier | Rôle |
|---|---|---|
| Analyse HTML | `popote-core/src/import/url.rs` | `importer_html(html, url, maintenant)`: premier objet `Recipe` des blocs `<script type="application/ld+json">` (`scraper`), converti en texte structuré puis passé à `importer` (même parseur que l'import texte); sans JSON-LD, la page entière passe par `importer`. Ajoute « Source : <url> » aux notes. |
| Réseau | `popote-app/src/reseau.rs` | `valider_url` (ajoute `https://` au besoin, refuse les autres schémas), `agent()` (`ureq` 2, délai de 20 s, User-Agent de navigateur), `telecharger_texte` (8 Mo max, UTF-8 avec remplacement), `telecharger_json` (paramètres dans la query string). Erreurs converties en `PopotError::Reseau`. |
| Commande | `popote-app/src/commands/recettes.rs` | `popote_import_url(url) -> RecetteImportee`: valide, télécharge, analyse; rien n'est enregistré. Test `import_url_reel` ignoré (réseau). |
| Modèle de clé API | `popote-app/src/deepl.rs` + `ProfilPrefs.deepl_api_key` | Clé lue dans le profil actif (`traduire_texte`), clé vide = absente → `PopotError::Validation("Aucune clé DeepL configurée")`; codes HTTP traduits en messages clairs (403 clé refusée, 456 quota, 429 surcharge). |
| Interface | `frontend/src/views/recettes/index.ts`, `api.ts` (`importUrl`) | Onglet « Adresse web » de la fenêtre d'import: un champ, « Analyser » → éditeur avec le brouillon. |

### Déjà géré par `url.rs` (avec tests)

- `@graph`, tableau de premier niveau, `@type` chaîne ou tableau
  (`["Recipe","NewsArticle"]`), plusieurs blocs JSON-LD sur la page (le
  premier qui contient un `Recipe` gagne).
- `recipeInstructions` en chaîne unique (sauts de ligne ou `<br>`), liste de
  chaînes, `HowToStep { text }`, `HowToSection { itemListElement }`
  imbriqués.
- `recipeYield` nombre, chaîne (« 4 portions », « 4-6 ») ou tableau.
- Durées ISO 8601 (`PT1H30M`, `P0DT0H20M`, `PT90S`, `P1D`, virgule
  décimale); `totalTime` seul compté comme préparation.
- Entités HTML et balises dans les valeurs (`Soupe à l&#39;oignon`,
  `<b>…</b>`).

### Lacunes actuelles côté site web (indépendantes de YouTube)

1. **`@type` sous forme d'IRI**: `"http://schema.org/Recipe"`,
   `"https://schema.org/Recipe"` ou `"schema:Recipe"` ne sont pas reconnus
   (`est_recette` compare à `"Recipe"` exactement).
2. **Recette imbriquée**: `WebPage.mainEntity` ou `Article.mainEntity`
   contenant le `Recipe` n'est pas exploré (seul `@graph` l'est).
3. **Nom des `HowToSection` perdu**: les étapes sont aplaties; « Pour la
   sauce » disparaît. On pourrait insérer le nom en tête de la première
   étape de la section.
4. **JSON-LD invalide**: virgules finales, commentaires HTML ou `<![CDATA[`
   autour du JSON, sauts de ligne non échappés dans les chaînes. `serde_json`
   refuse et on retombe sur le texte de la page. Un nettoyage minimal
   (retirer `<!--`/`-->`/CDATA, échapper les retours de ligne bruts) avant
   `from_str` récupérerait la plupart des cas.
5. **Ancienne propriété `ingredients`** (avant `recipeIngredient`) ignorée.
6. **Microdata / RDFa** (`itemprop="recipeIngredient"`) non lus: rare
   aujourd'hui, le repli texte suffit.
7. **Photo**: le champ `image` (chaîne, tableau ou `ImageObject { url }`)
   n'est pas utilisé. Télécharger la photo à l'import serait un ajout
   naturel (même chemin que `enregistrer_photo`), mais demande que la
   recette soit enregistrée d'abord.
8. **Jeu de caractères**: `telecharger_texte` décode toujours en UTF-8. Une
   page en ISO-8859-1 ou Windows-1252 (vieux sites québécois) donne des
   accents cassés. `ureq` 2 a une feature `charset` qui suit l'en-tête
   `Content-Type`; à défaut, lire le `<meta charset>`.
9. **Pas de relecture du texte**: en mode URL l'éditeur s'ouvre directement
   sur le brouillon. C'est correct quand le JSON-LD est trouvé, moins quand
   c'est le repli texte d'une page chargée (menus, publicités). Le
   brouillon reste modifiable, mais une zone de relecture comme pour les
   fichiers serait plus cohérente (voir § 5).

---

## 2. Récupérer le HTML et extraire le JSON-LD

La chaîne actuelle est la bonne; aucune crate nouvelle n'est nécessaire.

1. `reseau::valider_url` puis `reseau::telecharger_texte` (GET, `Accept:
   text/html`, `Accept-Language: fr-CA`), redirections suivies par `ureq`.
2. `scraper::Html::parse_document` puis le sélecteur
   `script[type="application/ld+json"]`; texte du script → `serde_json`.
3. Parcours récursif à la recherche d'un objet `@type` = `Recipe`
   (à étendre: IRI, `mainEntity`).
4. Conversion en texte structuré → `import::texte::importer`.

Alternative envisagée et écartée: une crate dédiée JSON-LD (`json-ld`,
expansion RDF complète). Trop lourde pour l'usage: les sites publient des
formes simples et l'analyse « à plat » sur `serde_json::Value` couvre les
variantes réelles.

---

## 3. YouTube: description via l'API YouTube Data v3

### 3.1 Extraire l'identifiant de la vidéo

Un identifiant fait 11 caractères `[A-Za-z0-9_-]`. Formes d'adresse à
reconnaître (avec ou sans `https://`, `www.`, `m.`):

| Forme | Exemple | Identifiant |
|---|---|---|
| `watch?v=` | `youtube.com/watch?v=dQw4w9WgXcQ&t=42s&list=…` | paramètre `v`, peu importe sa position |
| Lien court | `youtu.be/dQw4w9WgXcQ?si=abc&t=10` | premier segment du chemin |
| Shorts | `youtube.com/shorts/dQw4w9WgXcQ` | segment après `shorts/` |
| Live | `youtube.com/live/dQw4w9WgXcQ` | segment après `live/` |
| Intégration | `youtube.com/embed/ID`, `youtube-nocookie.com/embed/ID`, `youtube.com/v/ID` | segment après `embed/` ou `v/` |
| Mobile, musique | `m.youtube.com/watch?v=ID`, `music.youtube.com/watch?v=ID` | paramètre `v` |

À refuser avec un message clair (pas une vidéo): `youtube.com/@chaine`,
`/channel/…`, `/playlist?list=…` sans `v`, `/results?search_query=…`.
Le parsing passe par la crate `url` (WHATWG, query string décodée) plutôt
que par des expressions régulières; on valide ensuite l'identifiant
(longueur 11, alphabet). C'est de l'analyse pure: elle va dans
`popote-core`.

### 3.2 Appel `videos.list`

```
GET https://www.googleapis.com/youtube/v3/videos
    ?part=snippet
    &id=<identifiant>
    &key=<clé API>
    &fields=items(snippet(title,description,channelTitle,defaultLanguage,defaultAudioLanguage))
```

- `fields` réduit la réponse aux champs utiles (facultatif).
- Réponse utile: `items[0].snippet.title`, `.description` (texte brut,
  sauts de ligne conservés), `.channelTitle`, `.defaultLanguage` /
  `.defaultAudioLanguage` (indice de langue, en complément de `whichlang`).
- **`items` vide** = vidéo inexistante, privée ou supprimée (pas d'erreur
  HTTP): à traiter comme « vidéo introuvable ou privée ».
- `reseau::telecharger_json(url, &[("part","snippet"), ("id",…), ("key",…)])`
  fait déjà exactement ce GET; il faut seulement une conversion d'erreurs
  propre à YouTube (comme `deepl::erreur`).

**Quota** (vérifié sur la documentation Google, novembre 2026): 10 000
unités par jour et par projet par défaut, remise à zéro à minuit, heure du
Pacifique; `videos.list` coûte **1 unité**, et toute requête, même invalide,
coûte au moins 1 unité. Depuis 2026, `search.list` et `videos.insert` ont
leur propre réserve; `videos.list` reste dans la réserve commune. Pour deux
utilisateurs, le quota n'est pas une contrainte réelle.

**Erreurs à traduire** (corps JSON `error.errors[0].reason`):

| HTTP | `reason` | Message proposé |
|---|---|---|
| 400 | `keyInvalid` / `badRequest` | « Clé YouTube refusée: vérifiez-la dans les préférences » |
| 403 | `quotaExceeded` / `dailyLimitExceeded` | « Quota YouTube du jour atteint, réessayez demain » |
| 403 | `accessNotConfigured` | « L'API YouTube Data v3 n'est pas activée pour cette clé » |
| 403 | `forbidden`, autre | « YouTube a refusé la requête (403) » |
| — | transport | « Impossible de joindre YouTube (hors ligne ?) » |

`quotaExceeded` (403) est confirmé par la page d'erreurs officielle. Le
code et la `reason` exacts d'une clé invalide (400 `keyInvalid` ou
`badRequest` selon les sources) n'y figurent pas: à vérifier sur un vrai
appel, et à traiter par le code HTTP plutôt que par la seule `reason`.

Attention: `ureq` 2 renvoie `Error::Status(code, réponse)`; pour distinguer
`quotaExceeded` d'un autre 403, il faut lire le corps de la réponse
d'erreur (ce que `deepl.rs` ne fait pas, DeepL ayant des codes distincts).

### 3.3 Obtenir une clé

Google Cloud Console → créer un projet → activer « YouTube Data API v3 » →
Identifiants → Clé API. Restreindre la clé à cette seule API. Une
restriction par application (référent HTTP, IP) n'a pas de sens pour une
app de bureau: la clé est personnelle, propre à chaque utilisateur, comme
celle de DeepL. **Elle ne figure jamais dans le dépôt** (public): saisie
dans les préférences du profil, stockée en clair dans
`profils_utilisateurs.prefs` sur le poste, comme `deepl_api_key`.

### 3.4 Sans clé: options écartées ou partielles

- **oEmbed** (`https://www.youtube.com/oembed?url=…&format=json`): sans
  clé, mais ne donne que titre, chaîne et miniature, **pas la
  description**. Utile tout au plus pour afficher le titre dans le message
  d'erreur. Non retenu pour la V1.
- **Lire la page `watch`** (JSON `ytInitialPlayerResponse` embarqué):
  fonctionne sans clé mais est fragile (structure non documentée,
  changements fréquents, page de consentement cookies en Europe) et
  contraire aux conditions d'utilisation de YouTube. Écarté.
- **Sous-titres** (`captions.download`): exige OAuth et d'être propriétaire
  de la vidéo; la transcription d'une vidéo relève de l'« import par IA »,
  hors périmètre. Écarté.

Sans clé, une URL YouTube donne donc une erreur `Validation` « Aucune clé
YouTube configurée » et l'interface invite à la saisir (bouton ⚙), comme
pour DeepL.

### 3.5 Trouver un lien vers la recette dans la description

1. **Extraire les liens** du texte. La crate `linkify` (`LinkFinder`,
   0.12.0, Apache-2.0/MIT, sans dépendance, gère la ponctuation finale et
   les parenthèses) est plus fiable qu'une regex maison. Exiger un schéma
   (`url_must_have_scheme(true)`) pour éviter les faux positifs (« 2.5 kg »).
2. **Écarter** les domaines qui ne portent jamais une recette: réseaux
   sociaux (`instagram.com`, `tiktok.com`, `facebook.com`, `x.com`,
   `twitter.com`, `pinterest.*`, `threads.net`), `youtube.com`/`youtu.be`
   eux-mêmes, dons et abonnements (`patreon.com`, `ko-fi.com`,
   `buymeacoffee.com`), boutiques et affiliation (`amazon.*`, `amzn.to`,
   `geni.us`, `shopmy.us`, `rstyle.me`, `ltk.app`), pages de liens
   (`linktr.ee`, `beacons.ai`). Liste dans `popote-core`, testable.
3. **Classer** les candidats restants:
   - lien précédé, sur la même ligne ou la ligne au-dessus, d'un mot-clé
     (« recette », « recipe », « full recipe », « printable », « ingrédients »,
     « written recipe »): bonus fort;
   - chemin contenant `recipe`, `recette`, `recettes`: bonus;
   - domaine identique à celui d'autres liens de la description (le blog
     de la chaîne): bonus faible;
   - ordre d'apparition comme départage.
4. **Essayer** au plus 3 candidats dans l'ordre: télécharger, chercher un
   JSON-LD `Recipe`. Le premier qui en a un gagne. Une page sans JSON-LD ne
   suffit pas (une page d'accueil de blog serait « importée » à tort).
5. Paramètres de suivi (`utm_*`, `fbclid`, `gclid`, `si`) retirés avant
   d'enregistrer la source, pour une note « Source » propre.

### 3.6 Repli: description brute pour relecture

Aucun candidat, ou aucun ne porte un JSON-LD `Recipe`: beaucoup de
créateurs écrivent la recette directement dans la description (« INGRÉDIENTS
… ÉTAPES … »). On renvoie alors au frontend un texte à relire:

```
<titre de la vidéo>

<description, liens et lignes promotionnelles conservés>

Source : https://www.youtube.com/watch?v=<id>
```

Le frontend l'affiche dans une zone de texte modifiable (même composant que
le texte extrait d'un fichier), avec un bandeau « Aucune recette écrite
trouvée en lien; voici la description de la vidéo, à corriger avant
d'analyser ». « Analyser » passe le texte relu à `popote_import_texte`.
Ainsi l'utilisateur retire les horodatages (« 0:00 Intro »), les codes
promo et les liens avant le parseur. La traduction DeepL reste disponible
ensuite dans l'éditeur (détection de langue inchangée).

---

## 4. Crates: existantes, nouvelles, maturité

Versions vérifiées sur crates.io (`cargo search`, 2026-11-29).

| Crate | Version au dépôt | Dernière | Usage | Évaluation |
|---|---|---|---|---|
| `scraper` | 0.29.0 | 0.29.0 | HTML, sélecteurs CSS (popote-core) | À jour. Basée sur `html5ever` (Servo), très utilisée. Encore en 0.x: montées de version cassantes possibles, mais l'API utilisée ici (`Html`, `Selector`) est stable depuis longtemps. |
| `serde_json` | 1.0.154 | 1.0.154 | JSON-LD, réponses d'API | Référence de l'écosystème. |
| `ureq` | 2.12.1 | **3.5.2** | HTTP bloquant (popote-app) | La 2.x fonctionne et suffit. La 3.x est une réécriture (types de la crate `http`, plus de relance automatique des GET, rustls et gzip par défaut). Migrer est un chantier à part, non requis par cette fonctionnalité; à planifier avant que la 2.x ne reçoive plus de correctifs de sécurité. |
| `url` | (transitive) | 2.5.9 | Parsing d'URL YouTube et des liens, retrait des `utm_*` (popote-core) | Standard WHATWG, maintenue par l'équipe Servo; déjà dans l'arbre de dépendances via Tauri, l'ajouter en dépendance directe ne coûte rien. |
| `linkify` | — | 0.12.0 | Liens dans la description (popote-core) | Petite crate ciblée, sans dépendance, temps linéaire, maintenue (robinst). Ne garantit pas qu'un lien est valide: on filtre derrière avec `url`. |
| `reqwest` | — | 0.13.5 | — | Écartée: asynchrone, tire `tokio`/`hyper`; `ureq` couvre le besoin. |
| `regex` | — | 1.13.2 | — | Inutile si `url` et `linkify` sont retenues. |
| `iso8601` | — | 0.6.6 | — | Inutile: `duree_iso_minutes` couvre les formes rencontrées, avec tests. |

Crates YouTube dédiées (`google-youtube3`, `rusty_ytdl`, etc.): écartées.
La première est un client généré, lourd (asynchrone, OAuth); les secondes
contournent l'API. Un seul GET JSON ne justifie pas de dépendance.

---

## 5. Proposition d'intégration

Respecte `CLAUDE.md`: analyse pure dans `popote-core`, réseau dans
`popote-app`, `Result<T, PopotError>` partout, aucun `unwrap()` hors
tests, clé dans `ProfilPrefs` comme DeepL, interface en français.

### 5.1 `popote-core`

- `models/epicerie.rs`: `ProfilPrefs.youtube_api_key: Option<String>`
  (défaut `None`). `ProfilPrefs` est en `#[serde(default)]`: les préférences
  déjà en base se lisent sans migration SQL.
- Nouveau `import/youtube.rs` (sans réseau):
  - `id_video(url: &str) -> Option<String>`: formes du § 3.1;
  - `est_url_youtube(url: &str) -> bool`: hôte YouTube reconnu, même sans
    identifiant (pour l'erreur « ce n'est pas une vidéo »);
  - `SnippetVideo { titre, description, chaine, langue }` et
    `snippet_depuis_reponse(&Value) -> Result<SnippetVideo>`
    (`Introuvable` si `items` est vide);
  - `liens_candidats(description: &str) -> Vec<String>`: extraction,
    filtre de domaines, classement, `utm_*` retirés (§ 3.5);
  - `texte_de_repli(snippet, url_video) -> String` (§ 3.6).
- `import/url.rs`: combler les lacunes 1 à 5 du § 1 (IRI de `@type`,
  `mainEntity`, nom des sections, nettoyage du JSON, `ingredients`).
  Exposer `contient_recette(html) -> bool` (≈ `recette_json_ld(html).is_some()`)
  pour l'essai des candidats.
- Tests unitaires: toutes les formes d'URL, réponses `videos.list` réelles
  anonymisées en fixtures JSON, descriptions types (lien « Full recipe: »,
  seulement des liens Amazon, recette écrite dans la description).

### 5.2 `popote-app`

- Nouveau `youtube.rs`, sur le modèle de `deepl.rs`:
  `snippet(cle, id) -> Resultat<SnippetVideo>` via `reseau::agent()`, erreurs
  traduites (§ 3.2) en lisant `error.errors[0].reason` du corps.
- `commands/recettes.rs`: `popote_import_url` reste le point d'entrée unique
  (l'utilisateur colle n'importe quelle adresse dans le même champ), mais
  rend un résultat à deux cas:

  ```rust
  #[derive(Serialize)]
  #[serde(tag = "type")]
  pub enum ResultatImportUrl {
      /// Recette analysée (page web, ou lien trouvé dans une description).
      Recette { importation: RecetteImportee },
      /// Rien d'exploitable automatiquement: texte à relire puis analyser.
      ARelire { texte: String, motif: String },
  }
  ```

  Déroulement:
  1. `valider_url`; si `est_url_youtube` et `id_video` → branche YouTube,
     sinon chemin actuel (`telecharger_texte` + `importer_html` →
     `Recette`).
  2. Branche YouTube: clé du profil actif (absente ou vide →
     `Validation("Aucune clé YouTube configurée")`), `youtube::snippet`,
     `liens_candidats`, essai des 3 premiers (une erreur réseau sur un
     candidat passe au suivant, sans faire échouer l'import), premier
     `contient_recette` → `importer_html`, notes complétées par
     « Vidéo : <url> ».
  3. Aucun candidat retenu → `ARelire { texte: texte_de_repli(..), motif }`.

  Le délai total doit rester raisonnable: l'appel API plus 3 pages à 20 s
  chacune au pire. Un délai réduit (8 s) pour les candidats est prudent.
- Test ignoré `import_youtube_reel`, clé lue dans une variable
  d'environnement (`POPOTE_YOUTUBE_CLE`), **jamais dans le code**.
- CSP inchangée: tout le réseau passe par Rust.

### 5.3 `frontend`

- `types.ts`: `ProfilPrefs.youtube_api_key: string | null`;
  `ResultatImportUrl` (union `type: "Recette" | "ARelire"`).
- `api.ts`: `importUrl` rend `ResultatImportUrl`.
- `preferences.ts`: champ « Clé API YouTube (facultatif) » sous la clé
  DeepL, avec une ligne d'aide (« pour importer depuis une vidéo YouTube »).
- `views/recettes/index.ts`, mode URL:
  - message d'attente « Lecture de la vidéo et recherche du lien vers la
    recette… » pour une adresse YouTube;
  - `Recette` → éditeur, comme aujourd'hui;
  - `ARelire` → zone de texte modifiable préremplie dans la même fenêtre,
    bandeau avec le motif; « Analyser » appelle `importTexte`;
  - erreur « Aucune clé YouTube configurée » → notification avec renvoi
    aux préférences (⚙), comme pour DeepL.
  - L'aide de l'onglet mentionne YouTube.

### 5.4 Documentation

`CLAUDE.md`: ligne « YouTube (optionnel) » dans la pile technique, la
commande dans « Commandes Tauri », un paragraphe dans « Import de
recettes ».

---

## 6. Cas limites

### URL saisie

- Espaces, absence de schéma (`youtu.be/ID`): déjà corrigé par
  `valider_url`; l'extraction de l'identifiant doit aussi l'accepter.
- Paramètres parasites (`&t=42s`, `&list=…`, `&index=3`, `?si=…`,
  `&feature=share`, `&pp=…`): ignorés, seul `v` compte.
- Identifiant invalide (≠ 11 caractères): « adresse YouTube sans vidéo ».
- Chaîne, playlist, recherche: refus explicite (§ 3.1).
- Adresse YouTube dans le champ « texte collé »: hors périmètre, le parseur
  texte la traite comme du texte.

### Liens dans la description

- **Liens raccourcis** (`bit.ly`, `tinyurl.com`, `ow.ly`, `t.co`): les
  garder comme candidats; `ureq` suit les redirections (5 par défaut en
  2.x) et on lit la page finale. Garder l'adresse finale (`Response::get_url`
  en 2.x) pour la note « Source ».
- **Liens d'affiliation** (`amzn.to`, `geni.us`, `shopstyle`…): exclus
  avant tout téléchargement; un raccourci (`bit.ly`) qui mène à Amazon est
  écarté après coup faute de JSON-LD `Recipe`.
- **Plusieurs recettes** (vidéo « 3 soupers de semaine »): plusieurs liens
  valides; la V1 importe le premier et le signale (« 2 autres liens de
  recette dans la description »). Le choix parmi les liens est une
  amélioration possible.
- **Lien dans le commentaire épinglé** et non dans la description: lire les
  commentaires (`commentThreads.list`, 1 unité) est possible mais hors V1;
  le repli texte le dit.
- **Lien vers une page qui demande un abonnement** (recette réservée aux
  membres): pas de JSON-LD → candidat suivant, puis repli.
- Description vide ou réduite à des liens sociaux: repli avec un texte
  presque vide; le motif l'explique.
- Description en anglais: détection de langue existante, DeepL proposé.

### JSON-LD

- `@graph`, tableau, `@type` multiple: gérés.
- `@type` en IRI, `mainEntity`: à ajouter (§ 1).
- `HowToSection`: étapes gérées, nom de section à conserver (§ 1).
- `HowToStep` avec `text` vide mais `name` présent, ou `itemListElement` de
  `HowToDirection`/`HowToTip`: `name` est déjà le repli; un `HowToTip`
  pourrait aller dans les notes.
- Plusieurs `Recipe` sur la page (blog qui publie la recette principale et
  des suggestions): on garde le premier, généralement le bon; à défaut,
  préférer celui dont `name` ressemble au `<title>` de la page.
- JSON invalide: nettoyage minimal, sinon repli texte (§ 1).
- `recipeYield` en texte libre (« 1 pain de 9 po »): portions par défaut,
  à corriger dans l'éditeur.
- **Durées ISO 8601**: `PT1H30M`, `P0DT0H20M`, `PT30M0S`, décimales gérées.
  Durées non ISO (« 20 minutes », « 1 h 30 ») rejetées par
  `duree_iso_minutes`; un repli « texte » pourrait les lire, faible
  priorité. Durées nulles (`PT0M`) ignorées, correct.
- Unités en anglais (« cups », « tbsp »): gardées telles quelles,
  comportement documenté.

### Réseau et pages

- **Hors ligne**: `ureq::Error::Transport` → `PopotError::Reseau`, déjà
  affiché par `ui.tenter`. Message à rendre explicite (« Pas de connexion
  Internet ? »). Le reste de l'app fonctionne sans réseau: rien à changer.
- **Pages bloquées** (Cloudflare, anti-robots: 403, 429, 503 avec page de
  défi): erreur claire, suggestion de copier le texte de la page dans
  l'onglet « Texte collé ». Aucun contournement (pas de navigateur caché,
  pas de résolution de défi).
- **Pages rendues en JavaScript**: le JSON-LD est presque toujours dans le
  HTML initial (rendu serveur, exigé par les moteurs de recherche pour les
  « rich results »). Sinon le texte de la page est pauvre: même suggestion
  du texte collé. Un rendu dans une WebView cachée de Tauri est possible
  mais lourd; hors V1.
- **Page de consentement cookies** (sites européens, redirection vers
  `consent.*`): pas de JSON-LD → repli texte inutile; détecter l'hôte de
  consentement et le dire.
- **Encodage non UTF-8**: lacune 8 du § 1.
- **Page trop grosse**: coupée à 8 Mo; le JSON-LD est dans le `<head>`, donc
  presque toujours lu.
- **Redirection vers une autre langue** (`Accept-Language` ignoré): sans
  effet, la langue est détectée sur le texte.

### API YouTube et clé

- **Clé absente ou vide**: `Validation("Aucune clé YouTube configurée")`
  avant tout appel réseau (cas testé sans réseau, comme pour DeepL).
- **Clé invalide**: 400 `keyInvalid`; **API non activée**: 403
  `accessNotConfigured`; **quota épuisé**: 403 `quotaExceeded` (remise à
  zéro à minuit, heure du Pacifique). Messages distincts (§ 3.2).
- **Vidéo privée, supprimée, inexistante**: `items` vide → `Introuvable`.
- **Vidéo non répertoriée**: lisible avec l'identifiant, rien de
  particulier.
- **Vidéo avec restriction d'âge ou de région**: `videos.list` rend en
  général le `snippet` quand même; à vérifier sur un cas réel.
- **Clé en clair dans la base locale**: même compromis que DeepL; à
  documenter dans l'aide des préférences. Ne jamais la journaliser ni
  l'inclure dans un message d'erreur (l'URL de la requête contient la clé:
  ne pas la mettre dans `PopotError::Reseau`, contrairement à
  `reseau::erreur` qui cite l'URL).
- **Dépôt public**: aucune clé, même de test, dans le code, les fixtures ou
  `CLAUDE.md`; fixtures construites à la main.

---

## 7. Estimation et ordre suggéré

1. Lacunes JSON-LD du § 1 (points 1 à 5) dans `url.rs`, avec tests: utile
   tout de suite, indépendant de YouTube. Petit.
2. `import/youtube.rs` (identifiant, réponse, liens, repli), tests: moyen.
3. `ProfilPrefs.youtube_api_key`, `popote-app/src/youtube.rs`,
   `ResultatImportUrl`: moyen.
4. Frontend: préférences, zone de relecture en mode URL: moyen.
5. Vérification avec une vraie clé (test ignoré) et quelques vidéos de
   cuisine francophones et anglophones.

Hors V1, à noter: choix parmi plusieurs liens, commentaire épinglé,
photo depuis `image` ou la miniature de la vidéo, migration `ureq` 3.

---

## Sources

- [YouTube Data API — Videos: list](https://developers.google.com/youtube/v3/docs/videos/list)
- [YouTube Data API — Quota Calculator](https://developers.google.com/youtube/v3/determine_quota_cost)
- [YouTube Data API — Errors](https://developers.google.com/youtube/v3/docs/errors)
- [YouTube Data API — Overview](https://developers.google.com/youtube/v3/getting-started)
- [oEmbed (format)](https://oembed.com/)
- [ureq — migration 2 → 3](https://docs.rs/crate/ureq/latest/source/MIGRATE-2-to-3.md), [ureq sur GitHub](https://github.com/algesten/ureq)
- [linkify sur docs.rs](https://docs.rs/linkify)
- [schema.org Recipe](https://schema.org/Recipe)
- Versions: `cargo search` sur crates.io, 2026-11-29.
