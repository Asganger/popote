//! Photo d'une recette en PDF: la plus grande image embarquée de la
//! première page (fiches recettes, pages de recueil découpées, impressions
//! de sites). Lecture seule de la structure du PDF, sans rendu.
//!
//! - image JPEG (`DCTDecode`): rendue telle quelle (octets du fichier JPEG);
//! - image brute (`FlateDecode` ou sans filtre, 8 bits, gris/RVB/CMJN ou
//!   ICC): rendue en pixels RVB, à encoder par l'appelant;
//! - autres cas (JPEG 2000, palette, masques…): ignorés.
//!
//! Les images de moins de `SURFACE_MIN` pixels sont des icônes ou des logos,
//! jamais la photo (page Marmiton: icônes de 180×180).

use lopdf::{Document, Object};

/// Surface minimale (pixels) d'une photo de recette.
pub const SURFACE_MIN: i64 = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub enum ImagePdf {
    /// Fichier JPEG complet.
    Jpeg(Vec<u8>),
    /// Pixels RVB 8 bits, ligne par ligne.
    Rvb {
        largeur: u32,
        hauteur: u32,
        pixels: Vec<u8>,
    },
}

/// Plus grande image de la première page, si elle est exploitable. Un PDF
/// illisible donne `None` (la photo est un bonus, jamais une erreur
/// d'import).
pub fn plus_grande_image(pdf: &[u8]) -> Option<ImagePdf> {
    // lopdf peut paniquer sur un PDF malformé: on ne laisse pas une photo
    // faire échouer l'import.
    std::panic::catch_unwind(|| extraire(pdf)).ok().flatten()
}

fn extraire(pdf: &[u8]) -> Option<ImagePdf> {
    let doc = Document::load_mem(pdf).ok()?;
    let page = *doc.get_pages().values().next()?;
    let images = doc.get_page_images(page).ok()?;
    let image = images
        .iter()
        .filter(|i| i.width * i.height >= SURFACE_MIN)
        .max_by_key(|i| i.width * i.height)?;
    let filtres: Vec<&str> = image
        .filters
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .collect();
    match filtres.as_slice() {
        ["DCTDecode"] => Some(ImagePdf::Jpeg(image.content.to_vec())),
        [] | ["FlateDecode"] => {
            if image.bits_per_component != Some(8) {
                return None;
            }
            let composantes = composantes(&doc, image.origin_dict)?;
            let flux = doc.get_object(image.id).ok()?.as_stream().ok()?;
            let brut = flux.decompressed_content().ok()?;
            let (largeur, hauteur) = (
                u32::try_from(image.width).ok()?,
                u32::try_from(image.height).ok()?,
            );
            let pixels = en_rvb(&brut, largeur as usize * hauteur as usize, composantes)?;
            Some(ImagePdf::Rvb {
                largeur,
                hauteur,
                pixels,
            })
        }
        _ => None,
    }
}

/// Nombre de composantes de l'espace colorimétrique (1, 3 ou 4).
fn composantes(doc: &Document, dict: &lopdf::Dictionary) -> Option<usize> {
    let espace = dict.get(b"ColorSpace").ok()?;
    let espace = match espace {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        autre => autre,
    };
    match espace {
        Object::Name(nom) => match nom.as_slice() {
            b"DeviceGray" | b"CalGray" => Some(1),
            b"DeviceRGB" | b"CalRGB" => Some(3),
            b"DeviceCMYK" => Some(4),
            _ => None,
        },
        Object::Array(tableau) => match tableau.first()?.as_name().ok()? {
            b"ICCBased" => {
                let profil = match tableau.get(1)? {
                    Object::Reference(id) => doc.get_object(*id).ok()?,
                    autre => autre,
                };
                let n = profil
                    .as_stream()
                    .ok()?
                    .dict
                    .get(b"N")
                    .ok()?
                    .as_i64()
                    .ok()?;
                matches!(n, 1 | 3 | 4).then_some(n as usize)
            }
            b"CalRGB" => Some(3),
            b"CalGray" => Some(1),
            _ => None,
        },
        _ => None,
    }
}

