//! L'apparence choisie par le joueur, et l'écran où il la règle : chaque choix s'applique aussitôt.
use crate::{
    App, Event, Pick, Tab, perso,
    library::write_atomic,
    ui::{self, Kind, Pal},
};
use eframe::egui::{Color32, ColorImage, Id, Key, Rect, TextureOptions, Ui, pos2, vec2};
use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Nom, couleur des boutons, couleur d'appoint. Le curseur va de l'une à l'autre.
pub const DUOS: [(&str, Color32, Color32); 14] = [
    (later!("Corail"), ui::CORAL, ui::TEAL),
    (later!("Océan"), Color32::from_rgb(96, 172, 246), Color32::from_rgb(84, 222, 220)),
    (later!("Forêt"), Color32::from_rgb(112, 200, 120), Color32::from_rgb(214, 214, 92)),
    (later!("Soleil"), Color32::from_rgb(248, 176, 72), Color32::from_rgb(250, 142, 120)),
    (later!("Violette"), Color32::from_rgb(176, 146, 250), Color32::from_rgb(244, 144, 208)),
    (later!("Cerise"), Color32::from_rgb(248, 116, 112), Color32::from_rgb(250, 186, 96)),
    (later!("Menthe"), Color32::from_rgb(92, 214, 182), Color32::from_rgb(130, 182, 250)),
    (later!("Ardoise"), Color32::from_rgb(176, 184, 204), Color32::from_rgb(150, 188, 228)),
    // À partir d'ici, gagnées dans le pass (voir `pass.rs`).
    (later!("Glacier"), Color32::from_rgb(150, 210, 240), Color32::from_rgb(180, 196, 250)),
    (later!("Rubis"), Color32::from_rgb(250, 104, 138), Color32::from_rgb(255, 176, 128)),
    (later!("Néon"), Color32::from_rgb(80, 222, 134), Color32::from_rgb(248, 130, 232)),
    (later!("Minuit"), Color32::from_rgb(142, 158, 252), Color32::from_rgb(98, 226, 230)),
    (later!("Galaxie"), Color32::from_rgb(208, 142, 252), Color32::from_rgb(116, 200, 255)),
    (later!("Or"), Color32::from_rgb(240, 192, 70), Color32::from_rgb(250, 160, 84)),
];

const SIZES: [u8; 5] = [85, 92, 100, 108, 116];
/// Thèmes à soi, au plus.
const MOST: usize = 12;

