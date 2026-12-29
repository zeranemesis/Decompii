//! Images en ligne (jaquettes de GameTDB, aperçus de GameBanana) : cache, sinon téléchargement.
use crate::library::{Game, write_atomic};
use eframe::egui::{Color32, ColorImage};
use image::{DynamicImage, Rgba, RgbaImage, imageops::{self, FilterType}};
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
    /// La couleur la plus franche du visuel : celle des côtés d'une boîte en carton.
    pub frank: Color32,
}

/// GameTDB range les jaquettes par langue ; la lettre de région du code dit lesquelles essayer.
pub fn urls(game: &Game) -> Vec<String> {
    if game.engine.is_steam() {
        // Un petit jeu n'a pas toujours de jaquette haute : alors le bandeau de sa page.
        let banner = game.cover.strip_suffix("library_600x900.jpg").filter(|u| u.starts_with("https://")).map(|u| format!("{u}header.jpg"));
        return [Some(game.cover.clone()), banner].into_iter().flatten().collect();
    }
    if game.engine.is_program() {
        let title = game.cover.contains("/~");
        return libretro(game, if title { "Titles" } else { "Boxarts" }, &game.cover.replacen("/~", "/", 1)).into_iter().collect();
    }
    if game.engine.id != "ctrnative" {
        let mut all = addresses(game, "wii/coverfullHQ", "png");
        // Pas numérisée en entier : la face seule. Puis le même jeu ailleurs, dont une version modifiée garde les quatre lettres.
        all.extend(addresses(game, "wii/cover", "png"));
        if let Some(id) = game.cover.get(..3).filter(|_| game.cover.len() == 6 && game.cover.is_ascii()) {
            let maker = if game.cover.ends_with("01") { "01" } else { &game.cover[4..] };
            let others = [('P', "EN"), ('E', "US"), ('J', "JA")].iter().flat_map(|(r, l)| [maker, "01"].map(|m| format!("https://art.gametdb.com/wii/coverfullHQ/{l}/{id}{r}{m}.png")));
            others.for_each(|u| if !all.contains(&u) { all.push(u) });
        }
        return all;
    }
    // Pas toutes numérisées en grand : alors la moyenne, puis la grande d'un autre pays d'Europe.
    let mut all = addresses(game, "3ds/coverHQ", "jpg");
    all.extend(addresses(game, "3ds/coverM", "jpg"));
    if all.len() == 6 {
        all.extend(["DE", "ES", "IT", "NL", "PT", "AU"].map(|l| format!("https://art.gametdb.com/3ds/coverHQ/{l}/{}.jpg", game.cover)));
    }
    all
}

