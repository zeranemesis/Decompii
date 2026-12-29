//! L'atelier de dessin : une image de case faite pixel par pixel, ou une feuille à envoyer à ses amis.
//! À la souris, au doigt ou à la manette.
use crate::{
    App, Event, Pick,
    friends::EndpointId,
    perso::{self, What},
    screens, style,
    sounds::Cue,
    ui::{self, INK, Kind, paragraph, text},
};
use eframe::egui::{Align2, Color32, ColorImage, Event as Input, EventFilter, Id, Key, Mesh, Painter, PointerButton, Rect, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage, imageops::FilterType};
use std::{io::Cursor, path::{Path, PathBuf}, sync::Arc};

/// Les côtés d'une toile, en pixels. Une image à soi plus petite que le dernier se montre à pixels nets.
pub const SIDES: [usize; 3] = [16, 32, 64];
/// La feuille d'un message, tout en largeur.
pub const SHEET: [usize; 2] = [160, 90];
const BRUSHES: [u8; 4] = [1, 2, 3, 5];
/// Combien de gestes se défont.
const PAST: usize = 60;
/// La toile, sous le curseur.
const BOARD: &str = "toile";

const PALETTE: [u32; 32] = [
    0x14121C, 0x4A4858, 0x8E8C9C, 0xC9C8D2, 0xFFFFFF, 0x5A3218, 0xA8703C, 0xFFD6B0, //
    0x8C1424, 0xA8420E, 0xB07808, 0x1E6428, 0x0E6464, 0x163C8C, 0x4A2088, 0x8C1C64, //
    0xE62E36, 0xF87A1E, 0xFFC81E, 0x3CB43C, 0x1EB4AA, 0x2878F0, 0x8246DC, 0xF050A0, //
    0xFF8C8C, 0xFFB878, 0xFFF08C, 0xA0E678, 0x8CF0E0, 0x8CC8FF, 0xC8A0FF, 0xFFB4DC,
];

/// Le nom de chaque couleur de la palette dans un message.
const INKS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyzABCDEF";

/// Le dessin reçu, réécrit proprement ; `None` s'il est faux.
pub fn checked(letter: &str) -> Option<String> {
    Canvas::from_letter(letter).map(|c| c.letter())
}

