//! Les packs de thème : un zip fait par quelqu'un d'autre (`pack.json`, une image de fond, des sons, une musique, une police,
//! un curseur), au format `.ibxpack` de Kame. Decompii n'en fournit aucun et n'en partage aucun. Chacun est rangé dans son
//! dossier, sans toucher aux fichiers du joueur, et devient un de ses thèmes.
use crate::style::{self, Back, Style, Theme};
use crate::{App, Event, covers, perso};
use eframe::egui::Color32;
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Le curseur du pack, à la place du numéro d'une image du joueur.
pub const POINTER: u32 = u32::MAX;

const MAX_FILE: u64 = 24 << 20;

/// Ce que le joueur avait choisi avant le pack, rendu quand il le quitte.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Before {
    font: u8,
    soft: u8,
    pointer_image: u32,
    songs: Vec<(String, usize)>,
}

fn folder(dir: &Path, pack: u32) -> PathBuf {
    dir.join("packs").join(pack.to_string())
}

/// Le dossier où prendre `name` (police, fond, musique, sons) : celui du pack porté s'il l'apporte, sinon celui de l'accueil.
pub fn place(dir: &Path, home: u32, style: &Style, name: &str) -> PathBuf {
    let own = folder(dir, style.pack);
    if style.pack != 0 && own.join(name).exists() { own } else { perso::home_dir(dir, home) }
}

/// Le premier fichier que ces noms désignent et que Decompii sait lire ; une liste vaut son premier.
fn named<'a>(from: &'a Value, keys: &[&str], exts: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| {
        let one = from.get(k)?;
        let all = one.as_array().map_or(std::slice::from_ref(one), Vec::as_slice);
        all.iter().filter_map(Value::as_str).find(|f| f.rsplit_once('.').is_some_and(|(_, e)| exts.contains(&e.to_lowercase().as_str())))
    })
}

const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const SOUNDS: [&str; 2] = ["wav", "mp3"];

/// Les couleurs de l'interface viennent du fond ; déjà sombre sous une interface sombre, ou clair sous une claire, il est moins voilé.
fn dress(theme: &mut Theme, img: &DynamicImage) {
    let small = img.thumbnail_exact(16, 16).to_luma8();
    let light = small.pixels().map(|p| p.0[0] as u32).sum::<u32>() / 256;
    if let Some(form) = &mut theme.form
        && (if theme.dark { light < 90 } else { light > 120 })
    {
        form.veil = 0;
    }
    if let Some([main, other]) = covers::duo(img) {
        let bytes = |c: Color32| [c.r(), c.g(), c.b()];
        (theme.own, theme.tone) = (Some([bytes(other), bytes(main)]), Some(bytes(main)));
    }
}

