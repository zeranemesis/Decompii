//! La personnalisation poussée : couleurs au choix, cases de toutes tailles, images et titres posés sur l'accueil,
//! allure de chaque jeu, et plusieurs accueils que l'on garde, que l'on exporte et que l'on importe.
use crate::{
    App, Event, Pick,
    library::{Game, write_atomic},
    style::{self, Back, Style},
    ui::{self, INK, Kind, gradient, text},
};
use eframe::egui::{Align2, Color32, ColorImage, Id, Rect, Stroke, StrokeKind, TextureFilter, TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2};
use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

// ---- couleurs ----

/// Teintes et nuances proposées ; un code « #RRGGBB » donne toutes les autres.
pub const HUES: usize = 16;
pub const TONES: usize = 3;

pub fn luminance(c: Color32) -> f32 {
    let part = |v: u8| ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4);
    0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
}

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let a = s * l.min(1.0 - l);
    let part = |n: f32| {
        let k = (n + h * 12.0).rem_euclid(12.0);
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(part(0.0), part(8.0), part(4.0))
}

fn hue_of(c: Color32) -> (f32, f32) {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let span = hi - lo;
    if span < 0.004 {
        return (0.0, 0.0);
    }
    let h = if hi == r { (g - b) / span } else if hi == g { (b - r) / span + 2.0 } else { (r - g) / span + 4.0 };
    ((h / 6.0).rem_euclid(1.0), span / (1.0 - (hi + lo - 1.0).abs()).max(0.01))
}

/// Cette teinte, à la clarté voulue : ce qu'on lit dessus garde le même contraste quelle que soit la couleur.
fn at_light(h: f32, s: f32, wanted: f32) -> Color32 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if luminance(hsl(h, s, mid)) < wanted { lo = mid } else { hi = mid }
    }
    hsl(h, s, (lo + hi) / 2.0)
}

/// Une couleur de bouton que l'on peut lire partout : trop sombre ou trop claire, elle est ramenée au plus près.
pub fn legible(c: Color32) -> Color32 {
    let l = luminance(c);
    if (0.31..=0.66).contains(&l) { c } else { at_light(hue_of(c).0, hue_of(c).1, l.clamp(0.32, 0.65)) }
}

/// `c` prend la teinte de `base` sans changer de clarté.
pub fn tinted(c: Color32, base: Color32) -> Color32 {
    let (h, s) = hue_of(base);
    at_light(h, s.min(0.75), luminance(c))
}

/// Une case du nuancier ; la dernière colonne est grise.
pub fn swatch(hue: usize, tone: usize) -> Color32 {
    if hue >= HUES {
        return legible(Color32::from_gray([150, 185, 220][tone.min(2)]));
    }
    at_light(hue as f32 / HUES as f32, [0.95, 0.75, 0.42][tone.min(2)], [0.36, 0.5, 0.42][tone.min(2)])
}

pub fn from_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

// ---- cases ----

/// Ce que le joueur pose sur sa grille en plus de ses jeux.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum What {
    #[default]
    Picture,
    Title,
    /// Un logiciel de l'ordinateur ; `text` : son nom, `path` : son fichier.
    Program,
    /// `text` : le nom du widget (voir `widgets::WIDGETS`).
    Widget,
    /// Le dernier jeu lancé, en grand.
    Last,
    /// Des dossiers qui se remplissent d'eux-mêmes.
    Recent,
    Loved,
    /// Un menu de Decompii ; `text` : son nom français (voir `shortcuts`).
    Shortcut,
    /// Les boîtes debout sur une étagère ; `text` : « » tous les jeux, « recents » ou « favoris ».
    Shelf,
    /// Un jeu tiré au hasard.
    Lucky,
    /// Un badge de la collection ; `text` : son rang (voir `gacha.rs`).
    Badge,
    /// Un visage en gros plan ; `text` : le rang du personnage (voir `tuiles.rs`).
    Tile,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Piece {
    pub id: u32,
    pub what: What,
    pub text: String,
    pub path: PathBuf,
    /// Le numéro de son image dans `fonds/` ; 0 : aucune.
    pub image: u32,
    /// L'image remplit la case au lieu d'y tenir en entier.
    pub fill: bool,
    pub tint: Option<[u8; 3]>,
    /// Une image entière peut être penchée (en degrés), retournée, et n'occuper qu'une part de la case (0 : toute, 1, 2).
    pub turn: u16,
    pub flip: bool,
    pub small: u8,
}

impl Piece {
    pub fn key(&self) -> String {
        format!("case:{}", self.id)
    }
}

/// L'allure d'un jeu sur la grille.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Art {
    /// 0 : comme les autres ; 1 icône, 2 boîte, 3 jaquette plein cadre, 4 image à soi, 5 tuile de personnage (`image` : son rang).
    pub mode: u8,
    pub image: u32,
    pub tint: Option<[u8; 3]>,
    pub named: bool,
    /// Un nom à soi ; vide : le sien.
    pub name: String,
    /// 0 : la forme des autres ; sinon `Style::shape` + 1.
    pub shape: u8,
    /// 0 aucun, 1 respire, 2 flotte, 3 un reflet passe.
    pub motion: u8,
    /// Transparence : 0 aucune, puis un quart de plus à chaque fois.
    pub clear: u8,
}

impl Art {
    pub fn opacity(&self) -> f32 {
        1.0 - 0.25 * self.clear.min(3) as f32
    }
}

/// Un menu à poser sur l'accueil : son nom français, qui le retrouve dans la configuration, son icône et sa couleur.
fn shortcuts() -> Vec<(&'static str, ui::Icon, Color32)> {
    let menus = crate::TABS.iter().filter(|t| t.0 != crate::Tab::Home && crate::tabs().iter().any(|x| x.0 == t.0)).map(|t| (t.3, t.1, t.4));
    menus.chain([("Big Picture", ui::Icon::Screen, ui::IRIS), (later!("Quitter"), ui::Icon::Power, ui::CORAL)]).collect()
}

/// Une image à soi, fixe ou animée : chaque vue et sa durée en secondes.
pub struct Moving {
    pub frames: Vec<(TextureHandle, f32)>,
    long: f32,
}

impl Moving {
    /// La vue du moment ; demande l'image suivante si elle bouge.
    fn now(&self, ui: &Ui) -> &TextureHandle {
        if self.frames.len() > 1 {
            let mut t = ui.input(|i| i.time).rem_euclid(self.long as f64) as f32;
            for (tex, long) in &self.frames {
                if t < *long {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(long - t));
                    return tex;
                }
                t -= long;
            }
        }
        &self.frames[0].0
    }
}

pub type Frames = Vec<(ColorImage, f32)>;

/// L'échelle à laquelle une image penchée tient entière dans `room`.
fn turned_fit(size: eframe::egui::Vec2, room: eframe::egui::Vec2, angle: f32) -> f32 {
    let (s, c) = (angle.sin().abs(), angle.cos().abs());
    (room.x / (size.x * c + size.y * s)).min(room.y / (size.x * s + size.y * c))
}

/// Chaque case bouge à son tour, entre 0 et 1.
fn phase(key: &str) -> f32 {
    key.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as f32 % 97.0 / 97.0
}

/// Le dernier jeu lancé, sinon le premier de la liste.
pub fn last_played<'a>(stats: &std::collections::BTreeMap<String, crate::library::Stat>, games: &'a [Game]) -> Option<&'a Game> {
    games.iter().filter_map(|g| Some((stats.get(&g.key)?.last, g))).filter(|(at, _)| *at > 0).max_by_key(|(at, _)| *at).map(|(_, g)| g).or(games.first())
}

/// Range des cases de tailles données dans des colonnes de `rows` : chacune prend la première place où elle tient.
/// Rend la place de chaque case (colonne, rangée, largeur, hauteur), et à qui est chaque place, colonne après colonne.
pub fn lay(sizes: &[[u8; 2]], rows: usize) -> (Vec<[usize; 4]>, Vec<Option<usize>>) {
    let mut owner: Vec<Option<usize>> = vec![];
    let mut first = 0;
    let mut spots = Vec::with_capacity(sizes.len());
    for (i, [w, h]) in sizes.iter().enumerate() {
        let (w, h) = ((*w).max(1) as usize, (*h).max(1) as usize);
        let h = h.min(rows);
        while owner.get(first).is_some_and(Option::is_some) {
            first += 1;
        }
        let mut at = first;
        let cells = |at: usize| (0..w).flat_map(move |c| (0..h).map(move |r| at + c * rows + r));
        while at % rows + h > rows || cells(at).any(|c| owner.get(c).is_some_and(Option::is_some)) {
            at += 1;
        }
        let end = cells(at).max().unwrap_or(at) + 1;
        if owner.len() < end {
            owner.resize(end, None);
        }
        cells(at).for_each(|c| owner[c] = Some(i));
        spots.push([at / rows, at % rows, w, h]);
    }
    (spots, owner)
}

// ---- accueils ----

/// Un accueil gardé : son numéro (0 : celui d'origine) et son nom.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct HomeRef {
    pub id: u32,
    pub name: String,
}

/// Ce qui change avec l'accueil.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Kept {
    pub name: String,
    pub dark: bool,
    pub style: Style,
    pub songs: Vec<(String, usize)>,
}

/// L'accueil de l'ami chez qui l'on est.
pub const VISIT: u32 = u32::MAX;

/// Où sont le fond, les images, la police et les sons d'un accueil ; celui d'origine garde le dossier de Decompii.
pub fn home_dir(dir: &Path, id: u32) -> PathBuf {
    if id == 0 { dir.to_path_buf() } else if id == VISIT { dir.join("visite") } else { dir.join("accueils").join(id.to_string()) }
}

fn kept_file(dir: &Path, id: u32) -> PathBuf {
    dir.join("accueils").join(format!("{id}.json"))
}

pub fn image_file(home: &Path, n: u32) -> PathBuf {
    home.join("fonds").join(format!("img-{n}"))
}

/// La musique de menu du joueur : elle reste ici, un accueil partagé ne l'emporte pas.
pub const SONG: &str = "musique";

/// Les sons de l'interface que le joueur peut fournir : nom du fichier.
pub const CUES: [&str; 5] = ["curseur", "appui", "retour", "onglet", "message"];

/// Dans l'archive d'une visite, la liste des jeux.
const GAMES: &str = "jeux.json";

const MAX_FILE: u64 = 16 << 20;
const MAX_ALL: u64 = 160 << 20;

/// Un fichier qui fait partie d'un accueil, par son nom dans l'archive. Rien d'autre n'en sort ni n'y entre.
fn belongs(name: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) && !s.starts_with('.');
    match name.split_once('/') {
        None => matches!(name, "fond.jpg" | "police.ttf"),
        Some(("fonds", file)) => plain(file) && !file.starts_with("theme-"),
        Some(("interface", file)) => file.split_once('.').is_some_and(|(stem, ext)| CUES.contains(&stem) && matches!(ext, "wav" | "mp3")),
        _ => false,
    }
}

