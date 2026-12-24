//! L'apparence choisie par le joueur, et l'écran où il la règle : chaque choix s'applique aussitôt.
use crate::{
    App, Event, Pick, Tab,
    library::write_atomic,
    ui::{self, Kind, Pal, gradient, text},
};
use eframe::egui::{Align2, Color32, ColorImage, Id, Rect, TextureOptions, Ui, pos2, vec2};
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
}

impl Theme {
    /// Ce qui peut partir chez un ami, ou en venir : sans image ni musiques, et dans les bornes.
    pub fn shared(mut self) -> Theme {
        self.colors = self.colors.min(DUOS.len() - 1);
        self.chime = self.chime.min(3);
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
        Style { follow: false, colors: 0, back: Back::Cover, waves: true, effect: 0, covers: 6, consoles: true, big_picture: true, recent: true, favourites: true, order: vec![], case: true, sounds: true, boot: true, music: true, widgets: vec![], sections: vec![], sizes: Default::default(), looks: Default::default(), hidden: vec![], classic: false, rail: false, big_grid: false, grid: vec![], rows: 3, grid_icons: true, grid_banner: true, grid_tiles: false, chime: 0, themes: vec![] }
    }
}

impl Style {
    pub fn pal(&self, dark: bool) -> Pal {
        let (_, accent, second) = DUOS[self.colors.min(DUOS.len() - 1)];
        Pal::new(dark, accent, second)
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

fn open(path: &Path) -> Option<DynamicImage> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // Une photo de téléphone est souvent couchée, avec son sens noté à côté.
    let way = decoder.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(way);
    Some(img)
}

/// Copie l'image choisie dans le dossier de Decompii : l'original peut ensuite bouger ou disparaître.
fn import(path: &Path, dir: &Path) -> Result<ColorImage, String> {
    let img = open(path).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?;
    let img = if img.width().max(img.height()) > 2560 { img.resize(2560, 2560, FilterType::Triangle) } else { img };
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = vec![];
    rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90)).map_err(|e| e.to_string())?;
    write_atomic(&file(dir), &out).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(pixels(&rgb))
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
    /// À refaire après chaque changement de thème ou de couleurs.
    pub fn restyle(&mut self) {
        self.ux.pal = self.cfg.style.pal(self.cfg.dark);
    }

    pub fn follow_windows(&mut self) {
        let dark = self.ctx.system_theme().map(|t| t == eframe::egui::Theme::Dark);
        if let Some(dark) = dark.filter(|d| self.cfg.style.follow && *d != self.cfg.dark) {
            self.cfg.dark = dark;
            self.restyle();
        }
    }

    pub fn load_backdrop(&self) {
        let path = file(&self.dir);
        if self.cfg.style.back == Back::Picture {
            let work = move || Event::Backdrop(open(&path).map(|i| pixels(&i)).ok_or(tr!("Ton image de fond est introuvable").into()));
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
        let dir = self.dir.clone();
        self.background(async move { tokio::task::spawn_blocking(move || Event::Backdrop(import(&path, &dir))).await.ok() });
    }

    fn apply_theme(&mut self, t: Theme, picture: Option<PathBuf>) {
        let style = &mut self.cfg.style;
        (style.colors, style.waves, style.chime, style.follow) = (t.colors.min(DUOS.len() - 1), t.waves, t.chime.min(3), false);
        style.effect = t.effect;
        self.cfg.dark = t.dark;
        style.back = match (t.back, picture) {
            (Back::Picture, Some(from)) if std::fs::copy(&from, file(&self.dir)).is_ok() => Back::Picture,
            (Back::Picture, _) => Back::Colors,
            (back, _) => back,
        };
        if !t.songs.is_empty() {
            self.cfg.menu_songs = t.songs;
        }
        self.load_backdrop();
        self.sound(crate::sounds::Cue::Press);
    }

    /// Le réglage du moment devient un thème du joueur ; au-delà de quatre, le plus ancien laisse sa place.
    fn save_theme(&mut self) {
        let n = (1..).find(|n| !self.cfg.style.themes.iter().any(|t| t.name == tr!("Mon thème {0}", n))).unwrap_or(1);
        if self.cfg.style.themes.len() >= 4 {
            self.remove_theme(0);
        }
        let at = self.cfg.style.themes.len();
        let style = &self.cfg.style;
        let mut back = style.back;
        if back == Back::Picture && (std::fs::create_dir_all(self.dir.join("fonds")).is_err() || std::fs::copy(file(&self.dir), theme_file(&self.dir, at)).is_err()) {
            back = Back::Colors;
        }
        let theme = Theme { name: tr!("Mon thème {0}", n), colors: style.colors, back, waves: style.waves, effect: style.effect, dark: self.cfg.dark, chime: style.chime, songs: self.cfg.menu_songs.clone() };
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
        for k in i..4 {
            let _ = std::fs::rename(theme_file(&self.dir, k + 1), theme_file(&self.dir, k));
        }
        self.theme_open = None;
    }

    /// Un thème reçu d'un ami rejoint « Les miens » ; au-delà de quatre, le plus ancien laisse sa place.
    pub fn receive_themes(&mut self) {
        let got = self.social.take_themes();
        for theme in got {
            if self.cfg.style.themes.len() >= 4 {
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
        let (pal, before) = (self.ux.pal, (self.cfg.dark, self.cfg.style.clone()));
        let mut y = space.top();
        let mut row = |ui: &Ui, title: &str| {
            let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 60.0));
            y += 70.0;
            gradient(ui.painter(), r, 20.0, pal.plate);
            text(ui.painter(), r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, title, 16.0, true, pal.text, 150.0);
            pos2(r.left() + 124.0, r.center().y)
        };
        let step = ((space.width() - 130.0) / 5.0).min(156.0);
        let slot = |start: eframe::egui::Pos2, i: usize| Rect::from_min_size(start + vec2(i as f32 * step, -19.0), vec2(step - 10.0, 38.0));
        let kind = |on| if on { Kind::Primary } else { Kind::Plain };

        let at = row(ui, tr!("Thèmes"));
        for (i, (name, colors, back, waves, dark, chime)) in THEMES.into_iter().enumerate() {
            let on = {
                let s = &self.cfg.style;
                s.colors == colors && s.back == back && s.waves == waves && s.effect == 0 && s.chime == chime && !s.follow && self.cfg.dark == dark
            };
            if self.ux.button(ui, slot(at, i), Id::unique(("thèmes", i)), crate::langue::t(name), kind(on)) {
                self.apply_theme(Theme { name: name.into(), colors, back, waves, effect: 0, dark, chime, songs: vec![] }, None);
            }
        }
        let at = row(ui, tr!("Les miens"));
        for (i, theme) in self.cfg.style.themes.clone().into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("mes thèmes", i)), &theme.name, kind(self.theme_open == Some(i))) {
                let picture = theme_file(&self.dir, i);
                self.apply_theme(theme, Some(picture));
                self.theme_open = Some(i);
            }
        }
        if self.ux.button(ui, slot(at, 4), Id::unique("enregistrer thème"), tr!("Enregistrer"), Kind::Primary) {
            self.save_theme();
            self.theme_open = Some(self.cfg.style.themes.len() - 1);
        }
        // Le thème à soi choisi : son nom, l'offrir à un ami en ligne, le retirer.
        if let Some(i) = self.theme_open.filter(|&i| i < self.cfg.style.themes.len()) {
            let at = row(ui, tr!("Ce thème"));
            let mut name = self.cfg.style.themes[i].name.clone();
            self.ux.field(ui, slot(at, 0).union(slot(at, 1)), Id::unique(("nom thème", i)), &mut name, tr!("Nom du thème"), 24);
            self.cfg.style.themes[i].name = name;
            // shortcut: deux amis en ligne au plus tiennent sur la ligne ; passer à une liste si cela gêne.
            for (k, (id, friend)) in self.social.friends().into_iter().filter(|(_, f)| f.online()).take(2).enumerate() {
                if self.ux.button(ui, slot(at, 2 + k), Id::unique(("offrir thème", k)), &tr!("À {0}", friend.name), Kind::Plain) {
                    self.social.send_theme(id, self.cfg.style.themes[i].clone(), self.rt.handle());
                }
            }
            if self.ux.button(ui, slot(at, 4), Id::unique(("retirer thème", i)), tr!("Supprimer"), Kind::Plain) {
                self.remove_theme(i);
            }
        }

        let at = row(ui, tr!("Lumière"));
        let follow = self.cfg.style.follow;
        for (i, (name, on)) in [(tr!("Sombre"), !follow && self.cfg.dark), (tr!("Clair"), !follow && !self.cfg.dark), (if cfg!(target_os = "android") { tr!("Système") } else { tr!("Comme Windows") }, follow)].into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("thème", i)), name, kind(on)) {
                self.cfg.style.follow = i == 2;
                if i < 2 {
                    self.cfg.dark = i == 0;
                }
            }
        }

        let at = row(ui, tr!("Couleurs"));
        // Celles du pass n'apparaissent qu'une fois gagnées, ou offertes avec un thème.
        let shown: Vec<usize> = (0..DUOS.len()).filter(|&i| i == self.cfg.style.colors || self.cfg.pass.owns_color(i)).collect();
        for (k, &i) in shown.iter().enumerate() {
            let (name, accent, second) = DUOS[i];
            let name = crate::langue::t(name);
            let c = at + vec2(22.0 + k as f32 * 52.0, 0.0);
            let cell = Rect::from_center_size(c, vec2(44.0, 44.0));
            let resp = self.ux.hit(ui, cell, Id::unique(("couleurs", i)), name);
            let p = ui.painter();
            p.circle_filled(c, 16.0, accent);
            p.with_clip_rect(cell.with_min_x(c.x)).circle_filled(c, 16.0, second);
            if i == self.cfg.style.colors {
                p.circle_filled(c, 5.5, pal.text);
                text(p, at + vec2(24.0 + shown.len() as f32 * 52.0, 0.0), Align2::LEFT_CENTER, name, 15.0, true, pal.text, 200.0);
            }
            if resp.has_focus() {
                self.ux.ring(ui, cell.shrink(4.0), 18.0);
            }
            if resp.clicked() {
                self.cfg.style.colors = i;
            }
        }

        let at = row(ui, tr!("Fond"));
        for (i, (name, back)) in [(tr!("Jaquette"), Back::Cover), (tr!("Couleurs"), Back::Colors), (tr!("Mon image"), Back::Picture)].into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("fond", i)), name, kind(self.cfg.style.back == back)) {
                // L'image ne remplace le fond qu'une fois choisie et lue.
                if back == Back::Picture { self.pick(Pick::Backdrop) } else { self.cfg.style.back = back }
            }
        }
        if self.ux.button(ui, slot(at, 4), Id::unique("vagues"), crate::pass::effect_name(self.cfg.style.effect), kind(self.cfg.style.waves)) {
            self.cfg.style.waves ^= true;
        }

        let at = row(ui, tr!("Sons"));
        for (i, name) in crate::sounds::CHIMES.into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("sons", i)), crate::langue::t(name), kind(self.cfg.style.chime as usize == i)) {
                self.cfg.style.chime = i as u8;
                self.sound(crate::sounds::Cue::Press);
            }
        }

        let at = row(ui, tr!("Jaquettes"));
        for (i, (name, covers)) in [(tr!("Petites"), 8), (tr!("Moyennes"), 6), (tr!("Grandes"), 5)].into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("taille", i)), name, kind(self.cfg.style.covers == covers)) {
                self.cfg.style.covers = covers;
            }
        }

        let at = row(ui, tr!("Disposition"));
        let now = (self.cfg.style.classic, self.cfg.style.rail);
        let homes = [(tr!("Grille d'icônes"), (false, false)), (tr!("Rubriques"), (true, false)), (tr!("Défilement"), (false, true))];
        for (i, (name, home)) in homes.into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("disposition", i)), name, kind(now == home)) {
                (self.cfg.style.classic, self.cfg.style.rail) = home;
            }
        }
        let at = row(ui, "Big Picture");
        for (i, (name, grid)) in [(tr!("Grille d'icônes"), true), (tr!("Défilement"), false)].into_iter().enumerate() {
            if self.ux.button(ui, slot(at, i), Id::unique(("disposition big picture", i)), name, kind(self.cfg.style.big_grid == grid)) {
                self.cfg.style.big_grid = grid;
            }
        }
        if now == (false, false) || self.cfg.style.big_grid {
            let at = row(ui, tr!("Grille"));
            let style = &mut self.cfg.style;
            let parts = [(tr!("Icônes des jeux"), &mut style.grid_icons), (tr!("Bandeau"), &mut style.grid_banner), (tr!("Raccourcis"), &mut style.grid_tiles)];
            for (i, (name, on)) in parts.into_iter().enumerate() {
                *on ^= self.ux.button(ui, slot(at, i), Id::unique(("grille", i)), name, kind(*on));
            }
        }

        let at = row(ui, tr!("Accueil"));
        let style = &mut self.cfg.style;
        let parts = [(tr!("Consoles"), &mut style.consoles), ("Big Picture", &mut style.big_picture), (tr!("Récents"), &mut style.recent), (tr!("Favoris"), &mut style.favourites)];
        for (i, (name, on)) in parts.into_iter().enumerate() {
            *on ^= self.ux.button(ui, slot(at, i), Id::unique(("accueil", i)), name, kind(*on));
        }
        if self.ux.button(ui, slot(at, 4), Id::unique("ranger"), tr!("Ranger"), Kind::Plain) {
            self.switch(if self.railed() { Tab::Games } else { Tab::Home });
            self.toggle_arranging();
        }

        // Deux rangées de boutons : sept widgets ne tiennent pas sur une.
        for (line, chunk) in crate::widgets::WIDGETS.chunks(4).enumerate() {
            let at = row(ui, if line == 0 { tr!("Widgets") } else { "" });
            for (i, (id, name)) in chunk.iter().enumerate() {
                let on = self.cfg.style.widgets.iter().any(|w| w == id);
                if self.ux.button(ui, slot(at, i), Id::unique(("widget", *id)), crate::langue::t(name), kind(on)) {
                    if on { self.cfg.style.widgets.retain(|w| w != id) } else { self.cfg.style.widgets.push(id.to_string()) }
                }
            }
        }

        let at = row(ui, tr!("Ambiance"));
        if self.ux.button(ui, slot(at, 0), Id::unique("boîtier animé"), tr!("Boîtier animé"), kind(self.cfg.style.case)) {
            self.cfg.style.case ^= true;
        }
        if self.ux.button(ui, slot(at, 1), Id::unique("sons"), tr!("Sons"), kind(self.cfg.style.sounds)) {
            self.cfg.style.sounds ^= true;
        }
        if self.ux.button(ui, slot(at, 2), Id::unique("sons des consoles"), tr!("Sons des consoles"), kind(self.cfg.style.boot && self.cfg.style.sounds)) {
            self.cfg.style.boot ^= true;
        }
        if cfg!(not(target_os = "android")) && self.ux.button(ui, slot(at, 3), Id::unique("mes sons"), tr!("Mes sons"), Kind::Plain) {
            let dir = self.boot_sounds();
            let help = tr!("Pose ici ton propre son de démarrage pour une console, en .wav ou .mp3 : 3ds, gc, n64, sms, md ou gb. Par exemple gc.wav pour la GameCube. Sans fichier, Decompii joue le sien.");
            let done = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("LISEZ-MOI.txt"), help)).and_then(|()| crate::sheet::open_folder(&dir));
            if let Err(e) = done {
                self.toast(e.to_string());
            }
        }
        if self.ux.button(ui, slot(at, 4), Id::unique("style d'origine"), tr!("Tout remettre"), Kind::Plain) {
            (self.cfg.dark, self.cfg.style) = (true, Style::default());
        }
        ui.allocate_space(vec2(1.0, y - space.top()));
        if before != (self.cfg.dark, self.cfg.style.clone()) {
            self.restyle();
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color32) -> f32 {
        let part = |v: u8| ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4);
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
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
        assert_eq!(import(&path, &dir).unwrap().resolution(), [2560, 853]);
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
