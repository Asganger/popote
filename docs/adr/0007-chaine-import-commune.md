# ADR 0007 — Une chaîne d'import commune avec relecture par l'utilisateur

Statut: acceptée

## Contexte

Les recettes arrivent sous des formes très variées: texte collé, page web,
PDF à couche texte, PDF numérisé, photo. Écrire un parseur par source
multiplierait les cas.

## Décision

- Toutes les sources produisent du texte, analysé par un seul parseur
  (`import/texte.rs`, `importer_texte`).
- Pages web: JSON-LD schema.org/Recipe en priorité (`scraper`), converti en
  texte structuré; sinon texte de la page.
- PDF et OCR: texte positionné → `mise_en_page.rs` (pied de page retiré,
  zones ancrées sur les titres d'étapes, découpe XY-cut) → texte en ordre de
  lecture.
- Le texte extrait d'un fichier est présenté à l'utilisateur, modifiable,
  **avant** l'analyse; le brouillon obtenu s'ouvre dans l'éditeur et rien
  n'est enregistré sans action de l'utilisateur.
- Catégories et tags proposés par mots-clés (`classement.rs`); photo d'un
  PDF = plus grande image de la première page (au moins 200 000 pixels).
- Import en lot en ligne de commande (`examples/popote-import.rs`) par la
  même chaîne; un PDF de plus de 20 pages est ignoré, un nom déjà en base
  n'est pas réimporté.

## Conséquences

- Une amélioration du parseur profite à toutes les sources.
- Les pages très mises en page et l'OCR demandent une correction manuelle;
  le classement automatique est une proposition à relire.
