//! La capture glissée sous un dessin envoyé à un ami : petite, vérifiée, gardée dans son propre fichier.
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use sha2::{Digest, Sha256};
use std::io::Cursor;

/// La plus grande qui parte à un ami, et son poids.
const SIZE: [u32; 2] = [640, 360];
const HEAVIEST: usize = 72 << 10;

pub fn jpeg(img: &DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = vec![];
    img.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality)).ok()?;
    Some(out)
}

/// De quoi l'envoyer : à la taille d'un message, la meilleure qualité qui tienne.
pub fn small(img: &DynamicImage) -> Option<Vec<u8>> {
    let img = if img.width() > SIZE[0] || img.height() > SIZE[1] { img.resize(SIZE[0], SIZE[1], FilterType::Triangle) } else { img.clone() };
    [88, 78, 65, 50, 30].iter().find_map(|q| jpeg(&img, *q).filter(|b| b.len() <= HEAVIEST))
}

/// Une image de cette taille au plus, ou rien : elle peut venir d'une autre machine.
pub fn read(bytes: &[u8]) -> Option<DynamicImage> {
    let sized = || ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
    let (w, h) = sized().into_dimensions().ok()?;
    if bytes.len() > HEAVIEST || w == 0 || h == 0 || w > SIZE[0] || h > SIZE[1] {
        return None;
    }
    sized().decode().ok()
}

pub fn pack(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn unpack(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok().filter(|b| read(b).is_some())
}

/// Le nom de son fichier : deux fois la même photo n'en font qu'un.
pub fn name(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..16].iter().map(|b| format!("{b:02x}")).collect::<String>() + ".jpg"
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Une image qui ne se compresse pas.
    pub fn noisy(w: u32, h: u32) -> DynamicImage {
        let mut n = 1u32;
        image::RgbImage::from_fn(w, h, |_, _| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8])
        })
        .into()
    }

    #[test]
    fn a_photo_always_fits_in_a_message_and_a_wrong_one_is_refused() {
        let sent = small(&noisy(2560, 1440)).unwrap();
        assert!(sent.len() <= HEAVIEST);
        let back = read(&unpack(&pack(&sent)).unwrap()).unwrap();
        assert_eq!([back.width(), back.height()], SIZE);
        // Un écran presque carré garde sa forme.
        let tall = read(&small(&noisy(800, 720)).unwrap()).unwrap();
        assert_eq!((tall.width(), tall.height()), (400, 360));
        assert!(unpack(&pack(&jpeg(&noisy(641, 10), 50).unwrap())).is_none(), "trop large");
        assert!(unpack(&pack(&sent[..200])).is_none() && unpack("???").is_none());
        assert!(name(&sent) == name(&sent) && name(&sent).len() == 36);
    }
}
