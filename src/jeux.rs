//! Le thème d'un jeu de la bibliothèque : un fond composé avec l'image que Decompii montre déjà pour lui, ses couleurs, ses
//! musiques lues dans la copie du joueur. Rien n'est fourni avec Decompii, et rien ne part chez un ami.
use crate::{
    App, Event, covers,
    library::{Game, write_atomic},
    music,
    style::{self, Back, Form, Theme},
    ui,
};
use eframe::egui::{Align2, Color32, ColorImage, Id, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use image::{DynamicImage, Rgb, RgbImage, codecs::jpeg::JpegEncoder, imageops::FilterType};

const WIDE: u32 = 1920;
const TALL: u32 = 1080;
/// shortcut: les quarante premiers jeux ; ajouter une recherche si quelqu'un en veut un autre.
const MOST: usize = 40;

/// Assez claire pour qu'un texte sombre se lise dessus.
fn lively(c: Color32) -> [u8; 3] {
    let mut c = [c.r(), c.g(), c.b()].map(f32::from);
    while c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 < 158.0 {
        c = c.map(|v| v + (255.0 - v) * 0.08);
    }
    c.map(|v| v as u8)
}

fn picture(c: &ColorImage) -> RgbImage {
    let [w, h] = c.resolution();
    RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let p = c.pixels()[(y as usize * w) + x as usize];
        Rgb([p.r(), p.g(), p.b()])
    })
}

/// Le fond : l'image du jeu en plein écran, adoucie sous les cases, teintée à sa couleur et plus sombre à gauche et aux bords.
fn compose(cover: &RgbImage, light: Color32) -> RgbImage {
    let far = DynamicImage::ImageRgb8(cover.clone()).resize_to_fill(WIDE / 4, TALL / 4, FilterType::Triangle).fast_blur(3.0);
    let mut out = far.resize_exact(WIDE, TALL, FilterType::CatmullRom).to_rgb8();
    let light = [light.r(), light.g(), light.b()].map(f32::from);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (u, v) = (x as f32 / WIDE as f32, y as f32 / TALL as f32);
        let shade = (0.34 + 0.5 * u) * (1.0 - 0.9 * ((u - 0.5).powi(2) + (v - 0.5).powi(2)));
        let glow = (1.0 - (u - 0.85).hypot((v - 0.2) * 0.6) / 0.7).max(0.0).powi(2) * 0.3;
        for (c, l) in p.0.iter_mut().zip(light) {
            *c = (*c as f32 * shade + l * glow).min(255.0) as u8;
        }
    }
    out
}

/// L'allure va avec le jeu, et reste la même à chaque fois.
fn theme(game: &Game, art: &covers::Art, songs: Vec<(String, usize)>) -> Theme {
    let dice = crate::boutique::mix(7, &game.key) as usize;
    let form = Form { plan: [0, 2, 1, 0][dice % 4], rail: dice % 4 == 3, banner: true, icons: true, shape: [0, 2, 0][dice / 4 % 3], frame: 2, clear: true, cursor: [0, 4, 6, 5][dice / 12 % 4], ..Default::default() };
    let tone = [art.accent.r(), art.accent.g(), art.accent.b()].map(|c| (c as f32 * 0.42) as u8);
    Theme { name: game.title.chars().take(24).collect(), back: Back::Picture, dark: true, chime: [0, 5, 6, 7, 2, 1][dice / 48 % 6], own: Some([lively(art.frank), lively(art.accent)]), tone: Some(tone), form: Some(form), songs, ..Default::default() }
}

impl App {
    /// Compose le thème d'un jeu, puis le met.
    fn game_theme(&mut self, game: &Game) {
        let urls = self.cfg.boxes.get(&game.key).map_or_else(|| covers::urls(game), |own| vec![own.clone()]);
        let (http, cache, online, game) = (self.http.clone(), self.dir.join("images"), self.cfg.fetch_covers, game.clone());
        let file = self.dir.join("fonds").join("jeu.jpg");
        self.toast(tr!("Je prépare le thème de {0}…", game.title));
        self.background(async move {
            let art = covers::load(http, urls, cache, online, None).await.ok().flatten();
            let work = move || {
                let art = art.or_else(|| covers::stand_in(&game))?;
                let long = |(i, t): (usize, &music::Track)| (t.secs >= 40).then(|| (game.key.clone(), i));
                let songs = if game.engine.by_name() { vec![] } else { music::tracks(&game).unwrap_or_default().iter().enumerate().filter_map(long).take(6).collect() };
                let mut out = vec![];
                compose(&picture(&art.cover), art.frank).write_with_encoder(JpegEncoder::new_with_quality(&mut out, 91)).ok()?;
                std::fs::create_dir_all(file.parent()?).ok()?;
                write_atomic(&file, &out).ok()?;
                Some(Event::GameTheme(Box::new(theme(&game, &art, songs)), file))
            };
            tokio::task::spawn_blocking(work).await.ok()?
        });
    }