/// Toutes les jaquettes où ce jeu pourrait en avoir une autre : chaque pays, chaque sorte d'image.
pub fn choices(game: &Game) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    if game.engine.is_steam() {
        if let Some(base) = game.key.strip_prefix("steam:").filter(|id| id.chars().all(|c| c.is_ascii_digit())) {
            all.extend(["library_600x900_2x.jpg", "header.jpg", "library_hero.jpg", "capsule_616x353.jpg"].map(|f| format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{base}/{f}")));
        }
    } else if game.engine.is_program() {
        let title = game.cover.replacen("/~", "/", 1);
        all.extend(["Boxarts", "Titles", "Snaps"].iter().filter_map(|kind| libretro(game, kind, &title)));
        // Le même jeu, tel qu'il est sorti ailleurs.
        let name = title.split(" (").next().unwrap_or_default();
        all.extend(["USA", "Europe", "Japan", "USA, Europe", "World"].iter().filter_map(|land| libretro(game, "Boxarts", &format!("{name} ({land})"))));
    } else if let Some(id) = game.cover.get(..3).filter(|_| game.cover.len() >= 4 && game.cover.chars().all(|c| c.is_ascii_alphanumeric())) {
        let end = &game.cover[4..];
        let kinds: &[(&str, &str)] = if game.engine.id == "ctrnative" { &[("3ds/coverHQ", "jpg")] } else { &[("wii/cover", "png"), ("wii/coverfullHQ", "png")] };
        let lands = [('P', "FR"), ('P', "EN"), ('P', "DE"), ('P', "ES"), ('P', "IT"), ('P', "NL"), ('E', "US"), ('J', "JA"), ('K', "KO")];
        all.extend(kinds.iter().flat_map(|(kind, ext)| lands.map(|(r, l)| format!("https://art.gametdb.com/{kind}/{l}/{id}{r}{end}.{ext}"))));
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|u| seen.insert(u.clone()));
    all
}

/// Le logo du jeu, tel qu'il est imprimé sur les côtés de sa boîte en carton. Le même dans presque tous les pays.
pub fn logo_urls(game: &Game) -> Vec<String> {
    let title = game.cover.split(" (").next().unwrap_or_default();
    if title.is_empty() || title.contains("/~") {
        return vec![];
    }
    let others = ["USA, Europe", "USA", "Europe"].map(|land| format!("{title} ({land})"));
    let mut all: Vec<String> = std::iter::once(&game.cover).chain(&others).filter_map(|cover| libretro(game, "Logos", cover)).collect();
    all.dedup();
    all
}

/// « Console/Nom de la boîte », chez libretro ; GameTDB n'a pas ces consoles.
fn libretro(game: &Game, kind: &str, cover: &str) -> Option<String> {
    let (console, name) = if game.engine.is_n64() { ("Nintendo_-_Nintendo_64", cover) } else { cover.split_once('/')? };
    // Chez un ami, la console vient de lui : elle ne doit pas mener ailleurs que dans cette banque.
    if !console.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)) {
        return None;
    }
    let mut url = reqwest::Url::parse(&format!("https://raw.githubusercontent.com/libretro-thumbnails/{console}/master/Named_{kind}/")).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().push(&format!("{name}.png"));
    (!name.is_empty()).then(|| url.into())
}

/// Une jaquette de cette banque, par sa console et son nom exact.
pub fn boxart(console: &str, name: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(&format!("https://raw.githubusercontent.com/libretro-thumbnails/{console}/master/Named_Boxarts/")).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().push(&format!("{name}.png"));
    Some(url.into())
}