fn files(home: &Path) -> Vec<(String, PathBuf)> {
    let list = |sub: &str| fs::read_dir(home.join(sub)).into_iter().flatten().flatten().map(|e| (if sub.is_empty() { String::new() } else { format!("{sub}/") } + &e.file_name().to_string_lossy(), e.path())).collect::<Vec<_>>();
    ["", "fonds", "interface"].iter().flat_map(|s| list(s)).filter(|(n, p)| belongs(n) && p.is_file()).collect()
}

/// Un accueil venu d'ailleurs : rien qui lance un programme, ni les thèmes de son auteur.
pub fn tame(style: &mut Style) {
    style.pieces.retain(|p| p.what != What::Program);
    style.themes.clear();
    // Bien plus que n'en pose un joueur ; un fichier fait exprès pour bloquer l'écran s'arrête là.
    style.pieces.truncate(400);
    style.sections.truncate(200);
    style.grid.truncate(5000);
    style.pieces.iter_mut().for_each(|p| p.path = PathBuf::new());
    // Les fichiers d'un pack ne sont pas au joueur : son accueil part sans eux.
    if style.pack != 0 {
        (style.pack, style.before, style.back, style.font, style.chime, style.pointer, style.pointer_image) = (0, None, Back::Colors, 0, 0, 0, 0);
    }
}

/// Ce que l'accueil montre vraiment : une image retirée ne part pas avec lui.
fn used(style: &Style, name: &str) -> bool {
    let images = style.pieces.iter().map(|p| p.image).chain(style.arts.values().filter(|a| a.mode == 4).map(|a| a.image)).chain([style.pointer_image]);
    match name {
        "fond.jpg" => style.back == Back::Picture,
        "police.ttf" => style.font == 2,
        _ if name.starts_with("interface/") => style.chime == 4,
        _ => match name.strip_prefix("fonds/img-") {
            Some(n) => images.into_iter().any(|i| i.to_string() == n),
            None => style.looks.iter().any(|(part, l)| l.picture && style::art_file(Path::new(""), part).ends_with(name)),
        },
    }
}

/// L'archive d'un accueil ; avec `games` pour une visite. Une image pour laquelle il ne reste pas de place (`room`) n'y est pas.
pub fn pack_home<W: Write + std::io::Seek>(out: W, home: &Path, kept: &Kept, games: Option<&[u8]>, mut room: u64) -> std::io::Result<W> {
    let mut zip = zip::ZipWriter::new(out);
    let plain = zip::write::SimpleFileOptions::default();
    zip.start_file("accueil.json", plain).map_err(std::io::Error::other)?;
    zip.write_all(&serde_json::to_vec_pretty(kept)?)?;
    if let Some(games) = games {
        zip.start_file(GAMES, plain).map_err(std::io::Error::other)?;
        zip.write_all(games)?;
    }
    for (name, path) in files(home).into_iter().filter(|(n, _)| used(&kept.style, n)) {
        let Some(left) = room.checked_sub(fs::metadata(&path)?.len()) else { continue };
        room = left;
        let bytes = fs::read(path)?;
        zip.start_file(name.as_str(), plain).map_err(std::io::Error::other)?;
        zip.write_all(&bytes)?;
    }
    zip.finish().map_err(std::io::Error::other)
}

fn write_home(home: &Path, kept: &Kept, to: &Path) -> Result<(), String> {
    let part = to.with_extension("part");
    let work = || -> std::io::Result<()> {
        pack_home(fs::File::create(&part)?, home, kept, None, u64::MAX)?.sync_all()?;
        fs::rename(&part, to)
    };
    work().map_err(|e| {
        let _ = fs::remove_file(&part);
        e.to_string()
    })
}

/// Lit un accueil exporté dans `home`, un dossier neuf.
fn read_home(from: &Path, home: &Path) -> Result<Kept, String> {
    Ok(unpack_home(fs::File::open(from).map_err(|e| e.to_string())?, home)?.0)
}

/// L'accueil, et pour une visite la liste de ses jeux, encore à lire.
pub fn unpack_home(from: impl Read + std::io::Seek, home: &Path) -> Result<(Kept, Vec<u8>), String> {
    let mut games = vec![];
    let wrong = || tr!("ce fichier n'est pas un accueil de Decompii").to_string();
    let mut zip = zip::ZipArchive::new(from).map_err(|_| wrong())?;
    let mut kept: Option<Kept> = None;
    let mut left = MAX_ALL;
    for i in 0..zip.len().min(2000) {
        let item = zip.by_index(i).map_err(|_| wrong())?;
        let name = item.name().map_err(|_| wrong())?.to_string();
        if name != "accueil.json" && name != GAMES && !belongs(&name) {
            continue;
        }
        let mut bytes = vec![];
        // La taille annoncée peut mentir : c'est la lecture qui s'arrête.
        item.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|_| wrong())?;
        left = left.checked_sub(bytes.len() as u64).ok_or_else(|| tr!("cet accueil est trop lourd").to_string())?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(tr!("cet accueil est trop lourd").into());
        }
        if name == "accueil.json" {
            kept = Some(serde_json::from_slice(&bytes).map_err(|_| wrong())?);
            continue;
        }
        if name == GAMES {
            games = bytes;
            continue;
        }
        let to = home.join(&name);
        fs::create_dir_all(to.parent().unwrap_or(home)).and_then(|()| write_atomic(&to, &bytes)).map_err(|e| e.to_string())?;
    }
    let mut kept = kept.ok_or_else(wrong)?;
    tame(&mut kept.style);
    kept.songs.clear();
    kept.name = kept.name.chars().take(24).collect();
    Ok((kept, games))
}

// ---- images ----

/// Lit une image à soi. Un GIF garde ses mouvements, dans une limite qui laisse de la mémoire aux petits PC.
pub fn frames(bytes: &[u8], still: bool) -> Option<Frames> {
    let format = image::guess_format(bytes).ok()?;
    let pixels = |img: &image::RgbaImage| ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    if format == ImageFormat::Gif && !still {
        let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
        // Quelques octets peuvent annoncer des gigaoctets : l'image vient parfois d'un ami.
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height) = (Some(4096), Some(4096));
        decoder.set_limits(limits).ok()?;
        let mut out: Frames = vec![];
        // shortcut: 90 vues au plus, la suite d'un très long GIF n'est pas jouée ; décoder au fil de l'eau si cela manque.
        for frame in decoder.into_frames().take(90) {
            let Ok(frame) = frame else { break };
            let (n, d) = frame.delay().numer_denom_ms();
            let long = (n as f32 / d.max(1) as f32 / 1000.0).max(0.02);
            let img = frame.into_buffer();
            let img = if img.width().max(img.height()) > 320 { image::DynamicImage::ImageRgba8(img).resize(320, 320, FilterType::Triangle).to_rgba8() } else { img };
            out.push((pixels(&img), if long < 0.021 { 0.1 } else { long }));
        }
        return (!out.is_empty()).then_some(out);
    }
    let img = ImageReader::with_format(Cursor::new(bytes), format).decode().ok()?;
    let img = if img.width().max(img.height()) > 1024 { img.resize(1024, 1024, FilterType::Triangle) } else { img };
    Some(vec![(pixels(&img.to_rgba8()), 1.0)])
}

/// Copie l'image choisie dans l'accueil, sous le premier numéro libre.
pub fn take_image(path: &Path, home: &Path) -> Result<u32, String> {
    let wrong = || tr!("Cette image ne se lit pas : il faut un PNG, un JPEG, un WebP ou un GIF").to_string();
    let bytes = fs::read(path).map_err(|_| wrong())?;
    let bytes = if image::guess_format(&bytes).is_ok_and(|f| f == ImageFormat::Gif) {
        if bytes.len() as u64 > MAX_FILE {
            return Err(tr!("Ce GIF est trop lourd : 16 Mo au plus").into());
        }
        frames(&bytes, true).ok_or_else(wrong)?;
        bytes
    } else {
        let img = style::open(path).ok_or_else(wrong)?;
        let img = if img.width().max(img.height()) > 1024 { img.resize(1024, 1024, FilterType::Triangle) } else { img };
        let mut out = Cursor::new(vec![]);
        img.to_rgba8().write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
        out.into_inner()
    };
    keep_image(&bytes, home)
}

/// Écrit une image déjà vérifiée dans l'accueil, sous le premier numéro libre.
pub fn keep_image(bytes: &[u8], home: &Path) -> Result<u32, String> {
    let n = (1..).find(|n| !image_file(home, *n).exists()).unwrap_or(1);
    let to = image_file(home, n);
    fs::create_dir_all(home.join("fonds")).and_then(|()| write_atomic(&to, bytes)).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(n)
}

/// Une police se vérifie avant d'être gardée : egui s'arrêterait net sur un fichier abîmé.
pub fn font_ok(bytes: &[u8]) -> bool {
    use skrifa::MetadataProvider;
    skrifa::FontRef::from_index(bytes, 0).is_ok_and(|f| f.charmap().map('a').is_some())
}

impl App {
    pub fn look_dir(&self) -> PathBuf {
        home_dir(&self.dir, self.cfg.home)
    }

    /// Une image à soi, lue une fois hors de l'interface.
    pub fn own_image(&mut self, ui: &Ui, n: u32) -> Option<TextureHandle> {
        if n == 0 {
            return None;
        }
        if let std::collections::hash_map::Entry::Vacant(free) = self.arts.entry(n) {
            free.insert(None);
            let (home, path, still) = (self.cfg.home, self.art_path(n), self.light());
            self.background(async move {
                let work = move || frames(&fs::read(path).ok()?, still);
                Some(Event::Art(home, n, tokio::task::spawn_blocking(work).await.ok()??))
            });
        }
        Some(self.arts.get(&n)?.as_ref()?.now(ui).clone())
    }

    pub fn art_ready(&mut self, home: u32, n: u32, frames: Frames) {
        if home != self.cfg.home {
            return; // l'accueil a changé pendant la lecture
        }
        let long = frames.iter().map(|f| f.1).sum();
        // Un dessin de l'atelier, ou une petite icône, garde ses pixels nets.
        let crisp = TextureOptions { magnification: TextureFilter::Nearest, ..TextureOptions::LINEAR };
        let sharp = |image: &ColorImage| if image.width().max(image.height()) <= crate::dessin::SIDES[2] { crisp } else { TextureOptions::LINEAR };
        let frames = frames.into_iter().enumerate().map(|(k, (image, long))| {
            let look = sharp(&image);
            (self.ctx.load_texture(format!("image {n}.{k}"), image, look), long)
        }).collect();
        self.arts.insert(n, Some(Moving { frames, long }));
    }

    /// L'image choisie pour la case `key` (un jeu, ou une case à soi).
    pub fn take_case_image(&mut self, key: String, path: PathBuf) {
        let dir = self.look_dir();
        self.background(async move { tokio::task::spawn_blocking(move || Event::CaseImage(key, take_image(&path, &dir))).await.ok() });
    }

