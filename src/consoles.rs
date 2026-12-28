//! Les thèmes de consoles de la boutique : le décor de chacune, dessiné ici. Aucun logo, aucune image et aucun son ne viennent
//! d'une console ; leurs noms restent à leurs propriétaires.
use crate::decors::{glow, hill, luck, ramp, repeat, rgb, sky};
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, lerp, pos2, vec2};

/// Le premier décor de console, à la suite de ceux de `decors::SCENES`, et combien.
pub const FIRST: u8 = 17;
pub const COUNT: u8 = 12;
pub const WII: u8 = FIRST;

fn tri(x: f32) -> f32 {
    (x.rem_euclid(2.0) - 1.0).abs()
}

pub fn quad(mesh: &mut Mesh, at: [Pos2; 4], color: Color32) {
    let n = mesh.vertices.len() as u32;
    at.into_iter().for_each(|p| mesh.colored_vertex(p, color));
    mesh.add_triangle(n, n + 1, n + 2);
    mesh.add_triangle(n, n + 2, n + 3);
}

/// Un cube vu de coin, en trois faces.
fn cube(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x * 0.87, y) * s;
    let mut mesh = Mesh::default();
    quad(&mut mesh, [at(0.0, -1.0), at(1.0, -0.5), at(0.0, 0.0), at(-1.0, -0.5)], color);
    quad(&mut mesh, [at(-1.0, -0.5), at(0.0, 0.0), at(0.0, 1.0), at(-1.0, 0.5)], color.gamma_multiply(0.66));
    quad(&mut mesh, [at(1.0, -0.5), at(0.0, 0.0), at(0.0, 1.0), at(1.0, 0.5)], color.gamma_multiply(0.42));
    p.add(Shape::mesh(mesh));
}

/// Comme `decors::veil` : un décor clair sous une interface sombre, ou l'inverse, se voile.
pub fn veil(which: u8, dark: bool) -> f32 {
    let bright = matches!(which - FIRST, 0..=2 | 6 | 7 | 10..);
    if bright == dark { 0.72 } else { 0.0 }
}

