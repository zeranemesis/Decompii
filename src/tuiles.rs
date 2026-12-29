//! Les tuiles de personnages : un visage en gros plan pris sur une jaquette, dans un liseré à la couleur de sa console.
//! Decompii ne garde que les cadrages ; la jaquette vient de la banque publique, comme pour les pin's (voir `gacha.rs`).

use crate::{
    App, Event, covers,
    engines::{ENGINES, Engine},
    gacha,
    library::Game,
    style,
    ui::{self, text},
};
use eframe::egui::{Align2, Color32, ColorImage, CornerRadius, Id, Painter, Rect, TextureId, Ui, UiBuilder, pos2, vec2};
use image::{DynamicImage, imageops::FilterType};
use std::time::Instant;

/// Le rang du personnage dans la collection de badges, où est son visage (centre en parts de la largeur et de la hauteur,
/// demi-côté en parts de la largeur), et un mot des jeux auxquels il va.
const TILES: [(usize, [f32; 3], &str); 38] = [
    (0, [0.515, 0.360, 0.190], "mario"), // Mario
    (1, [0.600, 0.565, 0.195], "zelda"), // Link
    (2, [0.635, 0.700, 0.190], "pokemon"), // Pikachu
    (3, [0.650, 0.320, 0.300], "sonic"), // Sonic
    (4, [0.500, 0.300, 0.270], "metroid"), // Samus
    (5, [0.470, 0.652, 0.165], "kirby"), // Kirby
    (6, [0.780, 0.655, 0.215], "donkey kong"), // Donkey Kong
    (7, [0.520, 0.653, 0.300], "luigi"), // Luigi
    (8, [0.845, 0.550, 0.155], "pokemon"), // Dracaufeu
    (9, [0.540, 0.500, 0.165], "yoshi"), // Yoshi
    (10, [0.500, 0.490, 0.200], "wario"), // Wario
    (11, [0.433, 0.435, 0.170], "fox"), // Fox McCloud
    (12, [0.430, 0.310, 0.215], "mega man"), // Mega Man
    (13, [0.560, 0.470, 0.150], "crash"), // Crash Bandicoot
    (14, [0.530, 0.410, 0.200], "spyro"), // Spyro
    (15, [0.460, 0.345, 0.135], "f-zero"), // Captain Falcon
    (16, [0.390, 0.320, 0.210], "mario"), // Peach
    (17, [0.800, 0.360, 0.190], "mario"), // Bowser
    (19, [0.450, 0.628, 0.180], "dragon ball"), // Son Goku
    (20, [0.710, 0.250, 0.155], "rayman"), // Rayman
    (21, [0.640, 0.420, 0.130], "tomb raider"), // Lara Croft
    (22, [0.340, 0.620, 0.180], "banjo"), // Banjo
    (23, [0.540, 0.620, 0.200], "pokemon"), // Rayquaza
    (24, [0.740, 0.640, 0.200], "sonic"), // Tails
    (26, [0.790, 0.536, 0.180], "layton"), // Professeur Layton
    (27, [0.410, 0.430, 0.160], "ace attorney"), // Phoenix Wright
    (28, [0.510, 0.550, 0.165], "bomberman"), // Bomberman
    (29, [0.633, 0.493, 0.210], "resident evil"), // Leon Kennedy
    (30, [0.430, 0.780, 0.180], "monkey ball"), // AiAi
    (31, [0.570, 0.400, 0.210], "oddworld"), // Abe
    (32, [0.740, 0.450, 0.200], "parappa"), // PaRappa
    (33, [0.670, 0.315, 0.170], "croc"), // Croc
    (34, [0.480, 0.425, 0.200], "earthworm jim"), // Earthworm Jim
    (35, [0.530, 0.320, 0.280], "ecco"), // Ecco
    (36, [0.575, 0.505, 0.170], "tekken"), // Jin Kazama
    (37, [0.460, 0.370, 0.240], "alex kidd"), // Alex Kidd
    (38, [0.700, 0.325, 0.150], "kingdom hearts"), // Sora
    (39, [0.530, 0.410, 0.150], "mega man"), // Zero
];

