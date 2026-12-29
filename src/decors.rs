//! Les fonds dessinés (ciels, nuits, motifs) et le curseur de la souris. Aucun n'est une image : ils vont à toutes les
//! tailles d'écran et ne pèsent rien en mémoire.
use crate::{
    App, consoles, mondes, univers,
    pass::star,
    ui::{self, Pal, gradient},
};
use eframe::egui::{Color32, Context, CursorIcon, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;

/// Dans l'ordre de `Style::scene`, qui compte à partir de 1.
pub const SCENES: [&str; 16] = [
    later!("Ciel clair"),
    later!("Couchant"),
    later!("Océan"),
    later!("Prairie"),
    later!("Nuit étoilée"),
    later!("Galaxie"),
    later!("Aurore"),
    later!("Pois"),
    later!("Rayures"),
    later!("Damier"),
    later!("Croix"),
    later!("Triangles"),
    later!("Cœurs"),
    later!("Étoiles"),
    later!("Néon"),
    later!("Couleur du mois"),
];

/// Une couleur par mois, de janvier à décembre.
const MONTHS: [[u8; 3]; 12] = [[126, 166, 214], [150, 128, 214], [120, 196, 130], [232, 140, 176], [92, 190, 120], [90, 176, 226], [70, 130, 222], [240, 170, 70], [214, 130, 80], [196, 96, 72], [140, 124, 176], [206, 84, 92]];

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Un dégradé de haut en bas, à autant de couleurs que voulu.
pub fn ramp(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, (at, color)) in stops.iter().enumerate() {
        let y = r.top() + at * r.height();
        mesh.colored_vertex(pos2(r.left(), y), *color);
        mesh.colored_vertex(pos2(r.right(), y), *color);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Une lueur ronde, du centre vers rien.
pub fn glow(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    for i in 0..=32u32 {
        let a = i as f32 / 32.0 * TAU;
        mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * size, Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Une bande pleine sous une crête, dont `crest` donne la hauteur (0 en haut, 1 en bas) d'un bord à l'autre.
pub fn hill(p: &Painter, r: Rect, top: Color32, bottom: Color32, crest: impl Fn(f32) -> f32) {
    let mut mesh = Mesh::default();
    for i in 0..=48u32 {
        let x = i as f32 / 48.0;
        let at = pos2(r.left() + x * r.width(), r.top() + crest(x) * r.height());
        mesh.colored_vertex(at, top);
        mesh.colored_vertex(pos2(at.x, r.bottom()), bottom);
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Un motif répété en quinconce, qui glisse lentement en biais.
pub fn repeat(r: Rect, step: f32, slide: f32, mut draw: impl FnMut(Pos2, bool)) {
    let slide = slide.rem_euclid(step * 2.0);
    let (columns, lines) = ((r.width() / step) as i32 + 3, (r.height() / step) as i32 + 3);
    for line in -2..lines {
        for column in -2..columns {
            draw(r.min + vec2(column as f32, line as f32) * step + vec2(slide, slide), (line + column).rem_euclid(2) == 0);
        }
    }
}

pub fn luck(k: usize, salt: f32) -> f32 {
    ((k as f32 * 12.9898 + salt * 78.233).sin() * 43758.547).rem_euclid(1.0)
}

pub fn sky(p: &Painter, r: Rect, k: f32, time: f32, count: usize) {
    for n in 0..count {
        let blink = 0.55 + 0.45 * (time * (0.4 + luck(n, 3.0)) + n as f32 * 1.7).sin();
        let at = pos2(r.left() + luck(n, 1.0) * r.width(), r.top() + luck(n, 2.0) * r.height());
        p.circle_filled(at, (0.7 + luck(n, 4.0) * 1.6) * k.max(0.5), Color32::WHITE.gamma_multiply(0.15 + 0.6 * blink * luck(n, 5.0)));
    }
}

/// Le voile à poser dessus : un ciel de jour sous une interface sombre, ou une nuit sous une claire, gênerait la lecture.
pub fn veil(which: u8, dark: bool) -> f32 {
    match which {
        1 | 3 | 4 if dark => 0.5,
        2 if dark => 0.3,
        2 => 0.35,
        5..=7 | 15 if !dark => 0.72,
        mondes::FIRST.. => mondes::veil(which, dark),
        univers::FIRST.. => univers::veil(which, dark),
        consoles::FIRST.. => consoles::veil(which, dark),
        _ => 0.0,
    }
}

/// Peint le fond `which` dans `r` ; en petit (une vignette), le même dessin en réduction.
pub fn scene(p: &Painter, r: Rect, time: f32, pal: &Pal, which: u8) {
    let k = (r.width() / 1200.0).clamp(0.16, 1.4);
    let base = [pal.bg[0].lerp_to_gamma(pal.accent, 0.26), pal.bg[1].lerp_to_gamma(pal.second, 0.2)];
    let (one, two) = (pal.accent.gamma_multiply(0.2), pal.second.gamma_multiply(0.16));
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    match which {
        mondes::FIRST.. => mondes::scene(p, r, time, which),
        univers::FIRST.. => univers::scene(p, r, time, which),
        consoles::FIRST.. => consoles::scene(p, r, time, which),
        1 => {
            ramp(p, r, &[(0.0, rgb(108, 178, 238)), (0.6, rgb(176, 218, 246)), (1.0, rgb(232, 244, 250))]);
            glow(p, r.min + vec2(0.82, 0.16) * r.size(), 420.0 * k, Color32::WHITE.gamma_multiply(0.5));
            for n in 0..7 {
                let (size, y) = ((0.7 + luck(n, 2.0) * 0.8) * k, 0.1 + 0.62 * luck(n, 3.0));
                let x = (luck(n, 1.0) + time * 0.0022 * (0.6 + luck(n, 4.0))).rem_euclid(1.0) * 1.3 - 0.15;
                let c = r.min + vec2(x, y) * r.size();
                for (dx, dy, w) in [(0.0, 0.0, 46.0), (48.0, 8.0, 36.0), (-50.0, 10.0, 34.0), (88.0, 18.0, 22.0), (-88.0, 20.0, 20.0)] {
                    p.circle_filled(c + vec2(dx, dy) * size, w * size, rgb(238, 247, 253));
                }
            }
        }
        2 => {
            ramp(p, r, &[(0.0, rgb(72, 54, 124)), (0.4, rgb(196, 88, 128)), (0.68, rgb(248, 150, 100)), (0.78, rgb(255, 204, 128)), (1.0, rgb(150, 82, 120))]);
            let sun = r.min + vec2(0.5, 0.72) * r.size();
            glow(p, sun, 460.0 * k, rgb(255, 226, 160).gamma_multiply(0.6));
            p.circle_filled(sun, 84.0 * k, rgb(255, 238, 190));
            hill(p, r, rgb(116, 62, 116), rgb(48, 34, 84), |x| 0.74 + 0.008 * (x * 50.0 + time * 0.5).sin());
            for n in 0..9 {
                let y = sun.y + (24.0 + n as f32 * 22.0) * k;
                let wide = (150.0 - n as f32 * 9.0 + 26.0 * (time * 0.7 + n as f32 * 1.9).sin()) * k;
                p.line_segment([pos2(sun.x - wide, y), pos2(sun.x + wide, y)], Stroke::new(4.0 * k, rgb(255, 214, 160).gamma_multiply(0.4 - n as f32 * 0.035)));
            }
        }
        3 => {
            ramp(p, r, &[(0.0, rgb(64, 176, 214)), (0.5, rgb(24, 110, 176)), (1.0, rgb(10, 40, 96))]);
            for n in 0..5 {
                let x = 0.1 + n as f32 * 0.2 + 0.02 * (time * 0.2 + n as f32).sin();
                let (top, low) = (r.left() + x * r.width(), r.left() + (x - 0.16) * r.width());
                let mut ray = Mesh::default();
                for (at, c) in [(pos2(top, r.top()), 0.16), (pos2(top + 60.0 * k, r.top()), 0.16), (pos2(low, r.bottom()), 0.0), (pos2(low + 200.0 * k, r.bottom()), 0.0)] {
                    ray.colored_vertex(at, Color32::WHITE.gamma_multiply(c));
                }
                ray.add_triangle(0, 1, 2);
                ray.add_triangle(1, 2, 3);
                p.add(Shape::mesh(ray));
            }
            for n in 0..36 {
                let y = 1.05 - (luck(n, 3.0) + time * 0.02 * (0.5 + luck(n, 4.0))).rem_euclid(1.1);
                let c = r.min + vec2(luck(n, 1.0) + 0.01 * (time * 0.7 + n as f32).sin(), y) * r.size();
                p.circle(c, (3.0 + luck(n, 2.0) * 11.0) * k, Color32::WHITE.gamma_multiply(0.06), Stroke::new((1.4 * k).max(0.6), Color32::WHITE.gamma_multiply(0.28)));
            }
        }
        4 => {
            ramp(p, r, &[(0.0, rgb(130, 196, 240)), (0.7, rgb(222, 240, 246))]);
            glow(p, r.min + vec2(0.18, 0.2) * r.size(), 380.0 * k, rgb(255, 244, 196).gamma_multiply(0.8));
            hill(p, r, rgb(136, 196, 130), rgb(104, 176, 108), |x| 0.62 + 0.06 * (x * 5.0 + 1.0).sin());
            hill(p, r, rgb(104, 180, 98), rgb(72, 146, 80), |x| 0.74 + 0.05 * (x * 7.0 + 3.4).sin());
            hill(p, r, rgb(74, 156, 76), rgb(44, 112, 60), |x| 0.87 + 0.03 * (x * 9.0).sin());
            for n in 0..40 {
                let x = luck(n, 1.0);
                let c = r.min + vec2(x, 0.9 + 0.1 * luck(n, 2.0)) * r.size() + vec2(2.0 * k * (time * 1.1 + n as f32).sin(), 0.0);
                p.circle_filled(c, (2.0 + luck(n, 3.0) * 2.6) * k, [rgb(255, 244, 180), rgb(255, 206, 220), Color32::WHITE][n % 3].gamma_multiply(0.85));
            }
        }
        5 => {
            ramp(p, r, &[(0.0, rgb(10, 14, 42)), (0.6, rgb(28, 36, 88)), (1.0, rgb(62, 64, 124))]);
            sky(p, r, k, time, if k < 0.4 { 40 } else { 170 });
            let moon = r.min + vec2(0.84, 0.2) * r.size();
            glow(p, moon, 230.0 * k, rgb(240, 236, 210).gamma_multiply(0.35));
            p.circle_filled(moon, 46.0 * k, rgb(248, 242, 214));
            for (x, y, s) in [(-14.0, -10.0, 9.0), (12.0, 8.0, 12.0), (-6.0, 20.0, 6.0)] {
                p.circle_filled(moon + vec2(x, y) * k, s * k, rgb(224, 214, 184));
            }
        }
        6 => {
            ramp(p, r, &[(0.0, rgb(14, 8, 34)), (0.5, rgb(40, 18, 74)), (1.0, rgb(14, 20, 58))]);
            for (n, c) in [rgb(196, 80, 200), rgb(84, 110, 236), rgb(240, 120, 150), rgb(70, 196, 220), rgb(150, 90, 230)].into_iter().enumerate() {
                let at = r.min + vec2(0.1 + 0.2 * n as f32, 0.72 - 0.13 * n as f32) * r.size() + vec2((time * 0.06 + n as f32).sin(), (time * 0.05 + n as f32 * 2.0).cos()) * 34.0 * k;
                glow(p, at, (330.0 + 60.0 * luck(n, 1.0)) * k, c.gamma_multiply(0.3));
            }
            sky(p, r, k, time, if k < 0.4 { 46 } else { 200 });
        }
        7 => {
            ramp(p, r, &[(0.0, rgb(6, 20, 40)), (0.7, rgb(14, 44, 66)), (1.0, rgb(10, 24, 44))]);
            sky(p, r, k, time, if k < 0.4 { 24 } else { 90 });
            ui::aurora(p, r, time, rgb(70, 220, 160));
            hill(p, r, rgb(10, 30, 44), rgb(4, 14, 24), |x| 0.86 + 0.05 * (x * 8.0).sin() + 0.02 * (x * 23.0).sin());
        }
        8 => {
            ui::gradient(p, r, 0.0, base);
            repeat(r, 58.0 * k, time * 2.0 * k, |c, odd| _ = p.circle_filled(c, if odd { 15.0 } else { 9.0 } * k, if odd { one } else { two }));
        }
        9 => {
            ui::gradient(p, r, 0.0, base);
            let (wide, lean) = (64.0 * k, r.height());
            let slide = (time * 4.0 * k).rem_euclid(wide * 2.0);
            let mut x = r.left() - lean - wide * 2.0 + slide;
            while x < r.right() {
                p.add(Shape::convex_polygon(vec![pos2(x + lean, r.top()), pos2(x + lean + wide, r.top()), pos2(x + wide, r.bottom()), pos2(x, r.bottom())], one, Stroke::NONE));
                x += wide * 2.0;
            }
        }
        10 => {
            ui::gradient(p, r, 0.0, base);
            let side = 72.0 * k;
            repeat(r, side, time * 2.0 * k, |c, odd| {
                if odd {
                    p.rect_filled(Rect::from_min_size(c, vec2(side, side)), 0.0, one);
                }
            });
        }
        11 => {
            ui::gradient(p, r, 0.0, base);
            repeat(r, 56.0 * k, time * 2.0 * k, |c, odd| {
                let (s, c2) = (11.0 * k, if odd { one } else { two });
                p.rect_filled(Rect::from_center_size(c, vec2(s * 2.0, s * 0.6)), s * 0.2, c2);
                p.rect_filled(Rect::from_center_size(c, vec2(s * 0.6, s * 2.0)), s * 0.2, c2);
            });
        }
        12 => {
            ui::gradient(p, r, 0.0, base);
            repeat(r, 74.0 * k, time * 2.0 * k, |c, odd| {
                let s = if odd { 24.0 } else { -24.0 } * k;
                p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s), c + vec2(s, s * 0.7), c + vec2(-s, s * 0.7)], if odd { one } else { two }, Stroke::NONE));
            });
        }
        13 => {
            ui::gradient(p, r, 0.0, base);
            repeat(r, 70.0 * k, time * 2.0 * k, |c, odd| ui::heart(p, c, if odd { 14.0 } else { 9.0 } * k, if odd { one } else { two }));
        }
        14 => {
            ui::gradient(p, r, 0.0, base);
            repeat(r, 70.0 * k, time * 2.0 * k, |c, odd| star(p, c, if odd { 17.0 } else { 10.0 } * k, if odd { 0.0 } else { 0.6 }, if odd { one } else { two }));
        }
        15 => {
            ramp(p, r, &[(0.0, rgb(16, 8, 40)), (0.56, rgb(70, 20, 96)), (0.6, rgb(28, 10, 56)), (1.0, rgb(10, 4, 26))]);
            let (sun, line) = (r.min + vec2(0.5, 0.42) * r.size(), r.top() + r.height() * 0.58);
            glow(p, sun, 360.0 * k, pal.accent.gamma_multiply(0.45));
            let half = p.with_clip_rect(r.with_max_y(line).intersect(p.clip_rect()));
            half.circle_filled(sun, 120.0 * k, pal.accent);
            for n in 0..5 {
                let y = sun.y + (18.0 + n as f32 * 22.0) * k;
                half.rect_filled(Rect::from_min_max(pos2(sun.x - 130.0 * k, y), pos2(sun.x + 130.0 * k, y + (4.0 + n as f32 * 2.0) * k)), 0.0, rgb(64, 18, 90));
            }
            let stroke = Stroke::new((1.6 * k).max(0.7), pal.second.gamma_multiply(0.7));
            for n in -14..=14 {
                p.line_segment([pos2(sun.x + n as f32 * 46.0 * k, line), pos2(sun.x + n as f32 * 210.0 * k, r.bottom())], stroke);
            }
            // Les lignes couchées avancent vers nous.
            for n in 0..11 {
                let d = ((n as f32 + (time * 0.25).rem_euclid(1.0)) / 11.0).powi(2);
                p.line_segment([pos2(r.left(), line + d * (r.bottom() - line)), pos2(r.right(), line + d * (r.bottom() - line))], stroke);
            }
        }
        _ => {
            use chrono::Datelike;
            let [a, b, c] = MONTHS[chrono::Local::now().month0() as usize % 12];
            let month = rgb(a, b, c);
            ui::gradient(p, r, 0.0, [pal.bg[0].lerp_to_gamma(month, 0.5), pal.bg[1].lerp_to_gamma(month, 0.3)]);
            for (n, y) in [0.44, 0.5, 0.57].into_iter().enumerate() {
                let n = n as f32;
                hill(p, r, month.lerp_to_gamma(Color32::WHITE, 0.3).gamma_multiply(0.2), Color32::TRANSPARENT, |x| y + 0.05 * (x * (4.0 + n) + time * (0.16 + 0.05 * n) + n * 2.0).sin() + 0.02 * (x * 11.0 - time * 0.2).sin());
            }
        }
    }
}

/// Les curseurs de souris, dans l'ordre de `Style::pointer`.
pub const POINTERS: [&str; 6] = [later!("Du système"), later!("Flèche"), later!("Point"), later!("Étoile"), later!("Mon image…"), later!("Du thème")];

impl App {
    /// Le curseur de la souris choisi, dessiné à la place de celui du système.
    pub fn draw_pointer(&mut self, ui: &eframe::egui::Ui, ctx: &Context) {
        let which = self.cfg.style.pointer;
        let Some(at) = ctx.pointer_latest_pos().filter(|_| which > 0 && ctx.input(|i| i.pointer.has_pointer())) else { return };
        // Son image, tant qu'elle n'est pas lue, laisse celui du système.
        let own = if which == 4 { self.own_image(ui, self.cfg.style.pointer_image) } else { None };
        if which == 4 && own.is_none() {
            return;
        }
        ctx.set_cursor_icon(CursorIcon::None);
        let (p, pal) = (ctx.layer_painter(LayerId::new(Order::Debug, Id::unique("curseur de souris"))), self.ux.pal);
        let edge = Stroke::new(2.0, if self.cfg.dark { Color32::WHITE } else { ui::INK });
        match which {
            1 => {
                let at = |x: f32, y: f32| at + vec2(x, y);
                p.add(Shape::convex_polygon(vec![at(0.0, 0.0), at(18.0, 12.0), at(8.0, 13.5)], pal.accent, Stroke::NONE));
                p.add(Shape::convex_polygon(vec![at(0.0, 0.0), at(8.0, 13.5), at(4.0, 21.0)], pal.accent, Stroke::NONE));
                p.add(Shape::closed_line(vec![at(0.0, 0.0), at(18.0, 12.0), at(8.0, 13.5), at(4.0, 21.0)], edge));
            }
            2 => {
                p.circle_filled(at, 13.0, pal.accent.gamma_multiply(0.3));
                p.circle(at, 5.5, pal.accent, edge);
            }
            3 => {
                star(&p, at, 15.0, 0.0, edge.color);
                star(&p, at, 11.0, 0.0, pal.accent);
            }
            5 => self.ux.skin.pointer(&p, at, &pal, self.cfg.dark),
            _ => {
                if let Some(tex) = own {
                    let size = tex.resolution_vec2();
                    let size = size * (36.0 / size.max_elem());
                    ui::picture(&p, Rect::from_min_size(at - size * eframe::egui::Vec2::from(self.cfg.style.pointer_tip), size), 0.0, tex.id(), ui::FULL, Color32::WHITE);
                }
            }
        }
    }
}

/// Une vignette de fond aux coins ronds : ce qui dépasse des coins est repeint à la couleur d'autour.
pub fn thumb(p: &Painter, r: Rect, time: f32, pal: &Pal, which: u8, around: Color32) {
    if which == 0 {
        gradient(p, r, 0.0, [pal.bg[0].lerp_to_gamma(pal.accent, 0.3), pal.bg[1].lerp_to_gamma(pal.second, 0.22)]);
    } else {
        scene(p, r, time, pal, which);
        p.rect_filled(r, 0.0, pal.bg[1].gamma_multiply(veil(which, pal.dark)));
    }
    p.rect_stroke(r, 12.0, Stroke::new(6.0, around), eframe::egui::StrokeKind::Outside);
}

/// Où est le sujet d'un décor, de 0 à gauche à 1 à droite : ce qu'une affiche doit cadrer.
pub fn focus(which: u8) -> f32 {
    if which >= mondes::FIRST {
        [1.0, 0.55, 0.0, 0.5][(which - mondes::FIRST) as usize % 4]
    } else if which >= univers::FIRST {
        univers::focus(which)
    } else {
        0.8
    }
}

/// Le fond dessiné existe-t-il ? Un thème reçu d'une version plus récente en nomme peut-être un autre.
pub fn known(which: u8) -> u8 {
    if which >= mondes::FIRST + mondes::COUNT { 0 } else { which }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_draws_at_any_size() {
        let ctx = Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            let pal = crate::style::Style::default().pal(true);
            for which in 1..=SCENES.len() as u8 {
                for size in [vec2(1.0, 1.0), vec2(160.0, 90.0), vec2(3840.0, 2160.0)] {
                    scene(ui.painter(), Rect::from_min_size(Pos2::ZERO, size), 1234.5, &pal, which);
                }
            }
        });
        assert_eq!((known(3), known(200)), (3, 0));
    }
}