/// Lit un pack dans `to`, un dossier neuf. Les noms de l'archive ne servent qu'à y chercher : ceux du disque sont les nôtres.
fn read(from: &Path, to: &Path) -> Result<Theme, String> {
    let wrong = || tr!("ce fichier n'est pas un pack de thème").to_string();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(from).map_err(|e| e.to_string())?).map_err(|_| wrong())?;
    let list = (0..zip.len().min(4000)).filter_map(|i| zip.by_index(i).ok()?.name().ok().map(|n| n.to_string())).collect::<Vec<_>>();
    let head = list.iter().filter(|n| *n == "pack.json" || n.ends_with("/pack.json")).min_by_key(|n| n.len()).ok_or_else(wrong)?;
    let root = head.trim_end_matches("pack.json").to_string();
    let mut get = |name: &str| -> Option<Vec<u8>> {
        let mut bytes = vec![];
        zip.by_name(&format!("{root}{}", name.trim_start_matches("./"))).ok()?.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 <= MAX_FILE).then_some(bytes)
    };
    let pack: Value = serde_json::from_slice(&get("pack.json").ok_or_else(wrong)?).map_err(|_| wrong())?;
    let kind = pack["theme"].as_str().unwrap_or_default();
    let mut theme = style::for_pack(kind);
    theme.name = pack["name"].as_str().unwrap_or(tr!("Pack")).chars().take(40).collect();
    std::fs::create_dir_all(to.join("interface")).map_err(|e| e.to_string())?;
    let raw = to.join("brut");
    let mut some = false;

    let night = named(&pack["imagesDark"], &["background"], &PICTURES).filter(|_| theme.dark);
    if let Some(bytes) = night.or_else(|| named(&pack["images"], &["background"], &PICTURES)).and_then(&mut get)
        && std::fs::write(&raw, bytes).is_ok()
        && let Ok(img) = style::import_back(&raw, to, kind == "wii")
    {
        (theme.back, some) = (Back::Picture, true);
        dress(&mut theme, &img);
    }
    // Couleurs et habillage optionnels du pack : ils passent avant ceux tirés du fond.
    let hex = |v: &Value| v.as_str().and_then(perso::from_hex).map(|c| [c.r(), c.g(), c.b()]);
    let colors = &pack["colors"];
    if let (Some(a), Some(b)) = (hex(&colors["accent"]), hex(&colors["second"]).or_else(|| hex(&colors["accent"]))) {
        theme.own = Some([a, b]);
    }
    if let Some(tone) = hex(&colors["tone"]) {
        theme.tone = Some(tone);
    }
    if let Some(dark) = colors["dark"].as_bool().or_else(|| pack["dark"].as_bool()) {
        theme.dark = dark;
    }
    let skin_name = pack["skin"].as_str().filter(|s| !s.is_empty()).unwrap_or(kind);
    let skin_id = crate::habillage::Skin::parse_id(skin_name);
    if skin_id != 0 {
        theme.form.get_or_insert_default().skin = skin_id;
    }
    let sounds = [("curseur", &["move"][..]), ("appui", &["tap", "select", "confirm"]), ("retour", &["back", "close"]), ("onglet", &["tab", "pageTurn"]), ("message", &["message", "notify"])];
    for (ours, theirs) in sounds {
        let Some(file) = named(&pack["sounds"], theirs, &SOUNDS) else { continue };
        let ext = if file.to_lowercase().ends_with("mp3") { "mp3" } else { "wav" };
        if let Some(bytes) = get(file)
            && std::fs::write(to.join("interface").join(format!("{ours}.{ext}")), bytes).is_ok()
        {
            (theme.chime, some) = (4, true);
        }
    }
    if let Some(bytes) = named(&pack["music"], &["menu"], &SOUNDS).and_then(&mut get)
        && rodio::Decoder::try_from(std::io::Cursor::new(bytes.clone())).is_ok()
    {
        some |= std::fs::write(to.join(perso::SONG), bytes).is_ok();
    }
    if let Some(bytes) = named(&pack["font"], &["regular"], &["ttf", "otf"]).and_then(&mut get).filter(|b| perso::font_ok(b)) {
        some |= std::fs::write(to.join("police.ttf"), bytes).is_ok();
    }
    let hand = &pack["cursor"]["default"];
    if let Some(bytes) = named(hand, &["file"], &PICTURES).and_then(&mut get)
        && std::fs::write(&raw, bytes).is_ok()
        && let Some(img) = style::open(&raw)
        && perso::take_image(&raw, to).is_ok()
    {
        let tip = |k: &str, long: u32| (hand[k].as_f64().unwrap_or(0.0) as f32 / long.max(1) as f32).clamp(0.0, 1.0);
        theme.tip = [tip("x", img.width()), tip("y", img.height())];
        some = true;
    }
    let _ = std::fs::remove_file(&raw);
    if some || !kind.is_empty() { Ok(theme) } else { Err(tr!("ce pack n'a rien que Decompii sache lire").into()) }
}

impl App {
    pub fn source(&self, name: &str) -> PathBuf {
        place(&self.dir, self.cfg.home, &self.cfg.style, name)
    }

    pub fn import_pack(&mut self, from: PathBuf) {
        let id = (1..).find(|n| !folder(&self.dir, *n).exists()).unwrap_or(1);
        let to = folder(&self.dir, id);
        if let Err(e) = std::fs::create_dir_all(&to) {
            return self.toast(e.to_string());
        }
        self.background(async move {
            let work = move || {
                let got = read(&from, &to).map(|t| Box::new(Theme { pack: id, ..t }));
                if got.is_err() {
                    let _ = std::fs::remove_dir_all(&to); // le dossier neuf de cet import, et rien d'autre
                }
                Event::Pack(got)
            };
            tokio::task::spawn_blocking(work).await.ok()
        });
    }

    pub fn pack_read(&mut self, got: Result<Box<Theme>, String>) {
        match got {
            Ok(theme) => {
                self.toast(tr!("Thème ajouté : {0}", theme.name));
                self.keep_theme(*theme);
                self.wear_mine(self.cfg.style.themes.len() - 1);
                self.restyle();
                self.save();
            }
            Err(e) => self.toast(tr!("Pack illisible : {0}", e)),
        }
    }

    /// Quitte le pack porté : la police, la musique et le curseur d'avant reviennent.
    pub fn leave_pack(&mut self) {
        let style = &mut self.cfg.style;
        style.pack = 0;
        if let Some(b) = style.before.take() {
            (style.font, style.soft, style.pointer_image) = (b.font, b.soft, b.pointer_image);
            style.pointer = if style.pointer == 4 && b.pointer_image == 0 { 0 } else { style.pointer };
            self.cfg.menu_songs = b.songs;
        }
    }