/// Le carré du visage, agrandi en douceur : une jaquette de la banque a 512 pixels de large au plus.
fn crop(img: &DynamicImage, [x, y, half]: [f32; 3], wide: u32) -> DynamicImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let half = (half * w).min(w / 2.0).min(h / 2.0);
    let (left, top) = ((x * w).clamp(half, w - half) - half, (y * h).clamp(half, h - half) - half);
    let side = ((half * 2.0) as u32).max(1);
    img.crop_imm(left as u32, top as u32, side, side).resize_exact(wide, wide, FilterType::Lanczos3).unsharpen(wide as f32 / 210.0, 2)
}

/// La console d'une jaquette : son nom court, sa couleur, et le moteur qui en a le logo.
fn console(n: usize) -> (&'static str, [u8; 3], Option<&'static Engine>) {
    let engine = |id: &str| ENGINES.iter().find(|e| e.id == id);
    match gacha::jacket(n).map_or("", |j| j.0) {
        gacha::N64 => ("N64", [122, 128, 146], engine("ultranative")),
        gacha::GC => ("GC", [112, 96, 206], engine("dolnative")),
        gacha::MD => ("MD", [150, 34, 44], None),
        gacha::GBA => ("GBA", [74, 62, 170], None),
        gacha::DS => ("DS", [96, 104, 116], None),
        _ => ("PS1", [38, 72, 150], None),
    }
}

/// La couleur de sa console.
pub fn color(n: usize) -> [u8; 3] {
    console(n).1
}

impl App {
    /// `wide` : son côté en pixels.
    fn want_tile(&mut self, n: usize, wide: u32) -> Option<TextureId> {
        let key = format!("tuile{wide}:{n}");
        self.cover_uses.insert(key.clone(), Instant::now());
        if let Some(there) = self.covers.get(&key) {
            return there.as_ref().map(|c| c.tex.id());
        }
        let window = TILES.iter().find(|t| t.0 == n)?.1;
        let (folder, name) = gacha::jacket(n)?;
        let url = covers::boxart(folder, name)?;
        self.covers.insert(key.clone(), None);
        let (http, cache, online, queue) = (self.http.clone(), self.dir.join("images"), self.cfg.fetch_covers, self.slots.clone());
        self.background(async move {
            // Sans réseau, nouvel essai plus tard.
            let Some(img) = covers::original(http, url, cache, online, queue).await else { return Some(crate::forget(key).await) };
            let work = move || {
                let face = crop(&img, window, wide).into_rgba8();
                let cover = ColorImage::from_rgba_unmultiplied([wide as usize; 2], &face);
                covers::Art { cover, blur: ColorImage::filled([1, 1], Color32::BLACK), accent: Color32::TRANSPARENT, frank: Color32::TRANSPARENT }
            };
            Some(Event::Cover(key, tokio::task::spawn_blocking(work).await.ok()?))
        });
        None
    }

    /// La tuile `n` ; sur l'icône d'un jeu, l'étiquette est celle de sa console à lui. `tint` : un liseré au choix du joueur.
    pub fn character(&mut self, p: &Painter, r: Rect, n: usize, game: Option<&Game>, tint: Option<[u8; 3]>) {
        let (short, color, engine) = game.map_or_else(|| console(n), |g| (g.short(), g.engine.color, Some(g.engine)));
        let [red, green, blue] = tint.unwrap_or(color);
        let low = Color32::from_rgb(red, green, blue);
        let high = low.lerp_to_gamma(Color32::WHITE, 0.42);
        let side = r.width().min(r.height());
        let round = self.round(side);
        ui::gradient(p, r, round, [high, low]);
        let edge = (side * 0.036).max(2.0);
        let (inner, soft) = (r.shrink(edge), (round - edge).max(0.0));
        // En grand, la fine se prépare pendant que la petite est montrée.
        let small = self.want_tile(n, 256);
        let fine = if r.width().max(r.height()) * p.pixels_per_point() > 300.0 && !self.light() { self.want_tile(n, 640) } else { None };
        match fine.or(small) {
            Some(face) => ui::picture(p, inner, soft, face, style::fill(vec2(1.0, 1.0), inner.size()), Color32::WHITE),
            None => {
                p.rect_filled(inner, soft, low.lerp_to_gamma(Color32::BLACK, 0.5));
                text(p, inner.center(), Align2::CENTER_CENTER, gacha::badge_name(n).0, (side * 0.13).clamp(10.0, 18.0), true, Color32::WHITE, inner.width() - 8.0);
            }
        }
        // Trop petite ou ronde, la tuile n'a pas de coin où l'accrocher.
        if side < 56.0 || round > side * 0.32 {
            return;
        }
        let tab = Rect::from_min_size(r.min, vec2(0.27, 0.25) * side);
        p.rect_filled(tab, CornerRadius { nw: round as u8, ne: 0, sw: 0, se: (side * 0.09) as u8 }, high.lerp_to_gamma(low, 0.12));
        let middle = Rect::from_center_size(tab.center() + vec2(0.01, 0.01) * side, vec2(0.17, 0.17) * side);
        // Les logos tout en longueur seraient illisibles ici.
        let square = |e: &&Engine| self.logos.get(e.id).is_some_and(|l| (0.7..1.4).contains(&l.aspect_ratio()));
        match engine.filter(square) {
            Some(e) => self.logo(p, middle, e),
            None => _ = text(p, middle.center(), Align2::CENTER_CENTER, short, side * if short.len() < 3 { 0.10 } else { 0.082 }, true, Color32::WHITE, tab.width()),
        }
    }