/// Les couleurs offertes à tous ; les suivantes se gagnent.
pub const FREE: usize = 8;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Back {
    /// La jaquette du jeu choisi, floutée.
    #[default]
    Cover,
    Colors,
    Picture,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Style {
    /// Clair ou sombre selon Windows.
    pub follow: bool,
    pub colors: usize,
    pub back: Back,
    pub waves: bool,
    /// Le fond animé gagné dans le pass, à la place des vagues ; 0 : les vagues.
    pub effect: u8,
    /// Boîtiers GameCube par rangée, dans une fenêtre ordinaire.
    covers: usize,
    pub consoles: bool,
    pub big_picture: bool,
    pub recent: bool,
    pub favourites: bool,
    /// Tuiles, rubriques et jeux dans l'ordre choisi par le joueur ; voir `arrange.rs`.
    pub order: Vec<String>,
    /// Le boîtier s'ouvre au lancement d'un jeu.
    pub case: bool,
    pub sounds: bool,
    /// Le son d'allumage de la console au lancement d'un jeu.
    pub boot: bool,
    /// Les musiques choisies tournent dans les menus.
    pub music: bool,
    /// Les widgets montrés sur l'accueil (voir `widgets::WIDGETS`) ; aucun tant que le joueur n'en choisit pas.
    pub widgets: Vec<String>,
    /// Les rubriques créées par le joueur, avec leurs jeux.
    pub sections: Vec<Section>,
    /// Taille d'un widget ou d'un jeu sur l'accueil (« widget:horloge », « jeu:… ») : 0 petit, 1 moyen, 2 grand.
    pub sizes: std::collections::BTreeMap<String, u8>,
    /// L'allure de chaque rubrique de l'accueil, par sa clé.
    pub looks: std::collections::BTreeMap<String, Look>,
    /// Les tuiles de l'accueil retirées par le joueur, par leur clé de rangement.
    pub hidden: Vec<String>,
    /// L'accueil en rubriques, au lieu de la grille d'icônes (voir `grille.rs`).
    pub classic: bool,
    /// En fenêtre : tous les jeux sur une rangée qui défile, comme Big Picture. Et Big Picture en grille d'icônes.
    pub rail: bool,
    pub big_grid: bool,
    /// Les cases de la grille, colonne après colonne ; une chaîne vide est une case libre.
    pub grid: Vec<String>,
    /// Rangées d'icônes, de 1 (grandes) à 6 (petites).
    pub rows: u8,
    /// Dans la grille : l'icône de la ROM plutôt que la jaquette, le bandeau du haut, et les raccourcis
    /// (consoles, Big Picture, ajouter un dossier) parmi les jeux.
    pub grid_icons: bool,
    pub grid_banner: bool,
    pub grid_tiles: bool,
    /// Le jeu de sons de l'interface (voir `sounds::CHIMES`).
    pub chime: u8,
    /// Les thèmes enregistrés par le joueur.
    pub themes: Vec<Theme>,
    /// Deux couleurs à soi, à la place d'une paire de `DUOS` ; la teinte des fonds et des plaques.
    pub own: Option<[[u8; 3]; 2]>,
    pub tone: Option<[u8; 3]>,
    /// L'image de fond : 0 nette, 1 douce, 2 floue. Son voile : 0 léger, 1 normal, 2 fort.
    pub soft: u8,
    pub veil: u8,
    /// La taille de l'interface, sur 100.
    pub size: u8,
    /// Les cases : 0 arrondies, 1 carrées, 2 très rondes ; leur cadre : 0 clair, 1 sombre, 2 aucun ; leur nom dessous.
    pub shape: u8,
    pub frame: u8,
    pub named: bool,
    /// Voir `Ux::cursor`.
    pub cursor: u8,
    /// Le fond animé ne bouge plus.
    pub still: bool,
    /// Les panneaux laissent voir le fond.
    pub clear: bool,
    /// 0 la nôtre, 1 celle du système, 2 une à soi.
    pub font: u8,
    /// La force des sons de l'interface et des airs, sur 100 (voir `sounds::LOUD`).
    pub loud: [u8; 2],
    /// Dans la grille : l'allure et la taille de chaque case par sa clé, et les cases à soi (voir `perso.rs`).
    pub arts: std::collections::BTreeMap<String, perso::Art>,
    pub spans: std::collections::BTreeMap<String, [u8; 2]>,
    pub pieces: Vec<perso::Piece>,
}

/// Un thème : couleurs, fond, vagues, clair ou sombre, sons ; ceux du joueur gardent aussi leur image et leurs musiques.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub colors: usize,
    pub back: Back,
    pub waves: bool,
    pub effect: u8,
    pub dark: bool,
    pub chime: u8,
    /// Les musiques des menus, comme `Config::menu_songs` ; vide : celles du moment restent.
    pub songs: Vec<(String, usize)>,
    pub own: Option<[[u8; 3]; 2]>,
    pub tone: Option<[u8; 3]>,
}

impl Theme {
    /// Ce qui peut partir chez un ami, ou en venir : sans image ni musiques, et dans les bornes.
    pub fn shared(mut self) -> Theme {
        self.colors = self.colors.min(DUOS.len() - 1);
        self.chime = if self.chime > 3 { 0 } else { self.chime }; // ses propres sons ne voyagent pas
        if self.back == Back::Picture {
            self.back = Back::Colors;
        }
        self.songs.clear();
        self
    }
}

/// Les thèmes fournis : nom, couleurs (rang dans `DUOS`), fond, vagues, sombre, sons.
const THEMES: [(&str, usize, Back, bool, bool, u8); 5] = [
    (later!("Nuit"), 4, Back::Cover, true, true, 0),
    (later!("Plage"), 1, Back::Colors, true, false, 1),
    (later!("Sous-bois"), 2, Back::Colors, false, true, 2),
    (later!("Arcade"), 5, Back::Colors, false, true, 3),
    (later!("Matin"), 3, Back::Cover, true, false, 0),
];

/// Où l'image de fond d'un thème du joueur est gardée.
fn theme_file(dir: &Path, n: usize) -> PathBuf {
    dir.join("fonds").join(format!("theme-{n}.jpg"))
}

/// Une rubrique de l'accueil faite par le joueur.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Section {
    /// « rubrique:<n> », qui ne change pas quand on la renomme.
    pub id: String,
    pub name: String,
    pub games: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Look {
    /// 0 : sans fond ; sinon une des couleurs de `tint`.
    pub tint: usize,
    /// Une image à soi derrière la rubrique (voir `art_file`).
    pub picture: bool,
    /// Le titre n'est montré qu'en mode édition.
    pub untitled: bool,
}

/// Les couleurs de fond d'une rubrique : celles des thèmes.
pub const TINTS: usize = FREE;

pub fn tint(i: usize) -> Option<Color32> {
    DUOS.get(i.checked_sub(1)?).map(|d| d.1)
}

/// Où est gardée l'image de fond d'une rubrique.
pub fn art_file(dir: &Path, part: &str) -> PathBuf {
    let name: String = part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    dir.join("fonds").join(format!("{name}.jpg"))
}

