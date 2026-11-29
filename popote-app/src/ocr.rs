//! OCR et rendu d'images via les API intégrées de Windows (WinRT):
//! `Windows.Media.Ocr` pour la reconnaissance (français si la langue est
//! installée, sinon langues du profil), `Windows.Data.Pdf` pour rendre les
//! pages de PDF, `Windows.Graphics.Imaging` pour décoder les photos (JPEG,
//! PNG, HEIC si l'extension HEIF de Windows est présente) et produire les
//! aperçus PNG et les photos JPEG extraites des PDF.
//!
//! Aucune installation n'est nécessaire. Hors Windows, les fonctions
//! retournent une erreur explicite.
//!
//! Appels bloquants (`join`): à utiliser depuis une commande Tauri `async`,
//! jamais depuis le fil de l'interface.

use std::path::Path;

use popote_core::import::mise_en_page::PageOcr;

use crate::commands::Resultat;

/// Largeur des aperçus affichés dans la fenêtre d'import.
pub const LARGEUR_APERCU: u32 = 900;

#[cfg(windows)]
pub use windows_ocr::{
    apercu_image, apercu_page_pdf, jpeg_depuis_rvb, nb_pages_pdf, ocr_image, ocr_page_pdf,
};

#[cfg(not(windows))]
mod indisponible {
    use super::*;
    use popote_core::PopotError;

    fn erreur<T>() -> Resultat<T> {
        Err(PopotError::Validation(
            "la lecture d'images (OCR) n'est disponible que sous Windows".to_owned(),
        ))
    }
    pub fn nb_pages_pdf(_: &Path) -> Resultat<u32> {
        erreur()
    }
    pub fn ocr_page_pdf(_: &Path, _: u32) -> Resultat<PageOcr> {
        erreur()
    }
    pub fn apercu_page_pdf(_: &Path, _: u32) -> Resultat<Vec<u8>> {
        erreur()
    }
    pub fn ocr_image(_: &Path) -> Resultat<PageOcr> {
        erreur()
    }
    pub fn apercu_image(_: &Path) -> Resultat<Vec<u8>> {
        erreur()
    }
    pub fn jpeg_depuis_rvb(_: u32, _: u32, _: &[u8], _: u32) -> Resultat<Vec<u8>> {
        erreur()
    }
}
#[cfg(not(windows))]
pub use indisponible::*;

#[cfg(windows)]
mod windows_ocr {
    use super::*;

