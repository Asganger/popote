"""Découpe le livre « Un livre de cuisine vraiment pas cher — recettes d'ici »
en un PDF d'une page par recette.

Chaque page du PDF source est une planche double (photo à gauche, texte à
droite) et contient exactement une recette. Les pages d'en-tête de section
sont ignorées, de même que le mot de la fin (p. 112). Les fichiers produits (`output/SS-II_slug.pdf`) s'importent
ensuite avec `popote-import`, qui extrait la photo (plus grande image de la
page):

    pip install pypdf
    python split_livre.py [chemin_du_livre.pdf] [dossier_de_sortie]
    cargo run -p popote-app --release --example popote-import -- output

Par défaut, le livre est cherché dans `pdf/` (nom contenant
`un-livre-de-cuisine-vraiment-pas-cher-recettes-d-ici`) et la sortie va dans
`output/`.
"""

from __future__ import annotations

import re
import sys
import unicodedata
from pathlib import Path

from pypdf import PdfReader, PdfWriter

NOM_LIVRE = "un-livre-de-cuisine-vraiment-pas-cher-recettes-d-ici"

# (section, index, nom de la recette, page PDF numérotée à partir de 1)
RECETTES: list[tuple[int, int, str, int]] = [
    # 01 — Déjeuners et brunchs (en-tête p.6)
    (1, 1, "Sandwichs déjeuner à préparer d'avance", 7),
    (1, 2, "Pancakes au cottage et à l'avoine", 8),
    (1, 3, "Tartines gratinées aux œufs brouillés et champignons", 9),
    (1, 4, "Pain doré à la crème de yogourt", 10),
    (1, 5, "Gaufre au fromage et aux œufs", 11),
    (1, 6, "Œuf frit à la poêle au fromage feta", 12),
    (1, 7, "Mini-crêpes express aux bananes", 13),
    (1, 8, "Gaufres de pommes de terre au fromage gouda et crème sure", 14),
    (1, 9, "Crème de blé aux bleuets et au granola", 15),
    # 02 — Collations (en-tête p.16)
    (2, 1, "Popsicle de banane au yogourt", 17),
    (2, 2, "Bretzels sucrés-salés à la cannelle", 18),
    (2, 3, "Pain-gâteau au yogourt et aux framboises", 19),
    (2, 4, "Popsicle à saveur de tarte à la lime", 20),
    (2, 5, "Muffins à l'orange et aux canneberges", 21),
    (2, 6, "Pain-gâteau à la citrouille et au chocolat", 22),
    (2, 7, "Cubes de smoothie au yogourt et aux bleuets", 23),
    (2, 8, "Scones au fromage cheddar", 24),
    (2, 9, "Barres glacées au lait au chocolat, au beurre d'arachide et aux bananes", 25),
    # 03 — Bouchées et entrées (en-tête p.26)
    (3, 1, "Crème de tomate garnie de fromage et de miel", 27),
    (3, 2, "Bouchées de patates au bacon, au fromage en grains et sauce ranch", 28),
    (3, 3, "Trempette au fromage et au maïs à la coréenne", 29),
    (3, 4, "Velouté de maïs au yogourt", 30),
    (3, 5, "Mini-burgers au cheese steak et piments jalapeños", 31),
    (3, 6, "Croûtons faciles aux champignons crémeux", 32),
    (3, 7, "Crème à la patate douce et au navet", 33),
    (3, 8, "Croquettes de tofu, sauce barbecue au babeurre", 34),
    (3, 9, "Œufs farcis à la diable", 35),
    (3, 10, "Tomates cerises et ail confits au romarin et au beurre", 36),
    (3, 11, "Taquitos au poulet et au fromage", 37),
    (3, 12, "Potage de carottes à l'orange", 38),
    (3, 13, "Trempette aux oignons caramélisés et au bacon", 39),
    (3, 14, "Crème de courge gratinée", 40),
    # 04 — Plats principaux (en-tête p.41)
    (4, 1, "Jardinière de légumes et de pois chiches, quinoa crémeux à l'érable", 42),
    (4, 2, "Ragoût de porc à la crème et aux pommes", 43),
    (4, 3, "Macaroni au jambon et aux petits pois", 44),
    (4, 4, "Bol-repas tex-mex au poulet", 45),
    (4, 5, "Aubergines parmigiana", 46),
    (4, 6, "Nouilles au thon gratinées faciles à faire", 47),
    (4, 7, "Bol de Egg rolls", 48),
    (4, 8, "Porc effiloché et polenta crémeuse", 49),
    (4, 9, "Rôti de palette et sauce au fromage", 50),
    (4, 10, "Sandwich aux pois chiches", 51),
    (4, 11, "Filets de poulet panés et trempette à l'érable", 52),
    (4, 12, "Œufs poêlés aux poivrons, tomates, oignons et fromage (style chakchouka)", 53),
    (4, 13, "Poulet crémeux au cari à la mijoteuse", 54),
    (4, 14, "Soupe lasagne", 55),
    (4, 15, "Casserole de poulet aux pommes et au fromage", 56),
    (4, 16, "Fettucines Alfredo au fromage Cheddar d'ici", 57),
    (4, 17, "Côtelettes de porc, sauce au caramel, aux oignons verts et aux poivrons", 58),
    (4, 18, "Poulet crémeux à la Toscane", 59),
    (4, 19, "Chili à la viande", 60),
    (4, 20, "Soupe au tofu et pâte de cari rouge", 61),
    (4, 21, "Sandwich pita aux légumes et au fromage", 62),
    (4, 22, "One pot pasta aux olives, tomates et petits pois", 63),
    (4, 23, "Taco grilled cheese", 64),
    (4, 24, "Étagé de quinoa et de pois chiches gratiné", 65),
    (4, 25, "Orzo à la saucisse, aux mini-brocolis et au Cheddar d'ici one pot", 66),
    (4, 26, "Gratin de poulet et de jambon à la crème", 67),
    (4, 27, "Filets de poisson façon piccata", 68),
    (4, 28, "Smash burgers façon tacos", 69),
    (4, 29, "Pâtes crémeuses aux pois chiches", 70),
    (4, 30, "Hot chicken, sauce à la moutarde de Dijon et au miel", 71),
    (4, 31, "Pâtes au bœuf haché et aux fromages", 72),
    (4, 32, "Cuisses de poulet épicées et pommes de terre grelots", 73),
    (4, 33, "Pâtes crémeuses façon soupe à l'oignon", 74),
    (4, 34, "Hauts de cuisses de poulet et sauce crémeuse au paprika", 75),
    (4, 35, "Poivrons farcis au thon et fromage cheddar", 76),
    (4, 36, "Sandwich gyros express", 77),
    (4, 37, "Cari jaune au porc", 78),
    (4, 38, "Hot-dogs au chili gratiné", 79),
    (4, 39, "Gratin de citrouille au fromage", 80),
    # 05 — À-côtés (en-tête p.81)
    (5, 1, "Carottes rôties, sauce crémeuse épicée", 82),
    (5, 2, "Purée de pommes de terre au fromage", 83),
    (5, 3, "Salade de pâtes aux cornichons", 84),
    (5, 4, "Galettes de pommes de terre et brocoli", 85),
    (5, 5, "Radis à la crème et à la ciboulette rapides à faire", 86),
    (5, 6, "Purée de carottes, de panais et de fromage", 87),
    (5, 7, "Grelots rissolés au cari et romarin", 88),
    (5, 8, "Miche de pain à l'ail gratinée", 89),
    (5, 9, "Papillote de légumes racines", 90),
    (5, 10, "Pommes de terre dorées et yogourt à l'ail", 91),
    (5, 11, "Salade de couscous perlé aux tomates rôties et au feta", 92),
    (5, 12, "Purée de courge au yogourt", 93),
    (5, 13, "Gratin de légumes vide-frigo", 94),
    (5, 14, "Riz moyen-oriental aux lentilles et aux oignons", 95),
    # 06 — Desserts (en-tête p.96)
    (6, 1, "Beignets au four", 97),
    (6, 2, "Croustade aux bleuets, aux camerises et aux pommes", 98),
    (6, 3, "Panna cotta à la vanille et aux fruits", 99),
    (6, 4, "Gâteau aux biscuits à la crème", 100),
    (6, 5, "Pouding au riz et au sirop d'érable", 101),
    (6, 6, "Sucre à la crème au chocolat", 102),
    (6, 7, "Tarte au lait au chocolat", 103),
    (6, 8, "Pouding rapide aux biscuits et aux petits fruits", 104),
    (6, 9, "Fondue au sucre à la crème", 105),
    (6, 10, "Soufflés glacés aux fraises", 106),
    (6, 11, "Pouding étagé au citron et biscuits Graham", 107),
    (6, 12, "Sandwichs à la crème glacée garnis", 108),
    (6, 13, "Gâteau au lait chaud moelleux et son glaçage à la vanille", 109),
    (6, 14, "Crème caramel à l'orange", 110),
    (6, 15, "Crèmes glacées garnies", 111),
]