/// Lit l'image choisie et en garde une copie à `dest`, comme le fond de l'accueil.
pub fn import_art(path: &Path, dest: &Path) -> Result<ColorImage, String> {
    let img = open(path).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?;
    let img = if img.width().max(img.height()) > 1600 { img.resize(1600, 1600, FilterType::Triangle) } else { img };
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = vec![];
    rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 88)).map_err(|e| e.to_string())?;
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    write_atomic(dest, &out).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(pixels(&rgb))
}

pub fn read_art(dest: &Path) -> Option<ColorImage> {
    open(dest).map(|i| pixels(&i))
}

impl Default for Style {
    fn default() -> Style {
        Style { follow: false, colors: 0, back: Back::Cover, waves: true, effect: 0, covers: 6, consoles: true, big_picture: true, recent: true, favourites: true, order: vec![], case: true, sounds: true, boot: true, music: true, widgets: vec![], sections: vec![], sizes: Default::default(), looks: Default::default(), hidden: vec![], classic: false, rail: false, big_grid: false, grid: vec![], rows: 3, grid_icons: true, grid_banner: true, grid_tiles: false, chime: 0, themes: vec![], own: None, tone: None, soft: 0, veil: 1, size: 100, shape: 0, frame: 0, named: false, cursor: 0, still: false, clear: false, font: 0, loud: [100; 2], arts: Default::default(), spans: Default::default(), pieces: vec![] }
    }
}

impl Style {
    pub fn pal(&self, dark: bool) -> Pal {
        let (_, accent, second) = DUOS[self.colors.min(DUOS.len() - 1)];
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let mut pal = match self.own {
            Some(own) => Pal::new(dark, perso::legible(rgb(own[0])), perso::legible(rgb(own[1]))),
            None => Pal::new(dark, accent, second),
        };
        if self.clear {
            pal.glass = pal.glass.gamma_multiply(0.4);
        }
        self.tone.map_or(pal, |t| pal.tinted(rgb(t)))
    }

    pub fn scale(&self) -> f32 {
        self.size.clamp(SIZES[0], SIZES[4]) as f32 / 100.0
    }

    /// Le voile posé sur le fond, à la force choisie.
    pub fn dim(&self, veil: f32) -> f32 {
        match self.veil {
            0 => veil * 0.45,
            2 => (veil * 1.5).clamp(0.55, 0.9),
            _ => veil,
        }
    }

    /// Sur un écran très large, plus de jaquettes plutôt que des jaquettes qui ne tiennent plus en hauteur.
    pub fn columns(&self, width: f32) -> usize {
        let base = self.covers.clamp(4, 10);
        base.max((width * base as f32 / 1128.0) as usize)
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join("fond.jpg")
}

pub fn open(path: &Path) -> Option<DynamicImage> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // Une photo de téléphone est souvent couchée, avec son sens noté à côté.
    let way = decoder.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(way);
    Some(img)
}

/// Copie l'image choisie dans le dossier de Decompii : l'original peut ensuite bouger ou disparaître.
fn import(path: &Path, dir: &Path) -> Result<DynamicImage, String> {
    let img = open(path).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?;
    let img = if img.width().max(img.height()) > 2560 { img.resize(2560, 2560, FilterType::Triangle) } else { img };
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = vec![];
    rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90)).map_err(|e| e.to_string())?;
    write_atomic(&file(dir), &out).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(rgb)
}

/// L'image de fond, adoucie comme choisi : elle ne détourne plus le regard des jaquettes.
fn softened(img: DynamicImage, soft: u8) -> DynamicImage {
    match soft {
        0 => img,
        1 => img.thumbnail(640, 640).fast_blur(2.5),
        _ => img.thumbnail(320, 320).fast_blur(9.0),
    }
}

fn pixels(img: &DynamicImage) -> ColorImage {
    ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img.to_rgb8())
}

/// La partie de l'image qui remplit l'écran sans la déformer.
pub fn fill(image: eframe::egui::Vec2, screen: eframe::egui::Vec2) -> Rect {
    let part = screen / image;
    Rect::from_center_size(pos2(0.5, 0.5), part / part.max_elem())
}