/// Cette image telle quelle, en entier : ni réduite, ni recadrée.
pub async fn original(http: reqwest::Client, url: String, cache: PathBuf, online: bool, queue: std::sync::Arc<tokio::sync::Semaphore>) -> Option<DynamicImage> {
    load(http, vec![url.clone()], cache.clone(), online, Some(queue)).await.ok()??;
    image::load_from_memory(&fs::read(kept(&cache, &url)).ok()?).ok()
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

/// Chez libretro, une image commune à plusieurs pays n'y est qu'une fois : ailleurs, un fichier ne contient que son nom.
fn elsewhere(url: &str, bytes: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(bytes).ok().filter(|n| n.len() < 300 && n.ends_with(".png") && !n.contains('/'))?;
    let mut url = reqwest::Url::parse(url).ok()?;
    url.path_segments_mut().ok()?.pop().push(name);
    Some(url.into())
}

/// Le réseau n'a pas répondu : à redemander plus tard.
pub struct Offline;

/// Où l'image de cette adresse est gardée.
pub fn kept(cache: &Path, url: &str) -> PathBuf {
    cache.join(Sha256::digest(url).iter().take(16).map(|b| format!("{b:02x}")).collect::<String>())
}

/// La première de ces adresses qui existe ; `None` : il n'y a pas d'image.
/// `queue` : la file des téléchargements ; seul le réseau l'attend, une image déjà sur le disque arrive tout de suite.
/// Sans file, la demande passe devant (l'aperçu du Mii qu'on est en train de retoucher).
pub async fn load(http: reqwest::Client, urls: Vec<String>, cache: PathBuf, online: bool, queue: Option<std::sync::Arc<tokio::sync::Semaphore>>) -> Result<Option<Art>, Offline> {
    let Some(first) = &urls.first().cloned() else { return Ok(None) };
    // Steam garde ses jaquettes sur le disque.
    if !first.starts_with("https://") {
        return Ok(decode(fs::read(first).unwrap_or_default(), "").await);
    }
    let file = kept(&cache, first);
    // Un renvoi gardé par une version qui ne savait pas le suivre ne compte pas.
    if let Some(bytes) = fs::read(&file).ok().filter(|b| !b.is_empty() && elsewhere(first, b).is_none()) {
        return Ok(decode(bytes, first).await);
    }
    // Absente de toutes ces adresses-là : une liste plus longue sera essayée.
    let absent = kept(&cache, &urls.join(" "));
    if !online || absent.exists() {
        return Ok(None);
    }
    let _turn = match queue {
        Some(q) => Some(q.acquire_owned().await.map_err(|_| Offline)?),
        None => None,
    };
    let mut urls: std::collections::VecDeque<String> = urls.into();
    let mut hops = 0;
    while let Some(url) = urls.pop_front() {
        let mut resp = http.get(&url).send().await.map_err(|_| Offline)?;
        match resp.status().as_u16() {
            200 => {
                let mut bytes = vec![];
                while let Some(chunk) = resp.chunk().await.map_err(|_| Offline)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > MAX_BYTES {
                        return Ok(None);
                    }
                }
                if hops < 4 && let Some(other) = elsewhere(&url, &bytes) {
                    hops += 1;
                    urls.push_front(other);
                    continue;
                }
                save(&cache, &file, &bytes);
                return Ok(decode(bytes, first).await);
            }
            404 => {}
            _ => return Err(Offline), // une panne ne marque rien
        }
    }
    // Absente partout : un fichier vide évite de redemander à chaque démarrage.
    save(&cache, &absent, &[]);
    Ok(None)
}

pub fn save(cache: &Path, file: &Path, bytes: &[u8]) {
    // Cache seulement : en cas d'échec, l'image sera redemandée.
    let _ = fs::create_dir_all(cache).and_then(|()| write_atomic(file, bytes));
}

/// Scan d'un boîtier déplié, net : dos, tranche et face. On n'en montre que la face.
pub fn unfolded(url: &str) -> bool {
    url.contains("/coverfullHQ/")
}

pub fn face(img: DynamicImage) -> DynamicImage {
    let face = (img.height() as f32 * 0.712) as u32;
    if face < img.width() { img.crop_imm(img.width() - face, 0, face, img.height()) } else { img }
}

async fn decode(bytes: Vec<u8>, url: &str) -> Option<Art> {
    let (unfolded, logo, title, sega) = (unfolded(url), url.contains("/Named_Logos/"), url.contains("/Named_Titles/"), url.contains("/Sega_"));
    let work = move || {
        let img = image::load_from_memory(&bytes).ok()?;
        if logo {
            return prepare(&trim(&img)?);
        }
        let img = if unfolded { face(img) } else { img };
        if title {
            return prepare(&poster(&img, if sega { 0.71 } else { 1.0 }));
        }
        prepare(&if generic(&img) { from_eshop(&img) } else { img })
    };
    tokio::task::spawn_blocking(work).await.ok()?
}

/// Aucune jaquette en ligne : l'image rangée à côté du jeu, sinon celle que le jeu porte en lui.
pub fn stand_in(game: &Game) -> Option<Art> {
    if let Some((file, whole)) = crate::library::local_art(&game.rom)
        && let Ok(img) = image::load_from_memory(&fs::read(file).ok()?)
    {
        return prepare(&if whole { img } else { poster(&img, game.engine.box_ratio) });
    }
    if game.engine.is_program() || game.engine.is_steam() {
        return None;
    }
    let icon = crate::library::icon(game).0?;
    if game.engine.id == "ctrnative" { prepare(&dress(&icon, None).into()) } else { prepare(&poster(&icon.into(), game.engine.box_ratio)) }
}

