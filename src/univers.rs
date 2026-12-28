//! Les thèmes de la boutique inspirés d'univers de jeux connus : leurs couleurs et leurs paysages, redessinés ici. Aucune image
//! ni aucun son des jeux ; leurs noms restent à leurs propriétaires.

use crate::{
    consoles::{self, quad},
    decors::{glow, hill, luck, ramp, repeat, rgb, sky},
    pass::star,
    ui,
};
use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Le premier décor d'univers, à la suite de ceux des consoles, et combien.
pub const FIRST: u8 = consoles::FIRST + consoles::COUNT;
pub const COUNT: u8 = 12;

/// Comme `decors::veil`.
pub fn veil(which: u8, dark: bool) -> f32 {
    if matches!(which - FIRST, 0 | 2 | 3 | 5 | 9) == dark { 0.72 } else { 0.0 }
}

fn shape(p: &Painter, points: &[(f32, f32)], c: Pos2, s: f32, color: Color32) {
    p.add(Shape::convex_polygon(points.iter().map(|(x, y)| c + vec2(*x, *y) * s).collect(), color, Stroke::NONE));
}

/// Un nuage à fond plat.
fn cloud(p: &Painter, c: Pos2, s: f32, color: Color32) {
    for (dx, dy, w) in [(0.0, -0.35, 0.62), (0.62, -0.1, 0.46), (-0.62, -0.1, 0.46)] {
        p.circle_filled(c + vec2(dx, dy) * s, w * s, color);
    }
    p.rect_filled(Rect::from_min_max(c + vec2(-1.08, -0.1) * s, c + vec2(1.08, 0.36) * s), 0.23 * s, color);
}

/// Une pièce ou un anneau qui tourne sur lui-même : son demi-tour de `turn`, plein ou creux.
fn coin(p: &Painter, c: Pos2, s: f32, turn: f32, ring: bool) {
    let wide = vec2(turn.cos().abs().max(0.12) * s, s);
    if ring {
        p.add(Shape::ellipse_stroke(c, wide * 0.86, Stroke::new(s * 0.34, rgb(236, 158, 20))));
        p.add(Shape::ellipse_stroke(c, wide * 0.86, Stroke::new(s * 0.16, rgb(255, 226, 92))));
    } else {
        p.add(Shape::ellipse_filled(c, wide, rgb(214, 128, 12)));
        p.add(Shape::ellipse_filled(c, wide * 0.84, rgb(255, 212, 58)));
        p.add(Shape::ellipse_filled(c, wide * vec2(0.22, 0.56), rgb(214, 128, 12)));
    }
}

/// Un carré en relief : clair en haut à gauche, sombre en bas à droite.
fn block(p: &Painter, r: Rect, color: Color32) {
    let edge = r.width() * 0.14;
    let (a, b, c, d) = (r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom());
    let i = r.shrink(edge);
    let mut mesh = Mesh::default();
    for (at, light) in [([a, b, i.right_top(), i.left_top()], 0.45), ([a, i.left_top(), i.left_bottom(), d], 0.22), ([b, c, i.right_bottom(), i.right_top()], -0.25), ([d, i.left_bottom(), i.right_bottom(), c], -0.45)] {
        quad(&mut mesh, at, color.lerp_to_gamma(if light > 0.0 { Color32::WHITE } else { Color32::BLACK }, f32::abs(light)));
    }
    quad(&mut mesh, [i.left_top(), i.right_top(), i.right_bottom(), i.left_bottom()], color);
    p.add(Shape::mesh(mesh));
}