def slugifier(texte: str) -> str:
    """« Œufs farcis à la diable » → « oeufs-farcis-a-la-diable »."""
    texte = texte.replace("œ", "oe").replace("Œ", "oe").replace("æ", "ae").replace("Æ", "ae")
    texte = unicodedata.normalize("NFKD", texte)
    texte = "".join(c for c in texte if not unicodedata.combining(c)).lower()
    texte = re.sub(r"[^a-z0-9]+", "-", texte)
    return texte.strip("-")


def nom_fichier(section: int, index: int, nom: str) -> str:
    return f"{section:02d}-{index:02d}_{slugifier(nom)}.pdf"


def trouver_livre(argument: str | None) -> Path:
    if argument:
        return Path(argument)
    candidats = sorted(Path("pdf").glob(f"*{NOM_LIVRE}*.pdf"))
    if not candidats:
        raise SystemExit(f"Livre introuvable dans pdf/ (nom contenant « {NOM_LIVRE} »)")
    return candidats[0]


def verifier_mapping() -> None:
    """Pages et noms de fichiers uniques: une erreur de saisie ne doit pas
    écraser une recette par une autre."""
    pages = [p for *_, p in RECETTES]
    noms = [nom_fichier(s, i, n) for s, i, n, _ in RECETTES]
    if len(set(pages)) != len(pages) or len(set(noms)) != len(noms):
        raise SystemExit("Mapping incohérent: page ou nom de fichier en double")


