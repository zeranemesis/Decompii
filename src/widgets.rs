//! Les widgets de l'accueil : de petites fenêtres d'information que le joueur choisit et range.
use crate::{
    App, Tab, battery,
    library::Game,
    ui::{self, AMBER, CORAL, GREEN, IRIS, TEAL, gradient, text},
};
use eframe::egui::{Align2, Color32, Id, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Chaque widget : son nom dans la configuration, et celui qu'on lit.
pub const WIDGETS: [(&str, &str); 7] = [
    ("horloge", later!("Horloge")),
    ("batteries", later!("Batteries")),
    ("musique", later!("Musique")),
    ("temps", later!("Temps de jeu")),
    ("succes", later!("Succès")),
    ("amis", later!("Amis")),
    ("stockage", later!("Stockage")),
];

const DAYS: [&str; 7] = [later!("lundi"), later!("mardi"), later!("mercredi"), later!("jeudi"), later!("vendredi"), later!("samedi"), later!("dimanche")];

/// Le temps de tous les jeux, et le rang du plus joué avec le sien.
fn playtime<'a>(keys: impl Iterator<Item = &'a str>, stats: &std::collections::BTreeMap<String, crate::library::Stat>) -> (u64, Option<(usize, u64)>) {
    let secs: Vec<u64> = keys.map(|k| stats.get(k).map_or(0, |s| s.secs)).collect();
    let best = secs.iter().copied().enumerate().filter(|(_, s)| *s > 0).max_by_key(|(_, s)| *s);
    (secs.iter().sum(), best)
}

/// La couleur de chaque widget.
fn hue(id: &str) -> Color32 {
    match id {
        "horloge" | "stockage" => IRIS,
        "batteries" => GREEN,
        "musique" => CORAL,
        "temps" | "succes" => AMBER,
        _ => TEAL,
    }
}

/// Un anneau : le fond, puis la part remplie depuis midi, dans le sens des aiguilles.
fn gauge(p: &Painter, c: Pos2, r: f32, part: f32, width: f32, color: Color32, track: Color32) {
    p.circle_stroke(c, r, Stroke::new(width, track));
    let part = part.clamp(0.0, 1.0);
    if part > 0.0 {
        let steps = (64.0 * part).ceil().max(2.0) as usize;
        let at = |k: usize| {
            let a = -FRAC_PI_2 + TAU * part * k as f32 / steps as f32;
            c + vec2(a.cos(), a.sin()) * r
        };
        p.add(Shape::line((0..=steps).map(at).collect(), Stroke::new(width, color)));
        p.circle_filled(at(0), width / 2.0, color);
        p.circle_filled(at(steps), width / 2.0, color);
    }
}

/// Le petit dessin du coin, propre à chaque widget.
fn badge(p: &Painter, c: Pos2, id: &str, ink: Color32) {
    let s = 7.0;
    match id {
        "horloge" => {
            p.circle_stroke(c, s, Stroke::new(1.8, ink));
            p.line(vec![c + vec2(0.0, -4.5), c, c + vec2(3.5, 0.0)], Stroke::new(1.8, ink));
        }
        "batteries" => {
            let body = Rect::from_center_size(c - vec2(1.0, 0.0), vec2(14.0, 8.5));
            p.rect_stroke(body, 2.0, Stroke::new(1.6, ink), StrokeKind::Middle);
            p.rect_filled(Rect::from_center_size(pos2(body.right() + 1.8, c.y), vec2(2.0, 4.0)), 1.0, ink);
            p.rect_filled(body.shrink(2.2).with_max_x(body.left() + 8.0), 1.0, ink);
        }
        "musique" => ui::icon(p, c, s, ui::Icon::Note, ink),
        "temps" => ui::icon(p, c, s * 0.85, ui::Icon::Pad, ink),
        "succes" => {
            let star: Vec<Pos2> = (0..=10).map(|k| {
                let a = -FRAC_PI_2 + k as f32 * TAU / 10.0;
                c + vec2(a.cos(), a.sin()) * if k % 2 == 0 { s + 1.0 } else { s * 0.45 }
            }).collect();
            p.line(star, Stroke::new(1.6, ink));
        }
        "amis" => ui::icon(p, c, s, ui::Icon::Smile, ink),
        _ => ui::icon(p, c, s, ui::Icon::Disk, ink),
    }
}