/// Une boule en deux couleurs, sa bande et son bouton.
fn ball(p: &Painter, c: Pos2, s: f32, turn: f32, [top, low, band]: [Color32; 3]) {
    let half = |from: f32, color| {
        let points = (0..=24).map(|i| turn + from + PI * i as f32 / 24.0).map(|a| c + Vec2::angled(a) * s).collect();
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    half(PI, top);
    half(0.0, low);
    let along = Vec2::angled(turn) * s;
    p.line_segment([c - along, c + along], Stroke::new(s * 0.15, band));
    p.circle_stroke(c, s * 0.97, Stroke::new(s * 0.09, band));
    p.circle(c, s * 0.24, low, Stroke::new(s * 0.11, band));
}

pub fn scene(p: &Painter, r: Rect, time: f32, which: u8) {
    let k = (r.width() / 1200.0).clamp(0.16, 1.4);
    let small = k < 0.4;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * r.size();
    let white = |a: f32| Color32::WHITE.gamma_multiply(a);
    // Une traversée lente de l'écran, d'un bord à l'autre.
    let drift = |n: usize, speed: f32| (luck(n, 1.0) + time * speed * (0.6 + luck(n, 4.0))).rem_euclid(1.0) * 1.3 - 0.15;
    match which - FIRST {
        // Super Mario : le ciel, les collines rondes, les briques, les blocs et les pièces.
        0 => {
            ramp(p, r, &[(0.0, rgb(84, 146, 250)), (0.8, rgb(166, 212, 255)), (1.0, rgb(166, 212, 255))]);
            for n in 0..6 {
                cloud(p, at(drift(n, 0.004), 0.1 + 0.4 * luck(n, 2.0)), (34.0 + 26.0 * luck(n, 3.0)) * k, white(0.92));
            }
            let floor = at(0.0, 0.86).y;
            for (x, s, color) in [(0.12, 210.0, rgb(58, 170, 70)), (0.3, 120.0, rgb(104, 204, 84)), (0.74, 170.0, rgb(58, 170, 70)), (0.58, 90.0, rgb(104, 204, 84))] {
                let c = pos2(at(x, 0.0).x, floor);
                p.add(Shape::ellipse_filled(c, vec2(s, s * 0.9) * k, color.lerp_to_gamma(Color32::BLACK, 0.3)));
                p.add(Shape::ellipse_filled(c + vec2(0.0, 5.0) * k, vec2(s - 5.0, s * 0.9 - 5.0) * k, color));
                for side in [-1.0, 1.0] {
                    p.add(Shape::ellipse_filled(c + vec2(side * s * 0.13, -s * 0.5) * k, vec2(5.0, 15.0) * k * s / 150.0, rgb(24, 84, 40)));
                }
            }
            // Le tuyau.
            let c = pos2(at(0.9, 0.0).x, floor);
            for (x, y0, y1) in [(42.0, -78.0, 4.0), (52.0, -112.0, -74.0)] {
                let body = Rect::from_min_max(c + vec2(-x, y0) * k, c + vec2(x, y1) * k);
                p.rect_filled(body, 3.0 * k, rgb(14, 92, 30));
                let inside = body.shrink(3.0 * k);
                p.rect_filled(inside, 2.0 * k, rgb(40, 168, 58));
                p.rect_filled(inside.with_max_x(inside.left() + 14.0 * k), 2.0 * k, rgb(150, 236, 120));
            }
            let side = 40.0 * k;
            for row in 0..4 {
                for n in 0..(r.width() / side) as i32 + 2 {
                    let brick = Rect::from_min_size(pos2(r.left() + (n as f32 - 0.5 * (row % 2) as f32) * side, floor + row as f32 * side), vec2(side, side));
                    block(p, brick.shrink(0.6 * k), rgb(206, 104, 48));
                }
            }
            for (n, x) in [0.045, 0.045 + 44.0 * k / r.width(), 0.955].into_iter().enumerate() {
                let c = at(x, 0.3 + 0.24 * (n == 2) as i32 as f32) + vec2(0.0, -5.0 * k * (time * 1.6 + n as f32).sin().max(0.0));
                block(p, Rect::from_center_size(c, vec2(42.0, 42.0) * k), rgb(246, 176, 32));
                ui::text(p, c, Align2::CENTER_CENTER, "?", 27.0 * k, true, white(1.0), 60.0);
                coin(p, c - vec2(0.0, 52.0) * k, 15.0 * k, time * 2.0 + n as f32, false);
            }
        }
        // Zelda : le château au couchant, les trois triangles, les fées.
        1 => {
            ramp(p, r, &[(0.0, rgb(14, 44, 42)), (0.5, rgb(48, 98, 60)), (0.82, rgb(214, 178, 86)), (1.0, rgb(214, 178, 86))]);
            let c = at(0.5, 0.36);
            glow(p, c, 560.0 * k, rgb(255, 220, 110).gamma_multiply(0.42 + 0.06 * (time * 0.7).sin()));
            let gold = |a: f32| rgb(255, 214, 92).gamma_multiply(a);
            for (x, y) in [(0.0, -1.0), (-0.577, 0.0), (0.577, 0.0)] {
                let c = c + vec2(x, y) * 150.0 * k;
                shape(p, &[(0.0, 0.0), (0.565, 0.98), (-0.565, 0.98)], c, 150.0 * k, gold(0.34));
                shape(p, &[(0.0, 0.0), (0.0, 0.98), (-0.565, 0.98)], c, 150.0 * k, gold(0.2));
            }
            // Le château, au loin.
            let stone = rgb(30, 58, 50);
            for (x, w, h) in [(0.78, 60.0, 190.0), (0.745, 26.0, 150.0), (0.815, 26.0, 160.0), (0.72, 20.0, 100.0), (0.84, 20.0, 110.0)] {
                let foot = at(x, 0.86);
                p.rect_filled(Rect::from_min_max(foot + vec2(-w / 2.0, -h) * k, foot + vec2(w / 2.0, 0.0) * k), 0.0, stone);
                shape(p, &[(0.0, -1.1), (0.62, 0.0), (-0.62, 0.0)], foot - vec2(0.0, h) * k, w * k, stone);
                p.circle_filled(foot + vec2(0.0, -h * 0.72) * k, 3.5 * k, rgb(255, 224, 130));
            }
            for (n, (color, high)) in [(rgb(34, 74, 52), 0.8), (rgb(24, 56, 42), 0.87), (rgb(14, 36, 30), 0.93)].into_iter().enumerate() {
                let n = n as f32;
                hill(p, r, color, color.lerp_to_gamma(Color32::BLACK, 0.4), |x| high + 0.03 * (x * (5.0 + n * 3.0) + n * 2.0).sin());
            }
            for n in 0..(if small { 6 } else { 16 }) {
                let t = time * 0.16 * (0.6 + luck(n, 4.0)) + n as f32;
                let c = at(luck(n, 1.0) + 0.05 * t.sin(), 0.3 + 0.62 * luck(n, 2.0) + 0.05 * (t * 1.7).cos());
                glow(p, c, 17.0 * k, [rgb(190, 255, 214), rgb(255, 236, 170)][n % 2].gamma_multiply(0.75));
                p.circle_filled(c, 2.2 * k, white(0.95));
            }
        }
        // Pokémon : des balls partout, une grande dans le coin, et les hautes herbes.
        2 => {
            ramp(p, r, &[(0.0, rgb(250, 246, 232)), (0.55, rgb(214, 238, 250)), (1.0, rgb(150, 214, 170))]);
            let pale = [rgb(238, 84, 84).gamma_multiply(0.14), rgb(120, 130, 160).gamma_multiply(0.07), rgb(70, 76, 100).gamma_multiply(0.1)];
            repeat(r, 118.0 * k, time * 3.0 * k, |c, odd| {
                if odd {
                    ball(p, c, 27.0 * k, 0.4, pale);
                }
            });
            ball(p, at(0.93, 0.76), 170.0 * k, 0.2 + 0.05 * (time * 0.5).sin(), [rgb(232, 62, 62), rgb(250, 250, 250), rgb(38, 40, 54)]);
            glow(p, at(0.93, 0.76) + vec2(-70.0, -90.0) * k, 80.0 * k, white(0.55));
            ball(p, at(0.05, 0.66), 52.0 * k, -0.35 + 0.12 * (time * 1.1).sin(), [rgb(66, 118, 214), rgb(250, 250, 250), rgb(38, 40, 54)]);
            for row in 0..3 {
                let y = 0.89 + 0.045 * row as f32;
                let color = [rgb(66, 160, 92), rgb(48, 136, 78), rgb(34, 110, 66)][row];
                let step = 26.0 * k;
                for n in 0..(r.width() / step) as usize + 2 {
                    let foot = pos2(r.left() + (n as f32 - 0.5 * (row % 2) as f32) * step, at(0.0, y).y);
                    let lean = 0.12 * (time * 1.2 + n as f32 * 0.4 + row as f32).sin();
                    for (dx, high) in [(-0.42, 0.9), (0.0, 1.3), (0.42, 0.9)] {
                        shape(p, &[(dx * 0.5 - 0.17, 0.3), (dx * 1.5 + lean, -high), (dx * 0.5 + 0.17, 0.3)], foot, step, color);
                    }
                }
                p.rect_filled(r.with_min_y(at(0.0, y).y + 6.0 * k), 0.0, color);
            }
        }
        // Sonic : la mer, les palmiers, les anneaux et la terre en damier.
        3 => {
            ramp(p, r, &[(0.0, rgb(36, 112, 232)), (0.55, rgb(126, 206, 252)), (1.0, rgb(126, 206, 252))]);
            for n in 0..5 {
                cloud(p, at(drift(n, 0.005), 0.08 + 0.24 * luck(n, 2.0)), (24.0 + 22.0 * luck(n, 3.0)) * k, white(0.85));
            }
            hill(p, r, rgb(96, 128, 214), rgb(70, 160, 220), |x| 0.52 + 0.05 * ((x * 9.0).sin() * (x * 23.0).cos()) + 0.02 * (x * 40.0).sin());
            let sea = at(0.0, 0.6).y;
            ramp(p, r.with_min_y(sea), &[(0.0, rgb(40, 132, 228)), (0.6, rgb(52, 176, 236)), (1.0, rgb(52, 176, 236))]);
            for n in 0..(if small { 14 } else { 46 }) {
                let y = luck(n, 2.0);
                let c = pos2(at(drift(n, 0.01), 0.0).x, sea + y * 0.24 * r.height());
                p.rect_filled(Rect::from_center_size(c, vec2(18.0 + 50.0 * y, 2.4) * k), 1.0, white(0.25 + 0.35 * (time * 1.5 + n as f32).sin().max(0.0)));
            }
            let crest = |x: f32| 0.84 + 0.035 * (x * 7.0 + 0.6).sin();
            // Les palmiers, derrière la crête.
            for (x, s) in [(0.06, 1.0), (0.93, 1.15), (0.84, 0.75)] {
                let foot = at(x, crest(x) + 0.02);
                let top = foot + vec2(14.0, -190.0) * s * k;
                for i in 0..9 {
                    let t = i as f32 / 9.0;
                    p.circle_filled(foot.lerp(top, t) + vec2(-14.0 * (t * PI).sin(), 0.0) * s * k, (12.0 - 4.0 * t) * s * k, if i % 2 == 0 { rgb(188, 122, 58) } else { rgb(150, 90, 40) });
                }
                for i in 0..7 {
                    let a = -PI + PI * i as f32 / 6.0 + 0.04 * (time + i as f32).sin();
                    let tip = top + vec2(a.cos() * 84.0, a.sin() * 40.0 + 26.0) * s * k;
                    let mid = top + vec2(a.cos() * 48.0, a.sin() * 48.0 - 8.0) * s * k;
                    for (w, color) in [(15.0, rgb(22, 116, 44)), (8.0, rgb(74, 190, 66))] {
                        p.line(vec![top, mid, tip], Stroke::new(w * s * k, color));
                    }
                }
            }
            // La terre en damier, sous l'herbe.
            let side = 38.0 * k;
            let mut mesh = Mesh::default();
            for n in 0..(r.width() / side) as i32 + 1 {
                let x = r.left() + n as f32 * side;
                let top = at(0.0, crest((x - r.left()) / r.width())).y;
                for row in 0..(r.height() * 0.24 / side) as i32 + 1 {
                    let y = top + row as f32 * side;
                    let next = at(0.0, crest((x + side - r.left()) / r.width())).y + row as f32 * side;
                    quad(&mut mesh, [pos2(x, y), pos2(x + side, next), pos2(x + side, next + side), pos2(x, y + side)], if (n + row) % 2 == 0 { rgb(176, 98, 36) } else { rgb(228, 148, 62) });
                }
            }
            p.add(Shape::mesh(mesh));
            for (w, down, color) in [(26.0, 6.0, rgb(24, 128, 40)), (15.0, 0.0, rgb(94, 214, 62))] {
                p.line((0..=60).map(|i| i as f32 / 60.0).map(|x| at(x, crest(x)) + vec2(0.0, down * k)).collect(), Stroke::new(w * k, color));
            }
            for n in 0..5 {
                coin(p, at(0.4 + 0.05 * n as f32, 0.74 - 0.045 * (PI * n as f32 / 4.0).sin()), 15.0 * k, time * 1.8, true);
            }
        }
        // Metroid : une grotte, une planète rouge, la visée du casque.
        4 => {
            ramp(p, r, &[(0.0, rgb(6, 12, 24)), (0.6, rgb(18, 44, 58)), (1.0, rgb(10, 22, 30))]);
            sky(p, r, k, time, if small { 16 } else { 70 });
            let c = at(0.8, 0.34);
            glow(p, c, 380.0 * k, rgb(255, 110, 50).gamma_multiply(0.4));
            for (s, color) in [(150.0, rgb(120, 40, 26)), (140.0, rgb(196, 78, 40))] {
                p.circle_filled(c, s * k, color);
            }
            for (x, y, w, h) in [(-0.3, -0.35, 0.5, 0.07), (0.15, -0.05, 0.62, 0.09), (-0.2, 0.3, 0.55, 0.08), (0.1, 0.58, 0.4, 0.05)] {
                p.add(Shape::ellipse_filled(c + vec2(x, y) * 140.0 * k, vec2(w, h) * 140.0 * k, rgb(240, 136, 70).gamma_multiply(0.55)));
            }
            // La visée : des arcs, et un point qui balaie.
            let c = at(0.5, 0.48);
            for (n, s) in [250.0, 330.0, 420.0].into_iter().enumerate() {
                for side in 0..3 {
                    let from = side as f32 * TAU / 3.0 + time * [0.05, -0.035, 0.02][n];
                    let arc = (0..=20).map(|i| from + i as f32 / 20.0 * 1.3).map(|a| c + Vec2::angled(a) * s * k).collect();
                    p.line(arc, Stroke::new([3.0, 2.0, 5.0][n] * k, rgb(110, 236, 190).gamma_multiply(0.24)));
                }
            }
            // Les roches, en haut et en bas.
            let rock = |x: f32, n: f32| (x * 31.0 + n).sin().abs() * 0.07 + (x * 13.0 + n * 2.0).sin().abs() * 0.08;
            hill(p, r, rgb(26, 58, 62), rgb(8, 18, 24), |x| 0.95 - rock(x, 1.0));
            let mut roof = Mesh::default();
            for i in 0..80 {
                let (a, b) = (i as f32 / 80.0, (i + 1) as f32 / 80.0);
                quad(&mut roof, [at(a, 0.0), at(b, 0.0), at(b, rock(b, 4.0) * 0.8), at(a, rock(a, 4.0) * 0.8)], rgb(14, 32, 38));
            }
            p.add(Shape::mesh(roof));
            for n in 0..9 {
                let c = at(luck(n, 6.0), 0.9 + 0.08 * luck(n, 7.0));
                glow(p, c, 60.0 * k, rgb(90, 255, 170).gamma_multiply(0.3 + 0.2 * (time * 0.9 + n as f32).sin()));
                p.circle_filled(c, 5.0 * k, rgb(190, 255, 220));
            }
        }
        // Kirby : un ciel de bonbon, des étoiles et des arcs-en-ciel.
        5 => {
            ramp(p, r, &[(0.0, rgb(255, 172, 206)), (0.5, rgb(255, 214, 226)), (1.0, rgb(255, 240, 196))]);
            let c = at(0.2, 0.98);
            for (n, color) in [rgb(255, 130, 130), rgb(255, 184, 110), rgb(255, 236, 130), rgb(150, 224, 150), rgb(130, 200, 250), rgb(190, 160, 246)].into_iter().enumerate() {
                p.circle_stroke(c, (430.0 - 24.0 * n as f32) * k, Stroke::new(25.0 * k, color.gamma_multiply(0.55)));
            }
            for n in 0..7 {
                cloud(p, at(drift(n, 0.003), 0.12 + 0.62 * luck(n, 2.0)), (30.0 + 34.0 * luck(n, 3.0)) * k, white(0.8));
            }
            for n in 0..(if small { 9 } else { 24 }) {
                let c = at(drift(n + 20, 0.004), luck(n, 6.0));
                star(p, c, (8.0 + 15.0 * luck(n, 7.0)) * k, time * 0.3 * (luck(n, 8.0) - 0.5) + n as f32, [rgb(255, 214, 74), rgb(255, 255, 255), rgb(255, 150, 190)][n % 3].gamma_multiply(0.85));
            }
            for (n, (color, high)) in [(rgb(160, 226, 150), 0.86), (rgb(116, 204, 130), 0.92)].into_iter().enumerate() {
                hill(p, r, color, color.lerp_to_gamma(Color32::BLACK, 0.12), |x| high + 0.035 * (x * 9.0 + n as f32 * 2.4).sin());
            }
            for n in 0..7 {
                star(p, at(0.07 + 0.145 * n as f32, 0.955), 15.0 * k, 0.2, rgb(255, 236, 130).gamma_multiply(0.75));
            }
        }
        // Donkey Kong : la jungle, ses rais de soleil, les lianes et les tonneaux.
        6 => {
            ramp(p, r, &[(0.0, rgb(18, 52, 28)), (0.5, rgb(48, 112, 48)), (1.0, rgb(22, 50, 24))]);
            glow(p, at(0.5, 0.2), 640.0 * k, rgb(246, 220, 110).gamma_multiply(0.45));
            let mut light = Mesh::default();
            for n in 0..5 {
                let x = 0.2 + 0.15 * n as f32 + 0.015 * (time * 0.3 + n as f32).sin();
                quad(&mut light, [at(x, 0.0), at(x + 0.05, 0.0), at(x + 0.16, 1.0), at(x + 0.02, 1.0)], rgb(255, 236, 150).gamma_multiply(0.07));
            }
            p.add(Shape::mesh(light));
            for n in 0..4 {
                let (x, long) = (0.06 + 0.29 * n as f32, 0.24 + 0.16 * luck(n, 2.0));
                let sway = 0.012 * (time * 0.7 + n as f32).sin();
                p.line((0..=12).map(|i| i as f32 / 12.0).map(|t| at(x + sway * t + 0.012 * (t * 9.0).sin(), long * t)).collect(), Stroke::new(6.0 * k, rgb(88, 132, 48)));
            }
            // De grandes feuilles, dans les coins et au sol.
            let leaf = |c: Pos2, a: f32, s: f32, color: Color32| {
                let (along, across) = (Vec2::angled(a), Vec2::angled(a + PI / 2.0));
                let edge = |side: f32| (0..=10).map(move |i| i as f32 / 10.0).map(move |t| c + along * t * s + across * side * (t * PI).sin() * s * 0.17);
                p.add(Shape::convex_polygon(edge(1.0).chain(edge(-1.0).collect::<Vec<_>>().into_iter().rev()).collect(), color, Stroke::NONE));
                p.line_segment([c, c + along * s * 0.94], Stroke::new(s * 0.018, color.lerp_to_gamma(Color32::WHITE, 0.25)));
            };
            for n in 0..(if small { 14 } else { 30 }) {
                let (x, up) = (n as f32 / 30.0 * if small { 30.0 / 14.0 } else { 1.0 }, n % 2 == 0);
                let foot = if up { at(x, -0.03) } else { at(x, 1.03) };
                let a = if up { PI / 2.0 } else { -PI / 2.0 } + (luck(n, 3.0) - 0.5) * 1.9 + 0.05 * (time * 0.8 + n as f32).sin();
                leaf(foot, a, (110.0 + 90.0 * luck(n, 4.0)) * k * if up { 0.8 } else { 1.0 }, [rgb(26, 84, 36), rgb(40, 116, 46), rgb(20, 66, 32)][n % 3]);
            }
            for (x, y) in [(0.87, 0.9), (0.95, 0.9), (0.91, 0.765)] {
                let c = at(x, y);
                let barrel = Rect::from_center_size(c, vec2(84.0, 92.0) * k);
                p.rect_filled(barrel, 24.0 * k, rgb(112, 62, 24));
                p.rect_filled(barrel.shrink2(vec2(4.0, 3.0) * k), 22.0 * k, rgb(178, 104, 44));
                for dx in [-18.0, 0.0, 18.0] {
                    p.line_segment([c + vec2(dx, -40.0) * k, c + vec2(dx, 40.0) * k], Stroke::new(2.0 * k, rgb(128, 70, 28)));
                }
                for dy in [-26.0, 26.0] {
                    p.rect_filled(Rect::from_center_size(c + vec2(0.0, dy) * k, vec2(84.0, 9.0) * k), 2.0 * k, rgb(236, 190, 60));
                }
            }
            for n in 0..4 {
                let c = at(0.05 + 0.035 * n as f32, 0.8 - 0.03 * (n % 2) as f32) + vec2(0.0, 6.0 * k * (time * 1.4 + n as f32).sin());
                let arc = |s: f32| (0..=10).map(|i| 0.35 + i as f32 / 10.0 * 2.3).map(|a| c + Vec2::angled(a) * s * k).collect::<Vec<_>>();
                p.line(arc(20.0), Stroke::new(12.0 * k, rgb(196, 140, 20)));
                p.line(arc(20.0), Stroke::new(8.0 * k, rgb(255, 222, 70)));
            }
        }
        // Pac-Man : le labyrinthe bleu, les points, et la poursuite tout en bas.
        7 => {
            p.rect_filled(r, 0.0, rgb(3, 3, 12));
            let wall = |a: Rect| {
                p.rect_stroke(a, 16.0 * k, Stroke::new(3.0 * k, rgb(40, 60, 236)), StrokeKind::Middle);
                p.rect_stroke(a.shrink(8.0 * k), 10.0 * k, Stroke::new(1.6 * k, rgb(40, 60, 236).gamma_multiply(0.6)), StrokeKind::Middle);
            };
            for (x, y, w, h) in [(0.03, 0.14, 0.11, 0.18), (0.03, 0.42, 0.11, 0.26), (0.86, 0.14, 0.11, 0.18), (0.86, 0.42, 0.11, 0.26), (0.2, 0.16, 0.25, 0.09), (0.55, 0.16, 0.25, 0.09), (0.2, 0.36, 0.08, 0.32), (0.72, 0.36, 0.08, 0.32), (0.36, 0.36, 0.28, 0.32)] {
                wall(Rect::from_min_size(at(x, y), vec2(w, h) * r.size()));
            }
            let lane = at(0.0, 0.78).y;
            let run = (time * 0.05).rem_euclid(1.4) - 0.2;
            let gap = 34.0 * k;
            for n in 0..(r.width() / gap) as i32 + 1 {
                let x = r.left() + (n as f32 + 0.5) * gap;
                if x > r.left() + run * r.width() {
                    p.circle_filled(pos2(x, lane), if n % 9 == 4 { 8.0 } else { 3.2 } * k, rgb(255, 206, 170));
                }
            }
            let eater = pos2(r.left() + run * r.width(), lane);
            let bite = 0.1 + 0.55 * (time * 9.0).sin().abs();
            let mut pac = Mesh::default();
            pac.colored_vertex(eater, rgb(255, 226, 40));
            for i in 0..=30u32 {
                pac.colored_vertex(eater + Vec2::angled(bite + (TAU - 2.0 * bite) * i as f32 / 30.0) * 25.0 * k, rgb(255, 226, 40));
                if i > 0 {
                    pac.add_triangle(0, i, i + 1);
                }
            }
            p.add(Shape::mesh(pac));
            for (n, color) in [rgb(250, 40, 40), rgb(255, 170, 220), rgb(60, 230, 240), rgb(255, 176, 70)].into_iter().enumerate() {
                let c = eater - vec2((96.0 + 62.0 * n as f32) * k, 0.0);
                p.circle_filled(c - vec2(0.0, 4.0) * k, 21.0 * k, color);
                p.rect_filled(Rect::from_min_max(c + vec2(-21.0, -4.0) * k, c + vec2(21.0, 17.0) * k), 0.0, color);
                for i in 0..3 {
                    p.circle_filled(c + vec2(-14.0 + 14.0 * i as f32, 17.0 + 1.5 * (time * 12.0 + i as f32).sin()) * k, 7.0 * k, color);
                }
                for dx in [-6.0, 10.0] {
                    p.add(Shape::ellipse_filled(c + vec2(dx, -6.0) * k, vec2(5.5, 7.5) * k, white(1.0)));
                    p.circle_filled(c + vec2(dx + 2.5, -5.0) * k, 3.2 * k, rgb(30, 50, 220));
                }
            }
        }
        // Tetris : les pièces qui tombent, et le tas en bas.
        8 => {
            ramp(p, r, &[(0.0, rgb(14, 12, 44)), (0.6, rgb(38, 28, 92)), (1.0, rgb(20, 14, 56))]);
            let side = 34.0 * k;
            let mut lines = Mesh::default();
            for n in 0..(r.width() / side) as i32 + 1 {
                let x = r.left() + n as f32 * side;
                quad(&mut lines, [pos2(x, r.top()), pos2(x + 1.0, r.top()), pos2(x + 1.0, r.bottom()), pos2(x, r.bottom())], white(0.04));
            }
            p.add(Shape::mesh(lines));
            const COLORS: [Color32; 7] = [rgb(60, 208, 232), rgb(248, 210, 60), rgb(176, 96, 226), rgb(96, 208, 96), rgb(236, 82, 82), rgb(80, 120, 236), rgb(246, 158, 64)];
            const PIECES: [[(i32, i32); 4]; 7] = [[(0, 0), (1, 0), (2, 0), (3, 0)], [(0, 0), (1, 0), (0, 1), (1, 1)], [(0, 0), (1, 0), (2, 0), (1, 1)], [(1, 0), (2, 0), (0, 1), (1, 1)], [(0, 0), (1, 0), (1, 1), (2, 1)], [(0, 0), (0, 1), (1, 1), (2, 1)], [(2, 0), (0, 1), (1, 1), (2, 1)]];
            let columns = (r.width() / side) as i32 + 1;
            let square = |x: i32, y: f32, kind: usize, fade: f32| {
                let spot = Rect::from_min_size(pos2(r.left() + x as f32 * side, y), vec2(side, side)).shrink(1.0 * k);
                block(p, spot, COLORS[kind].lerp_to_gamma(rgb(30, 22, 76), 1.0 - fade));
            };
            for n in 0..(if small { 7 } else { 15 }) {
                let speed = 0.012 + 0.018 * luck(n, 2.0);
                let whole = luck(n, 1.0) + time * speed;
                let turn = whole.floor() as usize;
                // Elles descendent case par case.
                let y = r.top() + (((whole.fract() * 1.3 - 0.2) * r.height()) / side).floor() * side;
                let x = (luck(n * 7 + turn, 3.0) * columns as f32) as i32 - 1;
                let kind = (n + turn) % 7;
                PIECES[kind].iter().for_each(|(dx, dy)| square(x + dx, y + *dy as f32 * side, kind, 0.55));
            }
            for x in 0..columns {
                let high = 1 + (2.6 * (0.5 + 0.5 * (x as f32 * 0.9).sin()) + 1.6 * luck(x as usize / 2, 5.0)) as i32;
                for n in 0..high {
                    square(x, r.bottom() - (n + 1) as f32 * side, (luck((x / 2 + 31 * n) as usize, 6.0) * 7.0) as usize % 7, 0.95);
                }
            }
        }
        // Minecraft : tout en cubes, l'herbe, la terre, la pierre, et un soleil carré.
        9 => {
            ramp(p, r, &[(0.0, rgb(112, 164, 250)), (0.7, rgb(184, 212, 255)), (1.0, rgb(184, 212, 255))]);
            let side = (32.0 * k).max(5.0);
            let snap = |v: f32| (v / side).round() * side;
            for (s, a) in [(150.0, 0.25), (112.0, 0.5), (76.0, 1.0)] {
                p.rect_filled(Rect::from_center_size(at(0.84, 0.2), vec2(s, s) * k), 0.0, rgb(255, 250, 214).gamma_multiply(a));
            }
            for n in 0..6 {
                let c = r.min + vec2(at(drift(n, 0.003), 0.0).x - r.left(), snap((0.06 + 0.3 * luck(n, 2.0)) * r.height()));
                p.rect_filled(Rect::from_min_size(c, vec2(5.0, 1.0) * side), 0.0, white(0.8));
                p.rect_filled(Rect::from_min_size(c + vec2(side, -side), vec2(2.0 + (n % 2) as f32, 1.0) * side), 0.0, white(0.8));
            }
            let mut mesh = Mesh::default();
            let mut cell = |x: f32, y: f32, color: Color32, n: usize| {
                let spot = Rect::from_min_size(pos2(x, y), vec2(side, side));
                quad(&mut mesh, [spot.left_top(), spot.right_top(), spot.right_bottom(), spot.left_bottom()], color);
                // Quatre taches par face, comme de gros pixels.
                for i in 0..(if small { 0 } else { 4 }) {
                    let c = spot.min + vec2((luck(n * 4 + i, 1.0) * 4.0).floor(), (luck(n * 4 + i, 2.0) * 4.0).floor()) * side / 4.0;
                    let s = side / 4.0;
                    quad(&mut mesh, [c, c + vec2(s, 0.0), c + vec2(s, s), c + vec2(0.0, s)], if i % 2 == 0 { white(0.13) } else { Color32::from_black_alpha(34) });
                }
            };
            for back in [true, false] {
                for n in 0..(r.width() / side) as usize + 1 {
                    let m = n as f32 + if back { 40.0 } else { 0.0 };
                    let high = if back { 0.72 } else { 0.84 } + 0.07 * (m * 0.17).sin() + 0.04 * (m * 0.41).sin();
                    let (x, top) = (r.left() + n as f32 * side, r.top() + snap(high * r.height()));
                    for row in 0..((r.bottom() - top) / side) as usize + 1 {
                        let id = n * 57 + row + back as usize * 9999;
                        let color = match (row, luck(id, 9.0)) {
                            (0, _) => rgb(104, 178, 66),
                            (1..3, _) => rgb(140, 98, 66),
                            (_, l) if l > 0.95 => rgb(110, 226, 232),
                            (_, l) if l > 0.9 => rgb(214, 172, 120),
                            _ => rgb(132, 132, 136),
                        };
                        cell(x, top + row as f32 * side, if back { color.lerp_to_gamma(rgb(184, 212, 255), 0.45) } else { color }, id);
                    }
                    // Un arbre de temps en temps.
                    if !back && n % 13 == 3 {
                        for row in 1..5 {
                            cell(x, top - row as f32 * side, rgb(110, 80, 48), n * 91 + row);
                        }
                        for (dx, row) in [(-2i32, 4usize), (-1, 4), (1, 4), (2, 4), (-2, 5), (-1, 5), (0, 5), (1, 5), (2, 5), (-1, 6), (0, 6), (1, 6), (0, 7)] {
                            cell(x + dx as f32 * side, top - row as f32 * side, rgb(58, 132, 48), (n * 191 + row * 7) + (dx + 2) as usize);
                        }
                    }
                }
            }
            p.add(Shape::mesh(mesh));
        }
        // Final Fantasy : les cristaux, dans un bleu profond.
        10 => {
            ramp(p, r, &[(0.0, rgb(6, 10, 46)), (0.55, rgb(26, 60, 150)), (1.0, rgb(120, 176, 232))]);
            sky(p, r, k, time, if small { 16 } else { 80 });
            let crystal = |c: Pos2, s: f32, hue: Color32, a: f32| {
                glow(p, c, s * 2.3, hue.gamma_multiply(0.38 * a));
                let mut mesh = Mesh::default();
                // Huit facettes, chacune à sa lumière.
                for (x0, x1, light) in [(-0.5, -0.18, 0.15), (-0.18, 0.2, 0.75), (0.2, 0.5, 0.35)] {
                    let q = |x: f32, y: f32| c + vec2(x, y) * s;
                    let shade = |l: f32| hue.lerp_to_gamma(Color32::WHITE, l).gamma_multiply(0.78 * a);
                    let n = mesh.vertices.len() as u32;
                    for (at, l) in [(q(0.0, -1.25), light + 0.2), (q(x0, -0.55), light), (q(x1, -0.55), light), (q(x0, 0.45), light * 0.5), (q(x1, 0.45), light * 0.5), (q(0.0, 1.25), 0.0)] {
                        mesh.colored_vertex(at, shade(f32::min(l, 1.0)));
                    }
                    for [i, j, m] in [[0, 1, 2], [1, 2, 3], [2, 3, 4], [3, 4, 5]] {
                        mesh.add_triangle(n + i, n + j, n + m);
                    }
                }
                p.add(Shape::mesh(mesh));
            };
            let float = |n: f32| 9.0 * k * (time * 0.6 + n).sin();
            crystal(at(0.86, 0.46) + vec2(0.0, float(0.0)), 170.0 * k, rgb(110, 196, 255), 0.95);
            for (n, (x, y, s, color)) in [(0.08, 0.62, 66.0, rgb(255, 120, 110)), (0.16, 0.8, 46.0, rgb(130, 236, 160)), (0.72, 0.82, 52.0, rgb(255, 214, 110)), (0.03, 0.3, 34.0, rgb(196, 150, 255))].into_iter().enumerate() {
                crystal(at(x, y) + vec2(0.0, float(1.0 + n as f32 * 1.6)), s * k, color, 0.8);
            }
            for n in 0..3 {
                hill(p, r, white(0.13), white(0.02), |x| 0.86 + 0.035 * n as f32 + 0.025 * (x * (4.0 + n as f32) + time * 0.12 + n as f32 * 2.0).sin());
            }
        }
        // Castlevania : la pleine lune, le château et ses chauves-souris.
        _ => {
            ramp(p, r, &[(0.0, rgb(20, 8, 30)), (0.6, rgb(86, 20, 44)), (1.0, rgb(150, 52, 40))]);
            sky(p, r.with_max_y(at(0.0, 0.5).y), k, time, if small { 8 } else { 40 });
            let c = at(0.77, 0.32);
            glow(p, c, 430.0 * k, rgb(255, 210, 150).gamma_multiply(0.5));
            p.circle_filled(c, 138.0 * k, rgb(250, 226, 180));
            for (x, y, s) in [(-0.35, -0.2, 0.22), (0.3, 0.25, 0.28), (0.1, -0.5, 0.13), (-0.2, 0.5, 0.16)] {
                p.circle_filled(c + vec2(x, y) * 138.0 * k, s * 138.0 * k, rgb(226, 192, 142).gamma_multiply(0.6));
            }
            let dark = rgb(22, 8, 22);
            for (n, (x, w, h)) in [(0.66, 34.0, 200.0), (0.71, 52.0, 300.0), (0.755, 30.0, 390.0), (0.79, 64.0, 270.0), (0.85, 34.0, 330.0), (0.89, 46.0, 210.0), (0.94, 30.0, 260.0), (0.62, 24.0, 130.0)].into_iter().enumerate() {
                let foot = at(x, 0.93);
                p.rect_filled(Rect::from_min_max(foot + vec2(-w / 2.0, -h) * k, foot + vec2(w / 2.0, 0.0) * k), 0.0, dark);
                shape(p, &[(0.0, -1.9), (0.66, 0.0), (-0.66, 0.0)], foot - vec2(0.0, h) * k, w * k, dark);
                for i in 0..3 {
                    if luck(n * 3 + i, 1.0) > 0.35 {
                        let c = foot + vec2((luck(n * 3 + i, 2.0) - 0.5) * w * 0.5, -h * (0.35 + 0.25 * i as f32)) * k;
                        p.rect_filled(Rect::from_center_size(c, vec2(6.0, 13.0) * k), 3.0 * k, rgb(255, 184, 84).gamma_multiply(0.7 + 0.3 * (time * 3.0 + n as f32 + i as f32 * 2.0).sin().abs()));
                    }
                }
            }
            hill(p, r, dark, rgb(8, 3, 10), |x| 0.93 - 0.05 * (x * 7.0).sin() - 0.02 * (x * 29.0).sin().abs());
            for n in 0..(if small { 5 } else { 13 }) {
                let c = at(1.15 - drift(n, 0.018) * 0.99, 0.12 + 0.55 * luck(n, 2.0)) + vec2(0.0, 18.0 * k * (time * 1.3 + n as f32).sin());
                let (s, flap) = ((10.0 + 13.0 * luck(n, 3.0)) * k, (time * 9.0 + n as f32 * 1.9).sin());
                for side in [-1.0, 1.0] {
                    shape(p, &[(0.0, -0.1), (side * 0.9, -0.55 - 0.5 * flap), (side * 0.85, 0.05 - 0.3 * flap), (side * 0.4, 0.22)], c, s, dark);
                    shape(p, &[(side * 0.9, -0.55 - 0.5 * flap), (side * 1.7, -0.2 + 0.4 * flap), (side * 0.85, 0.05 - 0.3 * flap)], c, s, dark);
                }
                p.circle_filled(c, s * 0.24, dark);
            }
            for n in 0..2 {
                hill(p, r, rgb(190, 120, 130).gamma_multiply(0.12), Color32::TRANSPARENT, |x| 0.84 + 0.05 * n as f32 + 0.025 * (x * (5.0 + n as f32 * 2.0) - time * 0.14 + n as f32).sin());
            }
        }
    }
}
