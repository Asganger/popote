# ADR 0001 — Un seul trait pour l'accès aux données

Statut: acceptée

## Contexte

Le code métier (scoring, épicerie, préparation) doit pouvoir changer de
moteur de stockage sans être réécrit: aujourd'hui SQLite local, demain
éventuellement une base serveur (PostgreSQL). Si les moteurs appelaient
SQLite directement, chaque changement de stockage se propagerait partout.

## Décision

Tout l'accès aux données passe par le trait `CuisineStorage`
(`popote-core/src/storage/mod.rs`), implémenté par `SqliteCuisineStorage`.
Le code métier reçoit un `&dyn CuisineStorage` ou un
`Arc<dyn CuisineStorage>` et ne touche jamais SQLite. Le trait couvre
recettes, catégories, tags, carnets, plans, gabarits, événements de scoring,
vetos, listes d'épicerie et profils.

## Conséquences

- Ajouter un moteur de stockage = écrire une seconde implémentation du trait;
  les moteurs, les commandes et le frontend ne changent pas.
- Les moteurs se testent avec une base en mémoire.
- Toute nouvelle donnée persistée demande une méthode du trait, même
  triviale.
