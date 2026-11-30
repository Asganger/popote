# ADR 0022 — Import depuis une vidéo YouTube

Statut: proposée (2026-11-29). Exploration dans
[`docs/import-url-exploration.md`](../import-url-exploration.md); aucun code.

## Contexte

L'import d'une page web fonctionne (JSON-LD schema.org/Recipe, sinon texte
de la page; ADR 0007). Beaucoup de recettes sont publiées en vidéo, avec la
recette écrite liée dans la description.

## Décision proposée

- Description lue par l'API YouTube Data v3 (`videos.list`,
  `part=snippet`, un seul GET JSON), clé dans les préférences du profil comme
  DeepL (`ProfilPrefs.youtube_api_key`); pas de crate YouTube dédiée.
- Analyse sans réseau dans `popote-core` (`import/youtube.rs`): identifiant
  de la vidéo (`watch?v=`, `youtu.be`, `shorts`…), liens candidats extraits
  (`linkify` + `url`), filtrés et classés, paramètres `utm_*` retirés.
- Réseau dans `popote-app`: essai des premiers candidats; le premier dont la
  page contient un `Recipe` est importé.
- Repli: description brute présentée pour relecture avant analyse.
- `popote_import_url` reste le point d'entrée unique et rend soit une
  recette, soit un texte à relire.
- Rester sur `ureq` 2 (la migration vers la 3.x est un chantier séparé);
  `reqwest` écarté (asynchrone, plus lourd).
- Indépendamment de YouTube: combler les lacunes JSON-LD (`@type` en IRI,
  `mainEntity`, nom des `HowToSection`, JSON mal formé, ancienne propriété
  `ingredients`).

## Conséquences

- Fonction optionnelle: sans clé, l'app invite à en configurer une.
- Quota de l'API, pages bloquées ou rendues en JavaScript: le repli sur la
  relecture couvre ces cas.