fn ink(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Canvas {
    size: [usize; 2],
    px: Vec<Color32>,
}

impl Canvas {
    fn new(size: [usize; 2]) -> Canvas {
        Canvas { size, px: vec![Color32::TRANSPARENT; size[0] * size[1]] }
    }

    fn empty(&self) -> bool {
        self.px.iter().all(|c| *c == Color32::TRANSPARENT)
    }

    fn at(&self, [x, y]: [i32; 2]) -> Option<usize> {
        let [w, h] = self.size.map(|s| s as i32);
        ((0..w).contains(&x) && (0..h).contains(&y)).then_some((y * w + x) as usize)
    }

    fn mirrored(&self, [x, y]: [i32; 2]) -> [i32; 2] {
        [self.size[0] as i32 - 1 - x, y]
    }

    /// Un trait droit d'une case à l'autre, sans trou même quand la main va vite.
    fn line(&mut self, from: [i32; 2], to: [i32; 2], brush: u8, color: Color32, mirror: bool) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let steps = dx.abs().max(dy.abs()).max(1);
        let near = (brush as i32 - 1) / 2;
        for s in 0..=steps {
            let along = |a: i32, d: i32| a + (d as f32 * s as f32 / steps as f32).round() as i32;
            let c = [along(from[0], dx), along(from[1], dy)];
            for n in 0..(brush as i32).pow(2) {
                let spot = [c[0] - near + n % brush as i32, c[1] - near + n / brush as i32];
                for spot in [Some(spot), mirror.then(|| self.mirrored(spot))].into_iter().flatten() {
                    if let Some(i) = self.at(spot) {
                        self.px[i] = color;
                    }
                }
            }
        }
    }

    /// Remplit la zone d'une seule couleur qui contient cette case.
    fn fill(&mut self, from: [i32; 2], color: Color32) {
        let Some(old) = self.at(from).map(|i| self.px[i]).filter(|c| *c != color) else { return };
        let mut next = vec![from];
        while let Some([x, y]) = next.pop() {
            if let Some(i) = self.at([x, y]).filter(|i| self.px[*i] == old) {
                self.px[i] = color;
                next.extend([[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]);
            }
        }
    }

    /// Le même dessin sur une toile plus fine, ou plus grosse.
    fn resized(&self, size: [usize; 2]) -> Canvas {
        let [w, h] = size;
        let px = (0..w * h).map(|i| self.px[i / w * self.size[1] / h * self.size[0] + i % w * self.size[0] / w]).collect();
        Canvas { size, px }
    }

    fn of(img: &RgbaImage) -> Canvas {
        Canvas { size: [img.width() as usize, img.height() as usize], px: img.pixels().map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])).collect() }
    }

    /// Un dessin fait ici, relu tel quel ; `None` pour toute autre image.
    fn read(file: &Path) -> Option<Canvas> {
        if std::fs::metadata(file).ok()?.len() > 64 << 10 {
            return None;
        }
        let img = image::load_from_memory_with_format(&std::fs::read(file).ok()?, ImageFormat::Png).ok()?;
        (img.width() == img.height() && SIDES.contains(&(img.width() as usize))).then(|| Canvas::of(&img.to_rgba8()))
    }

    /// Une image quelconque, entière au milieu de la toile, en gros pixels.
    fn trace(file: &Path, size: [usize; 2], unfolded: bool) -> Option<Canvas> {
        let [w, h] = size.map(|s| s as u32);
        let img = style::open(file)?;
        let small = if unfolded { crate::covers::face(img) } else { img }.resize(w, h, FilterType::Triangle).to_rgba8();
        let mut img = RgbaImage::new(w, h);
        image::imageops::replace(&mut img, &small, ((w - small.width()) / 2) as i64, ((h - small.height()) / 2) as i64);
        Some(Canvas::of(&img))
    }

    fn png(&self) -> Option<Vec<u8>> {
        let raw = self.px.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        let mut out = Cursor::new(vec![]);
        RgbaImage::from_raw(self.size[0] as u32, self.size[1] as u32, raw)?.write_to(&mut out, ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }

    fn image(&self) -> ColorImage {
        ColorImage::new(self.size, self.px.clone())
    }

    /// La feuille en toutes lettres : une couleur de la palette, puis combien de fois elle se suit.
    fn letter(&self) -> String {
        let near = |c: Color32| {
            if c.a() < 128 {
                return b'.';
            }
            let far = |rgb: u32| ink(rgb).to_array().iter().zip(c.to_array()).map(|(a, b)| (*a as i32 - b as i32).pow(2)).sum::<i32>();
            INKS[(0..PALETTE.len()).min_by_key(|i| far(PALETTE[*i])).unwrap_or(0)]
        };
        let mut out = String::new();
        for run in self.px.iter().map(|c| near(*c)).collect::<Vec<_>>().chunk_by(|a, b| a == b) {
            out.push(run[0] as char);
            if run.len() > 1 {
                out += &run.len().to_string();
            }
        }
        out
    }

    /// Vient d'une autre machine : une feuille entière et juste, ou rien.
    fn from_letter(text: &str) -> Option<Canvas> {
        let (total, mut px, mut left) = (SHEET[0] * SHEET[1], vec![], text);
        while let Some(c) = left.bytes().next() {
            let color = if c == b'.' { Color32::TRANSPARENT } else { ink(PALETTE[INKS.iter().position(|i| *i == c)?]) };
            let digits = left[1..].bytes().take_while(u8::is_ascii_digit).count();
            let run = if digits == 0 { 1 } else { left[1..=digits].parse::<usize>().ok()? };
            if run == 0 || run > total - px.len() {
                return None;
            }
            px.resize(px.len() + run, color);
            left = &left[1 + digits..];
        }
        (px.len() == total).then_some(Canvas { size: SHEET, px })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pencil,
    Eraser,
    Bucket,
    Pipette,
}

/// Les outils, leur nom, et leur image, en pixels elle aussi.
const TOOLS: [(Tool, &str, [&str; 9]); 4] = [
    (Tool::Pencil, later!("Crayon"), [".......##", "......###", ".....###.", "....###..", "...###...", "..###....", ".###.....", ".##......", "#........"]),
    (Tool::Eraser, later!("Gomme"), [".....##..", "....####.", "...######", "..######.", ".######..", "#..###...", "#...#....", ".#.#.....", "..#......"]),
    (Tool::Bucket, later!("Remplir"), ["...#.....", "..#.#....", "..###....", ".#####...", "#######..", ".#######.", "..#####.#", "...###..#", "....#...#"]),
    (Tool::Pipette, later!("Pipette"), ["......##.", ".....####", "...#.####", "....####.", "...#.##..", "..#.#.#..", ".#.#.....", "#.#......", "##......."]),
];

/// La capture sous une feuille : de quoi l'envoyer, et la peindre.
#[derive(Clone)]
pub struct Photo {
    pub bytes: Arc<[u8]>,
    /// L'originale, pour garder le résultat en grand ; absente quand elle vient d'un ami.
    pub from: Option<PathBuf>,
    pub tex: TextureHandle,
}

/// Un dessin prêt à peindre, et la photo dessous.
pub type Leaf = (TextureHandle, Option<TextureHandle>);

/// Une image entière dans cette place, à sa forme.
pub fn within(r: Rect, size: eframe::egui::Vec2) -> Rect {
    Rect::from_center_size(r.center(), size * (r.width() / size.x).min(r.height() / size.y))
}

/// La capture en grand, avec le dessin par-dessus.
fn laid(photo: &DynamicImage, canvas: &Canvas) -> RgbImage {
    let side = (photo.width().max((photo.height() * SHEET[0] as u32).div_ceil(SHEET[1] as u32))).div_ceil(SHEET[0] as u32).max(4);
    let [w, h] = SHEET.map(|s| s as u32 * side);
    let mut all = RgbImage::new(w, h);
    image::imageops::replace(&mut all, &photo.to_rgb8(), ((w - photo.width().min(w)) / 2).into(), ((h - photo.height().min(h)) / 2).into());
    for (x, y, dot) in all.enumerate_pixels_mut() {
        let c = canvas.px[(y / side) as usize * SHEET[0] + (x / side) as usize];
        if c.a() > 127 {
            *dot = image::Rgb([c.r(), c.g(), c.b()]);
        }
    }
    all
}

/// La feuille d'un message : le papier réglé ou la capture, le dessin, et l'étiquette de son auteur, à sa couleur.
pub fn sheet(p: &Painter, r: Rect, (tex, photo): &Leaf, who: &EndpointId, name: &str) {
    let tint = ink(PALETTE[16 + who.as_bytes()[0] as usize % 8]);
    let white = tint.lerp_to_gamma(Color32::WHITE, 0.96);
    p.rect_filled(r.expand(5.0), 10.0, tint);
    p.rect_filled(r, 6.0, if photo.is_some() { Color32::BLACK } else { white });
    if let Some(photo) = photo {
        ui::picture(p, within(r, photo.resolution_vec2()), 6.0, photo.id(), ui::FULL, Color32::WHITE);
    }
    for n in (1..5).filter(|_| photo.is_none()) {
        p.hline(r.x_range(), r.top() + r.height() * n as f32 / 5.0, Stroke::new(1.0, tint.lerp_to_gamma(Color32::WHITE, 0.7)));
    }
    let dark = if perso::luminance(tint) > 0.4 { INK } else { Color32::WHITE };
    let words = ui::text(p, r.min + vec2(9.0, 3.0), Align2::LEFT_TOP, name, 13.0, true, Color32::TRANSPARENT, r.width() * 0.45);
    let tab = eframe::egui::CornerRadius { nw: 6, ne: 0, sw: 0, se: 8 };
    p.rect_filled(Rect::from_min_max(r.min, words.max + vec2(9.0, 3.0)), tab, tint);
    text(p, r.min + vec2(9.0, 3.0), Align2::LEFT_TOP, name, 13.0, true, dark, r.width() * 0.45);
    ui::picture(p, r, 6.0, tex.id(), ui::FULL, Color32::WHITE);
}

/// La plus grande largeur d'un dessin à pixels tous égaux, dans cette place.
pub fn fit(ui: &Ui, wide: f32, size: [usize; 2]) -> eframe::egui::Vec2 {
    let ppp = ui.ctx().pixels_per_point();
    let cell = (wide * ppp / size[0] as f32).floor().max(1.0) / ppp;
    vec2(size[0] as f32, size[1] as f32) * cell
}

fn stamp(p: &Painter, r: Rect, art: &[&str; 9], color: Color32) {
    let size = r.size() / 9.0;
    for (y, line) in art.iter().enumerate() {
        for (x, _) in line.bytes().enumerate().filter(|b| b.1 == b'#') {
            p.rect_filled(Rect::from_min_size(r.min + vec2(x as f32, y as f32) * size, size + vec2(0.3, 0.3)), 0.0, color);
        }
    }
}

pub struct Drawing {
    /// La case qui prendra ce dessin ; vide : une nouvelle.
    key: String,
    /// L'ami à qui l'envoyer, et si tous le reçoivent.
    to: Option<EndpointId>,
    all: bool,
    pub photo: Option<Photo>,
    canvas: Canvas,
    undo: Vec<Canvas>,
    redo: Vec<Canvas>,
    tool: Tool,
    color: Color32,
    brush: u8,
    mirror: bool,
    /// La case de la toile sous le curseur.
    at: [i32; 2],
    /// Le geste en cours : son outil, et sa dernière case.
    stroke: Option<(Tool, [i32; 2])>,
    /// Ce geste est tracé à la souris ou au doigt.
    hand: bool,
    tex: TextureHandle,
    stale: bool,
}

impl Drawing {
    /// Une feuille, à envoyer ou à garder dans l'album ; sinon, l'image d'une case.
    fn letter(&self) -> bool {
        self.canvas.size == SHEET
    }

    fn blank(&self) -> bool {
        self.canvas.empty() && self.photo.is_none()
    }

    /// Une seule action, qui se défait.
    fn change(&mut self, new: Canvas) {
        self.begin();
        self.canvas = new;
        self.end();
    }

    fn begin(&mut self) {
        self.undo.push(self.canvas.clone());
    }

    fn end(&mut self) {
        self.stale = true;
        if self.undo.last() == Some(&self.canvas) {
            self.undo.pop();
            return;
        }
        self.redo.clear();
        if self.undo.len() > PAST {
            self.undo.remove(0);
        }
    }

    fn lift(&mut self) {
        self.hand = false;
        if self.stroke.take().is_some() {
            self.end();
        }
    }

    fn step(&mut self, back: bool) {
        // Au milieu d'un trait, il n'est pas encore à défaire.
        if self.stroke.is_some() {
            return;
        }
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(c) = from.pop() {
            to.push(std::mem::replace(&mut self.canvas, c));
            self.stale = true;
            self.keep_inside();
        }
    }

    fn keep_inside(&mut self) {
        let [w, h] = self.canvas.size.map(|s| s as i32 - 1);
        self.at = [self.at[0].clamp(0, w), self.at[1].clamp(0, h)];
    }

    fn paint(&mut self, tool: Tool, to: [i32; 2]) {
        let color = if tool == Tool::Eraser { Color32::TRANSPARENT } else { self.color };
        match self.stroke {
            None => {
                self.begin();
                match tool {
                    Tool::Bucket => {
                        self.canvas.fill(to, color);
                        if self.mirror {
                            self.canvas.fill(self.canvas.mirrored(to), color);
                        }
                    }
                    Tool::Pipette => {
                        if let Some(c) = self.canvas.at(to).map(|i| self.canvas.px[i]).filter(|c| *c != Color32::TRANSPARENT) {
                            (self.color, self.tool) = (c, Tool::Pencil);
                        }
                    }
                    _ => self.canvas.line(to, to, self.brush, color, self.mirror),
                }
            }
            Some((_, from)) if from != to && matches!(tool, Tool::Pencil | Tool::Eraser) => self.canvas.line(from, to, self.brush, color, self.mirror),
            _ => return,
        }
        (self.stroke, self.stale) = (Some((tool, to)), true);
    }

    fn next_color(&mut self, step: usize) {
        let now = PALETTE.iter().position(|c| ink(*c) == self.color).unwrap_or(PALETTE.len() - step);
        self.color = ink(PALETTE[(now + step) % PALETTE.len()]);
        self.tool = if self.tool == Tool::Bucket { Tool::Bucket } else { Tool::Pencil };
    }
}

impl App {
    /// Dessine l'image de la case `key`, ou d'une nouvelle s'il est vide. Un dessin déjà fait ici se retouche.
    pub fn open_drawing(&mut self, key: &str) {
        let n = self.piece(key).map(|p| p.image).or(self.cfg.style.arts.get(key).filter(|a| a.mode == 4).map(|a| a.image)).unwrap_or(0);
        let canvas = (n > 0).then(|| Canvas::read(&self.art_path(n))).flatten().unwrap_or_else(|| Canvas::new([SIDES[1]; 2]));
        self.start_drawing(key, None, None, canvas);
    }

    /// Une feuille pour cet ami : blanche, ou un dessin de la conversation à continuer.
    pub fn open_letter(&mut self, to: EndpointId, from: Option<&crate::friends::Note>) {
        let canvas = from.and_then(|n| Canvas::from_letter(n.drawing.as_ref()?)).unwrap_or_else(|| Canvas::new(SHEET));
        let photo = from.and_then(|n| self.sent_photo(n.photo.as_ref()?));
        self.start_drawing("", Some(to), photo, canvas);
    }

    /// La photo d'un message, à remettre sous un dessin.
    fn sent_photo(&self, name: &str) -> Option<Photo> {
        let bytes = self.social.photo(name)?;
        Some(Photo { tex: self.photo_tex(&bytes)?, bytes: bytes.into(), from: None })
    }

    pub fn photo_tex(&self, bytes: &[u8]) -> Option<TextureHandle> {
        let img = crate::photo::read(bytes)?.to_rgb8();
        let image = ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img);
        Some(self.ctx.load_texture("photo", image, TextureOptions::LINEAR))
    }

    /// Dessiner sur une capture, pour un ami ou pour l'album.
    #[cfg(not(target_os = "android"))]
    pub fn draw_on(&mut self, photo: Photo, to: Option<EndpointId>) {
        self.start_drawing("", to, Some(photo), Canvas::new(SHEET));
    }

    /// Répondre en dessin, depuis l'annonce.
    pub fn draw_back(&mut self, id: EndpointId) {
        // Un dessin ou un Mii en cours ne se perd pas : la conversation attend derrière.
        let free = self.drawing.is_none() && self.atelier.is_none();
        if free && self.is_friend(id) {
            self.switch(crate::Tab::Friends);
            self.open_chat(id);
            self.open_letter(id, None);
        }
    }

    /// Le dessin d'un message, prêt à peindre.
    pub fn letter_tex(&mut self, note: &crate::friends::Note) -> Option<Leaf> {
        let number = (note.mine, note.number);
        if !self.letters.contains_key(&number) {
            let image = Canvas::from_letter(note.drawing.as_ref()?)?.image();
            let photo = note.photo.as_ref().and_then(|n| self.photo_tex(&self.social.photo(n)?));
            self.letters.insert(number, (self.ctx.load_texture("feuille", image, TextureOptions::NEAREST), photo));
        }
        self.letters.get(&number).cloned()
    }

    fn start_drawing(&mut self, key: &str, to: Option<EndpointId>, photo: Option<Photo>, canvas: Canvas) {
        let tex = self.ctx.load_texture("dessin", canvas.image(), TextureOptions::NEAREST);
        let at = canvas.size.map(|s| s as i32 / 2);
        // Un mot s'écrit en noir, d'un trait qui se voit, ou en jaune sur une photo ; une case commence en couleur.
        let (color, brush) = if photo.is_some() { (18, 2) } else if to.is_some() { (0, 2) } else { (16, 1) };
        self.drawing = Some(Drawing { key: key.into(), to, all: false, photo, canvas, undo: vec![], redo: vec![], tool: Tool::Pencil, color: ink(PALETTE[color]), brush, mirror: false, at, stroke: None, hand: false, tex, stale: false });
        self.confirm = None;
        self.ux.refocus = Some(Id::unique(BOARD));
    }

    /// Retour : de la toile aux outils à la manette, puis hors de l'atelier. Un dessin commencé demande confirmation.
    pub fn leave_drawing(&mut self, button: bool) {
        let Some(d) = &self.drawing else { return };
        if !button && self.pad.used && self.ux.last == Some(Id::unique(BOARD)) {
            self.ux.refocus = Some(Id::unique((BOARD, "outil", 0usize)));
        } else if !d.undo.is_empty() && self.confirm.as_deref() != Some("dessin") {
            self.confirm = Some("dessin".into());
            self.toast(tr!("Appuie encore pour jeter ton dessin"));
            // Échap a lâché le curseur : il attend sur « Annuler ».
            self.ux.refocus = Some(Id::unique((BOARD, "fin", 0usize)));
        } else {
            self.close_drawing();
        }
    }

    fn close_drawing(&mut self) {
        let Some(d) = self.drawing.take() else { return };
        self.confirm = None;
        #[cfg(not(target_os = "android"))]
        if self.back_to_album() {
            return;
        }
        self.ux.refocus = Some(if d.to.is_some() { Id::unique("dessiner ami") } else if d.key.is_empty() { Id::unique(("poser", "dessin", tr!("Dessin"))) } else { Id::unique("dessiner") });
    }

    /// Le dessin devient l'image de sa case.
    fn keep_drawing(&mut self) {
        if let Some((d, to)) = self.drawing.as_ref().and_then(|d| Some((d, d.to?))).filter(|(d, _)| !d.blank()) {
            let (letter, all, photo) = (d.canvas.letter(), d.all, d.photo.clone());
            self.close_drawing();
            let friends = self.social.friends().into_iter().filter(|(id, f)| *id == to || all && f.state == crate::friends::State::Friend);
            for (id, friend) in friends {
                self.social.post(id, tr!("Je t'ai envoyé un dessin : mets Decompii à jour pour le voir"), Some(letter.clone()), photo.as_ref().map(|p| &*p.bytes), self.rt.handle());
                // Depuis l'album, la conversation n'est pas là pour le montrer.
                if self.chat.is_none() && !all {
                    self.toast(tr!("Envoyé à {0}", friend.name));
                }
            }
            if self.chat.is_none() && all {
                self.toast(tr!("Envoyé à tous tes amis"));
            }
            return self.sound(Cue::Land);
        }
        #[cfg(not(target_os = "android"))]
        if let Some((canvas, from)) = self.drawing.as_ref().and_then(|d| Some((d.canvas.clone(), d.photo.as_ref()?.from.clone()?))) {
            self.close_drawing();
            return self.keep_capture(from, move |img| laid(&img, &canvas).into());
        }
        let Some(png) = self.drawing.as_ref().filter(|d| !d.canvas.empty()).and_then(|d| d.canvas.png()) else {
            return self.toast(tr!("Ta toile est vide : dessine quelque chose"));
        };
        let key = self.drawing.as_ref().map_or_else(String::new, |d| d.key.clone());
        self.close_drawing();
        let key = if key.is_empty() { self.add_piece(What::Picture, "", [2, 2]) } else { key };
        let dir = self.look_dir();
        self.sound(Cue::Land);
        self.background(async move { tokio::task::spawn_blocking(move || Event::CaseImage(key, perso::keep_image(&png, &dir))).await.ok() });
    }

    /// Une image choisie, à redessiner en pixels.
    fn trace(&self, path: PathBuf, size: [usize; 2], unfolded: bool) {
        self.background(async move { Some(Event::Traced(tokio::task::spawn_blocking(move || Canvas::trace(&path, size, unfolded)).await.ok()?)) });
    }

    pub fn trace_picked(&self, path: PathBuf) {
        if let Some(d) = &self.drawing {
            self.trace(path, d.canvas.size, false);
        }
    }

    pub fn traced(&mut self, canvas: Option<Canvas>) {
        let Some(d) = &mut self.drawing else { return };
        match canvas {
            // Pendant la lecture, un trait a pu commencer, ou la finesse changer.
            Some(c) => {
                d.lift();
                let size = d.canvas.size;
                d.change(if c.size == size { c } else { c.resized(size) });
                self.confirm = None;
            }
            None => self.toast(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP")),
        }
    }

    pub fn drawing_screen(&mut self, ui: &mut Ui, screen: Rect) {
        let Some(mut d) = self.drawing.take() else { return };
        let area = screen.shrink2(vec2(44.0, 28.0));
        let wide = (area.width() * 0.4).clamp(330.0, 480.0);
        let room = area.width() - wide - 18.0 - 36.0;
        let size = fit(ui, room.min((area.height() - 36.0) * d.canvas.size[0] as f32 / d.canvas.size[1] as f32), d.canvas.size) + vec2(36.0, 36.0);
        let left = area.center().x - (size.x + 18.0 + wide) / 2.0;
        let board = Rect::from_min_size(pos2(left, area.center().y - size.y / 2.0), size);
        let panel = Rect::from_min_size(pos2(board.right() + 18.0, area.top()), vec2(wide, area.height()));
        self.ux.glass(ui.painter(), board, 28.0);
        self.ux.glass(ui.painter(), panel, 28.0);
        self.draw_board(ui, board.shrink(18.0), &mut d);
        let done = self.drawing_panel(ui, panel, &mut d);
        if std::mem::take(&mut d.stale) {
            d.tex.set(d.canvas.image(), TextureOptions::NEAREST);
            ui.ctx().request_repaint();
        }
        self.drawing = Some(d);
        match done {
            Some(true) => self.keep_drawing(),
            Some(false) => self.leave_drawing(true),
            None => {}
        }
    }

    fn draw_board(&mut self, ui: &Ui, r: Rect, d: &mut Drawing) {
        let (p, pal, id) = (ui.painter().clone(), self.ux.pal, Id::unique(BOARD));
        let resp = self.ux.board(ui, r, id, tr!("Toile"));
        let focus = ui.memory(|m| m.has_focus(id));
        self.pad.brisk = focus;
        if focus {
            // Les flèches bougent dans la toile, pas d'un bouton à l'autre.
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        }
        let cell = r.width() / d.canvas.size[0] as f32;
        // La feuille est grande : la manette y avance de deux en deux, le trait reste plein.
        let step = if d.letter() { 2 } else { 1 };
        let under = |at: eframe::egui::Pos2| ((at - r.min) / cell).floor();
        let (events, pointer, down, moved) = ui.input(|i| (i.events.clone(), i.pointer.interact_pos(), i.pointer.any_down(), i.pointer.delta() != vec2(0.0, 0.0)));
        let idle = d.stroke.is_none();
        // Chaque mouvement compte, pas un par image : une courbe rapide reste une courbe.
        for e in &events {
            let (at, tool) = match e {
                Input::PointerButton { pos, button, pressed: true, .. } if d.stroke.is_none() && r.contains(*pos) && ui.ctx().layer_id_at(*pos).is_none_or(|l| l == ui.layer_id()) => {
                    d.hand = true;
                    (*pos, if *button == PointerButton::Secondary { Tool::Eraser } else { d.tool })
                }
                Input::PointerMoved(pos) if d.hand => (*pos, d.stroke.map_or(d.tool, |s| s.0)),
                Input::PointerButton { pressed: false, .. } if d.hand => {
                    d.lift();
                    continue;
                }
                _ => continue,
            };
            let c = under(at);
            d.at = [c.x as i32, c.y as i32];
            d.paint(tool, d.at);
            d.keep_inside();
        }
        if d.hand && !down {
            d.lift(); // relevé hors de la fenêtre
        }
        let mut fresh = false;
        for e in &events {
            let Input::Key { key, pressed: true, repeat, modifiers, .. } = e else { continue };
            if self.ux.was_editing() {
                continue;
            }
            match key {
                Key::ArrowLeft if focus => d.at[0] -= step,
                Key::ArrowRight if focus => d.at[0] += step,
                Key::ArrowUp if focus => d.at[1] -= step,
                Key::ArrowDown if focus => d.at[1] += step,
                Key::Enter | Key::Space if focus => fresh |= !repeat,
                Key::F => d.tool = if d.tool == Tool::Eraser { Tool::Pencil } else { Tool::Eraser },
                Key::R => d.step(true),
                Key::Z if modifiers.command => d.step(modifiers.shift),
                Key::Y if modifiers.command => d.step(false),
                Key::PageDown => d.next_color(1),
                Key::PageUp => d.next_color(PALETTE.len() - 1),
                Key::Home | Key::End => {
                    let now = BRUSHES.iter().position(|b| *b == d.brush).unwrap_or(0);
                    d.brush = BRUSHES[if *key == Key::End { (now + 1).min(BRUSHES.len() - 1) } else { now.saturating_sub(1) }];
                }
                _ => {}
            }
            d.keep_inside();
        }
        let held = focus && (ui.input(|i| i.key_down(Key::Enter) || i.key_down(Key::Space)) || self.pad.holding(Key::Enter));
        if !d.hand {
            if fresh || held && d.stroke.is_some() {
                d.paint(d.stroke.map_or(d.tool, |s| s.0), d.at);
            } else if d.stroke.is_some() {
                d.lift();
            } else if resp.hovered() && moved && let Some(at) = pointer {
                let c = under(at);
                d.at = [c.x as i32, c.y as i32];
                d.keep_inside();
            }
        }
        if idle && d.stale {
            self.confirm = None;
            self.sound(if matches!(d.tool, Tool::Bucket | Tool::Pipette) { Cue::Pop } else { Cue::Step });
        }
        if held {
            ui.ctx().request_repaint(); // la manette ne prévient pas quand le bouton se relève
        }

        if d.letter() {
            let name = self.cfg.name.clone();
            sheet(&p, r, &(d.tex.clone(), d.photo.as_ref().map(|p| p.tex.clone())), &self.social.id(), &name);
        } else {
            self.checkers(&p, r, d, cell);
        }
        if d.mirror {
            p.vline(r.center().x, r.y_range(), Stroke::new(2.0, pal.accent));
        }
        if focus || resp.hovered() {
            let size = if matches!(d.tool, Tool::Pencil | Tool::Eraser) { d.brush as i32 } else { 1 };
            let from = d.at.map(|v| (v - (size - 1) / 2) as f32 * cell);
            let spot = Rect::from_min_size(r.min + vec2(from[0], from[1]), vec2(size as f32, size as f32) * cell);
            let clip = p.with_clip_rect(r.expand(4.0));
            if d.tool != Tool::Eraser && d.tool != Tool::Pipette && d.stroke.is_none() {
                clip.rect_filled(spot, 0.0, d.color.gamma_multiply(0.6));
            }
            clip.rect_stroke(spot, 2.0, Stroke::new(4.0, Color32::from_black_alpha(200)), StrokeKind::Outside);
            clip.rect_stroke(spot, 2.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
        }
        if focus {
            self.ux.ring(ui, r, 6.0);
        }
    }

    /// Le damier dit ce qui restera transparent, la grille où tombent les pixels.
    fn checkers(&self, p: &Painter, r: Rect, d: &Drawing, cell: f32) {
        let pal = self.ux.pal;
        let shades = if pal.dark { [58, 70] } else { [236, 218] }.map(Color32::from_gray);
        let mut mesh = Mesh::default();
        for n in 0..256 {
            let (x, y) = (n % 16, n / 16);
            mesh.add_colored_rect(Rect::from_min_size(r.min + vec2(x as f32, y as f32) * r.width() / 16.0, r.size() / 16.0), shades[(x + y) % 2]);
        }
        p.add(mesh);
        p.image(d.tex.id(), r, ui::FULL, Color32::WHITE);
        for n in 1..d.canvas.size[0] {
            let (at, strong) = (n as f32 * cell, n % 8 == 0);
            let line = Stroke::new(1.0, Color32::from_rgba_unmultiplied(128, 128, 140, if strong { 90 } else if cell > 7.0 { 36 } else { 0 }));
            p.vline(r.left() + at, r.y_range(), line);
            p.hline(r.x_range(), r.top() + at, line);
        }
    }

    /// À qui part la feuille : cet ami, ou tous.
    fn letter_head(&mut self, ui: &Ui, space: Rect, d: &mut Drawing) {
        let pal = self.ux.pal;
        let Some(to) = d.to else {
            text(ui.painter(), space.min, Align2::LEFT_TOP, tr!("Dessiner dessus"), 24.0, true, pal.text, space.width());
            paragraph(ui.painter(), space.min + vec2(0.0, 40.0), tr!("Une copie ira dans ton album : la capture d'origine reste intacte."), 14.0, false, pal.muted, space.width(), 3);
            return;
        };
        let friends = self.social.friends();
        let name = friends.iter().find(|(id, _)| *id == to).map_or("", |(_, f)| &f.name);
        text(ui.painter(), space.min, Align2::LEFT_TOP, if d.photo.is_some() { tr!("Envoyer une capture") } else { tr!("Envoyer un dessin") }, 24.0, true, pal.text, space.width());
        let some = friends.iter().filter(|(_, f)| f.state == crate::friends::State::Friend).count() > 1;
        let w = (space.width() - 8.0) / 2.0;
        for (i, (label, all)) in [(name, false), (tr!("Tous mes amis"), true)].into_iter().enumerate().take(1 + some as usize) {
            let r = Rect::from_min_size(space.min + vec2(i as f32 * (w + 8.0), 46.0), vec2(w, 38.0));
            if self.ux.button(ui, r, Id::unique((BOARD, "pour", i)), label, if d.all == all { Kind::Primary } else { Kind::Plain }) {
                d.all = all;
            }
        }
    }

    /// Les outils. Rend « vrai » pour garder le dessin, « faux » pour partir.
    fn drawing_panel(&mut self, ui: &mut Ui, panel: Rect, d: &mut Drawing) -> Option<bool> {
        let pal = self.ux.pal;
        let mut done = None;
        let id = |what: &'static str, n: usize| Id::unique((BOARD, what, n));
        let foot = Rect::from_min_max(pos2(panel.left() + 22.0, panel.bottom() - 112.0), panel.max - vec2(22.0, 16.0));
        let old = (d.tool, d.color);
        screens::scroll(ui, panel.with_max_y(foot.top() - 4.0), "outils dessin", |ui, space| {
            let p = ui.painter().clone();
            let space = space.expand2(vec2(2.0, 8.0));
            let mut y = space.top();
            let gap = 8.0;
            let cut = |y: f32, tall: f32, of: usize, i: usize| {
                let w = (space.width() - gap * (of - 1) as f32) / of as f32;
                Rect::from_min_size(pos2(space.left() + i as f32 * (w + gap), y), vec2(w, tall))
            };

            if d.letter() {
                self.letter_head(ui, space, d);
            } else {
                // Le titre, la finesse, et ce que la case montrera.
                let shown = Rect::from_min_size(pos2(space.right() - 84.0, y), vec2(84.0, 84.0));
                p.rect_filled(shown, 18.0, pal.plate[1]);
                ui::picture(&p, shown, 18.0, d.tex.id(), ui::FULL, Color32::WHITE);
                p.rect_stroke(shown, 18.0, Stroke::new(1.5, pal.edge), StrokeKind::Inside);
                text(&p, pos2(space.left(), y), Align2::LEFT_TOP, tr!("Atelier de dessin"), 24.0, true, pal.text, space.width() - 98.0);
                let w = ((space.width() - 98.0 - 2.0 * gap) / 3.0).min(84.0);
                for (i, side) in SIDES.into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(space.left() + i as f32 * (w + gap), y + 46.0), vec2(w, 38.0));
                    let on = d.canvas.size[0] == side;
                    if self.ux.sign(ui, r, id("finesse", side), &tr!("Finesse : {0} pixels", side), &side.to_string(), if on { Kind::Primary } else { Kind::Plain }) && !on {
                        d.at = d.at.map(|v| (v as usize * side / d.canvas.size[0]) as i32);
                        d.change(d.canvas.resized([side; 2]));
                        self.confirm = None;
                    }
                }
            }
            y += 98.0;

            for (i, (tool, name, art)) in TOOLS.iter().enumerate() {
                let r = cut(y, 64.0, 4, i);
                let resp = self.ux.hit(ui, r, id("outil", i), crate::langue::t(name));
                let on = d.tool == *tool;
                if on { _ = p.rect_filled(r, 16.0, pal.accent) } else { ui::gradient(&p, r, 16.0, pal.plate) }
                let color = if on { INK } else { pal.text };
                stamp(&p, Rect::from_center_size(r.center() - vec2(0.0, 10.0), vec2(27.0, 27.0)), art, color);
                text(&p, r.center_bottom() - vec2(0.0, 7.0), Align2::CENTER_BOTTOM, crate::langue::t(name), 13.0, true, color, r.width() - 8.0);
                if resp.has_focus() {
                    self.ux.ring(ui, r, 16.0);
                }
                if resp.clicked() {
                    d.tool = *tool;
                    self.back_to_board();
                }
            }
            y += 74.0;

            for (i, brush) in BRUSHES.into_iter().enumerate() {
                let r = cut(y, 38.0, 8, i);
                let resp = self.ux.hit(ui, r, id("trait", i), &tr!("Trait : {0}", brush));
                let on = d.brush == brush;
                if on { _ = p.rect_filled(r, 12.0, pal.accent) } else { ui::gradient(&p, r, 12.0, pal.plate) }
                let s = 3.0 + brush as f32 * 3.4;
                p.rect_filled(Rect::from_center_size(r.center(), vec2(s, s)), 0.0, if on { INK } else { pal.text });
                if resp.has_focus() {
                    self.ux.ring(ui, r, 12.0);
                }
                if resp.clicked() {
                    d.brush = brush;
                }
            }
            if self.ux.button(ui, cut(y, 38.0, 2, 1), id("symétrie", 0), tr!("Symétrie"), if d.mirror { Kind::Primary } else { Kind::Plain }) {
                d.mirror ^= true;
            }
            y += 48.0;

            for (i, rgb) in PALETTE.into_iter().enumerate() {
                let color = ink(rgb);
                let r = cut(y + (i / 8) as f32 * 38.0, 32.0, 8, i % 8);
                let resp = self.ux.hit(ui, r, id("couleur", i), &perso::to_hex(color));
                p.rect_filled(r, 9.0, color);
                p.rect_stroke(r, 9.0, Stroke::new(1.0, pal.edge), StrokeKind::Inside);
                if d.color == color {
                    p.rect_stroke(r.shrink(1.5), 8.0, Stroke::new(3.0, if perso::luminance(color) > 0.4 { INK } else { Color32::WHITE }), StrokeKind::Inside);
                }
                if resp.has_focus() {
                    self.ux.ring(ui, r, 9.0);
                }
                if resp.clicked() {
                    d.color = color;
                    self.back_to_board();
                }
            }
            y += 4.0 * 38.0 + 4.0;

            // Un message ne connaît que les couleurs de la palette : l'ami voit exactement ce qui part.
            let letter = d.letter();
            if !letter {
                let now = cut(y, 38.0, 4, 0);
                p.rect_filled(now, 12.0, d.color);
                p.rect_stroke(now, 12.0, Stroke::new(1.5, pal.edge), StrokeKind::Inside);
                if let Some(c) = self.code_field(ui, cut(y, 38.0, 4, 1).union(cut(y, 38.0, 4, 2)).with_max_x(cut(y, 38.0, 2, 0).right()), BOARD, Some(d.color)) {
                    d.color = c;
                }
            }
            if self.ux.button(ui, if letter { cut(y, 38.0, 1, 0) } else { cut(y, 38.0, 2, 1) }, id("effacer", 0), tr!("Tout effacer"), Kind::Plain) {
                d.change(Canvas::new(d.canvas.size));
                self.confirm = None;
            }
            y += 48.0;

            for (i, (name, back)) in [(tr!("Défaire"), true), (tr!("Rétablir"), false)].into_iter().enumerate() {
                if self.ux.button(ui, cut(y, 38.0, 2, i), id("pas", i), name, Kind::Plain) {
                    d.step(back);
                }
            }
            y += 48.0;

            let games = self.games.clone();
            let cover = d.key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)).and_then(|g| self.cover_file(g));
            let whole = cut(y, 38.0, 1, 0);
            #[cfg(not(target_os = "android"))]
            if d.to.is_some() {
                let label = if d.photo.is_some() { tr!("Retirer la capture") } else { tr!("Sur une capture…") };
                if self.ux.button(ui, cut(y, 38.0, 2, 1), id("capture", 0), label, Kind::Plain) && d.photo.take().is_none() {
                    self.pick_capture();
                }
            }
            let half = cover.is_some() || d.to.is_some() && cfg!(not(target_os = "android"));
            if self.ux.button(ui, if half { cut(y, 38.0, 2, 0) } else { whole }, id("image", 0), tr!("Partir d'une image…"), Kind::Plain) {
                self.art_for = Some("dessin".into());
                self.pick(Pick::PartArt);
            }
            if let Some((cover, unfolded)) = cover && self.ux.button(ui, cut(y, 38.0, 2, 1), id("image", 1), tr!("Partir de sa jaquette"), Kind::Plain) {
                self.trace(cover, d.canvas.size, unfolded);
            }
            y += 44.0;
            ui.allocate_space(vec2(1.0, y - space.top()));
        });
        // Une couleur choisie ne laisse pas la gomme en main.
        if d.color != old.1 && matches!(old.0, Tool::Eraser | Tool::Pipette) && d.tool == old.0 {
            d.tool = Tool::Pencil;
        }

        let half = (foot.width() - 12.0) / 2.0;
        let button = |i: f32| Rect::from_min_size(pos2(foot.left() + i * (half + 12.0), foot.top() + 4.0), vec2(half, 46.0));
        if self.ux.button(ui, button(0.0), id("fin", 0), tr!("Annuler"), Kind::Plain) {
            done = Some(false);
        }
        if self.ux.button(ui, button(1.0), id("fin", 1), if d.to.is_some() { tr!("Envoyer") } else if d.letter() { tr!("Garder") } else { tr!("Terminé") }, Kind::Primary) {
            done = Some(true);
        }
        let key = |k| self.pad.label(k);
        let hint = if self.pad.used {
            let list = [
                (key(Key::Enter), tr!("Dessiner")),
                (key(Key::F), tr!("Gomme")),
                (key(Key::R), tr!("Défaire")),
                (&format!("{} {}", key(Key::PageUp), key(Key::PageDown)), tr!("Couleur")),
                (key(Key::Escape), tr!("Outils")),
            ];
            list.map(|(k, what)| format!("{k} {what}")).join("  ·  ")
        } else {
            tr!("Clic droit : gomme  ·  R : défaire  ·  Page haut et bas : couleur").to_string()
        };
        paragraph(ui.painter(), pos2(foot.left() + 2.0, foot.top() + 58.0), &hint, 13.0, false, pal.muted, foot.width() - 4.0, 2);
        done
    }

    /// À la manette, un outil ou une couleur choisi ramène sur la toile.
    fn back_to_board(&mut self) {
        if self.pad.used {
            self.ux.refocus = Some(Id::unique(BOARD));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color32 = Color32::from_rgb(230, 46, 54);

    #[test]
    fn a_kept_drawing_covers_the_capture_and_nothing_else() {
        let blue = image::Rgb([0, 0, 200]);
        let mut c = Canvas::new(SHEET);
        c.line([0, 0], [159, 0], 1, RED, false);
        let img = laid(&RgbImage::from_pixel(1920, 1080, blue).into(), &c);
        assert_eq!(img.dimensions(), (1920, 1080));
        assert!(*img.get_pixel(1919, 11) == image::Rgb([230, 46, 54]) && *img.get_pixel(0, 12) == blue);
        // Un écran 4:3 garde sa taille, entre deux bandes noires.
        let img = laid(&RgbImage::from_pixel(640, 480, blue).into(), &Canvas::new(SHEET));
        assert!(img.width() >= 854 && *img.get_pixel(img.width() / 2, img.height() / 2) == blue && img.get_pixel(0, 0).0 == [0; 3]);
        assert_eq!(img.pixels().filter(|p| **p == blue).count(), 640 * 480);
    }

    #[test]
    fn a_fast_line_has_no_hole_and_stays_on_the_canvas() {
        let mut c = Canvas::new([16; 2]);
        c.line([-3, 0], [20, 9], 1, RED, false);
        assert!((0..16).all(|x| (0..16).any(|y| c.px[y * 16 + x] == RED)));
        let mut c = Canvas::new([16; 2]);
        c.line([0, 0], [2, 0], 3, RED, true);
        assert!((0..256).all(|i| c.px[i] == c.px[i / 16 * 16 + 15 - i % 16]) && c.px[16 + 15] == RED);
    }

    #[test]
    fn filling_stops_at_the_outline() {
        let mut c = Canvas::new([16; 2]);
        c.line([4, 0], [4, 15], 1, RED, false);
        c.fill([0, 0], Color32::WHITE);
        c.fill([0, 0], Color32::WHITE); // déjà de cette couleur : rien, et sans fin
        assert_eq!([c.px[3], c.px[4], c.px[5]], [Color32::WHITE, RED, Color32::TRANSPARENT]);
        c.fill([99, 0], RED);
    }

    #[test]
    fn a_kept_drawing_comes_back_pixel_for_pixel() {
        let dir = std::env::temp_dir().join(format!("decompii-dessin-{}", std::process::id()));
        let mut c = Canvas::new([16; 2]);
        c.line([1, 1], [9, 5], 2, RED, true);
        let n = perso::keep_image(&c.png().unwrap(), &dir).unwrap();
        let file = perso::image_file(&dir, n);
        assert_eq!(Canvas::read(&file).as_ref(), Some(&c));
        assert_eq!(c.resized([64; 2]).resized([16; 2]), c);
        // Une photo n'est pas un dessin, mais se redessine, entière et centrée.
        let photo = dir.join("photo.png");
        RgbaImage::from_pixel(90, 45, image::Rgba([230, 46, 54, 255])).save(&photo).unwrap();
        assert!(Canvas::read(&photo).is_none());
        let traced = Canvas::trace(&photo, [32; 2], false).unwrap();
        assert_eq!([traced.px[0], traced.px[16 * 32]], [Color32::TRANSPARENT, RED]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_letter_arrives_whole_or_not_at_all() {
        let mut c = Canvas::new(SHEET);
        PALETTE.iter().enumerate().for_each(|(i, rgb)| c.line([i as i32 * 5, 0], [159 - i as i32, 89], 2, ink(*rgb), false));
        assert_eq!(Canvas::from_letter(&c.letter()), Some(c.clone()));
        // Une couleur hors palette prend la plus proche.
        c.px[0] = RED;
        assert!(c.letter().starts_with('q'));
        assert_eq!(checked("a7200.7200").as_deref(), Some("a7200.7200"));
        assert_eq!(checked(&"a00001".repeat(14400)).as_deref(), Some("a14400"));
        for bad in ["", "a", "a14401", "a14400b", "a0b14400", "a99999999999999999999999", "é14400", "?14400", "14400"] {
            assert_eq!(checked(bad), None, "{bad}");
        }
    }
}
