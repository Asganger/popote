# ADR 0009 — Langue détectée hors ligne, traduction DeepL optionnelle

Statut: acceptée

## Contexte

Une partie des recettes est en anglais. Le parseur et la détection du
préparable d'avance sont pensés pour le français.

## Décision

- Langue détectée hors ligne par `whichlang` sur le texte brut (aucune sous
  20 lettres).
- Hors français, l'éditeur propose « Traduire avec DeepL » si une clé est
  configurée dans le profil: traduction du texte source puis nouvel import.
  Clé `:fx` → `api-free.deepl.com`, sinon `api.deepl.com`;
  `target_lang=FR`, `preserve_formatting=1`.
- Si le brouillon a été retouché, confirmation avant traduction; le
  classement (catégories, tags, évaluation, favori) est reporté.
- Unités gardées telles qu'écrites, sans conversion ni traduction.

## Conséquences

- Aucune dépendance réseau obligatoire; sans clé, l'app invite à en
  configurer une.
- Les unités anglaises restent dans la recette; l'épicerie sait les
  reconnaître (ADR 0014).