impl App {
    /// À refaire après chaque changement d'apparence.
    pub fn restyle(&mut self) {
        let style = &self.cfg.style;
        (self.ux.pal, self.ux.cursor) = (style.pal(self.cfg.dark), style.cursor);
        for (loud, v) in crate::sounds::LOUD.iter().zip(style.loud) {
            loud.store(v, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn follow_windows(&mut self) {
        let dark = self.ctx.system_theme().map(|t| t == eframe::egui::Theme::Dark);
        if let Some(dark) = dark.filter(|d| self.cfg.style.follow && *d != self.cfg.dark) {
            self.cfg.dark = dark;
            self.restyle();
        }
    }

    pub fn load_backdrop(&self) {
        let (path, soft) = (file(&self.look_dir()), self.cfg.style.soft);
        if self.cfg.style.back == Back::Picture {
            let work = move || Event::Backdrop(open(&path).map(|i| pixels(&softened(i, soft))).ok_or(tr!("Ton image de fond est introuvable").into()));
            self.background(async move { tokio::task::spawn_blocking(work).await.ok() });
        }
    }

    pub fn backdrop_ready(&mut self, image: Result<ColorImage, String>) {
        match image {
            Ok(image) => {
                self.backdrop = Some(self.ctx.load_texture("fond", image, TextureOptions::LINEAR));
                self.cfg.style.back = Back::Picture;
                self.save();
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn take_backdrop(&mut self, path: PathBuf) {
        let (dir, soft) = (self.look_dir(), self.cfg.style.soft);
        self.background(async move { tokio::task::spawn_blocking(move || Event::Backdrop(import(&path, &dir).map(|i| pixels(&softened(i, soft))))).await.ok() });
    }

    fn apply_theme(&mut self, t: Theme, picture: Option<PathBuf>) {
        let home = self.look_dir();
        let style = &mut self.cfg.style;
        (style.colors, style.waves, style.chime, style.follow) = (t.colors.min(DUOS.len() - 1), t.waves, t.chime.min(4), false);
        (style.effect, style.own, style.tone) = (t.effect, t.own, t.tone);
        self.cfg.dark = t.dark;
        style.back = match (t.back, picture) {
            (Back::Picture, Some(from)) if std::fs::copy(&from, file(&home)).is_ok() => Back::Picture,
            (Back::Picture, _) => Back::Colors,
            (back, _) => back,
        };
        if !t.songs.is_empty() {
            self.cfg.menu_songs = t.songs;
        }
        self.load_backdrop();
        self.sound(crate::sounds::Cue::Press);
    }

    /// Le réglage du moment devient un thème du joueur ; au-delà de douze, le plus ancien laisse sa place.
    fn save_theme(&mut self) {
        let n = (1..).find(|n| !self.cfg.style.themes.iter().any(|t| t.name == tr!("Mon thème {0}", n))).unwrap_or(1);
        if self.cfg.style.themes.len() >= MOST {
            self.remove_theme(0);
        }
        let at = self.cfg.style.themes.len();
        let style = &self.cfg.style;
        let mut back = style.back;
        if back == Back::Picture && (std::fs::create_dir_all(self.dir.join("fonds")).is_err() || std::fs::copy(file(&self.look_dir()), theme_file(&self.dir, at)).is_err()) {
            back = Back::Colors;
        }
        let theme = Theme { name: tr!("Mon thème {0}", n), colors: style.colors, back, waves: style.waves, effect: style.effect, dark: self.cfg.dark, chime: style.chime, songs: self.cfg.menu_songs.clone(), own: style.own, tone: style.tone };
        self.toast(tr!("Thème enregistré : {0}", theme.name));
        self.cfg.style.themes.push(theme);
    }

    /// Retire un thème à soi, et son image ; les suivants prennent son rang (certains n'ont pas d'image).
    fn remove_theme(&mut self, i: usize) {
        if i >= self.cfg.style.themes.len() {
            return;
        }
        self.cfg.style.themes.remove(i);
        let _ = std::fs::remove_file(theme_file(&self.dir, i));
        for k in i..MOST {
            let _ = std::fs::rename(theme_file(&self.dir, k + 1), theme_file(&self.dir, k));
        }
        self.theme_open = None;
    }

    /// Un thème reçu d'un ami rejoint « Les miens » ; au-delà de douze, le plus ancien laisse sa place.
    pub fn receive_themes(&mut self) {
        let got = self.social.take_themes();
        for theme in got {
            if self.cfg.style.themes.len() >= MOST {
                self.remove_theme(0);
            }
            self.cfg.style.themes.push(theme);
            self.save();
        }
    }

    pub fn close_style(&mut self) -> bool {
        let open = std::mem::take(&mut self.styling);
        if open {
            self.ux.refocus = Some(Id::unique("apparence"));
        }
        open
    }

    pub fn style_screen(&mut self, ui: &mut Ui, space: Rect) {
        let before = (self.cfg.dark, self.cfg.style.clone());
        let pages = [tr!("Thèmes"), tr!("Couleurs"), tr!("Fond"), tr!("Accueil"), tr!("Interface"), tr!("Sons"), tr!("Mes accueils")];
        let wide = space.width() / pages.len() as f32;
        for (i, name) in pages.into_iter().enumerate() {
            let r = Rect::from_min_size(space.min + vec2(i as f32 * wide, 0.0), vec2(wide - 8.0, 42.0));
            if self.ux.button(ui, r, Id::unique(("page style", i)), name, kind(self.style_page == i)) {
                (self.style_page, self.confirm) = (i, None);
            }
        }
        self.ux.first = None; // la page y met son premier bouton
        let top = space.top() + 58.0;
        let y = match self.style_page {
            0 => self.themes_page(ui, space, top),
            1 => self.colors_page(ui, space, top),
            2 => self.back_page(ui, space, top),
            3 => self.layout_page(ui, space, top),
            4 => self.interface_page(ui, space, top),
            5 => self.sounds_page(ui, space, top),
            _ => self.homes_page(ui, space, top),
        };
        ui.allocate_space(vec2(1.0, y - space.top()));
        // Depuis les onglets de droite, egui descendrait jusqu'à la barre du bas : les lignes de la page commencent à gauche.
        let content = self.ux.first.replace(Id::unique(("page style", self.style_page)));
        if let Some(tab) = ui.memory(|m| m.focused()).filter(|f| (0..7usize).any(|i| *f == Id::unique(("page style", i)))) {
            ui.memory_mut(|m| m.set_focus_lock_filter(tab, eframe::egui::EventFilter { vertical_arrows: true, ..Default::default() }));
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.ux.refocus = content;
            } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                self.ux.refocus = Some(Id::unique("bouton quitter"));
            }
        }
        if before != (self.cfg.dark, self.cfg.style.clone()) {
            self.restyle();
            self.save();
        }
    }

    /// Une ligne de choix dont un seul est pris ; rend celui qu'on vient de toucher.
    fn choose(&mut self, ui: &Ui, space: Rect, y: &mut f32, title: &str, names: &[&str], now: usize) -> Option<usize> {
        let r = self.case_row(ui, space, y, title, 60.0);
        (0..names.len()).rfind(|&i| self.ux.button(ui, slot(r, i), Id::unique((title, i)), names[i], kind(now == i)))
    }

    fn themes_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let r = self.case_row(ui, space, &mut y, tr!("Fournis"), 60.0);
        for (i, (name, colors, back, waves, dark, chime)) in THEMES.into_iter().enumerate() {
            let on = {
                let s = &self.cfg.style;
                s.colors == colors && s.own.is_none() && s.tone.is_none() && s.back == back && s.waves == waves && s.effect == 0 && s.chime == chime && !s.follow && self.cfg.dark == dark
            };
            if self.ux.button(ui, slot(r, i), Id::unique(("thèmes", i)), crate::langue::t(name), kind(on)) {
                self.apply_theme(Theme { name: name.into(), colors, back, waves, effect: 0, dark, chime, ..Default::default() }, None);
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Les miens"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("enregistrer thème"), tr!("Enregistrer"), Kind::Primary) {
            self.save_theme();
            self.theme_open = Some(self.cfg.style.themes.len() - 1);
        }
        for (line, chunk) in self.cfg.style.themes.clone().chunks(5).enumerate() {
            let r = self.case_row(ui, space, &mut y, "", 60.0);
            for (k, theme) in chunk.iter().enumerate() {
                let i = line * 5 + k;
                if self.ux.button(ui, slot(r, k), Id::unique(("mes thèmes", i)), &theme.name, kind(self.theme_open == Some(i))) {
                    let picture = theme_file(&self.dir, i);
                    self.apply_theme(theme.clone(), Some(picture));
                    self.theme_open = Some(i);
                }
            }
        }
        // Le thème à soi choisi : son nom, l'offrir à un ami en ligne, le retirer.
        if let Some(i) = self.theme_open.filter(|&i| i < self.cfg.style.themes.len()) {
            let r = self.case_row(ui, space, &mut y, tr!("Ce thème"), 60.0);
            let mut name = self.cfg.style.themes[i].name.clone();
            self.ux.field(ui, slot(r, 0).union(slot(r, 1)), Id::unique(("nom thème", i)), &mut name, tr!("Nom du thème"), 24);
            self.cfg.style.themes[i].name = name;
            // shortcut: deux amis en ligne au plus tiennent sur la ligne ; passer à une liste si cela gêne.
            for (k, (id, friend)) in self.social.friends().into_iter().filter(|(_, f)| f.online()).take(2).enumerate() {
                if self.ux.button(ui, slot(r, 2 + k), Id::unique(("offrir thème", k)), &tr!("À {0}", friend.name), Kind::Plain) {
                    self.social.send_theme(id, self.cfg.style.themes[i].clone(), self.rt.handle());
                }
            }
            if self.ux.button(ui, slot(r, 4), Id::unique(("retirer thème", i)), tr!("Supprimer"), Kind::Plain) {
                self.remove_theme(i);
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Origine"), 60.0);
        // Un second appui confirme : les dossiers et les cases à soi partent aussi. Les thèmes enregistrés restent.
        let sure = self.confirm.as_deref() == Some("style");
        if self.ux.button(ui, slot(r, 0), Id::unique("style d'origine"), if sure { tr!("Vraiment ?") } else { tr!("Tout remettre") }, Kind::Plain) {
            self.confirm = if sure { None } else { Some("style".into()) };
            if sure {
                let themes = std::mem::take(&mut self.cfg.style.themes);
                (self.cfg.dark, self.cfg.style) = (true, Style { themes, ..Style::default() });
                self.refresh_fonts();
            }
        }
        y
    }

    fn colors_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let follow = self.cfg.style.follow;
        let system = if cfg!(not(windows)) { tr!("Système") } else { tr!("Comme Windows") };
        let now = if follow { 2 } else { usize::from(!self.cfg.dark) };
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Lumière"), &[tr!("Sombre"), tr!("Clair"), system], now) {
            self.cfg.style.follow = i == 2;
            if i < 2 {
                self.cfg.dark = i == 0;
            }
        }

        let pal = self.ux.pal;
        let r = self.case_row(ui, space, &mut y, tr!("Paires"), 60.0);
        // Celles du pass n'apparaissent qu'une fois gagnées, ou offertes avec un thème.
        let shown: Vec<usize> = (0..DUOS.len()).filter(|&i| i == self.cfg.style.colors || self.cfg.pass.owns_color(i)).collect();
        for (k, &i) in shown.iter().enumerate() {
            let (name, accent, second) = DUOS[i];
            let name = crate::langue::t(name);
            let c = pos2(r.left() + 170.0 + k as f32 * 46.0, r.center().y);
            let cell = Rect::from_center_size(c, vec2(42.0, 42.0));
            let resp = self.ux.hit(ui, cell, Id::unique(("couleurs", i)), name);
            let p = ui.painter();
            p.circle_filled(c, 16.0, accent);
            p.with_clip_rect(cell.with_min_x(c.x)).circle_filled(c, 16.0, second);
            if i == self.cfg.style.colors && self.cfg.style.own.is_none() {
                p.circle_filled(c, 5.5, pal.text);
            }
            if resp.has_focus() {
                self.ux.ring(ui, cell.shrink(4.0), 18.0);
            }
            if resp.clicked() {
                (self.cfg.style.colors, self.cfg.style.own) = (i, None);
            }
        }

        let bytes = |c: Color32| [c.r(), c.g(), c.b()];
        for (k, title) in [tr!("Boutons"), tr!("Appoint")].into_iter().enumerate() {
            let r = self.case_row(ui, space, &mut y, title, 118.0);
            let now = self.cfg.style.own.map(|own| Color32::from_rgb(own[k][0], own[k][1], own[k][2]));
            if let Some(c) = self.picker(ui, r, title, now, true) {
                let mut own = self.cfg.style.own.unwrap_or([bytes(pal.accent), bytes(pal.second)]);
                self.cfg.style.own = c.map(|c| {
                    own[k] = bytes(c);
                    own
                });
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Teinte"), 118.0);
        let now = self.cfg.style.tone.map(|[r, g, b]| Color32::from_rgb(r, g, b));
        if let Some(c) = self.picker(ui, r, "teinte", now, true) {
            self.cfg.style.tone = c.map(bytes);
        }
        let note = tr!("La teinte colore les fonds et les panneaux. Une couleur trop sombre ou trop claire est ajustée pour que tout reste lisible.");
        ui::paragraph(ui.painter(), pos2(space.left() + 4.0, y), note, 14.0, false, pal.muted, space.width() - 8.0, 3).bottom() + 10.0
    }

    fn back_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let backs = [Back::Cover, Back::Colors, Back::Picture];
        let now = backs.iter().position(|b| *b == self.cfg.style.back).unwrap_or(0);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Fond"), &[tr!("Jaquette"), tr!("Couleurs"), tr!("Mon image")], now) {
            // L'image ne remplace le fond qu'une fois choisie et lue.
            if backs[i] == Back::Picture { self.pick(Pick::Backdrop) } else { self.cfg.style.back = backs[i] }
        }
        if self.cfg.style.back == Back::Picture
            && let Some(i) = self.choose(ui, space, &mut y, tr!("Netteté"), &[tr!("Nette"), tr!("Douce"), tr!("Floue")], self.cfg.style.soft as usize)
        {
            self.cfg.style.soft = i as u8;
            self.load_backdrop();
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Voile"), &[tr!("Léger"), tr!("Normal"), tr!("Fort")], self.cfg.style.veil as usize) {
            self.cfg.style.veil = i as u8;
        }
        let r = self.case_row(ui, space, &mut y, tr!("Animation"), 60.0);
        let name = crate::pass::effect_name(self.cfg.style.effect);
        if self.ux.button(ui, slot(r, 0), Id::unique("vagues"), name, kind(self.cfg.style.waves)) {
            self.cfg.style.waves ^= true;
        }
        if self.ux.button(ui, slot(r, 2), Id::unique("panneaux clairs"), tr!("Panneaux transparents"), kind(self.cfg.style.clear)) {
            self.cfg.style.clear ^= true;
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("fond immobile"), tr!("Immobile"), kind(self.cfg.style.still)) {
            self.cfg.style.still ^= true;
        }
        y
    }

    fn layout_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let homes = [(false, false), (true, false), (false, true)];
        let now = homes.iter().position(|h| *h == (self.cfg.style.classic, self.cfg.style.rail)).unwrap_or(0);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Disposition"), &[tr!("Grille d'icônes"), tr!("Rubriques"), tr!("Défilement")], now) {
            (self.cfg.style.classic, self.cfg.style.rail) = homes[i];
        }
        if let Some(i) = self.choose(ui, space, &mut y, "Big Picture", &[tr!("Grille d'icônes"), tr!("Défilement")], usize::from(!self.cfg.style.big_grid)) {
            self.cfg.style.big_grid = i == 0;
        }
        if now == 0 || self.cfg.style.big_grid {
            let r = self.case_row(ui, space, &mut y, tr!("Grille"), 60.0);
            let style = &mut self.cfg.style;
            let parts = [(tr!("Icônes des jeux"), &mut style.grid_icons), (tr!("Bandeau"), &mut style.grid_banner), (tr!("Raccourcis"), &mut style.grid_tiles), (tr!("Noms"), &mut style.named)];
            for (i, (name, on)) in parts.into_iter().enumerate() {
                *on ^= self.ux.button(ui, slot(r, i), Id::unique(("grille", i)), name, kind(*on));
            }
            if let Some(i) = self.choose(ui, space, &mut y, tr!("Forme"), &[tr!("Arrondie"), tr!("Carrée"), tr!("Très ronde")], self.cfg.style.shape as usize) {
                self.cfg.style.shape = i as u8;
            }
            if let Some(i) = self.choose(ui, space, &mut y, tr!("Cadre"), &[tr!("Clair"), tr!("Sombre"), tr!("Aucun")], self.cfg.style.frame as usize) {
                self.cfg.style.frame = i as u8;
            }
        }
        let covers = [8, 6, 5];
        let now = covers.iter().position(|c| *c == self.cfg.style.covers).unwrap_or(1);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Jaquettes"), &[tr!("Petites"), tr!("Moyennes"), tr!("Grandes")], now) {
            self.cfg.style.covers = covers[i];
        }

        let r = self.case_row(ui, space, &mut y, tr!("Accueil"), 60.0);
        let style = &mut self.cfg.style;
        let parts = [(tr!("Consoles"), &mut style.consoles), ("Big Picture", &mut style.big_picture), (tr!("Récents"), &mut style.recent), (tr!("Favoris"), &mut style.favourites)];
        for (i, (name, on)) in parts.into_iter().enumerate() {
            *on ^= self.ux.button(ui, slot(r, i), Id::unique(("accueil", i)), name, kind(*on));
        }
        if self.ux.button(ui, slot(r, 4), Id::unique("ranger"), tr!("Ranger"), Kind::Primary) {
            self.switch(if self.railed() { Tab::Games } else { Tab::Home });
            self.toggle_arranging();
        }

        // Deux rangées de boutons : sept widgets ne tiennent pas sur une.
        for (line, chunk) in crate::widgets::WIDGETS.chunks(5).enumerate() {
            let r = self.case_row(ui, space, &mut y, if line == 0 { tr!("Widgets") } else { "" }, 60.0);
            for (i, (id, name)) in chunk.iter().enumerate() {
                let on = self.cfg.style.widgets.iter().any(|w| w == id);
                if self.ux.button(ui, slot(r, i), Id::unique(("widget", *id)), crate::langue::t(name), kind(on)) {
                    if on { self.cfg.style.widgets.retain(|w| w != id) } else { self.cfg.style.widgets.push(id.to_string()) }
                }
            }
        }
        y
    }

    fn interface_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let names = SIZES.map(|s| format!("{s} %"));
        let now = SIZES.iter().position(|s| *s == self.cfg.style.size).unwrap_or(2);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Taille"), &names.each_ref().map(String::as_str), now) {
            self.cfg.style.size = SIZES[i];
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Curseur"), &[tr!("Deux couleurs"), tr!("Une couleur"), tr!("Épais"), tr!("Fin")], self.cfg.style.cursor as usize) {
            self.cfg.style.cursor = i as u8;
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Police"), &["Decompii", tr!("Système"), tr!("La mienne…")], self.cfg.style.font as usize) {
            if i == 2 { self.pick(Pick::Font) } else { self.set_font(i as u8) }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Lancement"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("boîtier animé"), tr!("Boîtier animé"), kind(self.cfg.style.case)) {
            self.cfg.style.case ^= true;
        }
        y
    }

    fn sounds_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let r = self.case_row(ui, space, &mut y, tr!("Sons"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("sons"), tr!("Interface"), kind(self.cfg.style.sounds)) {
            self.cfg.style.sounds ^= true;
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("sons des consoles"), tr!("Sons des consoles"), kind(self.cfg.style.boot && self.cfg.style.sounds)) {
            self.cfg.style.boot ^= true;
        }
        let names = crate::sounds::CHIMES.map(crate::langue::t);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Style"), &names, self.cfg.style.chime as usize) {
            self.cfg.style.chime = i as u8;
            crate::sounds::read_mine(self.look_dir().join("interface"));
            self.sound(crate::sounds::Cue::Press);
        }
        for (k, title) in [tr!("Force"), tr!("Jingles")].into_iter().enumerate() {
            let levels = [25, 50, 75, 100];
            let now = levels.iter().position(|v| *v == self.cfg.style.loud[k]).unwrap_or(3);
            if let Some(i) = self.choose(ui, space, &mut y, title, &["25 %", "50 %", "75 %", "100 %"], now) {
                self.cfg.style.loud[k] = levels[i];
                crate::sounds::LOUD[k].store(levels[i], std::sync::atomic::Ordering::Relaxed);
                self.sound(crate::sounds::Cue::Press);
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Musique"), 60.0);
        let own = self.cfg.menu_songs.iter().any(|p| p.0 == crate::jukebox::OWN);
        if self.ux.button(ui, slot(r, 0), Id::unique("musique à soi"), tr!("Mon fichier…"), kind(own)) {
            self.pick(Pick::Song);
        }
        if own && self.ux.button(ui, slot(r, 1), Id::unique("musique retirée"), tr!("Retirer"), Kind::Plain) {
            self.cfg.menu_songs.retain(|p| p.0 != crate::jukebox::OWN);
            self.restart_menu_music();
            self.save();
        }
        if cfg!(not(target_os = "android")) {
            let r = self.case_row(ui, space, &mut y, tr!("Mes sons"), 60.0);
            let console = tr!("Pose ici ton propre son de démarrage pour une console, en .wav ou .mp3 : 3ds, gc, n64, sms, md ou gb. Par exemple gc.wav pour la GameCube. Sans fichier, Decompii joue le sien.");
            let own = tr!("Pose ici tes sons en .wav ou .mp3 : curseur, appui, retour, onglet et message. Par exemple appui.wav. Choisis ensuite « Les miens ».");
            for (i, (name, dir, help)) in [(tr!("Interface"), self.look_dir().join("interface"), own), (tr!("Consoles"), self.boot_sounds(), console)].into_iter().enumerate() {
                if self.ux.button(ui, slot(r, i), Id::unique(("mes sons", i)), name, Kind::Plain) {
                    let done = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("LISEZ-MOI.txt"), help)).and_then(|()| crate::sheet::open_folder(&dir));
                    if let Err(e) = done {
                        self.toast(e.to_string());
                    }
                }
            }
        }
        y
    }
}

