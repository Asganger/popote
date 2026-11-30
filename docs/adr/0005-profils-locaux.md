# ADR 0005 — Deux profils locaux sans authentification

Statut: acceptée

## Contexte

L'app est partagée par quelques personnes sur un même poste. Une
authentification n'apporterait rien localement.

## Décision

Deux profils fixes créés par le seed (`profils_utilisateurs`), sans mot de
passe ni jeton. Le profil actif est mémorisé dans `profil_actif.txt` du
dossier de données. Chaque profil porte ses préférences (`ProfilPrefs`:
poids de chevauchement, clé DeepL, option « minimiser les frais »).

## Conséquences

- Aucune donnée n'est protégée entre profils; les clés d'API sont stockées
  en clair dans les préférences.
- Un hôte disposant d'une vraie authentification pourra remplacer ce
  mécanisme sans toucher aux moteurs.