/// Une face de boîte faite d'une capture : posée sur elle-même, floue et assombrie.
fn poster(shot: &DynamicImage, ratio: f32) -> DynamicImage {
    let (h, w) = (680u32, (680.0 * ratio) as u32);
    let back = shot.resize_to_fill(w / 8, h / 8, FilterType::Triangle).blur(2.5).brighten(-28).resize_exact(w, h, FilterType::Triangle);
    let (mut out, mut front) = (back.to_rgba8(), shot.resize((w as f32 * 0.88) as u32, (h as f32 * 0.8) as u32, FilterType::CatmullRom).to_rgba8());
    round(&mut front, 14.0);
    let at = |all: u32, own: u32| (all - own) as i64 / 2;
    imageops::overlay(&mut out, &front, at(w, front.width()), at(h, front.height()));
    out.into()
}

/// Un logo sans le vide qui l'entoure ; `None` : rien n'y est dessiné.
fn trim(img: &DynamicImage) -> Option<DynamicImage> {
    let seen = img.to_rgba8();
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in seen.enumerate_pixels().filter(|(_, _, p)| p[3] > 24) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    (x1 > x0).then(|| img.crop_imm(x0, y0, x1 - x0, y1 - y0))
}

/// Le plus grand côté d'une jaquette, en pixels : suit la hauteur de l'écran (voir `App::ui`).
pub static SIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(700);

pub fn prepare(img: &DynamicImage) -> Option<Art> {
    let pixels = |i: &DynamicImage| ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i.to_rgba8());
    let wide = img.resize_to_fill(96, 54, FilterType::Triangle).blur(5.0);
    // Pas plus grande que l'écran n'en montre : à 1080 lignes, la moitié de la mémoire. Jamais agrandie : des centaines de vignettes de Mii rempliraient la mémoire.
    let side = SIDE.load(std::sync::atomic::Ordering::Relaxed);
    let small = (img.width().max(img.height()) > side).then(|| img.resize(side, side, FilterType::Triangle));
    Some(Art { cover: pixels(small.as_ref().unwrap_or(img)), accent: accent(&wide), frank: frank(img), blur: pixels(&wide) })
}

/// La boîte que GameTDB donne aux jeux de l'eShop sans vraie jaquette : fond crème, grand sac orange, et la bannière
/// du jeu toute petite au milieu.
fn generic(img: &DynamicImage) -> bool {
    let small = img.resize_exact(48, 42, FilterType::Triangle).to_rgb8();
    let share = |xs: std::ops::Range<u32>, ys: std::ops::Range<u32>, f: &dyn Fn([u8; 3]) -> bool| {
        let all = (xs.len() * ys.len()) as f32;
        ys.flat_map(|y| xs.clone().map(move |x| (x, y))).filter(|&(x, y)| f(small.get_pixel(x, y).0)).count() as f32 / all
    };
    let orange = |[r, g, b]: [u8; 3]| r > 215 && (110..200).contains(&g) && b < 100;
    let cream = |[r, g, b]: [u8; 3]| r > 225 && g > 215 && b > 190;
    share(32..41, 27..35, &orange) > 0.5 && share(2..10, 22..28, &cream) > 0.8
}

/// La bannière de la boîte eShop, en grand sur une vraie face ; la tranche « NINTENDO 3DS » reste.
fn from_eshop(img: &DynamicImage) -> DynamicImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let cut = |x0: f32, y0: f32, x1: f32, y1: f32| img.crop_imm((w * x0) as u32 + 1, (h * y0) as u32 + 1, (w * (x1 - x0)) as u32 - 2, (h * (y1 - y0)) as u32 - 2);
    let spine = cut(0.896, 0.0, 1.0, 1.0).to_rgba8();
    dress(&cut(0.1836, 0.2485, 0.7096, 0.4706).to_rgba8(), Some(&spine)).into()
}