    /// Les tuiles à choisir, celles qui vont à ce jeu d'abord. Rend celle qui est prise.
    pub fn tile_choices(&mut self, ui: &mut Ui, space: Rect, y: &mut f32, game: Option<&Game>, now: Option<usize>) -> Option<usize> {
        // Une page à part : ce qui surgit n'y prend pas de place.
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(space));
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        text(&p, pos2(space.left() + 4.0, *y + 20.0), Align2::LEFT_CENTER, tr!("Tuiles de personnages"), 20.0, true, pal.text, space.width());
        *y += 42.0;
        let mut all: Vec<_> = TILES.iter().collect();
        all.sort_by_key(|t| !game.is_some_and(|g| g.matches(t.2)));
        let gap = 12.0;
        let columns = ((space.width() + gap) / (128.0 + gap)).floor().max(1.0) as usize;
        let side = (space.width() + gap) / columns as f32 - gap;
        let mut chosen = None;
        for (i, (n, ..)) in all.iter().enumerate() {
            let r = Rect::from_min_size(pos2(space.left() + (i % columns) as f32 * (side + gap), *y + (i / columns) as f32 * (side + gap)), vec2(side, side));
            let resp = self.ux.hit(ui, r, Id::unique(("tuile", n)), gacha::badge_name(*n).0);
            let (r, _) = self.stir(ui, r, &resp);
            if ui.is_rect_visible(r) {
                self.unfold(ui, space, r, |app, ui| {
                    if now == Some(*n) {
                        ui.painter().rect_filled(r.expand(4.0), app.round(side) + 4.0, pal.accent);
                    }
                    app.character(ui.painter(), r, *n, game, None);
                    app.gleam(ui, r.shrink(side * 0.036), &resp);
                    if resp.has_focus() {
                        app.ux.ring(ui, r, app.round(side));
                    }
                });
            }
            if resp.clicked() {
                chosen = Some(*n);
            }
        }
        *y += all.len().div_ceil(columns) as f32 * (side + gap) + 8.0;
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_has_its_character_and_its_word() {
        let mut ranks: Vec<_> = TILES.iter().map(|t| t.0).collect();
        ranks.dedup();
        assert_eq!(ranks.len(), TILES.len());
        for (n, [x, y, half], word) in TILES {
            assert!(gacha::jacket(n).is_some() && !word.is_empty());
            assert!([x, y].iter().all(|v| (0.0..1.0).contains(v)) && (0.1..0.5).contains(&half));
        }
    }

    #[test]
    fn a_crop_stays_inside_any_jacket() {
        for (w, h) in [(512, 357), (512, 730), (3, 2), (1, 1)] {
            for (_, window, _) in TILES {
                let face = crop(&DynamicImage::new_rgb8(w, h), window, 256);
                assert_eq!((face.width(), face.height()), (256, 256));
            }
        }
    }
}