    pub fn before_pack(&self) -> Before {
        let s = &self.cfg.style;
        Before { font: s.font, soft: s.soft, pointer_image: s.pointer_image, songs: self.cfg.menu_songs.clone() }
    }

    /// Le reste de l'accueil est déjà au thème du pack : ses fichiers prennent la place de ceux du joueur.
    pub fn enter_pack(&mut self, theme: &Theme, before: Before) {
        let own = folder(&self.dir, theme.pack);
        let style = &mut self.cfg.style;
        (style.pack, style.before) = (theme.pack, Some(before));
        if own.join("fond.jpg").is_file() {
            (style.back, style.soft) = (Back::Picture, 0);
        }
        if own.join("police.ttf").is_file() {
            style.font = 2;
        }
        if own.join("fonds").is_dir() {
            (style.pointer, style.pointer_image, style.pointer_tip) = (4, POINTER, theme.tip);
        }
        if own.join(perso::SONG).is_file() {
            self.cfg.menu_songs = vec![(crate::jukebox::OWN.into(), 0)];
        }
    }

    /// Les sons, la police, la musique et le curseur viennent peut-être d'un autre dossier.
    pub fn reload_pack(&mut self) {
        self.arts.remove(&POINTER);
        self.refresh_fonts();
        crate::sounds::read_mine(self.source("interface").join("interface"));
        self.restart_menu_music();
    }

    /// Le dossier d'un pack part avec son dernier thème. Avec plusieurs accueils, un autre le porte peut-être : il reste.
    pub fn drop_pack(&self, pack: u32) {
        let used = self.cfg.style.pack == pack || self.cfg.style.themes.iter().any(|t| t.pack == pack);
        if pack != 0 && !used && self.cfg.homes.len() < 2 {
            let _ = std::fs::remove_dir_all(folder(&self.dir, pack));
        }
    }

    /// Le dossier de l'image `n` : celle du curseur d'un pack est dans le sien.
    pub fn art_path(&self, n: u32) -> PathBuf {
        if n == POINTER { perso::image_file(&folder(&self.dir, self.cfg.style.pack), 1) } else { perso::image_file(&self.look_dir(), n) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zipped(path: &Path, files: &[(&str, Vec<u8>)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn a_pack_brings_its_files_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("decompii-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(32, 16, image::Rgba([9, 90, 200, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let json = br#"{"name":"Un nom vraiment beaucoup trop long pour une carte","theme":"ps3","images":{"background":"a/f.png"},"sounds":{"move":["x.ogg","s/m.wav"],"back":"../../dehors.wav"},"cursor":{"default":{"file":"c.png","x":8,"y":4}},"font":{"regular":"abimee.ttf"}}"#;
        let zip = dir.join("p.ibxpack");
        zipped(&zip, &[("P/pack.json", json.to_vec()), ("P/a/f.png", png.clone()), ("P/s/m.wav", vec![1, 2]), ("P/c.png", png), ("P/abimee.ttf", vec![0; 40]), ("P/mechant.exe", vec![0])]);
        let theme = read(&zip, &dir.join("1")).unwrap();
        assert_eq!((theme.name.chars().count(), theme.back, theme.chime, theme.tip), (40, Back::Picture, 4, [0.25, 0.25]));
        // Un fond bleu et sombre, tout petit : ses couleurs, moins de voile, agrandi au pixel près.
        assert!(theme.own.unwrap()[1][2] > 180 && theme.form.as_ref().unwrap().veil == 0);
        assert_eq!(image::image_dimensions(dir.join("1").join("fond.jpg")).unwrap(), (1920, 960));
        assert_eq!(theme.form.as_ref().unwrap().plan, 3);
        let mut all: Vec<_> = ["", "interface", "fonds"].iter().flat_map(|s| std::fs::read_dir(dir.join("1").join(s)).unwrap().flatten()).filter(|e| e.path().is_file()).map(|e| e.file_name().into_string().unwrap()).collect();
        all.sort();
        assert_eq!(all, ["curseur.wav", "fond.jpg", "img-1"]);
        let shared = Theme { pack: 7, ..theme }.shared();
        assert_eq!((shared.pack, shared.back, shared.chime), (0, Back::Colors, 0));

        zipped(&zip, &[("autre.json", vec![])]);
        assert!(read(&zip, &dir.join("2")).is_err());
        zipped(&zip, &[("pack.json", b"{\"name\":\"vide\"}".to_vec())]);
        assert!(read(&zip, &dir.join("3")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