/// Une face de boîte 3DS autour d'une image du jeu : elle-même floutée en fond, puis posée en grand, et la tranche à droite.
pub fn dress(art: &RgbaImage, spine: Option<&RgbaImage>) -> RgbaImage {
    const W: u32 = 688;
    const H: u32 = 680;
    let mut out = RgbaImage::from_pixel(W + 80, H, Rgba([255, 255, 255, 255]));
    let back = imageops::resize(&imageops::blur(&imageops::resize(art, W / 8, H / 8, FilterType::Triangle), 2.5), W, H, FilterType::Triangle);
    imageops::overlay(&mut out, &back, 0, 0);
    let width = 620;
    let height = (width as f32 * art.height() as f32 / art.width().max(1) as f32).min(H as f32 * 0.8) as u32;
    let mut front = imageops::resize(art, width, height, FilterType::Lanczos3);
    round(&mut front, 22.0);
    let (x, y) = ((W - width) as i64 / 2, (H as f32 * 0.44) as i64 - height as i64 / 2);
    let mut shadow = RgbaImage::from_fn(width + 80, height + 80, |px, py| {
        let inside = front.get_pixel_checked(px.wrapping_sub(40), py.wrapping_sub(40)).is_some_and(|p| p[3] > 0);
        Rgba([0, 0, 0, if inside { 120 } else { 0 }])
    });
    shadow = imageops::blur(&shadow, 14.0);
    imageops::overlay(&mut out, &shadow, x - 40, y - 40 + 10);
    imageops::overlay(&mut out, &front, x, y);
    match spine {
        Some(s) => imageops::overlay(&mut out, &imageops::resize(s, 80, H, FilterType::Triangle), W as i64, 0),
        None => (0..H).for_each(|py| out.put_pixel(W, py, Rgba([214, 214, 214, 255]))),
    }
    out
}

/// Arrondit les coins d'une image, bords adoucis.
fn round(img: &mut RgbaImage, radius: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (dx, dy) = ((radius - cx).max(cx - (w - radius)).max(0.0), (radius - cy).max(cy - (h - radius)).max(0.0));
        let cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
        p[3] = (p[3] as f32 * cover) as u8;
    }
}

/// Photographie les bannières 3D, dans le contexte graphique de la fenêtre : pour les jeux que GameTDB n'a pas.
#[cfg(not(target_os = "android"))]
pub struct Camera {
    stage: crate::stage::Stage,
    gl: eframe::glow::Context,
    film: eframe::glow::Framebuffer,
}

#[cfg(not(target_os = "android"))]
impl Camera {
    const SIZE: [i32; 2] = [1000, 600];

    /// `context` : un accès neuf au contexte de la fenêtre, à chaque appel.
    pub fn new(context: impl Fn() -> eframe::glow::Context) -> Option<Camera> {
        use eframe::glow::{self, HasContext};
        let (stage, gl) = (crate::stage::Stage::new(context()), context());
        // SAFETY: le contexte de la fenêtre est actif dans ce fil, celui d'eframe.
        unsafe {
            let film = gl.create_framebuffer().ok()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(film));
            for (format, at) in [(glow::RGBA8, glow::COLOR_ATTACHMENT0), (glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)] {
                let store = gl.create_renderbuffer().ok()?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(store));
                gl.renderbuffer_storage(glow::RENDERBUFFER, format, Self::SIZE[0], Self::SIZE[1]);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, at, glow::RENDERBUFFER, Some(store));
            }
            let ready = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            ready.then_some(Camera { stage, gl, film })
        }
    }

    /// La bannière à l'instant où elle montre le plus de choses ; à appeler pendant que la fenêtre se dessine.
    pub fn shoot(&mut self, banner: crate::banner::Banner) -> RgbaImage {
        use eframe::glow::{self, HasContext};
        let [w, h] = Self::SIZE;
        self.stage.show(Some(banner));
        // SAFETY: même fil, même contexte ; egui remet tout son état avant de dessiner.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.film)) };
        let grab = |time: f32, fade: f32| {
            self.stage.draw([w, h], time, fade, None);
            let mut px = vec![0u8; (w * h * 4) as usize];
            unsafe { self.gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px))) };
            px
        };
        let empty = grab(0.0, 0.0);
        let ink = |px: &Vec<u8>| px.iter().zip(&empty).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
        let best = [1.5, 3.0, 4.5, 6.0].map(|t| grab(t, 1.0)).into_iter().max_by_key(ink).unwrap_or_default();
        self.stage.show(None);
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
        let (mut img, mut back) = (RgbaImage::from_raw(w as u32, h as u32, best).unwrap_or_default(), RgbaImage::from_raw(w as u32, h as u32, empty).unwrap_or_default());
        imageops::flip_vertical_in_place(&mut img);
        imageops::flip_vertical_in_place(&mut back);
        framed(img, &back)
    }
}