/// Un sol en damier qui fuit vers l'horizon et avance.
fn floor(p: &Painter, r: Rect, time: f32, colors: [Color32; 2]) {
    let mut mesh = Mesh::default();
    // `d` : la distance, de 1 (à nos pieds) à 9 (l'horizon).
    let y = |d: f32| r.top() + r.height() * (1.0 / d - 0.11).max(0.0) / 0.89;
    let x = |d: f32, n: f32| r.center().x + n * r.width() * 0.22 / d;
    let slide = (time * 0.35).rem_euclid(2.0);
    for line in 0..20i32 {
        let near = 1.0 + (line as f32 - slide) * 0.5;
        let (near, far) = (near.clamp(1.0, 9.0), (near + 0.5).clamp(1.0, 9.0));
        for n in -22..22 {
            let edge = 2.6 * far;
            if near < far && (n as f32).abs() < edge + 1.0 {
                let n2 = n as f32;
                quad(&mut mesh, [pos2(x(far, n2), y(far)), pos2(x(far, n2 + 1.0), y(far)), pos2(x(near, n2 + 1.0), y(near)), pos2(x(near, n2), y(near))], colors[(line + n).rem_euclid(2) as usize]);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// La crête du socle de la Wii : haute sur les bords, creusée au milieu, sous l'heure.
fn dip(x: f32) -> f32 {
    let t = (((x - 0.5).abs() - 0.27) / 0.1).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Le socle gris au liseré bleu qui porte l'heure, de `top` au bas de l'écran.
pub fn wii_base(ui: &Ui, top: f32, deep: f32) {
    let screen = ui.ctx().content_rect();
    socle(&ui.painter().with_clip_rect(screen), screen.with_min_y(top), deep / (screen.bottom() - top).max(1.0));
}

fn socle(p: &Painter, r: Rect, deep: f32) {
    hill(p, r, rgb(222, 227, 231), rgb(196, 203, 209), |x| deep * dip(x));
    let line: Vec<Pos2> = (0..=96).map(|i| i as f32 / 96.0).map(|x| pos2(r.left() + x * r.width(), r.top() + deep * dip(x) * r.height())).collect();
    let thick = (r.width() / 420.0).clamp(1.2, 4.0);
    p.line(line, Stroke::new(thick, rgb(60, 190, 236)));
}

pub fn scene(p: &Painter, r: Rect, time: f32, which: u8) {
    let k = (r.width() / 1200.0).clamp(0.16, 1.4);
    let small = k < 0.4;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * r.size();
    let white = |a: f32| Color32::WHITE.gamma_multiply(a);
    match which - FIRST {
        // Wii : blanc cassé, fines rayures.
        0 => {
            ramp(p, r, &[(0.0, rgb(248, 249, 250)), (1.0, rgb(228, 232, 236))]);
            let step = (7.0 * k).max(3.0);
            let mut lines = Mesh::default();
            for n in 0..(r.height() / step) as i32 {
                let y = r.top() + n as f32 * step;
                quad(&mut lines, [pos2(r.left(), y), pos2(r.right(), y), pos2(r.right(), y + step * 0.4), pos2(r.left(), y + step * 0.4)], rgb(58, 67, 76).gamma_multiply(0.05));
            }
            p.add(Shape::mesh(lines));
            if small {
                socle(p, r.with_min_y(at(0.0, 0.76).y), 0.3);
            }
        }
        // Wii U : un dégradé doux, des bulles de verre.
        1 => {
            ramp(p, r, &[(0.0, rgb(250, 252, 251)), (0.55, rgb(232, 239, 237)), (1.0, rgb(204, 218, 216))]);
            for n in 0..9 {
                let c = at(luck(n, 1.0), luck(n, 2.0)) + vec2((time * 0.07 + n as f32).sin(), (time * 0.05 + n as f32 * 2.0).cos()) * 26.0 * k;
                p.circle(c, (60.0 + 130.0 * luck(n, 3.0)) * k, white(0.3), Stroke::new(1.5 * k, white(0.7)));
            }
        }
        // 3DS : les petits carreaux clairs de l'écran du bas.
        2 => {
            ramp(p, r, &[(0.0, rgb(250, 250, 252)), (0.5, rgb(236, 238, 242)), (1.0, rgb(214, 218, 226))]);
            repeat(r, 46.0 * k, time * 1.5 * k, |c, odd| _ = p.rect_filled(Rect::from_center_size(c, vec2(34.0, 34.0) * k), 8.0 * k, if odd { white(0.75) } else { rgb(150, 160, 180).gamma_multiply(0.1) }));
        }
        // Switch : le gris uni du thème sombre et son trait au-dessus des touches.
        3 => {
            p.rect_filled(r, 0.0, rgb(45, 45, 45));
            p.line_segment([at(0.03, 0.865), at(0.97, 0.865)], Stroke::new(1.5, white(0.3)));
        }
        // GameCube : des cubes translucides dans l'indigo.
        4 => {
            ramp(p, r, &[(0.0, rgb(74, 62, 152)), (0.6, rgb(40, 32, 100)), (1.0, rgb(18, 14, 54))]);
            glow(p, at(0.5, 0.45), 520.0 * k, rgb(150, 130, 250).gamma_multiply(0.35));
            for n in 0..16 {
                let up = (luck(n, 2.0) - time * 0.006 * (0.5 + luck(n, 4.0))).rem_euclid(1.0) * 1.3 - 0.15;
                let c = at(luck(n, 1.0), up) + vec2(18.0 * k * (time * 0.2 + n as f32).sin(), 0.0);
                cube(p, c, (24.0 + 74.0 * luck(n, 3.0)) * k, rgb(176, 162, 255).gamma_multiply(0.12 + 0.16 * luck(n, 5.0)));
            }
        }
        // Nintendo 64 : des reliefs à grosses facettes, aux quatre couleurs de sa manette.
        5 => {
            ramp(p, r, &[(0.0, rgb(16, 34, 92)), (0.7, rgb(46, 92, 176)), (1.0, rgb(96, 150, 214))]);
            sky(p, r.with_max_y(at(0.0, 0.5).y), k, time, if small { 12 } else { 46 });
            for (n, (color, high)) in [(rgb(0, 118, 72), 0.56), (rgb(24, 88, 200), 0.68), (rgb(206, 44, 42), 0.79), (rgb(246, 188, 32), 0.9)].into_iter().enumerate() {
                let n = n as f32;
                hill(p, r, color, color.lerp_to_gamma(Color32::BLACK, 0.45), |x| high + 0.09 * tri(x * (5.0 + n) + n * 0.7 + time * 0.01 * (n + 1.0)) - 0.03 * tri(x * 13.0 + n));
            }
        }
        // Super Nintendo : un sol qui tourne vers l'horizon, sous un ciel pâle.
        6 => {
            ramp(p, r, &[(0.0, rgb(172, 190, 236)), (0.5, rgb(238, 232, 246)), (1.0, rgb(238, 232, 246))]);
            let line = at(0.0, 0.52).y;
            for n in 0..5 {
                let c = at((luck(n, 1.0) + time * 0.003).rem_euclid(1.0) * 1.2 - 0.1, 0.1 + 0.28 * luck(n, 2.0));
                for (dx, w) in [(0.0, 30.0), (30.0, 22.0), (-30.0, 20.0)] {
                    p.circle_filled(c + vec2(dx, 0.0) * k, w * k, white(0.95));
                }
                p.rect_filled(Rect::from_center_size(c + vec2(0.0, 14.0) * k, vec2(104.0, 18.0) * k), 9.0 * k, white(0.95));
            }
            floor(p, r.with_min_y(line), time, [rgb(150, 132, 206), rgb(196, 184, 228)]);
            glow(p, pos2(r.center().x, line), 620.0 * k, white(0.5));
        }
        // Game Boy : quatre verts, en gros points.
        7 => {
            p.rect_filled(r, 0.0, rgb(176, 200, 84));
            let dot = (16.0 * k).max(3.0);
            let columns = (r.width() / dot) as i32 + 1;
            let snap = |v: f32| (v / dot).round() * dot;
            for (color, high, wave, speed) in [(rgb(150, 178, 62), 0.6, 0.11, 0.3), (rgb(108, 142, 52), 0.76, 0.08, 0.6), (rgb(62, 100, 54), 0.9, 0.04, 1.2)] {
                let shift = (time * speed) as i32;
                let mut mesh = Mesh::default();
                for n in 0..columns {
                    let m = (n + shift) as f32;
                    let y = r.top() + snap((high + wave * (m * 0.11).sin() + wave * 0.4 * (m * 0.31).sin()) * r.height());
                    let x = r.left() + n as f32 * dot;
                    quad(&mut mesh, [pos2(x, y), pos2(x + dot, y), pos2(x + dot, r.bottom()), pos2(x, r.bottom())], color);
                }
                p.add(Shape::mesh(mesh));
            }
            for n in 0..5 {
                let x = snap(((luck(n, 1.0) + time * 0.004).rem_euclid(1.0) * 1.2 - 0.1) * r.width());
                let c = pos2(r.left() + x, r.top() + snap((0.1 + 0.3 * luck(n, 2.0)) * r.height()));
                for (y, from, to) in [(0.0, -2.0, 3.0), (1.0, -4.0, 5.0), (2.0, -5.0, 6.0)] {
                    p.rect_filled(Rect::from_min_max(c + vec2(from, y) * dot, c + vec2(to, y + 1.0) * dot), 0.0, rgb(206, 222, 128));
                }
            }
        }
        // PlayStation 2 : des tours de verre dans le noir, et des lueurs qui tournent.
        8 => {
            ramp(p, r, &[(0.0, rgb(2, 3, 14)), (0.6, rgb(8, 14, 56)), (1.0, rgb(24, 44, 120))]);
            let mut towers = Mesh::default();
            for n in 0..(if small { 24 } else { 64 }) {
                let deep = 0.4 + 0.6 * luck(n, 3.0);
                let (x, wide) = (r.left() + luck(n, 1.0) * r.width(), 26.0 * deep * k);
                let y = r.bottom() - r.height() * (0.06 + 0.42 * luck(n, 2.0) * deep);
                quad(&mut towers, [pos2(x, y), pos2(x + wide, y), pos2(x + wide, r.bottom()), pos2(x, r.bottom())], rgb(110, 150, 250).gamma_multiply(0.05 + 0.1 * deep));
            }
            p.add(Shape::mesh(towers));
            for n in 0..7 {
                for tail in 0..10 {
                    let t = time * 0.32 - tail as f32 * 0.05 + n as f32 * 0.9;
                    let c = at(0.5 + 0.36 * (t + n as f32 * 0.13).cos(), 0.42 + 0.24 * (t * 1.3 + n as f32).sin());
                    let fade = 1.0 - tail as f32 / 10.0;
                    glow(p, c, 34.0 * k * fade, [rgb(120, 190, 255), rgb(190, 160, 255), rgb(130, 255, 230)][n % 3].gamma_multiply(0.5 * fade));
                }
            }
        }
        // PlayStation 3 : la vague de soie.
        9 => {
            ramp(p, r, &[(0.0, rgb(12, 18, 36)), (0.45, rgb(36, 66, 116)), (1.0, rgb(10, 16, 34))]);
            let wave = |x: f32, n: f32| 0.5 + 0.07 * (x * 3.4 + time * 0.16 + n * 0.16).sin() + 0.035 * (x * 7.0 - time * 0.11 + n * 0.3).sin();
            for n in 0..3 {
                hill(p, r, rgb(150, 190, 240).gamma_multiply(0.16), Color32::TRANSPARENT, |x| wave(x, n as f32 * 3.0));
            }
            for n in 0..(if small { 5 } else { 14 }) {
                let line: Vec<Pos2> = (0..=40).map(|i| i as f32 / 40.0).map(|x| at(x, wave(x, n as f32 * 0.7) + 0.004 * n as f32)).collect();
                p.line(line, Stroke::new((1.4 * k).max(0.5), white(0.2 - 0.012 * n as f32)));
            }
            for n in 0..(if small { 10 } else { 50 }) {
                let x = (luck(n, 1.0) + time * 0.004).rem_euclid(1.0);
                let blink = 0.5 + 0.5 * (time * (0.6 + luck(n, 2.0)) + n as f32).sin();
                p.circle_filled(at(x, wave(x, luck(n, 3.0) * 9.0) + 0.1 * (luck(n, 4.0) - 0.5)), (0.8 + 1.4 * luck(n, 5.0)) * k.max(0.5), white(0.6 * blink));
            }
        }
        // Xbox 360 : le blanc, et de grands anneaux verts.
        10 => {
            ramp(p, r, &[(0.0, rgb(252, 253, 250)), (0.6, rgb(232, 238, 226)), (1.0, rgb(198, 208, 188))]);
            let c = at(0.86, 0.3);
            glow(p, c, 560.0 * k, rgb(150, 214, 50).gamma_multiply(0.75));
            for n in 0..8 {
                let size = (90.0 + 105.0 * (n as f32 + (time * 0.05).rem_euclid(1.0))) * k;
                p.circle_stroke(c, size, Stroke::new((13.0 - n as f32) * k, rgb(130, 194, 40).gamma_multiply((0.42 - 0.05 * n as f32).max(0.02))));
            }
        }
        // Dreamcast : un ciel presque blanc, des anneaux orange qui montent.
        _ => {
            ramp(p, r, &[(0.0, rgb(252, 252, 254)), (0.6, rgb(226, 236, 246)), (1.0, rgb(172, 204, 234))]);
            for (n, y) in [0.78, 0.85, 0.92].into_iter().enumerate() {
                let n = n as f32;
                hill(p, r, rgb(110, 172, 226).gamma_multiply(0.35), rgb(70, 140, 210).gamma_multiply(0.45), |x| y + 0.02 * (x * (6.0 + n) + time * 0.3 + n * 2.0).sin());
            }
            for n in 0..14 {
                let up = 1.1 - (luck(n, 2.0) + time * 0.012 * (0.5 + luck(n, 4.0))).rem_euclid(1.0) * 1.25;
                let (c, size) = (at(luck(n, 1.0) + 0.01 * (time * 0.5 + n as f32).sin(), up), (12.0 + 34.0 * luck(n, 3.0)) * k);
                let color = if n % 3 == 0 { rgb(80, 150, 220) } else { rgb(246, 140, 60) };
                p.circle_stroke(c, size, Stroke::new(size * 0.28, color.gamma_multiply(0.5)));
            }
        }
    }
}

/// Une case libre d'une page d'icônes : une place en verre.
pub fn slot(p: &Painter, r: Rect, round: f32, dark: bool) {
    let a = if dark { 0.05 } else { 0.42 };
    p.rect_filled(r, round, Color32::WHITE.gamma_multiply(a));
    p.rect_stroke(r, round, Stroke::new(1.5, Color32::WHITE.gamma_multiply(lerp(0.12..=0.9, if dark { 0.0 } else { 1.0 }))), StrokeKind::Inside);
}
