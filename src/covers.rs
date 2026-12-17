//! Images en ligne (jaquettes de GameTDB, aperçus de GameBanana) : cache, sinon téléchargement.
use crate::library::{Game, write_atomic};
use eframe::egui::{Color32, ColorImage};
use image::{DynamicImage, imageops::FilterType};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 12 << 20;

pub struct Art {
    pub cover: ColorImage,
    /// Version floutée, étirée en fond d'écran.
    pub blur: ColorImage,
    pub accent: Color32,
}

/// GameTDB range les jaquettes par langue ; la lettre de région du code dit lesquelles essayer.
pub fn urls(game: &Game) -> Vec<String> {
    if game.engine.is_steam() {
        return vec![game.cover.clone()];
    }
    let kind = if game.engine.id == "ctrnative" { "3ds/coverHQ" } else { "wii/coverfullHQ" };
    addresses(game, kind, if game.engine.id == "ctrnative" { "jpg" } else { "png" })
}

/// Le disque GameCube d'origine, photographié ; GameTDB n'a pas les cartouches 3DS.
pub fn disc_urls(game: &Game) -> Vec<String> {
    if game.engine.id != "dolnative" { vec![] } else { addresses(game, "wii/disc", "png") }
}

fn addresses(game: &Game, kind: &str, ext: &str) -> Vec<String> {
    let Some(region) = game.cover.chars().nth(3).filter(|_| game.cover.chars().all(|c| c.is_ascii_alphanumeric())) else { return vec![] };
    let langs: &[&str] = match region {
        'E' => &["US", "EN"],
        'J' => &["JA"],
        'K' => &["KO"],
        _ => &["FR", "EN", "US"],
    };
    langs.iter().map(|l| format!("https://art.gametdb.com/{kind}/{l}/{}.{ext}", game.cover)).collect()
}

/// Le réseau n'a pas répondu : à redemander plus tard.
pub struct Offline;

/// Où l'image de cette adresse est gardée.
pub fn kept(cache: &Path, url: &str) -> PathBuf {
    cache.join(Sha256::digest(url).iter().take(16).map(|b| format!("{b:02x}")).collect::<String>())
}

/// La première de ces adresses qui existe ; `None` : il n'y a pas d'image.
pub async fn load(http: reqwest::Client, urls: Vec<String>, cache: PathBuf, online: bool) -> Result<Option<Art>, Offline> {
    let Some(first) = urls.first() else { return Ok(None) };
    // Steam garde ses jaquettes sur le disque.
    if !first.starts_with("https://") {
        return Ok(decode(fs::read(first).unwrap_or_default(), false).await);
    }
    let file = kept(&cache, first);
    // Scan du boîtier déplié, net : dos, tranche et face. On n'en montre que la face.
    let unfolded = first.contains("/coverfullHQ/");
    if let Ok(bytes) = fs::read(&file) {
        return Ok(decode(bytes, unfolded).await);
    }
    if !online {
        return Ok(None);
    }
    for url in urls {
        let mut resp = http.get(url).send().await.map_err(|_| Offline)?;
        match resp.status().as_u16() {
            200 => {
                let mut bytes = vec![];
                while let Some(chunk) = resp.chunk().await.map_err(|_| Offline)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > MAX_BYTES {
                        return Ok(None);
                    }
                }
                save(&cache, &file, &bytes);
                return Ok(decode(bytes, unfolded).await);
            }
            404 => {}
            _ => return Err(Offline), // une panne ne marque rien
        }
    }
    // Absente partout : un fichier vide évite de redemander à chaque démarrage.
    save(&cache, &file, &[]);
    Ok(None)
}

fn save(cache: &Path, file: &Path, bytes: &[u8]) {
    // Cache seulement : en cas d'échec, l'image sera redemandée.
    let _ = fs::create_dir_all(cache).and_then(|()| write_atomic(file, bytes));
}

async fn decode(bytes: Vec<u8>, unfolded: bool) -> Option<Art> {
    let work = move || {
        let img = image::load_from_memory(&bytes).ok()?;
        let face = (img.height() as f32 * 0.712) as u32;
        prepare(&if unfolded && face < img.width() { img.crop_imm(img.width() - face, 0, face, img.height()) } else { img })
    };
    tokio::task::spawn_blocking(work).await.ok()?
}

fn prepare(img: &DynamicImage) -> Option<Art> {
    let pixels = |i: &DynamicImage| ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i.to_rgba8());
    let wide = img.resize_to_fill(96, 54, FilterType::Triangle).blur(5.0);
    // Les jaquettes font 680 points de haut : gardées entières pour un écran 4K. Jamais agrandie : des centaines de vignettes de Mii rempliraient la mémoire.
    let small = (img.width().max(img.height()) > 700).then(|| img.resize(700, 700, FilterType::Triangle));
    Some(Art { cover: pixels(small.as_ref().unwrap_or(img)), accent: accent(&wide), blur: pixels(&wide) })
}

/// Moyenne pondérée par la saturation : la couleur vive l'emporte sur les gris.
fn accent(img: &DynamicImage) -> Color32 {
    let (mut sum, mut total) = ([0f32; 3], 0.001);
    for p in img.to_rgb8().pixels() {
        let (hi, lo) = (*p.0.iter().max().unwrap() as f32, *p.0.iter().min().unwrap() as f32);
        let w = (hi - lo) / 255.0 + 0.01;
        (0..3).for_each(|i| sum[i] += p.0[i] as f32 * w);
        total += w;
    }
    Color32::from_rgb((sum[0] / total) as u8, (sum[1] / total) as u8, (sum[2] / total) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_addresses() {
        let game = |engine: usize, cover: &str| Game {
            engine: &crate::engines::ENGINES[engine],
            cover: cover.into(),
            key: String::new(),
            title: String::new(),
            rom: PathBuf::new(),
            inner: String::new(),
            code: String::new(),
            english: String::new(),
            encrypted: false,
        };
        assert_eq!(urls(&game(0, "AREP"))[0], "https://art.gametdb.com/3ds/coverHQ/FR/AREP.jpg");
        assert_eq!(urls(&game(1, "GALE01"))[0], "https://art.gametdb.com/wii/coverfullHQ/US/GALE01.png");
        assert_eq!(disc_urls(&game(1, "GM4P01"))[1], "https://art.gametdb.com/wii/disc/EN/GM4P01.png");
        assert!(disc_urls(&game(0, "AREP")).is_empty());
        assert!(urls(&game(1, "")).is_empty() && urls(&game(1, "../../x")).is_empty());
    }

    #[test]
    fn accent_prefers_vivid() {
        let mut img = image::RgbImage::from_pixel(10, 10, image::Rgb([128, 128, 128]));
        (0..10).for_each(|x| img.put_pixel(x, 0, image::Rgb([250, 10, 10])));
        let c = accent(&img.into());
        assert!(c.r() > c.g() + 40);
    }
}