    pub fn case_image_ready(&mut self, key: &str, image: Result<u32, String>) {
        match image {
            Ok(n) => {
                let style = &mut self.cfg.style;
                if key == "souris" {
                    (style.pointer, style.pointer_image, style.pointer_tip) = (4, n, [0.0; 2]);
                } else if let Some(p) = style.pieces.iter_mut().find(|p| p.key() == key) {
                    p.image = n;
                } else {
                    let art = style.arts.entry(key.to_string()).or_default();
                    (art.image, art.mode) = (n, 4);
                }
                self.save();
            }
            Err(e) => self.toast(e),
        }
    }

    // ---- cases ----

    pub fn piece(&self, key: &str) -> Option<&Piece> {
        self.cfg.style.pieces.iter().find(|p| p.key() == key)
    }

    pub fn piece_name(&self, piece: &Piece) -> String {
        match piece.what {
            What::Last => tr!("Dernier jeu").into(),
            What::Recent => tr!("Joués récemment").into(),
            What::Loved => tr!("Favoris").into(),
            What::Widget => crate::widgets::WIDGETS.iter().find(|w| w.0 == piece.text).map_or(tr!("Widgets"), |w| crate::langue::t(w.1)).into(),
            What::Shortcut => crate::langue::t(shortcuts().iter().find(|s| s.0 == piece.text).map_or("Big Picture", |s| s.0)).into(),
            What::Shelf => tr!("Étagère").into(),
            What::Lucky => tr!("Jeu au hasard").into(),
            What::Badge | What::Tile => crate::gacha::badge_name(piece.text.parse().unwrap_or(0)).0.into(),
            _ if !piece.text.trim().is_empty() => piece.text.clone(),
            What::Picture => tr!("Image").into(),
            What::Title => tr!("Titre").into(),
            What::Program => tr!("Programme").into(),
        }
    }

    /// Les jeux d'un dossier : celui du joueur, ou un qui se remplit tout seul.
    pub fn folder_games(&self, id: &str, games: &[Game]) -> Option<Vec<String>> {
        if let Some(s) = self.cfg.style.sections.iter().find(|s| s.id == id) {
            return Some(s.games.clone());
        }
        let piece = self.piece(id)?;
        let what = match (piece.what, piece.text.as_str()) {
            (What::Shelf, "recents") => What::Recent,
            (What::Shelf, "favoris") => What::Loved,
            (what, _) => what,
        };
        match what {
            What::Shelf => Some(games.iter().map(|g| g.key.clone()).collect()),
            What::Loved => Some(games.iter().filter(|g| self.cfg.favourites.contains(&g.key)).map(|g| g.key.clone()).collect()),
            What::Recent => {
                let mut played: Vec<(i64, &String)> = games.iter().filter_map(|g| Some((self.cfg.stats.get(&g.key)?.last, &g.key))).filter(|(at, _)| *at > 0).collect();
                played.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
                Some(played.into_iter().take(24).map(|(_, k)| k.clone()).collect())
            }
            _ => None,
        }
    }

    pub fn case_size(&self, key: &str) -> [u8; 2] {
        self.cfg.style.spans.get(key).map_or([1, 1], |[w, h]| [(*w).clamp(1, 6), (*h).clamp(1, 6)])
    }

    /// Une nouvelle case, qui n'a pas encore sa place.
    pub fn new_piece(&mut self, what: What, words: &str) -> String {
        let style = &mut self.cfg.style;
        let id = style.pieces.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let piece = Piece { id, what, text: words.into(), ..Default::default() };
        let key = piece.key();
        style.pieces.push(piece);
        key
    }

    /// Pose une nouvelle case dans la première place libre et ouvre sa page.
    pub fn add_piece(&mut self, what: What, words: &str, size: [u8; 2]) -> String {
        let key = self.new_piece(what, words);
        let style = &mut self.cfg.style;
        if size != [1, 1] {
            style.spans.insert(key.clone(), size);
        }
        self.grid_insert(&key);
        self.save();
        self.open_part(&format!("allure:{key}"));
        key
    }

    /// La pose sur l'accueil, où elle tombe à sa place.
    pub fn drop_piece(&mut self, what: What, n: usize, size: [u8; 2]) {
        let key = self.new_piece(what, &n.to_string());
        if size != [1, 1] {
            self.cfg.style.spans.insert(key.clone(), size);
        }
        self.grid_insert(&key);
        self.home_editing = None;
        self.land(&key);
        self.grid_follow = Some(key);
        self.save();
    }

    pub fn remove_piece(&mut self, key: &str) {
        // Un badge laisse sa case libre : rien d'autre ne bouge.
        if self.badge_of(key).is_some() {
            self.cfg.style.grid.iter_mut().filter(|k| *k == key).for_each(String::clear);
        }
        self.cfg.style.pieces.retain(|p| p.key() != key);
        self.cfg.style.spans.remove(key);
        self.save();
    }