impl App {
    /// Un widget : une plaque teintée de sa couleur, son nom à côté de son dessin, puis ce qu'il montre en grand.
    /// Un clic mène à l'écran qui en dit plus.
    pub fn widget_tile(&mut self, ui: &Ui, rect: Rect, games: &[Game], id: &'static str) {
        let name = WIDGETS.iter().find(|w| w.0 == id).map_or(id, |w| crate::langue::t(w.1));
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("widget", id)), name);
        // Petit widget : les chiffres seuls, le dessin d'à côté est poussé hors de la tuile, que la peinture coupe.
        let narrow = r.width() < 260.0;
        let aside = if narrow { 0.0 } else { 110.0 };
        let (p, pal) = (ui.painter().with_clip_rect(ui.clip_rect().intersect(r)), self.ux.pal);
        let color = hue(id);
        let ink = pal.ink(color);
        gradient(&p, r, 22.0, [pal.plate[0].lerp_to_gamma(color, 0.22), pal.plate[1].lerp_to_gamma(color, 0.06)]);
        let chip = r.left_top() + vec2(30.0, 30.0);
        p.circle_filled(chip, 15.0, color.gamma_multiply(0.22));
        badge(&p, chip, id, ink);
        text(&p, chip + vec2(24.0, 0.0), Align2::LEFT_CENTER, &name.to_uppercase(), 12.0, true, ink, r.width() - 90.0);
        // Sous le titre : les chiffres à gauche, le dessin à droite.
        let body = Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 56.0), r.max - vec2(20.0, 16.0));
        let side = pos2(r.right() - 20.0 - body.height() / 2.0 + if narrow { 1000.0 } else { 0.0 }, body.center().y - 10.0);
        let track = pal.text.gamma_multiply(0.12);
        // Une rangée d'icônes de plus fait des widgets plus bas : le chiffre se tasse, la ligne du dessous reste entière.
        let k = (body.height() / 64.0).min(1.0);
        let big = |s: &str, c: Color32| text(&p, body.left_top(), Align2::LEFT_TOP, s, 34.0 * k, true, c, body.width() - aside);
        let small = |y: f32, s: &str, width: f32| text(&p, pos2(body.left(), y), Align2::LEFT_TOP, s, 14.0, false, pal.muted, width);
        let round = body.height() / 2.0 - 4.0;
        match id {
            "horloge" => {
                use chrono::{Datelike, Timelike};
                let now = chrono::Local::now();
                let day = crate::langue::t(DAYS[now.weekday().num_days_from_monday() as usize]);
                big(&now.format("%H:%M").to_string(), pal.text);
                small(body.top() + 46.0 * k, &format!("{day} {}", now.format("%d/%m/%Y")), body.width() - aside);
                // Le cadran : les heures, puis les deux aiguilles.
                let face = side + vec2(0.0, 10.0);
                p.circle_filled(face, round, pal.text.gamma_multiply(0.06));
                p.circle_stroke(face, round, Stroke::new(2.0, ink));
                for h in 0..12 {
                    let a = h as f32 * TAU / 12.0;
                    let d = vec2(a.sin(), -a.cos());
                    p.line_segment([face + d * (round - 6.0), face + d * (round - 2.5)], Stroke::new(1.5, pal.muted));
                }
                let hand = |turn: f32, len: f32, width: f32, c: Color32| {
                    let a = turn * TAU;
                    p.line_segment([face, face + vec2(a.sin(), -a.cos()) * len], Stroke::new(width, c));
                };
                let minutes = now.minute() as f32 + now.second() as f32 / 60.0;
                hand(((now.hour() % 12) as f32 + minutes / 60.0) / 12.0, round * 0.5, 3.0, pal.text);
                hand(minutes / 60.0, round * 0.78, 2.0, ink);
                p.circle_filled(face, 3.0, ink);
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            }
            "batteries" if self.charges.is_empty() => {
                big("—", pal.muted);
                small(body.top() + 46.0 * k, tr!("Aucune batterie à afficher"), body.width());
            }
            "batteries" => {
                // Un anneau par batterie, de gauche à droite.
                let shown: Vec<_> = self.charges.iter().take(5).collect();
                let room = body.width() / shown.len() as f32;
                let r = (room / 2.0 - 8.0).min(round - 6.0);
                for (i, c) in shown.into_iter().enumerate() {
                    let at = pos2(body.left() + room * (i as f32 + 0.5), body.top() + r + 2.0);
                    gauge(&p, at, r, c.percent as f32 / 100.0, 6.0, battery::color(c), track);
                    text(&p, at, Align2::CENTER_CENTER, &format!("{}", c.percent), 17.0, true, pal.text, r * 2.0);
                    let who = if c.player == 0 { tr!("Appareil").to_string() } else { battery::player(c.player) };
                    let who = if c.charging { format!("{who} +") } else { who };
                    text(&p, at + vec2(0.0, r + 14.0), Align2::CENTER_CENTER, &who, 12.0, true, pal.muted, room);
                }
            }
            "musique" => {
                let playing = self.playing();
                match playing.and_then(|(song, key)| Some((song, games.iter().find(|g| g.key == key)?))) {
                    Some((song, game)) => {
                        let art = Rect::from_min_size(body.left_top(), vec2(body.height(), body.height()));
                        self.artwork(&p, art, 12.0, game);
                        let x = art.right() + 14.0;
                        let width = body.right() - x - 56.0;
                        text(&p, pos2(x, body.top() + 6.0), Align2::LEFT_TOP, &song, 18.0, true, pal.text, width);
                        text(&p, pos2(x, body.top() + 32.0), Align2::LEFT_TOP, &game.title, 14.0, false, pal.muted, width);
                        // Lecture ou pause, comme sur un lecteur.
                        let button = pos2(body.right() - 22.0, body.center().y);
                        p.circle_filled(button, 22.0, color);
                        if self.music_paused() {
                            p.add(Shape::convex_polygon(vec![button + vec2(-6.0, -9.0), button + vec2(10.0, 0.0), button + vec2(-6.0, 9.0)], ui::INK, Stroke::NONE));
                        } else {
                            for dx in [-5.0, 5.0] {
                                p.rect_filled(Rect::from_center_size(button + vec2(dx, 0.0), vec2(5.0, 17.0)), 1.5, ui::INK);
                            }
                        }
                    }
                    _ => {
                        big(tr!("Silence"), pal.muted);
                        small(body.top() + 46.0 * k, tr!("Ouvrir le juke-box"), body.width());
                    }
                }
            }
            "temps" => {
                let (total, best) = playtime(games.iter().map(|g| g.key.as_str()), &self.cfg.stats);
                big(&if total == 0 { "0 min".to_string() } else { crate::screens::duration(total) }, pal.text);
                match best {
                    Some((i, secs)) => {
                        let art = Rect::from_center_size(side + vec2(0.0, 10.0), vec2(round * 2.0, round * 2.0) * 0.95);
                        self.artwork(&p, art, 10.0, &games[i]);
                        small(body.top() + 46.0 * k, &tr!("Le plus joué : {0} ({1})", games[i].title, crate::screens::duration(secs)), if narrow { body.width() } else { body.width() - art.width() - 16.0 });
                    }
                    None => {
                        small(body.top() + 46.0 * k, tr!("Aucune partie pour l'instant"), body.width());
                    }
                }
            }
            "succes" => {
                let (done, all) = games.iter().filter_map(|g| self.cfg.stats.get(&g.key)).fold((0, 0), |(d, a), s| (d + s.done, a + s.total));
                big(&done.to_string(), pal.text);
                small(body.top() + 46.0 * k, &tr!("sur {0}  ·  RetroAchievements", all), body.width() - aside);
                let part = if all > 0 { done as f32 / all as f32 } else { 0.0 };
                let at = side + vec2(0.0, 10.0);
                gauge(&p, at, round - 4.0, part, 8.0, color, track);
                text(&p, at, Align2::CENTER_CENTER, &format!("{} %", (part * 100.0).round()), 16.0, true, pal.text, round * 2.0);
            }
            "amis" => {
                let friends = self.social.friends();
                let online: Vec<_> = friends.iter().filter(|(_, f)| f.online()).collect();
                big(&online.len().to_string(), if online.is_empty() { pal.muted } else { pal.text });
                small(body.top() + 46.0 * k, if online.is_empty() { tr!("Personne en ligne") } else { tr!("en ligne") }, body.width() - aside);
                // Les Mii qui se chevauchent, chacun avec sa pastille verte.
                for (i, (id, f)) in online.iter().take(if narrow { 0 } else { 4 }).enumerate() {
                    let at = pos2(body.right() - 26.0 - i as f32 * 30.0, side.y + 10.0);
                    p.circle_filled(at, 24.0, pal.plate[0]);
                    self.portrait(&p, at, 22.0, id.as_bytes(), f.mii.as_deref(), false);
                    p.circle_filled(at + vec2(15.0, 15.0), 5.5, GREEN);
                }
                if online.is_empty() {
                    let at = side + vec2(0.0, 10.0);
                    p.circle_stroke(at, round - 6.0, Stroke::new(2.0, track));
                    ui::icon(&p, at, round * 0.5, ui::Icon::Smile, pal.muted.gamma_multiply(0.6));
                }
            }
            "stockage" => self.storage_widget(&p, body, side + vec2(0.0, 10.0), round - 4.0, color, track),
            _ => {}
        }
        if focus {
            self.ux.ring(ui, r, 22.0);
        }
        if clicked {
            match id {
                "musique" if self.now_playing().is_some() => self.toggle_music(),
                "musique" => self.switch(Tab::Music),
                "amis" => self.switch(Tab::Friends),
                "stockage" => self.switch(Tab::Storage),
                "batteries" => {
                    self.drawer = 1; // la manette
                    self.switch(Tab::Settings);
                }
                _ => self.switch(Tab::Games),
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn storage_widget(&self, p: &Painter, body: Rect, at: Pos2, r: f32, color: Color32, track: Color32) {
        let pal = self.ux.pal;
        let aside = if at.x > body.right() { 0.0 } else { 110.0 };
        let k = (body.height() / 64.0).min(1.0);
        let dir = self.cfg.games_dir(&self.dir);
        let Some(disk) = crate::storage::disks(std::iter::once(dir.as_path())).into_iter().next() else {
            text(p, body.left_top(), Align2::LEFT_TOP, tr!("Espace libre inconnu"), 14.0, false, pal.muted, body.width());
            return;
        };
        let used = 1.0 - disk.free as f32 / disk.total.max(1) as f32;
        text(p, body.left_top(), Align2::LEFT_TOP, &tr!("{0} Go libres", disk.free >> 30), 34.0 * k, true, pal.text, body.width() - aside);
        text(p, body.left_top() + vec2(0.0, 46.0 * k), Align2::LEFT_TOP, &tr!("sur {0} Go, disque {1}", disk.total >> 30, disk.name), 14.0, false, pal.muted, body.width() - aside);
        gauge(p, at, r, used, 8.0, if used > 0.9 { CORAL } else { color }, track);
        text(p, at, Align2::CENTER_CENTER, &format!("{} %", (used * 100.0).round()), 16.0, true, pal.text, r * 2.0);
    }

    // shortcut: pas d'espace libre sur Android ; l'ajouter via StatFs si le widget y est demandé.
    #[cfg(target_os = "android")]
    fn storage_widget(&self, p: &Painter, body: Rect, _: Pos2, _: f32, _: Color32, _: Color32) {
        text(p, body.left_top(), Align2::LEFT_TOP, tr!("Espace libre inconnu"), 14.0, false, self.ux.pal.muted, body.width());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_played_game_wins() {
        let stats = [("a", 60), ("b", 3600)].map(|(k, secs)| (k.to_string(), crate::library::Stat { secs, ..Default::default() })).into();
        assert_eq!(playtime(["a", "b", "c"].into_iter(), &stats), (3660, Some((1, 3600))));
        assert_eq!(playtime(["c"].into_iter(), &stats), (0, None));
    }
}