def main() -> int:
    livre = trouver_livre(sys.argv[1] if len(sys.argv) > 1 else None)
    sortie = Path(sys.argv[2] if len(sys.argv) > 2 else "output")
    verifier_mapping()
    lecteur = PdfReader(livre)
    nb_pages = len(lecteur.pages)
    sortie.mkdir(parents=True, exist_ok=True)
    print(f"Livre: {livre} ({nb_pages} pages)")

    total = len(RECETTES)
    extraites = 0
    douteuses: list[str] = []
    for n, (section, index, nom, page) in enumerate(RECETTES, start=1):
        fichier = sortie / nom_fichier(section, index, nom)
        if not 1 <= page <= nb_pages:
            print(f"[{n:3}/{total}] ÉCHEC p.{page}: hors du livre — {nom}")
            continue
        source = lecteur.pages[page - 1]  # pypdf: index à partir de 0
        ecrivain = PdfWriter()
        ecrivain.add_page(source)
        with open(fichier, "wb") as f:
            ecrivain.write(f)
        extraites += 1
        # Garde-fou contre un décalage du mapping: le titre doit figurer
        # dans le texte de la page (comparé en slug, sauts de ligne compris).
        trouve = slugifier(nom) in slugifier(source.extract_text() or "")
        if not trouve:
            douteuses.append(f"{fichier.name} (p.{page})")
        print(f"[{n:3}/{total}] p.{page:3} → {fichier.name}{'' if trouve else '  ⚠ titre non retrouvé'}")

    print(f"{extraites}/{total} recettes extraites dans {sortie.as_posix()}/")
    if douteuses:
        print(f"Titre non retrouvé dans la page ({len(douteuses)}), à vérifier:")
        for d in douteuses:
            print(f"  {d}")
    return 0 if extraites == total else 1


if __name__ == "__main__":
    sys.exit(main())