/// La bannière du jeu choisi, animée en direct dans le bandeau de l'accueil : dessinée dans une image à part, qu'egui pose.
#[cfg(not(target_os = "android"))]
pub struct Live {
    stage: crate::stage::Stage,
    gl: eframe::glow::Context,
    film: eframe::glow::Framebuffer,
    pub tex: eframe::glow::Texture,
    /// L'image vue par egui, une fois enregistrée (il faut pour cela le `Frame` d'eframe).
    pub id: Option<eframe::egui::TextureId>,
    /// Le jeu montré, et depuis quand.
    pub key: Option<String>,
    since: std::time::Instant,
}

#[cfg(not(target_os = "android"))]
impl Live {
    /// L'écran du haut de la 3DS, 400 × 240, deux fois.
    pub const SIZE: [i32; 2] = [800, 480];

    pub fn new(context: impl Fn() -> eframe::glow::Context) -> Option<Live> {
        use eframe::glow::{self, HasContext};
        let (stage, gl) = (crate::stage::Stage::new(context()), context());
        let [w, h] = Self::SIZE;
        // SAFETY: le contexte de la fenêtre est actif dans ce fil, celui d'eframe.
        unsafe {
            let tex = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for (name, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            let film = gl.create_framebuffer().ok()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(film));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
            let depth = gl.create_renderbuffer().ok()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));
            let ready = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            ready.then(|| Live { stage, gl, film, tex, id: None, key: None, since: std::time::Instant::now() })
        }
    }

    pub fn show(&mut self, key: Option<String>, banner: Option<crate::banner::Banner>) {
        self.stage.show(banner);
        self.key = key;
        self.since = std::time::Instant::now();
    }

    /// Dessine l'instant présent ; vrai tant que l'image bouge. À appeler pendant que la fenêtre se dessine.
    pub fn render(&mut self) -> bool {
        use eframe::glow::{self, HasContext};
        let time = self.since.elapsed().as_secs_f32();
        // SAFETY: même fil, même contexte ; egui remet tout son état avant de dessiner.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.film)) };
        self.stage.draw(Self::SIZE, time, (time / 0.3).min(1.0), None);
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
        time < 0.3 || self.stage.moves()
    }
}