    /// Le dessin d'une case à soi. Rend vrai si elle a été choisie.
    pub fn piece_tile(&mut self, ui: &Ui, rect: Rect, key: &str, games: &[Game]) {
        let Some(piece) = self.piece(key).cloned() else { return };
        let (pal, name) = (self.ux.pal, self.piece_name(&piece));
        let id = Id::unique(("case à soi", key));
        let tint = piece.tint.map(rgb);
        let decor = matches!(piece.what, What::Picture | What::Title | What::Tile);
        if decor {
            // Un décor ne prend le curseur que pour être rangé.
            let editing = self.arranging.is_some();
            let focus = if editing {
                let resp = self.ux.hit(ui, rect, id, &name);
                self.touched = Some((id, resp.clicked(), resp.has_focus()));
                resp.has_focus()
            } else {
                false
            };
            let p = ui.painter().clone();
            let round = self.round(rect.width().min(rect.height()));
            if piece.what == What::Title {
                if let Some(c) = tint {
                    p.rect_filled(rect, round, c.gamma_multiply(0.25));
                }
                let size = (rect.height() * 0.42).clamp(16.0, 44.0);
                let ink = tint.map_or(pal.text, |c| pal.ink(c));
                text(&p, rect.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, &name, size, true, ink, rect.width() - 28.0);
            } else if piece.what == What::Tile {
                self.character_tile(ui, rect, key, &piece);
            } else if let Some(tex) = self.own_image(ui, piece.image) {
                let size = tex.resolution_vec2();
                let turned = |uv: Rect| if piece.flip { Rect::from_min_max(pos2(uv.right(), uv.top()), pos2(uv.left(), uv.bottom())) } else { uv };
                if piece.fill {
                    ui::picture(&p, rect, round, tex.id(), turned(style::fill(size, rect.size())), Color32::WHITE);
                } else {
                    let angle = (piece.turn as f32).to_radians();
                    let room = rect.size() * [1.0, 0.75, 0.5][piece.small.min(2) as usize];
                    let at = Rect::from_center_size(rect.center(), size * turned_fit(size, room, angle));
                    let shape = eframe::egui::epaint::RectShape::filled(at, 0.0, Color32::WHITE);
                    p.add(shape.with_texture(tex.id(), turned(ui::FULL)).with_angle(angle));
                }
            } else if editing {
                p.rect_filled(rect, round, pal.text.gamma_multiply(0.08));
                text(&p, rect.center(), Align2::CENTER_CENTER, &name, 15.0, true, pal.muted, rect.width() - 16.0);
            }
            if focus {
                self.ux.ring(ui, rect, round);
            }
            return;
        }
        match piece.what {
            What::Badge => self.badge_tile(ui, rect, key, &piece),
            What::Widget => {
                if let Some(w) = crate::widgets::WIDGETS.iter().find(|w| w.0 == piece.text) {
                    self.widget_tile(ui, rect, games, w.0, key);
                }
            }
            What::Recent | What::Loved => {
                let shown = self.folder_games(key, games).unwrap_or_default();
                let color = tint.unwrap_or(if piece.what == What::Loved { ui::CORAL } else { ui::IRIS });
                let (r, _, focus) = self.tile(ui, rect, id, &name);
                self.paint_folder(ui, r, color, &shown, games);
                self.name_pill(ui, r, &name);
                if focus {
                    self.ux.ring(ui, r, self.round(r.width().min(r.height())));
                }
            }
            What::Last => {
                let Some(game) = last_played(&self.cfg.stats, games) else { return };
                let (r, _, focus) = self.tile(ui, rect, id, &tr!("Reprendre {0}", game.title));
                self.wide_card(ui, r, game, true);
                if focus {
                    self.ux.ring(ui, r, self.round(r.width().min(r.height())));
                }
            }
            What::Shelf => {
                let (r, _, focus) = self.tile(ui, rect, id, &name);
                let shown = self.folder_games(key, games).unwrap_or_default();
                self.shelf(ui, r, tint.unwrap_or(Color32::from_rgb(120, 84, 58)), &shown, games);
                if focus {
                    self.ux.ring(ui, r, self.round(r.width().min(r.height())));
                }
            }
            _ => {
                let (r, _, focus) = self.tile(ui, rect, id, &name);
                let p = ui.painter().clone();
                let small = r.width().min(r.height());
                let round = self.round(small);
                let menu = shortcuts().into_iter().find(|s| piece.what == What::Shortcut && s.0 == piece.text);
                let color = tint.unwrap_or(match (&menu, piece.what) {
                    (Some(m), _) => m.2,
                    (_, What::Lucky) => ui::AMBER,
                    _ => pal.accent,
                });
                gradient(&p, r, round, [color.lerp_to_gamma(Color32::WHITE, 0.2), color.lerp_to_gamma(Color32::BLACK, 0.2)]);
                match self.own_image(ui, piece.image) {
                    Some(tex) => ui::picture(&p, r, round, tex.id(), style::fill(tex.resolution_vec2(), r.size()), Color32::WHITE),
                    None if let Some((_, icon, _)) = menu => ui::icon(&p, r.center() - vec2(0.0, r.height() * 0.05), small * 0.2, icon, INK),
                    None if piece.what == What::Lucky => {
                        let c = r.center() - vec2(0.0, r.height() * 0.05);
                        let die = Rect::from_center_size(c, vec2(small, small) * 0.42);
                        p.rect_filled(die, small * 0.08, Color32::WHITE);
                        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0)] {
                            p.circle_filled(c + vec2(x, y) * small * 0.11, small * 0.036, INK);
                        }
                    }
                    None => {
                        let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        text(&p, r.center() - vec2(0.0, r.height() * 0.06), Align2::CENTER_CENTER, &first, r.height() * 0.42, true, INK, r.width());
                    }
                }
                self.name_pill(ui, r, &name);
                if focus {
                    self.ux.ring(ui, r, round);
                }
            }
        }
    }

    /// Des boîtes debout sur une planche ; trop nombreuses pour la case, elles défilent lentement.
    fn shelf(&mut self, ui: &Ui, r: Rect, wood: Color32, keys: &[String], games: &[Game]) {
        let round = self.round(r.width().min(r.height()));
        let board = (r.height() * 0.1).clamp(8.0, 22.0);
        gradient(ui.painter(), r, round, [wood.lerp_to_gamma(Color32::BLACK, 0.62), wood.lerp_to_gamma(Color32::BLACK, 0.42)]);
        let p = ui.painter().with_clip_rect(r.shrink(3.0).intersect(ui.clip_rect()));
        let floor = r.bottom() - board - 6.0;
        p.rect_filled(Rect::from_min_max(pos2(r.left(), floor), pos2(r.right(), floor + board)), 0.0, wood);
        p.rect_filled(Rect::from_min_size(pos2(r.left(), floor), vec2(r.width(), 2.0)), 0.0, wood.lerp_to_gamma(Color32::WHITE, 0.35));
        let tall = floor - r.top() - 12.0;
        let boxes: Vec<(&Game, f32)> = keys.iter().filter_map(|k| games.iter().find(|g| g.key == *k)).take(60).map(|g| (g, tall * self.ratio(g))).collect();
        let gap = 10.0;
        let long: f32 = boxes.iter().map(|b| b.1 + gap).sum();
        let fits = long <= r.width() - 2.0 * gap;
        let slide = if fits || self.light() { 0.0 } else { (ui.input(|i| i.time) * 16.0).rem_euclid(long as f64) as f32 };
        let mut x = r.left() + gap - slide;
        for (game, wide) in boxes.iter().chain(boxes.iter().take(if fits { 0 } else { boxes.len() })) {
            let at = Rect::from_min_size(pos2(x, floor - tall), vec2(*wide, tall));
            x += wide + gap;
            if at.right() > r.left() && at.left() < r.right() {
                self.artwork(&p, at, 5.0, game);
            }
        }
        if boxes.is_empty() {
            text(&p, r.center() - vec2(0.0, board), Align2::CENTER_CENTER, tr!("Aucun jeu ici"), 15.0, true, Color32::from_white_alpha(170), r.width() - 20.0);
        }
    }

    /// L'arrondi d'une tuile dont ce n'est pas la forme habituelle dans la grille.
    pub fn rounding(&self, r: Rect, usual: f32) -> f32 {
        match &self.skin {
            Some(a) if a.shape > 0 || self.cfg.style.shape > 0 => self.round(r.width().min(r.height())),
            _ => usual,
        }
    }

    /// L'image du joueur à la place du dessin d'une tuile ; faux s'il n'en a pas mis.
    pub fn skin_image(&mut self, ui: &Ui, r: Rect, round: f32) -> bool {
        let Some(image) = self.skin.as_ref().filter(|a| a.mode == 4).map(|a| a.image) else { return false };
        let Some(tex) = self.own_image(ui, image) else { return false };
        ui::picture(ui.painter(), r, round, tex.id(), style::fill(tex.resolution_vec2(), r.size()), Color32::WHITE);
        true
    }

    /// Le mouvement d'une case, à son propre rythme.
    pub fn sway(&self, ui: &Ui, r: Rect, key: &str) -> Rect {
        let motion = self.skin.as_ref().map_or(0, |a| a.motion);
        if !matches!(motion, 1 | 2) || self.light() {
            return r;
        }
        let turn = (ui.input(|i| i.time).rem_euclid(3600.0) as f32 * 1.8 + phase(key) * std::f32::consts::TAU).sin();
        if motion == 1 { r.expand(r.width().min(r.height()) * 0.018 * turn) } else { r.translate(vec2(0.0, 3.5 * turn)) }
    }

    /// Un reflet traverse la case, puis se fait attendre.
    pub fn shine(&self, ui: &Ui, r: Rect, key: &str) {
        let t = (ui.input(|i| i.time).rem_euclid(3600.0) as f32 * 0.24 + phase(key)).rem_euclid(1.0) * 3.4;
        if t > 1.0 || self.light() {
            return;
        }
        let r = r.shrink(self.round(r.width().min(r.height())) * 0.3);
        let (wide, lean) = (r.height() * 0.32, r.height() * 0.4);
        let x = r.left() - wide * 2.0 - lean + t * (r.width() + 4.0 * wide + lean);
        let mut mesh = eframe::egui::Mesh::default();
        for (n, (dx, alpha)) in [(0.0, 0.0), (wide, 0.3), (wide * 2.0, 0.0)].into_iter().enumerate() {
            let color = Color32::WHITE.gamma_multiply(alpha);
            mesh.colored_vertex(pos2(x + dx + lean, r.top()), color);
            mesh.colored_vertex(pos2(x + dx, r.bottom()), color);
            if n > 0 {
                let n = 2 * n as u32;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).add(eframe::egui::Shape::mesh(mesh));
    }

    pub fn take_shortcut(&mut self, name: &str) {
        match crate::TABS.iter().find(|t| t.3 == name) {
            Some(tab) => self.switch(tab.0),
            None if name == "Quitter" => self.leaving = true,
            None => self.toggle_big(),
        }
    }

    /// Ouvre un jeu au hasard, plutôt un qu'on n'a pas encore lancé.
    pub fn lucky_game(&mut self, games: &[Game]) {
        let fresh: Vec<&Game> = games.iter().filter(|g| self.cfg.stats.get(&g.key).is_none_or(|s| s.last == 0)).collect();
        let list = if fresh.is_empty() { games.iter().collect() } else { fresh };
        let n = chrono::Local::now().timestamp_micros() as usize;
        if let Some(game) = list.get(n % list.len().max(1)) {
            self.opened_from = self.ux.last;
            self.open_sheet(game);
        }
    }

    /// Le nom d'une case, sur une pastille en bas.
    pub fn name_pill(&self, ui: &Ui, r: Rect, name: &str) {
        if r.width() < 56.0 {
            return;
        }
        let size = (r.height() * 0.09).clamp(10.5, 15.0);
        let wide = (ui::breadth(name) * size * 0.62 + 20.0).min(r.width() - 12.0);
        let pill = Rect::from_center_size(pos2(r.center().x, r.bottom() - size - 4.0), vec2(wide, size + 9.0));
        let p = ui.painter();
        p.rect_filled(pill, pill.height() / 2.0, Color32::from_black_alpha(170));
        text(p, pill.center(), Align2::CENTER_CENTER, name, size, true, Color32::WHITE, wide - 12.0);
    }

    /// Un jeu sur une case plus large que haute : sa jaquette floutée, son image et son nom.
    pub fn wide_card(&mut self, ui: &Ui, r: Rect, game: &Game, resume: bool) {
        self.want_cover(game);
        let p = ui.painter().clone();
        let round = self.round(r.width().min(r.height()));
        match self.covers.get(&game.key) {
            Some(Some(c)) => ui::picture(&p, r, round, c.blur.id(), style::fill(vec2(16.0, 9.0), r.size()), Color32::from_gray(150)),
            _ => gradient(&p, r, round, [Color32::from_gray(70), Color32::from_gray(40)]),
        }
        let side = (r.height() - 24.0).min(r.width() * 0.45);
        let art = Rect::from_center_size(pos2(r.left() + 12.0 + side / 2.0, r.center().y), vec2(side, side));
        self.artwork(&p, art, 12.0, game);
        let x = art.right() + 14.0;
        let width = r.right() - x - 14.0;
        if width < 40.0 {
            return;
        }
        let size = (r.height() * 0.13).clamp(14.0, 24.0);
        let top = if resume { text(&p, pos2(x, art.top() + 4.0), Align2::LEFT_TOP, tr!("Reprendre"), 12.5, true, Color32::from_white_alpha(200), width).bottom() + 6.0 } else { art.top() + 4.0 };
        let title = ui::paragraph(&p, pos2(x, top), &game.title, size, true, Color32::WHITE, width, 2);
        let played = self.cfg.stats.get(&game.key).filter(|s| s.secs > 0).map(|s| crate::screens::duration(s.secs)).unwrap_or_default();
        text(&p, title.left_bottom() + vec2(0.0, 5.0), Align2::LEFT_TOP, &played, 13.0, false, Color32::from_white_alpha(210), width);
    }

    /// Lance le programme d'une case. Le chemin vient du joueur seul : un accueil importé n'en contient jamais.
    #[cfg(not(target_os = "android"))]
    pub fn open_program(&mut self, path: &Path) {
        if !path.is_file() {
            return self.toast(tr!("Programme introuvable : {0}", path.display()));
        }
        let done = if cfg!(windows) {
            crate::sheet::open_folder(path) // l'Explorateur ouvre aussi un raccourci
        } else if path.extension().is_some_and(|e| e == "desktop") {
            crate::engines::quiet("gio").arg("launch").arg(path).spawn().map(drop)
        } else {
            std::process::Command::new(path).spawn().map(drop)
        };
        if let Err(e) = done {
            self.toast(e.to_string());
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn program_chosen(&mut self, path: PathBuf) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().chars().take(30).collect::<String>();
        match self.art_for.take().and_then(|key| self.cfg.style.pieces.iter_mut().find(|p| p.key() == key)) {
            Some(p) => (p.path, p.text) = (path, name),
            None => {
                self.add_piece(What::Program, &name, [1, 1]);
                if let Some(p) = self.cfg.style.pieces.last_mut() {
                    p.path = path;
                }
            }
        }
        self.save();
    }

    // ---- défaire ----

    /// En mode édition, chaque état de l'accueil est retenu.
    pub fn remember(&mut self) {
        if self.undo.last() != Some(&self.cfg.style) {
            self.undo.push(self.cfg.style.clone());
            if self.undo.len() > 30 {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo_last(&mut self) {
        if self.undo.len() > 1 {
            self.undo.pop();
            if let Some(before) = self.undo.last() {
                self.cfg.style = before.clone();
            }
            self.grid_held = None;
            self.restyle();
            self.save();
        }
    }

    // ---- plusieurs accueils ----

    pub fn kept(&self) -> Kept {
        let name = self.cfg.homes.iter().find(|h| h.id == self.cfg.home).map(|h| h.name.clone()).unwrap_or_default();
        let mut style = self.cfg.style.clone();
        style.themes.clear();
        Kept { name, dark: self.cfg.dark, style, songs: self.cfg.menu_songs.clone() }
    }

    fn keep_home(&self) -> Result<(), String> {
        let file = kept_file(&self.dir, self.cfg.home);
        let bytes = serde_json::to_vec(&self.kept()).map_err(|e| e.to_string())?;
        fs::create_dir_all(file.parent().unwrap_or(&self.dir)).and_then(|()| write_atomic(&file, &bytes)).map_err(|e| e.to_string())
    }

    fn wear_home(&mut self, id: u32, kept: Kept) {
        let themes = std::mem::take(&mut self.cfg.style.themes);
        (self.cfg.home, self.cfg.dark, self.cfg.style) = (id, kept.dark, kept.style);
        self.cfg.style.themes = themes;
        if !kept.songs.is_empty() {
            self.cfg.menu_songs = kept.songs;
        }
        self.settle_home();
        self.save();
    }

    /// L'accueil porté a changé : tout ce qui en était lu est relu.
    pub fn settle_home(&mut self) {
        (self.folder_open, self.grid_held, self.grid_focus, self.arranging) = (None, None, None, None);
        (self.grid_x, self.grid_goal) = (0.0, 0.0);
        self.undo.clear();
        self.arts.clear();
        self.part_art.clear();
        self.backdrop = None;
        self.restart_menu_music();
        self.load_backdrop();
        self.load_part_art();
        self.refresh_fonts();
        crate::sounds::read_mine(self.source("interface").join("interface"));
        self.restyle();
    }

    /// Passe à un autre accueil ; celui d'avant est gardé tel quel.
    pub fn switch_home(&mut self, id: u32) {
        if id == self.cfg.home {
            return;
        }
        let read = || -> Result<Kept, String> { serde_json::from_slice(&fs::read(kept_file(&self.dir, id)).map_err(|e| e.to_string())?).map_err(|e| e.to_string()) };
        // Rien n'est quitté tant que celui du moment n'est pas écrit et l'autre lu.
        match self.keep_home().and_then(|()| read()) {
            Ok(kept) => self.wear_home(id, kept),
            Err(e) => self.toast(tr!("Accueil illisible : {0}", e)),
        }
    }

    pub fn next_home(&self) -> u32 {
        (1..).find(|n| !self.cfg.homes.iter().any(|h| h.id == *n) && !home_dir(&self.dir, *n).exists() && !kept_file(&self.dir, *n).exists()).unwrap_or(1)
    }

    fn name_home(&mut self) {
        if self.cfg.homes.is_empty() {
            self.cfg.homes.push(HomeRef { id: self.cfg.home, name: tr!("Mon accueil").into() });
        }
    }

    /// Un nouvel accueil, copie de celui du moment (`copy`) ou d'origine.
    pub fn new_home(&mut self, copy: bool) {
        self.name_home();
        let id = self.next_home();
        let (from, to) = (self.look_dir(), home_dir(&self.dir, id));
        let copied = || -> std::io::Result<()> {
            fs::create_dir_all(&to)?;
            for (name, path) in files(&from).into_iter().filter(|_| copy) {
                let to = to.join(name);
                fs::create_dir_all(to.parent().unwrap_or(&self.dir))?;
                fs::copy(path, to)?;
            }
            if copy && from.join(SONG).is_file() {
                fs::copy(from.join(SONG), to.join(SONG))?;
            }
            Ok(())
        };
        if let Err(e) = copied().map_err(|e| e.to_string()).and_then(|()| self.keep_home()) {
            return self.toast(e);
        }
        let kept = if copy { self.kept() } else { Kept { dark: self.cfg.dark, ..Default::default() } };
        self.cfg.homes.push(HomeRef { id, name: tr!("Accueil {0}", self.cfg.homes.len() + 1) });
        self.wear_home(id, kept);
    }

    /// Retire un accueil que l'on ne porte pas. Celui d'origine partage le dossier de Decompii : il reste.
    fn remove_home(&mut self, id: u32) {
        if id == self.cfg.home || id == 0 {
            return;
        }
        self.cfg.homes.retain(|h| h.id != id);
        let _ = fs::remove_dir_all(home_dir(&self.dir, id));
        let _ = fs::remove_file(kept_file(&self.dir, id));
        self.save();
    }

    pub fn export_home(&mut self, to: Option<PathBuf>) {
        #[cfg(not(target_os = "android"))]
        let Some(to) = to else { return self.pick(Pick::HomeOut) };
        #[cfg(target_os = "android")]
        let to = to.unwrap_or_else(|| self.dir.join("accueil-decompii.zip"));
        let (mut kept, home) = (self.kept(), self.look_dir());
        tame(&mut kept.style);
        kept.style.scene = style::given(kept.style.scene);
        kept.songs.clear();
        self.background(async move {
            let work = move || {
                write_home(&home, &kept, &to)?;
                #[cfg(target_os = "android")]
                {
                    crate::android::call("exporter", &[&to.to_string_lossy()]);
                    Ok(tr!("Choisis où ranger la copie").to_string())
                }
                #[cfg(not(target_os = "android"))]
                Ok(tr!("Accueil enregistré dans {0}", to.display()))
            };
            Some(Event::Home(tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string()))))
        });
    }

    /// Un accueil reçu s'ajoute aux autres : le tien n'est jamais remplacé.
    pub fn import_home(&mut self, from: PathBuf) {
        let id = self.next_home();
        let home = home_dir(&self.dir, id);
        if let Err(e) = fs::create_dir_all(&home) {
            return self.toast(e.to_string());
        }
        self.background(async move { tokio::task::spawn_blocking(move || Event::HomeRead(id, read_home(&from, &home).map(Box::new))).await.ok() });
    }

    /// Ce qui s'achète ou se gagne ne vient pas avec l'accueil d'un autre : ni un décor de la boutique, ni un badge.
    fn own(&self, style: &mut Style) {
        let (scene, pass) = (style.scene, &self.cfg.pass);
        let had = |t: &style::Theme| t.form.as_ref().is_some_and(|f| f.scene == scene) && (crate::boutique::free(t) || pass.bought(&t.name));
        if style::given(scene) != scene && !style::shop_themes().iter().any(had) {
            style.scene = 0;
        }
        style.pieces.retain(|p| p.what != What::Badge || p.text.parse().is_ok_and(|n: usize| pass.badges.contains_key(&n)));
    }

    pub fn home_read(&mut self, id: u32, mut kept: Result<Box<Kept>, String>) {
        self.name_home();
        if let Ok(kept) = &mut kept {
            self.own(&mut kept.style);
        }
        match kept.and_then(|kept| self.keep_home().map(|()| kept)) {
            Ok(kept) => {
                let name = if kept.name.trim().is_empty() { tr!("Accueil {0}", self.cfg.homes.len() + 1) } else { kept.name.clone() };
                self.toast(tr!("Accueil ajouté : {0}", name));
                self.cfg.homes.push(HomeRef { id, name });
                self.wear_home(id, *kept);
            }
            Err(e) => {
                let _ = fs::remove_dir_all(home_dir(&self.dir, id)); // le dossier neuf de cet import, et rien d'autre
                self.toast(tr!("Accueil illisible : {0}", e));
            }
        }
    }

    /// Un morceau à soi, joué dans les menus à la place de ceux des jeux.
    pub fn take_song(&mut self, path: &Path) {
        if fs::File::open(path).ok().and_then(|f| rodio::Decoder::try_from(f).ok()).is_none() {
            return self.toast(tr!("Cette musique est illisible"));
        }
        let to = self.source(SONG).join(SONG);
        self.restart_menu_music(); // Windows ne remplace pas un fichier en cours de lecture
        let part = to.with_extension("part");
        if let Err(e) = fs::copy(path, &part).and_then(|_| fs::rename(&part, &to)) {
            return self.toast(e.to_string());
        }
        self.cfg.menu_songs = vec![(crate::jukebox::OWN.into(), 0)];
        self.cfg.style.music = true;
        self.restart_menu_music();
        self.save();
    }

    // ---- police ----

    pub fn refresh_fonts(&self) {
        crate::fonts(&self.ctx, self.cfg.style.font, &self.source("police.ttf"));
    }

    pub fn take_font(&mut self, path: &Path) {
        let bytes = fs::read(path).unwrap_or_default();
        if !font_ok(&bytes) {
            return self.toast(tr!("Cette police ne se lit pas : il faut un fichier .ttf ou .otf"));
        }
        if let Err(e) = write_atomic(&self.source("police.ttf").join("police.ttf"), &bytes) {
            return self.toast(e.to_string());
        }
        self.set_font(2);
        self.save();
    }

    pub fn set_font(&mut self, font: u8) {
        self.cfg.style.font = font;
        self.refresh_fonts();
    }

    // ---- pages ----

    /// Une ligne de la page d'une case : son titre, et où poser ses boutons.
    pub fn case_row(&self, ui: &Ui, space: Rect, y: &mut f32, label: &str, tall: f32) -> Rect {
        let r = Rect::from_min_size(pos2(space.left(), *y), vec2(space.width(), tall));
        *y += tall + 10.0;
        gradient(ui.painter(), r, 20.0, self.ux.pal.plate);
        text(ui.painter(), pos2(r.left() + 22.0, r.top() + 30.0), Align2::LEFT_CENTER, label, 16.0, true, self.ux.pal.text, 130.0);
        r
    }

    /// Un nuancier : sans couleur (si `none`), les teintes, et un code à soi. Rend le choix s'il a changé.
    pub fn picker(&mut self, ui: &mut Ui, r: Rect, salt: &str, now: Option<Color32>, none: bool) -> Option<Option<Color32>> {
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        let step = ((r.width() - 150.0 - 150.0) / (HUES + 2) as f32).min(42.0);
        let mut chosen = None;
        for tone in 0..TONES {
            for hue in 0..=HUES + 1 {
                let c = pos2(r.left() + 150.0 + (hue as f32 + 0.5) * step, r.top() + 24.0 + tone as f32 * 34.0);
                let color = match hue {
                    0 if tone > 0 || !none => continue,
                    0 => None,
                    h => Some(swatch(h - 1, tone)),
                };
                let spot = Rect::from_center_size(c, vec2(step.min(34.0), 32.0));
                let label = color.map_or(tr!("Couleur d'origine").to_string(), to_hex);
                let resp = self.ux.hit(ui, spot, Id::unique((salt, hue, tone)), &label);
                match color {
                    Some(color) => _ = p.circle_filled(c, 12.0, color),
                    None => {
                        p.circle_stroke(c, 11.0, Stroke::new(2.0, pal.muted));
                        p.line_segment([c + vec2(-7.0, 7.0), c + vec2(7.0, -7.0)], Stroke::new(2.0, pal.muted));
                    }
                }
                if now == color {
                    p.circle_stroke(c, 15.0, Stroke::new(2.5, pal.text));
                }
                if resp.has_focus() {
                    self.ux.ring(ui, spot.shrink(2.0), 15.0);
                }
                if resp.clicked() {
                    chosen = Some(color);
                }
            }
        }
        // Son code exact, à taper ou à recopier d'ailleurs.
        let field = Rect::from_min_size(pos2(r.right() - 136.0, r.center().y - 19.0), vec2(120.0, 38.0));
        self.code_field(ui, field, salt, now).map(Some).or(chosen)
    }

    /// Le code d'une couleur, à taper ; rend la couleur quand il en donne une autre.
    pub fn code_field(&mut self, ui: &mut Ui, field: Rect, salt: &str, now: Option<Color32>) -> Option<Color32> {
        let id = Id::unique((salt, "code"));
        let shown = now.map(to_hex).unwrap_or_default();
        let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone());
        self.ux.field(ui, field, id, &mut typed, "#RRGGBB", 7);
        let typing = ui.memory(|m| m.has_focus(id)) || self.ux.typing.as_ref().is_some_and(|t| t.id == id);
        let chosen = from_hex(&typed).filter(|c| Some(*c) != now);
        ui.data_mut(|d| if typing { _ = d.insert_temp(id, typed) } else { _ = d.remove_temp::<String>(id) });
        chosen
    }

    /// « Ajouter » : tout ce qu'on peut poser sur la grille.
    pub fn add_page(&mut self, ui: &mut Ui, space: Rect) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let title = text(&p, space.min + vec2(4.0, 4.0), Align2::LEFT_TOP, tr!("Ajouter à l'accueil"), 28.0, true, pal.text, space.width());
        let mut y = text(&p, title.left_bottom() + vec2(0.0, 6.0), Align2::LEFT_TOP, tr!("Chaque case se déplace, change de taille et se règle ensuite."), 15.0, false, pal.muted, space.width()).bottom() + 18.0;
        let tile = self.tile_choices(ui, space, &mut y, None, None);
        let mut chosen = None;
        y += 10.0;
        let mut all: Vec<(String, &str, Color32, What, &str, [u8; 2])> = vec![
            (tr!("Image ou GIF").into(), tr!("Un décor à toi, animé si tu veux"), ui::TEAL, What::Picture, "", [2, 2]),
            (tr!("Titre").into(), tr!("Quelques mots pour nommer un coin de l'accueil"), ui::AMBER, What::Title, "", [3, 1]),
            (tr!("Dernier jeu").into(), tr!("Reprends ta partie, en grand"), ui::CORAL, What::Last, "", [2, 1]),
            (tr!("Joués récemment").into(), tr!("Un dossier qui se remplit tout seul"), ui::IRIS, What::Recent, "", [1, 1]),
            (tr!("Favoris").into(), tr!("Un dossier qui se remplit tout seul"), ui::CORAL, What::Loved, "", [1, 1]),
            (tr!("Étagère").into(), tr!("Tes boîtes debout, qui défilent"), ui::AMBER, What::Shelf, "", [4, 1]),
            (tr!("Jeu au hasard").into(), tr!("Pour découvrir un jeu oublié"), ui::AMBER, What::Lucky, "", [1, 1]),
        ];
        for (id, name) in crate::widgets::WIDGETS {
            all.push((crate::langue::t(name).into(), tr!("Widget"), ui::GREEN, What::Widget, id, [2, 1]));
        }
        for (name, _, color) in shortcuts() {
            all.push((crate::langue::t(name).into(), tr!("Raccourci"), color, What::Shortcut, name, [1, 1]));
        }
        let columns = 3;
        let wide = (space.width() - 12.0 * (columns - 1) as f32) / columns as f32;
        let mut k = 0usize;
        let mut card = |app: &mut App, ui: &mut Ui, id: &str, name: &str, hint: &str, color: Color32| {
            let r = Rect::from_min_size(pos2(space.left() + (k % columns) as f32 * (wide + 12.0), y + (k / columns) as f32 * 84.0), vec2(wide, 74.0));
            k += 1;
            let resp = app.ux.hit(ui, r, Id::unique(("poser", id, name)), name);
            let (r, on) = app.stir(ui, r, &resp);
            app.unfold(&mut ui.new_child(UiBuilder::new().max_rect(space)), space, r, |app, ui| {
                let p = ui.painter();
                gradient(p, r, 20.0, pal.plate);
                app.gleam(ui, r, &resp);
                // Le « + » fait un quart de tour quand on arrive dessus.
                let c = r.left_center() + vec2(34.0, 0.0);
                p.circle_filled(c, 18.0 + 2.0 * on, color);
                for turn in [0.0, 1.0] {
                    let arm = eframe::egui::Vec2::angled((turn + on) * std::f32::consts::FRAC_PI_2) * 7.0;
                    p.line_segment([c - arm, c + arm], eframe::egui::Stroke::new(3.0, INK));
                }
                text(p, r.min + vec2(66.0, 15.0), Align2::LEFT_TOP, name, 16.0, true, pal.text, wide - 80.0);
                text(p, r.min + vec2(66.0, 40.0), Align2::LEFT_TOP, hint, 13.0, false, pal.muted, wide - 80.0);
                if resp.has_focus() {
                    app.ux.ring(ui, r, 20.0);
                }
            });
            resp.clicked()
        };
        let draw = card(self, ui, "dessin", tr!("Dessin"), tr!("Crée ton image, pixel par pixel"), pal.accent);
        for (name, hint, color, what, words, size) in &all {
            if card(self, ui, words, name, hint, *color) {
                chosen = Some((*what, words.to_string(), *size));
            }
        }
        let folder = card(self, ui, "dossier", tr!("Nouveau dossier"), tr!("Range plusieurs jeux dans une case"), pal.accent);
        #[cfg(not(target_os = "android"))]
        let program = card(self, ui, "programme", tr!("Programme"), tr!("Ouvre un autre logiciel d'ici"), pal.second);
        y += k.div_ceil(columns) as f32 * 84.0;
        self.badge_choices(ui, space, &mut y);
        ui.allocate_space(vec2(1.0, y + 10.0 - space.top()));
        if let Some(n) = tile {
            self.drop_piece(What::Tile, n, [2, 2]);
        }
        if draw {
            self.open_drawing("");
        }
        if folder {
            self.new_folder();
        }
        #[cfg(not(target_os = "android"))]
        if program {
            self.art_for = None;
            self.pick(Pick::Program);
        }
        if let Some((what, words, size)) = chosen {
            let key = self.add_piece(what, &words, size);
            if what == What::Picture {
                self.art_for = Some(format!("allure:{key}"));
                self.pick(Pick::PartArt);
            }
        }
    }

    /// La page d'une case : sa taille, son allure, son image, ses couleurs.
    pub fn case_page(&mut self, ui: &mut Ui, space: Rect, key: &str) {
        let games = self.games.clone();
        let game = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k));
        let piece = self.piece(key).cloned();
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let before = self.cfg.style.clone();
        let name = self.case_name(key);
        let title = text(&p, space.min + vec2(4.0, 4.0), Align2::LEFT_TOP, &name, 28.0, true, pal.text, space.width());
        let mut y = text(&p, title.left_bottom() + vec2(0.0, 6.0), Align2::LEFT_TOP, tr!("Chaque choix s'applique aussitôt. Échap pour revenir à l'accueil."), 15.0, false, pal.muted, space.width()).bottom() + 18.0;
        let kind = |on| if on { Kind::Primary } else { Kind::Plain };
        let step = ((space.width() - 160.0) / 5.0).min(176.0);
        let slot = |r: Rect, i: usize| Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * step, r.top() + 11.0), vec2(step - 10.0, 38.0));

        for (axis, label, most) in [(0, tr!("Largeur"), 6u8), (1, tr!("Hauteur"), 4)] {
            let r = self.case_row(ui, space, &mut y, label, 60.0);
            let now = self.case_size(key);
            for n in 1..=most {
                let at = Rect::from_min_size(pos2(r.left() + 150.0 + (n - 1) as f32 * 74.0, r.top() + 11.0), vec2(64.0, 38.0));
                if self.ux.button(ui, at, Id::unique(("taille case", axis, n)), &n.to_string(), kind(now[axis] == n)) {
                    let mut size = now;
                    size[axis] = n;
                    if size == [1, 1] { _ = self.cfg.style.spans.remove(key) } else { _ = self.cfg.style.spans.insert(key.into(), size) }
                }
            }
        }

        if let Some(game) = game {
            let art = self.cfg.style.arts.get(key).cloned().unwrap_or_default();
            let r = self.case_row(ui, space, &mut y, tr!("Image"), 60.0);
            for (i, name) in [tr!("Automatique"), tr!("Icône"), tr!("Boîte"), tr!("Jaquette"), tr!("Mon image…")].into_iter().enumerate() {
                if self.ux.button(ui, slot(r, i), Id::unique(("allure", i)), name, kind(art.mode as usize == i)) {
                    if i == 4 {
                        self.art_for = Some(format!("allure:{key}"));
                        self.pick(Pick::PartArt);
                    } else {
                        self.cfg.style.arts.entry(key.into()).or_default().mode = i as u8;
                    }
                }
            }
            let r = self.case_row(ui, space, &mut y, tr!("Nom"), 60.0);
            if self.ux.button(ui, slot(r, 0), Id::unique("nom affiché"), tr!("Affiché"), kind(art.named)) {
                self.cfg.style.arts.entry(key.into()).or_default().named ^= true;
            }
            if self.ux.button(ui, slot(r, 1).union(slot(r, 2)), Id::unique("jaquette en fond"), tr!("Mettre sa jaquette en fond"), Kind::Plain) {
                self.cover_as_backdrop(game);
            }
            let r = self.case_row(ui, space, &mut y, tr!("Cadre"), 118.0);
            if let Some(c) = self.picker(ui, r, "cadre", art.tint.map(rgb), true) {
                self.cfg.style.arts.entry(key.into()).or_default().tint = c.map(|c| [c.r(), c.g(), c.b()]);
            }
            let now = (art.mode == 5).then_some(art.image as usize);
            if let Some(n) = self.tile_choices(ui, space, &mut y, Some(game), now) {
                let art = self.cfg.style.arts.entry(key.into()).or_default();
                (art.mode, art.image) = (5, n as u32);
            }
            y = self.box_choices(ui, space, y, game);
        }

        if let Some(piece) = &piece {
            let mut new = piece.clone();
            if matches!(piece.what, What::Title | What::Program) {
                let r = self.case_row(ui, space, &mut y, tr!("Nom"), 60.0);
                self.ux.field(ui, slot(r, 0).union(slot(r, 2)), Id::unique("texte case"), &mut new.text, tr!("Ton texte"), 40);
                #[cfg(not(target_os = "android"))]
                if piece.what == What::Program && self.ux.button(ui, slot(r, 3), Id::unique("autre programme"), tr!("Programme…"), Kind::Plain) {
                    self.art_for = Some(key.into());
                    self.pick(Pick::Program);
                }
            }
            if matches!(piece.what, What::Picture | What::Program | What::Shortcut | What::Lucky) {
                let r = self.case_row(ui, space, &mut y, tr!("Image"), 60.0);
                if self.ux.button(ui, slot(r, 0), Id::unique("image case"), tr!("Choisir…"), Kind::Primary) {
                    self.art_for = Some(format!("allure:{key}"));
                    self.pick(Pick::PartArt);
                }
                if piece.what == What::Picture {
                    for (i, (name, fill)) in [(tr!("Entière"), false), (tr!("Plein cadre"), true)].into_iter().enumerate() {
                        if self.ux.button(ui, slot(r, 1 + i), Id::unique(("cadrage", i)), name, kind(piece.fill == fill)) {
                            new.fill = fill;
                        }
                    }
                } else if piece.image > 0 && self.ux.button(ui, slot(r, 1), Id::unique("sans image"), tr!("Retirer l'image"), Kind::Plain) {
                    new.image = 0;
                }
            }
            if piece.what == What::Picture && !piece.fill {
                let r = self.case_row(ui, space, &mut y, tr!("Taille"), 60.0);
                for (i, name) in ["100 %", "75 %", "50 %"].into_iter().enumerate() {
                    if self.ux.button(ui, slot(r, i), Id::unique(("taille image", i)), name, kind(piece.small as usize == i)) {
                        new.small = i as u8;
                    }
                }
                let r = self.case_row(ui, space, &mut y, tr!("Rotation"), 60.0);
                for (i, (name, by)) in [("− 15°", 345), ("+ 15°", 15)].into_iter().enumerate() {
                    if self.ux.button(ui, slot(r, i * 2), Id::unique(("pencher", i)), name, Kind::Plain) {
                        new.turn = (piece.turn + by) % 360;
                    }
                }
                if self.ux.button(ui, slot(r, 1), Id::unique("droite"), &format!("{}°", piece.turn), kind(piece.turn == 0)) {
                    new.turn = 0;
                }
                if self.ux.button(ui, slot(r, 3), Id::unique("miroir"), tr!("Miroir"), kind(piece.flip)) {
                    new.flip ^= true;
                }
            }
            if piece.what == What::Badge {
                let r = self.case_row(ui, space, &mut y, tr!("Cadre"), 60.0);
                for (i, name) in [tr!("Automatique"), tr!("Aucun"), tr!("Écrin")].into_iter().enumerate() {
                    if self.ux.button(ui, slot(r, i), Id::unique(("écrin", i)), name, kind(piece.small as usize == i)) {
                        new.small = i as u8;
                    }
                }
            }
            if piece.what == What::Shelf {
                let r = self.case_row(ui, space, &mut y, tr!("Jeux"), 60.0);
                for (i, (name, from)) in [(tr!("Tous"), ""), (tr!("Récents"), "recents"), (tr!("Favoris"), "favoris")].into_iter().enumerate() {
                    if self.ux.button(ui, slot(r, i), Id::unique(("jeux étagère", i)), name, kind(piece.text == from)) {
                        new.text = from.into();
                    }
                }
            }
            if !matches!(piece.what, What::Picture | What::Widget | What::Last | What::Badge) {
                let r = self.case_row(ui, space, &mut y, tr!("Couleur"), 118.0);
                if let Some(c) = self.picker(ui, r, "couleur case", piece.tint.map(rgb), true) {
                    new.tint = c.map(|c| [c.r(), c.g(), c.b()]);
                }
            }
            if let Some(p) = self.cfg.style.pieces.iter_mut().find(|p| p.id == piece.id)
                && new != *piece
            {
                *p = new;
            }
        }

        // Ce que toutes les cases ont en commun : nom, image, forme, mouvement, transparence.
        let mut art = self.cfg.style.arts.get(key).cloned().unwrap_or_default();
        let (tile, old) = (["console:", "rubrique:"].iter().any(|k| key.starts_with(k)), art.clone());
        if game.is_some() || key.starts_with("console:") {
            let r = self.case_row(ui, space, &mut y, tr!("Renommer"), 60.0);
            self.ux.field(ui, slot(r, 0).union(slot(r, 2)), Id::unique("nom à soi"), &mut art.name, &name, 40);
        }
        if tile {
            let r = self.case_row(ui, space, &mut y, tr!("Image"), 60.0);
            if self.ux.button(ui, slot(r, 0), Id::unique("image d'origine"), tr!("D'origine"), kind(art.mode != 4)) {
                art.mode = 0;
            }
            if self.ux.button(ui, slot(r, 1), Id::unique("image de tuile"), tr!("Mon image…"), kind(art.mode == 4)) {
                self.art_for = Some(format!("allure:{key}"));
                self.pick(Pick::PartArt);
            }
        }
        if game.is_some() || tile || piece.as_ref().is_some_and(|p| matches!(p.what, What::Picture | What::Program | What::Shortcut | What::Lucky)) {
            let r = self.case_row(ui, space, &mut y, tr!("Dessin"), 60.0);
            if self.ux.button(ui, slot(r, 0), Id::unique("dessiner"), tr!("Dessiner…"), Kind::Plain) {
                self.open_drawing(key);
            }
        }
        if key.starts_with("console:") || piece.as_ref().is_some_and(|p| p.what == What::Widget) {
            let r = self.case_row(ui, space, &mut y, tr!("Couleur"), 118.0);
            if let Some(c) = self.picker(ui, r, "couleur tuile", art.tint.map(rgb), true) {
                art.tint = c.map(|c| [c.r(), c.g(), c.b()]);
            }
        }
        if !piece.as_ref().is_some_and(|p| p.what == What::Picture && !p.fill || p.what == What::Badge) {
            let r = self.case_row(ui, space, &mut y, tr!("Forme"), 60.0);
            for (i, name) in [tr!("Comme les autres"), tr!("Arrondie"), tr!("Carrée"), tr!("Très ronde"), tr!("Cercle")].into_iter().enumerate() {
                if self.ux.button(ui, slot(r, i), Id::unique(("forme case", i)), name, kind(art.shape as usize == i)) {
                    art.shape = i as u8;
                }
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Mouvement"), 60.0);
        for (i, name) in [tr!("Aucun"), tr!("Respire"), tr!("Flotte"), tr!("Reflet")].into_iter().enumerate() {
            if self.ux.button(ui, slot(r, i), Id::unique(("mouvement case", i)), name, kind(art.motion as usize == i)) {
                art.motion = i as u8;
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Opacité"), 60.0);
        for (i, name) in ["100 %", "75 %", "50 %", "25 %"].into_iter().enumerate() {
            if self.ux.button(ui, slot(r, i), Id::unique(("opacité case", i)), name, kind(art.clear as usize == i)) {
                art.clear = i as u8;
            }
        }
        if art != old {
            self.cfg.style.arts.insert(key.into(), art);
        }

        let r = self.case_row(ui, space, &mut y, "", 60.0);
        let mut at = 0;
        if key.starts_with("rubrique:") {
            if self.ux.button(ui, slot(r, 0).union(slot(r, 1)), Id::unique("ouvrir dossier case"), tr!("Jeux et couleur du dossier"), Kind::Plain) {
                return self.open_part(key);
            }
            at = 2;
        }
        if self.ux.button(ui, slot(r, at), Id::unique("retirer case"), tr!("Retirer"), Kind::Plain) {
            self.grid_remove(key);
            self.home_editing = None;
        }
        if self.ux.button(ui, slot(r, at + 1), Id::unique("case finie"), tr!("Terminé"), Kind::Primary) {
            self.close_home_edit();
        }
        if at == 0 && self.ux.button(ui, slot(r, 2).union(slot(r, 3)), Id::unique("même allure"), tr!("Même allure pour toutes"), Kind::Plain) {
            self.spread(key);
        }
        ui.allocate_space(vec2(1.0, y + 10.0 - space.top()));
        if before != self.cfg.style {
            self.save();
        }
    }

    /// Donne la forme, le mouvement, la transparence et la couleur de cette case à toutes celles de sa sorte.
    fn spread(&mut self, key: &str) {
        let style = &mut self.cfg.style;
        let art = style.arts.get(key).cloned().unwrap_or_default();
        let sort = key.split_inclusive(':').next().unwrap_or(key);
        for k in style.grid.iter().filter(|k| k.starts_with(sort)) {
            let a = style.arts.entry(k.clone()).or_default();
            (a.shape, a.motion, a.clear, a.tint) = (art.shape, art.motion, art.clear, art.tint);
        }
        self.save();
        self.toast(tr!("Même allure pour toutes les cases de cette sorte"));
    }

    /// Les autres jaquettes du jeu trouvées en ligne, et la sienne. Rend le bas de la page.
    fn box_choices(&mut self, ui: &mut Ui, space: Rect, y: f32, game: &Game) -> f32 {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let head = text(&p, pos2(space.left() + 4.0, y + 8.0), Align2::LEFT_TOP, tr!("Jaquette"), 20.0, true, pal.text, 300.0);
        let mut y = head.bottom() + 12.0;
        let now = self.cfg.boxes.get(&game.key).cloned();
        let button = |i: usize| Rect::from_min_size(pos2(space.left() + i as f32 * 210.0, y), vec2(200.0, 40.0));
        if self.ux.button(ui, button(0), Id::unique("jaquette d'origine"), tr!("D'origine"), if now.is_none() { Kind::Primary } else { Kind::Plain }) {
            self.set_box(game, None);
        }
        if self.ux.button(ui, button(1), Id::unique("jaquette à soi"), tr!("Mon image…"), if now.as_deref().is_some_and(|u| !u.starts_with("https://")) { Kind::Primary } else { Kind::Plain }) {
            self.art_for = Some(format!("boite:{}", game.key));
            self.pick(Pick::PartArt);
        }
        y += 54.0;
        let urls = if self.cfg.fetch_covers { crate::covers::choices(game) } else { vec![] };
        let (y, taken) = self.picture_rows(ui, space, y, 150.0, &urls, tr!("Cette jaquette"), now.as_deref());
        if let Some(i) = taken {
            self.set_box(game, Some(urls[i].clone()));
        }
        self.iidb_choices(ui, space, y, game)
    }

    /// Des images en ligne à choisir, de la même hauteur, ligne après ligne. Rend le bas, et celle qui est prise.
    #[allow(clippy::too_many_arguments)]
    pub fn picture_rows(&mut self, ui: &mut Ui, space: Rect, mut y: f32, tall: f32, urls: &[String], word: &str, now: Option<&str>) -> (f32, Option<usize>) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let (mut x, mut taken) = (space.left(), None);
        for (i, url) in urls.iter().enumerate() {
            let key = format!("choix:{url}");
            if !self.covers.contains_key(&key) {
                self.want_picture(key.clone(), vec![url.clone()], None);
            }
            // Celles qui n'existent pas ne laissent pas de trou.
            let Some(Some((tex, size))) = self.covers.get(&key).map(|c| c.as_ref().map(|c| (c.tex.id(), c.tex.resolution_vec2()))) else { continue };
            self.cover_uses.insert(key, std::time::Instant::now());
            let wide = (tall * size.x / size.y).min(space.width());
            if x + wide > space.right() && x > space.left() {
                (x, y) = (space.left(), y + tall + 14.0);
            }
            let r = Rect::from_min_size(pos2(x, y), vec2(wide, tall));
            x += wide + 14.0;
            let resp = self.ux.hit(ui, r, Id::unique((word, url)), word);
            ui::picture(&p, r, 10.0, tex, ui::FULL, Color32::WHITE);
            if now == Some(url) {
                p.rect_stroke(r, 10.0, Stroke::new(3.0, pal.accent), StrokeKind::Outside);
            }
            if resp.has_focus() {
                self.ux.ring(ui, r, 10.0);
            }
            if resp.clicked() {
                taken = Some(i);
            }
        }
        (if x > space.left() { y + tall + 20.0 } else { y }, taken)
    }

    /// La jaquette choisie pour ce jeu : une adresse, un fichier à soi, ou celle d'origine.
    fn set_box(&mut self, game: &Game, url: Option<String>) {
        match url {
            Some(url) => drop(self.cfg.boxes.insert(game.key.clone(), url)),
            None => drop(self.cfg.boxes.remove(&game.key)),
        }
        self.covers.remove(&game.key);
        self.save();
    }

    /// Une image à soi devient la jaquette du jeu, partout dans Decompii.
    pub fn take_box(&mut self, key: String, path: PathBuf) {
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let dest = self.dir.join("jaquettes").join(format!("{name}.jpg"));
        self.background(async move { tokio::task::spawn_blocking(move || Event::Box(key, style::import_art(&path, &dest).map(|_| dest))).await.ok() });
    }

    pub fn box_ready(&mut self, key: &str, file: Result<PathBuf, String>) {
        let games = self.games.clone();
        match file {
            Ok(file) => {
                if let Some(game) = games.iter().find(|g| g.key == key) {
                    self.set_box(game, Some(file.to_string_lossy().into()));
                }
            }
            Err(e) => self.toast(e),
        }
    }

    /// La jaquette du jeu, si elle est déjà sur le disque, et si c'est un boîtier déplié.
    pub fn cover_file(&self, game: &Game) -> Option<(PathBuf, bool)> {
        let own = self.cfg.boxes.get(&game.key).cloned();
        let first = own.or_else(|| crate::covers::urls(game).into_iter().next())?;
        let unfolded = crate::covers::unfolded(&first);
        let path = if first.starts_with("https://") { crate::covers::kept(&self.dir.join("images"), &first) } else { first.into() };
        path.is_file().then_some((path, unfolded))
    }

    fn cover_as_backdrop(&mut self, game: &Game) {
        match self.cover_file(game) {
            Some((path, _)) => {
                self.take_backdrop(path);
                self.cfg.style.back = Back::Picture;
            }
            None => self.toast(tr!("Ce jeu n'a pas encore de jaquette")),
        }
    }

    /// « Mes accueils » dans Personnaliser. Rend le bas de la page.
    pub fn homes_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let pal = self.ux.pal;
        self.name_home();
        let r = self.case_row(ui, space, &mut y, tr!("Créer"), 60.0);
        let slot = |r: Rect, i: usize| Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * 196.0, r.top() + 11.0), vec2(186.0, 38.0));
        if self.ux.button(ui, slot(r, 0), Id::unique("copier accueil"), tr!("Copier celui-ci"), Kind::Primary) {
            self.new_home(true);
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("accueil neuf"), tr!("Partir de zéro"), Kind::Plain) {
            self.new_home(false);
        }
        let r = self.case_row(ui, space, &mut y, tr!("Partager"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("exporter accueil"), tr!("Enregistrer celui-ci…"), Kind::Plain) {
            self.export_home(None);
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("importer accueil"), tr!("Ouvrir un accueil…"), Kind::Plain) {
            self.pick(Pick::HomeIn);
        }
        for home in self.cfg.homes.clone() {
            let on = home.id == self.cfg.home;
            let r = self.case_row(ui, space, &mut y, if on { tr!("Celui-ci") } else { "" }, 60.0);
            let mut name = home.name.clone();
            self.ux.field(ui, slot(r, 0).union(slot(r, 1)), Id::unique(("nom accueil", home.id)), &mut name, tr!("Nom de l'accueil"), 24);
            if name != home.name
                && let Some(h) = self.cfg.homes.iter_mut().find(|h| h.id == home.id)
            {
                h.name = name;
                self.save();
            }
            if on {
                continue;
            }
            if self.ux.button(ui, slot(r, 2), Id::unique(("porter accueil", home.id)), tr!("Utiliser"), Kind::Primary) {
                self.switch_home(home.id);
            }
            if home.id == 0 {
                continue;
            }
            // Un second appui confirme : ce que contient un accueil supprimé ne revient pas.
            let sure = self.confirm.as_deref() == Some(&format!("accueil:{}", home.id));
            if self.ux.button(ui, slot(r, 3), Id::unique(("supprimer accueil", home.id)), if sure { tr!("Vraiment ?") } else { tr!("Supprimer") }, Kind::Plain) {
                if sure {
                    self.confirm = None;
                    self.remove_home(home.id);
                } else {
                    self.confirm = Some(format!("accueil:{}", home.id));
                }
            }
        }
        let note = tr!("Un accueil garde ses cases, ses images, ses couleurs, sa police et ses sons. Un fichier partagé ne contient ni tes jeux ni tes programmes.");
        ui::paragraph(ui.painter(), pos2(space.left() + 4.0, y + 4.0), note, 14.0, false, pal.muted, space.width() - 8.0, 3).bottom() + 10.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn any_color_stays_readable() {
        let grid = (0..=HUES).flat_map(|h| (0..TONES).map(move |t| swatch(h, t)));
        let odd = ["#000000", "#FFFFFF", "#0000FF", "#FFFF00", "#7F0000"].map(|c| from_hex(c).unwrap());
        let all: Vec<Color32> = grid.chain(odd).collect();
        for &c in &all {
            let ink = legible(c);
            assert!(contrast(ink, INK) > 4.3, "{} : bouton {}", to_hex(c), contrast(ink, INK));
            for &base in &all {
                for dark in [true, false] {
                    let pal = ui::Pal::new(dark, ink, ink).tinted(base);
                    let worst = pal.plate.map(|b| contrast(pal.ink(ink), b)).into_iter().fold(99.0, f32::min);
                    assert!(worst > 3.3, "{} sur {} : {worst}", to_hex(c), to_hex(base));
                    assert!(pal.plate.iter().chain(&pal.bg).all(|b| contrast(pal.text, *b) > 7.0), "texte sur {}", to_hex(base));
                }
            }
        }
        assert_eq!(from_hex("#12aBff").map(to_hex).as_deref(), Some("#12ABFF"));
        assert!((turned_fit(eframe::egui::vec2(100.0, 50.0), eframe::egui::vec2(100.0, 100.0), std::f32::consts::FRAC_PI_2) - 1.0).abs() < 0.001);
        assert!(from_hex("#12").is_none() && from_hex("zzzzzz").is_none());
    }

    #[test]
    fn cases_of_any_size_never_overlap() {
        let sizes = [[1, 1], [2, 2], [1, 1], [1, 1], [3, 9], [1, 2], [1, 1]];
        for rows in 1..=6 {
            let (spots, owner) = lay(&sizes, rows);
            let mut seen = vec![0; sizes.len()];
            owner.iter().flatten().for_each(|&i| seen[i] += 1);
            for (i, [_, row, w, h]) in spots.iter().enumerate() {
                assert_eq!(seen[i], w * h, "case {i} à {rows} rangées");
                assert!(row + h <= rows);
            }
        }
        // Sans grande case, l'ancien rangement : colonne après colonne.
        assert_eq!(lay(&[[1, 1]; 5], 3).0, [[0, 0, 1, 1], [0, 1, 1, 1], [0, 2, 1, 1], [1, 0, 1, 1], [1, 1, 1, 1]]);
    }

    #[test]
    fn a_shared_home_comes_back_without_programs_or_stray_files() {
        let dir = std::env::temp_dir().join(format!("decompii-accueil-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (from, to) = (dir.join("de"), dir.join("vers"));
        fs::create_dir_all(from.join("fonds")).unwrap();
        fs::create_dir_all(&to).unwrap();
        for (name, words) in [("fonds/img-1", "image"), ("fond.jpg", "fond"), ("fonds/img-2", "retirée"), ("identite.key", "secret"), ("config.json", "secret"), ("fonds/theme-0.jpg", "autre")] {
            fs::write(from.join(name), words).unwrap();
        }
        let mut style = Style::default();
        style.pieces.push(Piece { id: 1, what: What::Program, path: "C:/calc.exe".into(), ..Default::default() });
        style.pieces.push(Piece { id: 2, what: What::Title, text: "Salut".into(), image: 1, ..Default::default() });
        style.back = Back::Picture;
        let file = dir.join("a.zip");
        write_home(&from, &Kept { name: "Le mien".into(), dark: true, style, songs: vec![] }, &file).unwrap();
        let kept = read_home(&file, &to).unwrap();
        assert_eq!((kept.name.as_str(), kept.style.pieces.len(), kept.style.pieces[0].text.as_str()), ("Le mien", 1, "Salut"));
        let mut got: Vec<String> = files(&to).into_iter().map(|f| f.0).collect();
        got.sort();
        assert_eq!(got, ["fond.jpg", "fonds/img-1"]);
        assert!(!to.join("identite.key").exists() && !to.join("config.json").exists());
        for bad in ["../fond.jpg", "fonds/../../x", "fonds/..", "interface/x.exe", "/fond.jpg", "fonds/a/b", "C:fond.jpg", "fonds\\x"] {
            assert!(!belongs(bad), "{bad}");
        }
        fs::write(&file, "rien").unwrap();
        assert!(read_home(&file, &to).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_badge_on_the_home_screen_survives_a_restart() {
        let badge = Piece { id: 4, what: What::Badge, text: "12".into(), ..Default::default() };
        let read: Piece = serde_json::from_str(&serde_json::to_string(&badge).unwrap()).unwrap();
        assert_eq!((read.key(), read.what, read.text.parse()), ("case:4".to_string(), What::Badge, Ok(12usize)));
        assert_eq!(crate::gacha::badge_name(12).0, "Mega Man");
    }

    #[test]
    fn own_pictures_keep_their_moves_and_get_free_numbers() {
        let dir = std::env::temp_dir().join(format!("decompii-images-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut gif = vec![];
        {
            let mut out = image::codecs::gif::GifEncoder::new(&mut gif);
            for c in [0u8, 255] {
                out.encode_frame(image::Frame::from_parts(image::RgbaImage::from_pixel(8, 8, image::Rgba([c, c, c, 255])), 0, 0, image::Delay::from_numer_denom_ms(120, 1))).unwrap();
            }
        }
        assert_eq!(frames(&gif, false).unwrap().len(), 2);
        assert_eq!(frames(&gif, true).unwrap().len(), 1);
        let path = dir.join("a.gif");
        fs::write(&path, &gif).unwrap();
        assert_eq!((take_image(&path, &dir), take_image(&path, &dir)), (Ok(1), Ok(2)));
        fs::write(&path, "faux").unwrap();
        assert!(take_image(&path, &dir).is_err());
        fs::remove_dir_all(dir).unwrap();
        assert!(font_ok(include_bytes!("../assets/fonts/rounded_medium.ttf")) && !font_ok(b"pas une police"));
    }
}
