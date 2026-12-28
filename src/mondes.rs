//! Les mondes de Decompii : des lieux inventés pour la boutique, chacun avec son décor, son air, ses sons et son curseur.
use crate::{
    decors::{glow, hill, luck, ramp, rgb, sky},
    univers,
};
use eframe::egui::{Color32, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Le premier de ces décors, à la suite de ceux d'univers, et combien.
pub const FIRST: u8 = univers::FIRST + univers::COUNT;
pub const COUNT: u8 = 4;

/// Comme `decors::veil`.
pub fn veil(which: u8, dark: bool) -> f32 {
    if (which - FIRST == 2) == dark { 0.72 } else { 0.0 }
}

fn shape(p: &Painter, points: &[(f32, f32)], c: Pos2, s: f32, color: Color32) {
    p.add(Shape::convex_polygon(points.iter().map(|(x, y)| c + vec2(*x, *y) * s).collect(), color, Stroke::NONE));
}

/// Une roue dentée, son moyeu et ses rayons.
fn gear(p: &Painter, c: Pos2, s: f32, teeth: usize, turn: f32, color: Color32) {
    let dark = color.lerp_to_gamma(Color32::BLACK, 0.45);
    for i in 0..teeth {
        let (out, side) = (Vec2::angled(turn + TAU * i as f32 / teeth as f32), PI * s * 0.42 / teeth as f32);
        let across = out.rot90() * side;
        p.add(Shape::convex_polygon(vec![c + out * s * 0.84 - across * 1.5, c + out * s * 1.08 - across, c + out * s * 1.08 + across, c + out * s * 0.84 + across * 1.5], color, Stroke::NONE));
    }
    p.circle_stroke(c, s * 0.76, Stroke::new(s * 0.22, color));
    p.circle_stroke(c, s * 0.66, Stroke::new(s * 0.03, dark));
    for i in 0..5 {
        p.line_segment([c, c + Vec2::angled(turn + TAU * i as f32 / 5.0) * s * 0.7], Stroke::new(s * 0.1, color));
    }
    p.circle(c, s * 0.2, color, Stroke::new(s * 0.05, dark));
    p.circle_filled(c, s * 0.07, dark);
}

/// Où le curseur est à l'écran, de -1 à 1, adouci par `App::lean`.
pub const LEAN: &str = "penche";

/// Une lumière de cinéma : les bords s'assombrissent.
fn vignette(p: &Painter, r: Rect, color: Color32) {
    let (mut mesh, inside) = (Mesh::default(), r.shrink2(r.size() * vec2(0.2, 0.26)));
    let ring = |q: Rect| [q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom()];
    ring(r).into_iter().for_each(|c| mesh.colored_vertex(c, color));
    ring(inside).into_iter().for_each(|c| mesh.colored_vertex(c, Color32::TRANSPARENT));
    for i in 0..4u32 {
        let next = (i + 1) % 4;
        mesh.add_triangle(i, next, i + 4);
        mesh.add_triangle(next, next + 4, i + 4);
    }
    p.add(Shape::mesh(mesh));
}

pub fn scene(p: &Painter, r: Rect, time: f32, which: u8) {
    // Un bandeau bas garde le sujet entier.
    let k = (r.width() / 1200.0).min(r.height() / 560.0).clamp(0.16, 1.4);
    let small = k < 0.4;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * r.size();
    // Chaque plan glisse selon sa distance : loin un peu, près beaucoup.
    let lean: Vec2 = p.ctx().data(|d| d.get_temp(Id::unique(LEAN))).unwrap_or_default();
    let near = |x: f32, y: f32, depth: f32| at(x, y) - lean * depth * 26.0 * k;
    let slide = |depth: f32| lean.x * depth * 26.0 * k / r.width();
    let white = |a: f32| Color32::WHITE.gamma_multiply(a);
    let drift = |n: usize, speed: f32| (luck(n, 1.0) + time * speed * (0.6 + luck(n, 4.0))).rem_euclid(1.0) * 1.3 - 0.15;
    match which - FIRST {
        // Le phare : son faisceau tourne sur une mer de brume, des barques dorment.
        0 => {
            ramp(p, r, &[(0.0, rgb(10, 22, 44)), (0.5, rgb(26, 66, 88)), (0.66, rgb(92, 138, 146)), (1.0, rgb(92, 138, 146))]);
            sky(p, r.with_max_y(at(0.0, 0.5).y), k, time, if small { 10 } else { 60 });
            let sea = at(0.0, 0.66).y;
            // La lune et son reflet.
            let moon = near(0.42, 0.2, 0.15);
            glow(p, moon, 240.0 * k, rgb(210, 232, 240).gamma_multiply(0.4));
            p.circle_filled(moon, 40.0 * k, rgb(236, 240, 228));
            for (x, y, s) in [(-0.3, -0.2, 0.2), (0.25, 0.3, 0.26), (0.3, -0.35, 0.13)] {
                p.circle_filled(moon + vec2(x, y) * 40.0 * k, s * 40.0 * k, rgb(206, 216, 210));
            }
            // Des îles au loin, en deux plans.
            hill(p, r, rgb(48, 92, 110), rgb(38, 88, 104), |x| 0.68 - 0.1 * (-((x + slide(0.35) - 0.12) * 7.0).powi(2)).exp() - 0.07 * (-((x - 0.56) * 9.0).powi(2)).exp() - 0.008 * (x * 50.0).sin().abs());
            let foot = near(0.8, 0.8, 1.0);
            let lamp = foot - vec2(0.0, 322.0) * k;
            // Vu de côté, un faisceau qui tourne s'allonge et se raccourcit.
            for side in [0.0, PI] {
                let sweep = (time * 0.35 + side).cos();
                let end = lamp + vec2(sweep * r.width() * 1.6, 60.0 * k);
                for (wide, a) in [(150.0, 0.07), (80.0, 0.1), (30.0, 0.14)] {
                    let half = vec2(0.0, wide * sweep.abs().max(0.2)) * k;
                    p.add(Shape::convex_polygon(vec![lamp, end - half, end + half], rgb(255, 232, 170).gamma_multiply(a), Stroke::NONE));
                }
            }
            ramp(p, r.with_min_y(sea), &[(0.0, rgb(38, 88, 104)), (1.0, rgb(8, 26, 44))]);
            for n in 0..(if small { 12 } else { 44 }) {
                let y = luck(n, 2.0);
                let c = pos2(at(drift(n, 0.006), 0.0).x, sea + (0.02 + y * 0.96) * (r.bottom() - sea));
                p.rect_filled(Rect::from_center_size(c, vec2(14.0 + 60.0 * y, 2.2) * k), 1.0, white(0.08 + 0.16 * (time + n as f32).sin().max(0.0)));
            }
            for n in 0..9 {
                let y = sea + (8.0 + 17.0 * n as f32) * k;
                let wide = (26.0 + 9.0 * n as f32) * (0.8 + 0.2 * (time * 1.4 + n as f32 * 1.3).sin());
                p.rect_filled(Rect::from_center_size(pos2(moon.x + 5.0 * k * (time + n as f32).sin(), y), vec2(wide, 3.2) * k), 1.5 * k, rgb(226, 236, 226).gamma_multiply(0.42 - 0.035 * n as f32));
            }
            for (n, (x, y, s)) in [(0.16, 0.76, 1.0), (0.4, 0.71, 0.6), (0.55, 0.86, 1.4)].into_iter().enumerate() {
                let c = near(x, y, 0.5 + s * 0.6) + vec2(0.0, 4.0 * (time * 0.9 + n as f32 * 2.0).sin()) * k;
                shape(p, &[(-1.0, -0.2), (1.1, -0.2), (0.7, 0.2), (-0.75, 0.2)], c, 44.0 * s * k, rgb(92, 48, 44));
                p.line_segment([c - vec2(0.0, 8.0) * s * k, c - vec2(0.0, 62.0) * s * k], Stroke::new(3.0 * s * k, rgb(60, 36, 38)));
                glow(p, c - vec2(0.0, 58.0) * s * k, 40.0 * s * k, rgb(255, 180, 96).gamma_multiply(0.8));
                p.circle_filled(c - vec2(0.0, 58.0) * s * k, 4.5 * s * k, rgb(255, 226, 160));
            }
            hill(p, r, rgb(18, 34, 46), rgb(6, 14, 26), |x| 1.02 - 0.24 * (-((x + slide(1.0) - 0.82) * 6.5).powi(2)).exp() - 0.012 * (x * 60.0).sin().abs());
            // La maison du gardien, une fenêtre allumée, sa cheminée qui fume.
            let home = foot + vec2(-92.0, 6.0) * k;
            p.rect_filled(Rect::from_min_max(home + vec2(-40.0, -44.0) * k, home + vec2(40.0, 6.0) * k), 0.0, rgb(206, 196, 184));
            p.rect_filled(Rect::from_min_max(home + vec2(16.0, -88.0) * k, home + vec2(28.0, -50.0) * k), 0.0, rgb(120, 62, 58));
            shape(p, &[(-1.2, 0.0), (0.0, -0.95), (1.2, 0.0)], home - vec2(0.0, 42.0) * k, 42.0 * k, rgb(138, 62, 58));
            for x in [-22.0, 12.0] {
                p.rect_filled(Rect::from_center_size(home + vec2(x, -20.0) * k, vec2(15.0, 18.0) * k), 2.0 * k, rgb(255, 214, 130));
            }
            glow(p, home - vec2(6.0, 20.0) * k, 80.0 * k, rgb(255, 196, 110).gamma_multiply(0.4));
            for n in 0..5 {
                let t = (time * 0.14 + n as f32 / 5.0).rem_euclid(1.0);
                p.circle_filled(home + vec2(22.0 + 26.0 * t, -90.0 - 84.0 * t) * k, (5.0 + 15.0 * t) * k, white(0.16 * (1.0 - t)));
            }
            for (from, to, color) in [(0.0, 0.34, rgb(226, 220, 206)), (0.34, 0.62, rgb(196, 78, 70)), (0.62, 1.0, rgb(226, 220, 206))] {
                let (a, b) = (foot - vec2(0.0, 290.0 * from) * k, foot - vec2(0.0, 290.0 * to) * k);
                let wide = |t: f32| vec2(38.0 - 14.0 * t, 0.0) * k;
                p.add(Shape::convex_polygon(vec![a - wide(from), b - wide(to), b + wide(to), a + wide(from)], color, Stroke::NONE));
                p.add(Shape::convex_polygon(vec![a + wide(from) * 0.35, b + wide(to) * 0.35, b + wide(to), a + wide(from)], Color32::from_black_alpha(60), Stroke::NONE));
            }
            p.rect_filled(Rect::from_center_size(foot - vec2(0.0, 294.0) * k, vec2(70.0, 10.0) * k), 2.0 * k, rgb(40, 44, 58));
            p.rect_filled(Rect::from_center_size(lamp, vec2(38.0, 46.0) * k), 3.0 * k, rgb(255, 236, 176));
            shape(p, &[(-0.62, 0.0), (0.0, -0.72), (0.62, 0.0)], lamp - vec2(0.0, 22.0) * k, 48.0 * k, rgb(40, 44, 58));
            glow(p, lamp, 170.0 * k, rgb(255, 224, 150).gamma_multiply(0.75));
            for y in [70.0, 160.0, 240.0] {
                p.rect_filled(Rect::from_center_size(foot + vec2(-6.0, -y) * k, vec2(9.0, 15.0) * k), 4.0 * k, rgb(70, 62, 70));
            }
            // Des mouettes.
            for n in 0..(if small { 2 } else { 6 }) {
                let c = at(drift(n, 0.014), 0.14 + 0.3 * luck(n, 2.0)) + vec2(0.0, 9.0 * (time + n as f32).sin()) * k;
                let flap = 5.0 * (time * 4.0 + n as f32 * 2.0).sin();
                for side in [-1.0, 1.0] {
                    let wing = (0..=8).map(|i| i as f32 / 8.0).map(|t| c + vec2(side * 20.0 * t, -(9.0 + flap) * (t * PI * 0.8).sin() + 3.0 * t) * k).collect();
                    p.add(Shape::line(wing, Stroke::new(2.0 * k, white(0.7))));
                }
            }
            for n in 0..3 {
                let n = n as f32;
                hill(p, r, rgb(176, 206, 208).gamma_multiply(0.16), Color32::TRANSPARENT, |x| 0.68 + 0.09 * n + 0.025 * (x * (4.0 + n * 2.0) + time * 0.1 * (1.0 + n) + n * 2.0).sin());
            }
        }
        // Le train de nuit : il passe sur son viaduc, au-dessus d'une vallée de lanternes.
        1 => {
            ramp(p, r, &[(0.0, rgb(18, 12, 48)), (0.55, rgb(84, 44, 108)), (0.8, rgb(226, 122, 112)), (1.0, rgb(226, 122, 112))]);
            sky(p, r.with_max_y(at(0.0, 0.6).y), k, time, if small { 14 } else { 90 });
            let moon = near(0.72, 0.26, 0.15);
            glow(p, moon, 380.0 * k, rgb(255, 196, 170).gamma_multiply(0.45));
            p.circle_filled(moon, 92.0 * k, rgb(255, 224, 198));
            for (x, y, s) in [(-0.35, -0.25, 0.2), (0.25, 0.3, 0.26), (0.35, -0.3, 0.12), (-0.25, 0.45, 0.13)] {
                p.circle_filled(moon + vec2(x, y) * 92.0 * k, s * 92.0 * k, rgb(240, 196, 176));
            }
            for n in 0..4 {
                let c = at(drift(n, 0.003), 0.2 + 0.24 * luck(n, 2.0));
                for (dx, w) in [(-0.5, 0.7), (0.0, 1.0), (0.6, 0.6)] {
                    p.add(Shape::ellipse_filled(c + vec2(dx * 150.0, 6.0 * dx) * k, vec2(110.0 * w, 11.0 * w) * k, rgb(186, 110, 150).gamma_multiply(0.35)));
                }
            }
            for (n, (color, high)) in [(rgb(96, 56, 118), 0.56), (rgb(58, 34, 88), 0.66)].into_iter().enumerate() {
                let n = n as f32;
                hill(p, r, color, color.lerp_to_gamma(Color32::BLACK, 0.3), |x| high - 0.1 * (((x + slide(0.3 + 0.3 * n)) * (5.0 + 3.0 * n) + n).sin() * (x * 13.0).cos()).abs() + 0.02 * (x * 31.0).sin());
            }
            // Un village dans la vallée.
            for n in 0..(if small { 7 } else { 22 }) {
                let c = near(luck(n, 6.0), 0.6 + 0.08 * luck(n, 7.0), 0.7);
                let s = (9.0 + 8.0 * luck(n, 8.0)) * k;
                p.rect_filled(Rect::from_center_size(c, vec2(s * 1.6, s * 1.2)), 0.0, rgb(44, 26, 70));
                shape(p, &[(-1.0, -0.55), (0.0, -1.4), (1.0, -0.55)], c, s, rgb(70, 34, 78));
                p.rect_filled(Rect::from_center_size(c, vec2(s, s) * 0.42), 0.0, rgb(255, 206, 120).gamma_multiply(0.7 + 0.3 * (time * 0.8 + n as f32 * 3.0).sin()));
            }
            let deck = at(0.0, 0.7).y;
            let stone = rgb(34, 20, 54);
            let step = 150.0 * k;
            for n in 0..(r.width() / step) as usize + 2 {
                let x = r.left() + n as f32 * step;
                p.rect_filled(Rect::from_min_max(pos2(x - 15.0 * k, deck), pos2(x + 15.0 * k, r.bottom())), 0.0, stone);
                let arch: Vec<Pos2> = (0..=16).map(|i| PI + PI * i as f32 / 16.0).map(|a| pos2(x + step / 2.0, deck + 78.0 * k) + vec2(a.cos() * 60.0, a.sin() * 54.0) * k).collect();
                p.add(Shape::line(arch, Stroke::new(18.0 * k, stone)));
            }
            p.rect_filled(Rect::from_min_max(pos2(r.left(), deck), pos2(r.right(), deck + 26.0 * k)), 0.0, stone);
            // La locomotive et cinq voitures, puis un long silence.
            let head = r.left() + ((time * 0.045).rem_euclid(1.0) * 2.1 - 0.1) * r.width();
            for n in 0..6 {
                let car = Rect::from_min_size(pos2(head - (n as f32 + 1.0) * 176.0 * k, deck - 58.0 * k), vec2(168.0, 50.0) * k);
                if car.right() < r.left() || car.left() > r.right() {
                    continue;
                }
                p.rect_filled(car, 9.0 * k, if n == 0 { rgb(182, 60, 78) } else { rgb(52, 60, 116) });
                p.rect_filled(car.with_min_y(car.bottom() - 9.0 * k), 3.0 * k, rgb(236, 186, 96));
                for i in 0..5 {
                    let c = car.left_top() + vec2(24.0 + 30.0 * i as f32, 20.0) * k;
                    p.rect_filled(Rect::from_center_size(c, vec2(19.0, 18.0) * k), 3.0 * k, rgb(255, 226, 150));
                }
                for i in 0..4 {
                    p.circle_filled(car.left_bottom() + vec2(24.0 + 40.0 * i as f32, 2.0) * k, 7.0 * k, rgb(20, 12, 34));
                }
                if n == 0 {
                    p.rect_filled(Rect::from_min_size(car.right_top() + vec2(-40.0, -24.0) * k, vec2(17.0, 26.0) * k), 3.0 * k, rgb(112, 36, 58));
                    for i in 0..9 {
                        let t = (time * 0.35 + i as f32 / 9.0).rem_euclid(1.0);
                        p.circle_filled(car.right_top() + vec2(-32.0 - 260.0 * t, -30.0 - 70.0 * t) * k, (8.0 + 30.0 * t) * k, rgb(250, 220, 226).gamma_multiply(0.32 * (1.0 - t)));
                    }
                    glow(p, car.right_center(), 130.0 * k, rgb(255, 236, 180).gamma_multiply(0.8));
                }
            }
            for n in 0..(if small { 6 } else { 18 }) {
                let c = at(luck(n, 1.0) + 0.02 * (time * 0.3 + n as f32).sin(), 1.05 - (luck(n, 2.0) + time * 0.012 * (0.5 + luck(n, 3.0))).rem_euclid(1.0) * 0.95) - lean * (0.5 + 1.5 * luck(n, 3.0)) * 26.0 * k;
                glow(p, c, 32.0 * k, rgb(255, 160, 80).gamma_multiply(0.7));
                p.rect_filled(Rect::from_center_size(c, vec2(12.0, 16.0) * k), 4.0 * k, rgb(255, 206, 126));
            }
        }
        // La serre suspendue : des îles-jardins sous verre, des papillons.
        2 => {
            ramp(p, r, &[(0.0, rgb(196, 232, 240)), (0.6, rgb(232, 246, 232)), (1.0, rgb(250, 240, 214))]);
            glow(p, at(0.2, 0.12), 520.0 * k, rgb(255, 246, 200).gamma_multiply(0.8));
            for n in 0..5 {
                let c = at(drift(n, 0.004), 0.2 + 0.7 * luck(n, 2.0));
                for (dx, s) in [(-0.7, 0.4), (0.0, 0.6), (0.7, 0.4)] {
                    p.circle_filled(c + vec2(dx, 0.0) * 60.0 * k, 60.0 * s * k, white(0.6));
                }
            }
            // Les rayons du soleil, puis une montgolfière.
            for n in 0..6 {
                let a = 0.35 + 0.22 * n as f32 + 0.03 * (time * 0.3 + n as f32).sin();
                let (from, far) = (at(0.2, 0.04), 1300.0 * k);
                p.add(Shape::convex_polygon(vec![from, from + Vec2::angled(a) * far, from + Vec2::angled(a + 0.09) * far], rgb(255, 244, 196).gamma_multiply(0.2), Stroke::NONE));
            }
            let c = near(0.38, 0.3, 0.3) + vec2(20.0 * (time * 0.12).sin(), 14.0 * (time * 0.3).sin()) * k;
            for (wide, color) in [(1.0, rgb(240, 128, 110)), (0.68, rgb(252, 214, 132)), (0.32, rgb(240, 128, 110))] {
                p.add(Shape::ellipse_filled(c, vec2(56.0 * wide, 62.0) * k, color));
            }
            for x in [-1.0, 1.0] {
                p.line_segment([c + vec2(x * 32.0, 50.0) * k, c + vec2(x * 11.0, 92.0) * k], Stroke::new(2.0 * k, rgb(120, 90, 70)));
            }
            p.rect_filled(Rect::from_center_size(c + vec2(0.0, 101.0) * k, vec2(26.0, 20.0) * k), 4.0 * k, rgb(166, 112, 72));
            for (n, (x, y, s)) in [(0.14, 0.62, 1.0), (0.85, 0.46, 1.25), (0.5, 0.88, 0.85), (0.62, 0.24, 0.55)].into_iter().enumerate() {
                let (s, c) = (s * 130.0 * k, near(x, y, s) + vec2(0.0, 9.0 * (time * 0.5 + n as f32 * 1.7).sin()) * k);
                shape(p, &[(-1.0, 0.0), (1.0, 0.0), (0.62, 0.42), (0.1, 0.92), (-0.5, 0.5)], c, s, rgb(156, 122, 98));
                shape(p, &[(-0.5, 0.5), (0.1, 0.92), (0.1, 0.1), (-0.8, 0.1)], c, s, rgb(132, 100, 82));
                shape(p, &[(-1.04, -0.06), (1.04, -0.06), (0.9, 0.14), (-0.9, 0.14)], c, s, rgb(112, 178, 104));
                shape(p, &[(-1.04, -0.06), (1.04, -0.06), (1.0, 0.0), (-1.0, 0.0)], c, s, rgb(156, 212, 128));
                // Une cascade et des lianes.
                ramp(p, Rect::from_min_max(c + vec2(0.62, 0.0) * s, c + vec2(0.76, 1.15) * s), &[(0.0, rgb(186, 230, 244)), (0.4, rgb(206, 238, 248).gamma_multiply(0.8)), (1.0, Color32::TRANSPARENT)]);
                for i in 0..4 {
                    let t = (time * 0.5 + i as f32 / 4.0).rem_euclid(1.0);
                    p.rect_filled(Rect::from_center_size(c + vec2(0.66 + 0.02 * i as f32, 1.1 * t) * s, vec2(0.02, 0.14) * s), 1.0, white(0.8 * (1.0 - t)));
                }
                for i in 0..5 {
                    let from = c + vec2(-0.84 + 0.3 * i as f32, 0.12) * s;
                    let end = from + vec2(0.05 * (time * 0.9 + i as f32).sin(), 0.2 + 0.24 * luck(i + n * 5, 8.0)) * s;
                    p.line_segment([from, end], Stroke::new(0.022 * s, rgb(84, 150, 88)));
                    p.circle_filled(end, 0.04 * s, rgb(246, 214, 120));
                }
                for i in 0..7 {
                    let (from, lean) = (c + vec2(-0.72 + 0.24 * i as f32, -0.04) * s, 0.06 * (time * 1.1 + i as f32 + n as f32).sin());
                    let top = from + vec2(lean, -0.24 - 0.34 * luck(i + 7 * n, 3.0)) * s;
                    p.line_segment([from, top], Stroke::new(0.03 * s, rgb(70, 140, 84)));
                    for side in [-1.0, 1.0] {
                        p.add(Shape::ellipse_filled(from.lerp(top, 0.55) + vec2(side * 0.07, 0.0) * s, vec2(0.07, 0.035) * s, rgb(96, 170, 96)));
                    }
                    p.circle_filled(top, 0.075 * s, [rgb(244, 132, 146), rgb(250, 194, 92), rgb(166, 140, 226)][(i + n) % 3]);
                    p.circle_filled(top, 0.03 * s, rgb(255, 248, 220));
                }
                let dome: Vec<Pos2> = (0..=24).map(|i| PI + PI * i as f32 / 24.0).map(|a| c + vec2(a.cos() * 0.96, a.sin() * 1.02 - 0.05) * s).collect();
                p.add(Shape::convex_polygon(dome.clone(), white(0.2), Stroke::NONE));
                p.add(Shape::line(dome, Stroke::new(0.03 * s, rgb(120, 160, 160))));
                for wide in [0.34, 0.68] {
                    let rib = (0..=24).map(|i| PI + PI * i as f32 / 24.0).map(|a| c + vec2(a.cos() * wide, a.sin() * 1.02 - 0.05) * s).collect();
                    p.add(Shape::line(rib, Stroke::new(0.014 * s, rgb(120, 160, 160).gamma_multiply(0.7))));
                }
            }
            for n in 0..(if small { 4 } else { 12 }) {
                let t = time * 0.2 * (0.6 + luck(n, 4.0)) + n as f32 * 2.0;
                let c = at(luck(n, 1.0) + 0.08 * t.sin(), luck(n, 2.0) + 0.06 * (t * 1.6).cos());
                let open = 0.35 + 0.65 * (time * 7.0 + n as f32).sin().abs();
                let color = [rgb(240, 120, 150), rgb(92, 150, 226), rgb(246, 176, 70)][n % 3];
                for side in [-1.0, 1.0] {
                    p.add(Shape::ellipse_filled(c + vec2(side * 7.0 * open, -3.0) * k, vec2(7.0 * open, 8.0) * k, color));
                    p.add(Shape::ellipse_filled(c + vec2(side * 5.0 * open, 6.0) * k, vec2(5.0 * open, 5.0) * k, color.gamma_multiply(0.8)));
                }
                p.rect_filled(Rect::from_center_size(c, vec2(2.4, 16.0) * k), 1.0, rgb(70, 56, 60));
            }
        }
        // L'atelier : de grandes roues de cuivre, des cadrans et de la vapeur.
        _ => {
            ramp(p, r, &[(0.0, rgb(34, 22, 24)), (1.0, rgb(74, 44, 34))]);
            glow(p, at(0.5, 1.0), 900.0 * k, rgb(255, 140, 60).gamma_multiply(0.35));
            for (x, y, s, teeth, way) in [(0.08, 0.2, 170.0, 20, 1.0), (0.27, 0.05, 90.0, 11, -1.8), (0.93, 0.78, 230.0, 26, -1.0), (0.74, 0.97, 110.0, 13, 2.0), (0.9, 0.16, 90.0, 12, 1.4), (0.04, 0.9, 120.0, 14, -1.3)] {
                let turn = way * time * 0.12;
                gear(p, near(x, y, s / 130.0) + vec2(9.0, 12.0) * k, s * k, teeth, turn, Color32::from_black_alpha(80));
                gear(p, near(x, y, s / 130.0), s * k, teeth, turn, [rgb(196, 124, 72), rgb(170, 138, 76), rgb(142, 86, 62)][teeth % 3]);
            }
            // La grande horloge, à l'heure du joueur près d'un tour de roue.
            let (c, s) = (near(0.56, 0.24, 0.4), 118.0 * k);
            glow(p, c, s * 2.2, rgb(255, 196, 110).gamma_multiply(0.45));
            p.circle(c, s, rgb(252, 236, 200), Stroke::new(14.0 * k, rgb(176, 118, 62)));
            p.circle_stroke(c, s * 0.86, Stroke::new(2.0 * k, rgb(150, 110, 78)));
            for i in 0..12 {
                let a = Vec2::angled(TAU * i as f32 / 12.0);
                p.line_segment([c + a * s * 0.7, c + a * s * 0.83], Stroke::new(if i % 3 == 0 { 7.0 } else { 3.0 } * k, rgb(74, 46, 40)));
            }
            gear(p, c, s * 0.3, 12, time * 0.3, rgb(214, 170, 104));
            for (turn, long, thick) in [(time / 60.0, 0.48, 8.0), (time / 5.0, 0.72, 5.0)] {
                p.line_segment([c, c + Vec2::angled(turn) * s * long], Stroke::new(thick * k, rgb(62, 36, 34)));
            }
            p.circle_filled(c, 9.0 * k, rgb(190, 74, 52));
            // Des lampes au bout de leur fil.
            for (n, x) in [0.2, 0.38, 0.76].into_iter().enumerate() {
                let c = at(x, 0.0) + vec2(5.0 * (time * 0.8 + n as f32).sin(), 120.0 + 40.0 * luck(n, 3.0)) * k;
                p.line_segment([at(x, 0.0), c], Stroke::new(3.0 * k, rgb(24, 16, 18)));
                glow(p, c + vec2(0.0, 10.0) * k, 150.0 * k, rgb(255, 190, 96).gamma_multiply(0.55));
                p.circle_filled(c + vec2(0.0, 8.0) * k, 10.0 * k, rgb(255, 236, 180));
                shape(p, &[(-1.0, 0.3), (-0.4, -0.5), (0.4, -0.5), (1.0, 0.3)], c, 27.0 * k, rgb(58, 104, 98));
            }
            for (n, (x, y)) in [(0.3, 0.86), (0.43, 0.92)].into_iter().enumerate() {
                let (c, s) = (near(x, y, 1.2), 52.0 * k);
                p.circle(c, s, rgb(240, 226, 196), Stroke::new(8.0 * k, rgb(182, 132, 70)));
                for i in 0..9 {
                    let a = Vec2::angled(PI * 0.75 + PI * 1.5 * i as f32 / 8.0);
                    p.line_segment([c + a * s * 0.68, c + a * s * 0.86], Stroke::new(2.6 * k, rgb(74, 50, 42)));
                }
                let needle = Vec2::angled(PI * (1.5 + 0.55 * (time * 0.6 + n as f32 * 2.0).sin() + 0.02 * (time * 17.0).sin()));
                p.line_segment([c, c + needle * s * 0.7], Stroke::new(4.0 * k, rgb(200, 62, 48)));
                p.circle_filled(c, 6.0 * k, rgb(74, 50, 42));
            }
            let pipe = Rect::from_min_max(at(0.0, 0.5), at(1.0, 0.5) + vec2(0.0, 24.0) * k);
            p.rect_filled(pipe, 0.0, rgb(120, 74, 54));
            p.rect_filled(pipe.with_max_y(pipe.top() + 7.0 * k), 0.0, rgb(206, 146, 100));
            for n in 0..6 {
                let c = at(0.08 + 0.17 * n as f32, 0.5) + vec2(0.0, 12.0) * k;
                p.rect(Rect::from_center_size(c, vec2(22.0, 36.0) * k), 4.0 * k, rgb(152, 98, 66), Stroke::new(2.0 * k, rgb(70, 42, 34)), StrokeKind::Inside);
            }
            for n in 0..(if small { 8 } else { 24 }) {
                let t = (luck(n, 2.0) + time * 0.12).rem_euclid(1.0);
                let c = at(0.165 + 0.34 * (n % 3) as f32, 0.5) + vec2(26.0 * (t * 5.0 + n as f32).sin() * t, -260.0 * t) * k;
                p.circle_filled(c, (9.0 + 44.0 * t) * k, white(0.10 * (1.0 - t)));
            }
        }
    }
    vignette(p, r, if which - FIRST == 2 { rgb(90, 130, 120).gamma_multiply(0.22) } else { Color32::from_black_alpha(135) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_holds_while_the_cursor_moves() {
        let ctx = eframe::egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            for lean in [vec2(-1.0, -1.0), vec2(1.0, 1.0)] {
                ui.data_mut(|d| d.insert_temp(Id::unique(LEAN), lean));
                for which in FIRST..FIRST + COUNT {
                    for size in [vec2(90.0, 150.0), vec2(1200.0, 300.0), vec2(3840.0, 2160.0)] {
                        scene(ui.painter(), Rect::from_min_size(Pos2::ZERO, size), 77.7, which);
                    }
                }
            }
        });
    }
}