/// Recadrée sur ce que la bannière montre : le fond du menu HOME seul n'apprend rien.
fn framed(img: RgbaImage, back: &RgbaImage) -> RgbaImage {
    let drawn = |x: u32, y: u32| img.get_pixel(x, y).0.iter().zip(back.get_pixel(x, y).0).any(|(a, b)| a.abs_diff(b) > 24);
    let (w, h) = img.dimensions();
    let xs: Vec<u32> = (0..w).filter(|&x| (0..h).step_by(4).any(|y| drawn(x, y))).collect();
    let ys: Vec<u32> = (0..h).filter(|&y| (0..w).step_by(4).any(|x| drawn(x, y))).collect();
    let (Some(&x0), Some(&x1), Some(&y0), Some(&y1)) = (xs.first(), xs.last(), ys.first(), ys.last()) else { return img };
    let margin = ((x1 - x0).max(y1 - y0) / 16).max(8);
    let (x0, y0, x1, y1) = (x0.saturating_sub(margin), y0.saturating_sub(margin), (x1 + margin).min(w - 1), (y1 + margin).min(h - 1));
    // Presque rien de dessiné : mieux vaut la bannière entière.
    if x1 - x0 < 64 || y1 - y0 < 64 {
        return img;
    }
    imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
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

/// Prise dans le décor, près du bord droit et sous le logo, qui a ses propres couleurs ; jamais une moyenne de deux teintes.
fn frank(img: &DynamicImage) -> Color32 {
    let small = img.thumbnail_exact(50, 50).to_rgb8();
    let all = hues(small.enumerate_pixels().filter(|(x, y, _)| *x >= 36 && (12..42).contains(y)).map(|(_, _, p)| p));
    all.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default().0
}

/// La couleur qui domine une image, puis celle d'une autre teinte qui y ressort le plus ; rien pour une image grise.
pub fn duo(img: &DynamicImage) -> Option<[Color32; 2]> {
    let all = hues(img.thumbnail_exact(64, 64).to_rgb8().pixels());
    let first = (0..12).max_by(|a, b| all[*a].1.total_cmp(&all[*b].1))?;
    let (main, weight) = all[first];
    let far = |i: usize| (3..=9).contains(&((i + 12 - first) % 12));
    let other = (0..12).filter(|i| far(*i) && all[*i].1 > weight * 0.06).max_by(|a, b| all[*a].1.total_cmp(&all[*b].1));
    (weight > 64.0).then(|| [main, other.map_or(main.lerp_to_gamma(Color32::WHITE, 0.35), |i| all[i].0)])
}

/// Les pixels rangés par teinte, en douze parts : la couleur moyenne de chacune, et son poids, plus fort pour une couleur vive.
fn hues<'a>(pixels: impl Iterator<Item = &'a image::Rgb<u8>>) -> [(Color32, f32); 12] {
    let mut hues = [([0f32; 3], 0.0f32); 12];
    for p in pixels {
        let [r, g, b] = p.0.map(f32::from);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let span = (hi - lo).max(1.0);
        let turn = if hi == r { (g - b) / span + 6.0 } else if hi == g { (b - r) / span + 2.0 } else { (r - g) / span + 4.0 };
        let weight = (hi - lo) / 255.0 + 0.0001;
        let (sum, total) = &mut hues[(turn * 2.0) as usize % 12];
        [r, g, b].iter().zip(sum).for_each(|(c, s)| *s += c * weight);
        *total += weight;
    }
    hues.map(|(sum, total)| {
        let [r, g, b] = sum.map(|s| (s / total.max(0.0001)) as u8);
        (Color32::from_rgb(r, g, b), total)
    })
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
            packed: false,
        };
        assert_eq!(urls(&game(0, "AREP"))[0], "https://art.gametdb.com/3ds/coverHQ/FR/AREP.jpg");
        assert_eq!(urls(&game(0, "A3RP"))[3], "https://art.gametdb.com/3ds/coverM/FR/A3RP.jpg"); // pas numérisée en grand
        assert_eq!((urls(&game(0, "A3RP")).len(), urls(&game(0, "A3RE")).len()), (12, 4));
        assert_eq!(urls(&game(1, "GALE01"))[0], "https://art.gametdb.com/wii/coverfullHQ/US/GALE01.png");
        assert_eq!(disc_urls(&game(1, "GM4P01"))[1], "https://art.gametdb.com/wii/disc/EN/GM4P01.png");
        assert!(disc_urls(&game(0, "AREP")).is_empty());
        assert!(urls(&game(1, "")).is_empty() && urls(&game(1, "../../x")).is_empty());
        #[cfg(not(target_os = "android"))]
        {
            let n64 = crate::engines::ENGINES.iter().position(|e| e.is_n64()).unwrap();
            let logos = logo_urls(&game(n64, "Super Mario 64 (USA)"));
            assert_eq!(logos[0], "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Logos/Super%20Mario%2064%20(USA).png");
            assert!(logo_urls(&game(n64, "")).is_empty());
            assert!(elsewhere(&logos[0], b"Mario (Europe).png").unwrap().ends_with("/Named_Logos/Mario%20(Europe).png"));
        }
        assert!(elsewhere("https://a.b/c.png", b"../secret.png").is_none() && elsewhere("https://a.b/c.png", b"\x89PNG").is_none());
    }

    #[test]
    fn sides_take_one_frank_color() {
        // Bande grise et violette à gauche, visuel surtout rouge avec du bleu.
        let art = RgbaImage::from_fn(100, 100, |x, y| Rgba(match (x, y) { (..20, _) => [90, 60, 200, 255], (_, ..40) => [20, 40, 210, 255], _ => [210, 30, 20, 255] }));
        let c = frank(&art.into());
        assert!(c.r() > 190 && c.b() < 40, "{c:?}");
    }

    #[test]
    fn a_picture_gives_two_different_colors() {
        // Un ciel bleu et un toit orange ; tout bleu, la seconde est la même en plus clair ; gris, rien.
        let sky = |roof: u32| DynamicImage::from(RgbaImage::from_fn(100, 100, |_, y| Rgba(if y >= 100 - roof { [220, 90, 30, 255] } else { [60, 110, 230, 255] })));
        let [main, other] = duo(&sky(20)).unwrap();
        assert!(main.b() > 200 && other.r() > 200 && other.b() < 60, "{main:?} {other:?}");
        let [main, other] = duo(&sky(0)).unwrap();
        assert!(other.b() >= main.b() && other.r() > main.r(), "{main:?} {other:?}");
        assert!(duo(&RgbaImage::from_pixel(9, 9, Rgba([120, 120, 120, 255])).into()).is_none());
    }

    #[test]
    fn logos_lose_their_margins() {
        let mut logo = RgbaImage::new(40, 30);
        assert!(trim(&logo.clone().into()).is_none());
        (10..25).for_each(|x| logo.put_pixel(x, 12, Rgba([255, 0, 0, 255])));
        let cut = trim(&logo.into()).unwrap();
        assert_eq!((cut.width(), cut.height()), (15, 1));
    }

    #[test]
    fn eshop_boxes_get_a_real_face() {
        let mut eshop = RgbaImage::from_pixel(768, 680, Rgba([245, 238, 222, 255]));
        (520..680).for_each(|x| (450..640).for_each(|y| eshop.put_pixel(x, y, Rgba([245, 150, 30, 255]))));
        (150..540).for_each(|x| (175..315).for_each(|y| eshop.put_pixel(x, y, Rgba([20, 90, 200, 255]))));
        let eshop = DynamicImage::from(eshop);
        assert!(generic(&eshop) && !generic(&DynamicImage::from(RgbaImage::from_pixel(768, 680, Rgba([40, 90, 200, 255])))));
        let face = from_eshop(&eshop).to_rgba8();
        assert_eq!(face.dimensions(), (768, 680));
        assert_eq!(face.get_pixel(344, 300).0, [20, 90, 200, 255]); // la bannière, en grand au milieu
        assert!(!generic(&face.into()));
    }

    #[test]
    fn a_banner_photo_keeps_what_it_shows() {
        let back = RgbaImage::from_pixel(1000, 600, Rgba([240, 240, 240, 255]));
        let mut img = back.clone();
        (300..700).for_each(|x| (200..400).for_each(|y| img.put_pixel(x, y, Rgba([200, 30, 30, 255]))));
        assert_eq!(framed(img, &back).dimensions(), (448, 248)); // et une marge
        assert_eq!(framed(back.clone(), &back).dimensions(), (1000, 600));
    }

    #[test]
    fn accent_prefers_vivid() {
        let mut img = image::RgbImage::from_pixel(10, 10, image::Rgb([128, 128, 128]));
        (0..10).for_each(|x| img.put_pixel(x, 0, image::Rgb([250, 10, 10])));
        let c = accent(&img.into());
        assert!(c.r() > c.g() + 40);
    }
}