/// Pixels gris, RVB ou CMJN (8 bits) → RVB.
fn en_rvb(brut: &[u8], nb_pixels: usize, composantes: usize) -> Option<Vec<u8>> {
    let utiles = brut.get(..nb_pixels * composantes)?;
    Some(match composantes {
        3 => utiles.to_vec(),
        1 => utiles.iter().flat_map(|&g| [g, g, g]).collect(),
        4 => utiles
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let k = 255 - u16::from(p[3]);
                let canal = |c: u8| ((255 - u16::from(c)) * k / 255) as u8;
                [canal(p[0]), canal(p[1]), canal(p[2])]
            })
            .collect(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    /// PDF d'une page avec les images données (dictionnaire, contenu).
    fn pdf(images: Vec<(lopdf::Dictionary, Vec<u8>)>) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut xobjets = lopdf::Dictionary::new();
        for (i, (dict, contenu)) in images.into_iter().enumerate() {
            let id = doc.add_object(Stream::new(dict, contenu));
            xobjets.set(format!("Im{i}"), id);
        }
        let ressources = doc.add_object(dictionary! { "XObject" => xobjets });
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Resources" => ressources,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page.into()],
                "Count" => 1,
            }),
        );
        let catalogue = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalogue);
        let mut sortie = Vec::new();
        doc.save_to(&mut sortie).unwrap();
        sortie
    }

    fn image(largeur: i64, hauteur: i64, filtre: Option<&str>, espace: &str) -> lopdf::Dictionary {
        let mut d = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => largeur,
            "Height" => hauteur,
            "BitsPerComponent" => 8,
            "ColorSpace" => espace,
        };
        if let Some(f) = filtre {
            d.set("Filter", f);
        }
        d
    }

    #[test]
    fn jpeg_le_plus_grand_tel_quel() {
        let octets = pdf(vec![
            (
                image(180, 180, Some("DCTDecode"), "DeviceRGB"),
                b"icone".to_vec(),
            ),
            (
                image(800, 600, Some("DCTDecode"), "DeviceRGB"),
                b"\xFF\xD8photo".to_vec(),
            ),
            (
                image(500, 500, Some("DCTDecode"), "DeviceRGB"),
                b"autre".to_vec(),
            ),
        ]);
        assert_eq!(
            plus_grande_image(&octets),
            Some(ImagePdf::Jpeg(b"\xFF\xD8photo".to_vec()))
        );
    }

    #[test]
    fn pixels_bruts_compresses_en_rvb() {
        let (l, h) = (500, 400);
        let gris: Vec<u8> = (0..l * h).map(|i| (i % 256) as u8).collect();
        let mut flux = Stream::new(image(l as i64, h as i64, None, "DeviceGray"), gris.clone());
        flux.compress().unwrap();
        let octets = pdf(vec![(flux.dict.clone(), flux.content.clone())]);
        let Some(ImagePdf::Rvb {
            largeur,
            hauteur,
            pixels,
        }) = plus_grande_image(&octets)
        else {
            panic!("image RVB attendue");
        };
        assert_eq!((largeur, hauteur), (500, 400));
        assert_eq!(pixels.len(), 500 * 400 * 3);
        assert_eq!(&pixels[3..6], &[gris[1]; 3]);
    }

    #[test]
    fn sans_photo() {
        // Icônes seulement, PDF illisible, filtre non pris en charge.
        let icones = pdf(vec![(
            image(180, 180, Some("DCTDecode"), "DeviceRGB"),
            b"x".to_vec(),
        )]);
        assert_eq!(plus_grande_image(&icones), None);
        assert_eq!(plus_grande_image(b"pas un pdf"), None);
        let jp2 = pdf(vec![(
            image(800, 600, Some("JPXDecode"), "DeviceRGB"),
            b"x".to_vec(),
        )]);
        assert_eq!(plus_grande_image(&jp2), None);
    }

    #[test]
    fn cmjn_converti() {
        assert_eq!(
            en_rvb(&[0, 0, 0, 0, 0, 255, 255, 0], 2, 4),
            Some(vec![255, 255, 255, 255, 0, 0])
        );
        assert_eq!(en_rvb(&[1, 2], 2, 3), None, "données trop courtes");
    }
}