fn kind(on: bool) -> Kind {
    if on { Kind::Primary } else { Kind::Plain }
}

/// Le bouton `i` d'une ligne de Personnaliser (voir `App::case_row`).
fn slot(r: Rect, i: usize) -> Rect {
    let step = ((r.width() - 160.0) / 5.0).min(170.0);
    Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * step, r.top() + 11.0), vec2(step - 10.0, 38.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (perso::luminance(a) + 0.05, perso::luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_palette_stays_readable() {
        for (name, accent, second) in DUOS {
            assert!(contrast(accent, ui::INK) > 4.5, "{name} : bouton {}", contrast(accent, ui::INK));
            for pal in [Pal::new(true, accent, second), Pal::new(false, accent, second)] {
                for ink in [pal.ink(accent), pal.ink(second)] {
                    let worst = pal.plate.map(|b| contrast(ink, b)).into_iter().fold(99.0, f32::min);
                    assert!(worst > 3.8, "{name} : texte {worst}");
                }
            }
        }
    }

    #[test]
    fn damaged_choices_still_draw() {
        let style: Style = serde_json::from_str(r#"{"colors": 99, "covers": 0}"#).unwrap();
        style.pal(true);
        assert_eq!((style.columns(1128.0), style.waves), (4, true));
        assert_eq!([1000.0, 1128.0, 1590.0].map(|w| Style::default().columns(w)), [6, 6, 8]);
    }

    #[test]
    fn own_picture_is_copied_and_fills_the_screen() {
        let dir = std::env::temp_dir().join(format!("decompii-fond-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("photo.png");
        DynamicImage::new_rgb8(3000, 1000).save(&path).unwrap();
        let img = import(&path, &dir).unwrap();
        assert_eq!((img.width(), img.height(), softened(img, 2).width()), (2560, 853, 320));
        std::fs::remove_file(&path).unwrap();
        assert!(open(&file(&dir)).is_some());
        std::fs::write(&path, "pas une image").unwrap();
        assert!(import(&path, &dir).is_err());
        assert!(open(&file(&dir)).is_some()); // un échec garde l'ancien fond
        std::fs::remove_dir_all(dir).unwrap();

        let uv = fill(vec2(2000.0, 1000.0), vec2(1000.0, 1000.0));
        assert_eq!((uv.width(), uv.height()), (0.5, 1.0));
    }
}