    use popote_core::import::mise_en_page::LigneOcr;
    use popote_core::PopotError;
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{
        DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    fn erreur(contexte: &str, e: windows::core::Error) -> PopotError {
        PopotError::Validation(format!("{contexte}: {}", e.message()))
    }

    /// Initialise WinRT sur le fil courant (sans effet s'il l'est déjà).
    fn initialiser() {
        // SAFETY: RoInitialize n'a pas de précondition; un échec (fil déjà
        // initialisé dans un autre mode) laisse l'appartement existant utilisable.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    fn moteur() -> Resultat<OcrEngine> {
        let francais = Language::CreateLanguage(&HSTRING::from("fr"))
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l));
        francais
            .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
            .map_err(|e| erreur("aucune langue OCR disponible dans Windows", e))
    }

    fn fichier(chemin: &Path) -> Resultat<StorageFile> {
        let chemin = HSTRING::from(chemin.as_os_str());
        StorageFile::GetFileFromPathAsync(&chemin)
            .and_then(|op| op.join())
            .map_err(|e| erreur("fichier inaccessible", e))
    }

    fn document(chemin: &Path) -> Resultat<PdfDocument> {
        let f = fichier(chemin)?;
        PdfDocument::LoadFromFileAsync(&f)
            .and_then(|op| op.join())
            .map_err(|e| erreur("PDF illisible", e))
    }

    fn page(chemin: &Path, numero: u32) -> Resultat<PdfPage> {
        let doc = document(chemin)?;
        let n = doc.PageCount().map_err(|e| erreur("PDF illisible", e))?;
        if numero == 0 || numero > n {
            return Err(PopotError::Validation(format!(
                "page {numero} hors du document ({n} pages)"
            )));
        }
        doc.GetPage(numero - 1)
            .map_err(|e| erreur("page illisible", e))
    }

    /// Rend une page en PNG à la largeur demandée.
    fn rendre_page(
        page: &PdfPage,
        largeur: u32,
    ) -> windows::core::Result<InMemoryRandomAccessStream> {
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth(largeur)?;
        let flux = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&flux, &options)?
            .join()?;
        Ok(flux)
    }

    fn octets(flux: &IRandomAccessStream) -> windows::core::Result<Vec<u8>> {
        flux.Seek(0)?;
        let taille = u32::try_from(flux.Size()?).unwrap_or(u32::MAX);
        let lecteur = DataReader::CreateDataReader(&flux.GetInputStreamAt(0)?)?;
        lecteur.LoadAsync(taille)?.join()?;
        let mut tampon = vec![0u8; taille as usize];
        lecteur.ReadBytes(&mut tampon)?;
        Ok(tampon)
    }

    fn reconnaitre(image: &SoftwareBitmap) -> Resultat<PageOcr> {
        let moteur = moteur()?;
        let resultat = moteur
            .RecognizeAsync(image)
            .and_then(|op| op.join())
            .map_err(|e| erreur("échec de l'OCR", e))?;
        let mut lignes = Vec::new();
        let ocr = resultat.Lines().map_err(|e| erreur("échec de l'OCR", e))?;
        for ligne in &ocr {
            let (Ok(texte), Ok(mots)) = (ligne.Text(), ligne.Words()) else {
                continue;
            };
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for mot in &mots {
                if let Ok(r) = mot.BoundingRect() {
                    x0 = x0.min(r.X);
                    y0 = y0.min(r.Y);
                    x1 = x1.max(r.X + r.Width);
                    y1 = y1.max(r.Y + r.Height);
                }
            }
            if x0 <= x1 {
                lignes.push(LigneOcr::new(&texte.to_string(), x0, y0, x1 - x0, y1 - y0));
            }
        }
        Ok(PageOcr {
            largeur: image.PixelWidth().unwrap_or(0) as f32,
            hauteur: image.PixelHeight().unwrap_or(0) as f32,
            lignes,
        })
    }

    /// Décode une image (orientation EXIF respectée), réduite si besoin pour
    /// ne pas dépasser `cote_max` pixels.
    fn decoder(flux: &IRandomAccessStream, cote_max: u32) -> windows::core::Result<SoftwareBitmap> {
        let decodeur = BitmapDecoder::CreateAsync(flux)?.join()?;
        let (l, h) = (
            decodeur.OrientedPixelWidth()?,
            decodeur.OrientedPixelHeight()?,
        );
        let transformation = BitmapTransform::new()?;
        let plus_grand = l.max(h);
        if plus_grand > cote_max {
            let echelle = cote_max as f32 / plus_grand as f32;
            transformation.SetScaledWidth(((decodeur.PixelWidth()? as f32) * echelle) as u32)?;
            transformation.SetScaledHeight(((decodeur.PixelHeight()? as f32) * echelle) as u32)?;
            transformation.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        }
        decodeur
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transformation,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .join()
    }

    fn png(image: &SoftwareBitmap) -> windows::core::Result<Vec<u8>> {
        let flux = InMemoryRandomAccessStream::new()?;
        let encodeur = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId()?, &flux)?.join()?;
        encodeur.SetSoftwareBitmap(image)?;
        encodeur.FlushAsync()?.join()?;
        octets(&flux.cast()?)
    }

    use windows::core::Interface;

    fn flux_fichier(chemin: &Path) -> Resultat<IRandomAccessStream> {
        let f = fichier(chemin)?;
        f.OpenReadAsync()
            .and_then(|op| op.join())
            .and_then(|flux| flux.cast())
            .map_err(|e| erreur("image illisible", e))
    }

    pub fn nb_pages_pdf(chemin: &Path) -> Resultat<u32> {
        initialiser();
        document(chemin)?
            .PageCount()
            .map_err(|e| erreur("PDF illisible", e))
    }

    /// OCR d'une page (numérotée à partir de 1). La largeur de rendu suit la
    /// taille de la page (≈ 2 pixels par point), bornée pour rester rapide.
    pub fn ocr_page_pdf(chemin: &Path, numero: u32) -> Resultat<PageOcr> {
        initialiser();
        let page = page(chemin, numero)?;
        let largeur_pt = page.Size().map(|s| s.Width).unwrap_or(800.0);
        let largeur = ((largeur_pt * 2.0) as u32).clamp(1600, 3200);
        let image = rendre_page(&page, largeur)
            .and_then(|flux| decoder(&flux.cast()?, u32::MAX))
            .map_err(|e| erreur("rendu de la page impossible", e))?;
        reconnaitre(&image)
    }

    pub fn apercu_page_pdf(chemin: &Path, numero: u32) -> Resultat<Vec<u8>> {
        initialiser();
        let page = page(chemin, numero)?;
        rendre_page(&page, LARGEUR_APERCU)
            .and_then(|flux| octets(&flux.cast()?))
            .map_err(|e| erreur("rendu de la page impossible", e))
    }

    pub fn ocr_image(chemin: &Path) -> Resultat<PageOcr> {
        initialiser();
        let flux = flux_fichier(chemin)?;
        let cote_max = OcrEngine::MaxImageDimension().unwrap_or(4000);
        let image = decoder(&flux, cote_max).map_err(|e| erreur(MESSAGE_IMAGE, e))?;
        reconnaitre(&image)
    }

    pub fn apercu_image(chemin: &Path) -> Resultat<Vec<u8>> {
        initialiser();
        let flux = flux_fichier(chemin)?;
        decoder(&flux, LARGEUR_APERCU)
            .and_then(|image| png(&image))
            .map_err(|e| erreur(MESSAGE_IMAGE, e))
    }

    /// Encode des pixels RVB 8 bits en JPEG (encodeur de Windows), réduits
    /// pour que le plus grand côté ne dépasse pas `cote_max`.
    pub fn jpeg_depuis_rvb(
        largeur: u32,
        hauteur: u32,
        rvb: &[u8],
        cote_max: u32,
    ) -> Resultat<Vec<u8>> {
        initialiser();
        let encoder = || -> windows::core::Result<Vec<u8>> {
            let bgra: Vec<u8> = rvb
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], 255])
                .collect();
            let ecrivain = DataWriter::new()?;
            ecrivain.WriteBytes(&bgra)?;
            let tampon = ecrivain.DetachBuffer()?;
            let image = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
                &tampon,
                BitmapPixelFormat::Bgra8,
                largeur as i32,
                hauteur as i32,
                BitmapAlphaMode::Ignore,
            )?;
            let flux = InMemoryRandomAccessStream::new()?;
            let encodeur =
                BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &flux)?.join()?;
            encodeur.SetSoftwareBitmap(&image)?;
            let plus_grand = largeur.max(hauteur);
            if plus_grand > cote_max {
                let echelle = cote_max as f32 / plus_grand as f32;
                let transformation = encodeur.BitmapTransform()?;
                transformation.SetScaledWidth(((largeur as f32) * echelle).round() as u32)?;
                transformation.SetScaledHeight(((hauteur as f32) * echelle).round() as u32)?;
                transformation.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
            }
            encodeur.FlushAsync()?.join()?;
            octets(&flux.cast()?)
        };
        if rvb.len() < largeur as usize * hauteur as usize * 3 {
            return Err(PopotError::Validation("pixels incomplets".to_owned()));
        }
        encoder().map_err(|e| erreur("encodage JPEG impossible", e))
    }

    const MESSAGE_IMAGE: &str =
        "format d'image non pris en charge (pour les photos HEIC, installez « Extensions d'images HEIF » depuis le Microsoft Store)";
}
