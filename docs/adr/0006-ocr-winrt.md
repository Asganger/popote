# ADR 0006 — OCR et rendu d'images par les API Windows (WinRT)

Statut: acceptée (2026-11-28)

## Contexte

L'import doit lire des PDF numérisés et des photos de recettes. Tesseract
exige une installation séparée et des fichiers de langue.

## Décision

- PDF numériques: couche texte lue par `pdf-extract`, avec la position des
  caractères.
- Pages numérisées et photos (JPEG, PNG, HEIC avec l'extension HEIF de
  Windows): OCR par `Windows.Media.Ocr`; rendu des pages par
  `Windows.Data.Pdf`; conversions d'images par `Windows.Graphics.Imaging`.
- Aucune installation supplémentaire; le français est inclus dans Windows.

## Conséquences

- L'OCR lie l'app à Windows 10/11, déjà la seule plateforme visée.
- Qualité d'OCR correcte mais imparfaite (mots courts omis, confusions de
  caractères): la relecture du texte est obligatoire (ADR 0007).