    /// Une étagère : un thème par jeu du joueur.
    pub fn game_shelf(&mut self, ui: &mut Ui, space: Rect, y: &mut f32) {
        let pal = self.ux.pal;
        let games: Vec<Game> = self.games.iter().take(MOST).cloned().collect();
        let head = ui::text(ui.painter(), pos2(space.left() + 4.0, *y + 14.0), Align2::LEFT_CENTER, tr!("Les thèmes de tes jeux"), 19.0, true, pal.text, 420.0);
        ui::text(ui.painter(), head.right_center() + vec2(14.0, 1.0), Align2::LEFT_CENTER, tr!("Gratuits : la jaquette, les couleurs et la musique de chaque jeu"), 13.5, false, pal.muted, space.right() - head.right() - 20.0);
        *y += 38.0;
        let chosen = self.gallery(space, y, games.len(), 5, 128.0, |app, r, i| app.game_poster(ui, r, &games[i]));
        if let Some(i) = chosen {
            self.game_theme(&games[i]);
        }
    }

    fn game_poster(&mut self, ui: &Ui, r: Rect, game: &Game) -> bool {
        let id = Id::unique(("thème du jeu", &game.key));
        let resp = self.ux.hit(ui, r, id, &game.title);
        if !ui.is_rect_visible(r) {
            return resp.clicked();
        }
        let frame = Color32::from_rgb(22, 21, 30);
        self.ux.shadow(ui.painter(), r, 16.0, 12);
        ui.painter().rect_filled(r, 16.0, frame);
        let art = r.shrink(5.0);
        let p = ui.painter().with_clip_rect(art.intersect(ui.clip_rect()));
        let box_ = Rect::from_min_max(pos2(art.right() - art.height() * 0.78, art.top() + 9.0), art.max - vec2(12.0, 9.0));
        // La couleur vient de la jaquette : on la dessine une première fois pour la connaître, le fond la couvre.
        let wall = self.artwork(&p, box_, 6.0, game);
        ui::gradient(&p, art, 0.0, [wall.accent.lerp_to_gamma(Color32::WHITE, 0.12), wall.accent.lerp_to_gamma(Color32::BLACK, 0.62)]);
        if let Some(blur) = wall.blur {
            ui::picture(&p, art, 0.0, blur, style::fill(vec2(96.0, 54.0), art.size()), Color32::from_white_alpha(150));
        }
        self.artwork(&p, box_, 6.0, game);
        p.rect_stroke(art, 11.0, Stroke::new(5.0, frame), StrokeKind::Outside);
        let wide = box_.left() - art.left() - 20.0;
        ui::paragraph(&p, art.min + vec2(13.0, 13.0), &game.title, 14.0, true, Color32::from_black_alpha(190), wide, 3);
        ui::paragraph(&p, art.min + vec2(12.0, 12.0), &game.title, 14.0, true, Color32::WHITE, wide, 3);
        if resp.has_focus() {
            self.ux.ring(ui, r, 16.0);
        }
        resp.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_keeps_the_colors_and_stays_dark_on_the_left() {
        for size in [(300, 430), (430, 300), (1, 1)] {
            let out = compose(&RgbImage::from_pixel(size.0, size.1, Rgb([230, 120, 40])), Color32::from_rgb(230, 120, 40));
            assert_eq!(out.dimensions(), (WIDE, TALL));
            assert!(out.get_pixel(60, 540).0[0] < 110, "{size:?}");
            assert!(out.get_pixel(WIDE - 400, 400).0[0] > 140, "{size:?}");
        }
        for c in [Color32::BLACK, Color32::from_rgb(0, 0, 200), Color32::WHITE] {
            let [r, g, b] = lively(c).map(f32::from);
            assert!(r * 0.3 + g * 0.59 + b * 0.11 > 155.0);
        }
    }
}
