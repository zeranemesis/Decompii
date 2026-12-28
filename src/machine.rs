//! La machine à capsules, dessinée : son globe de verre, ses capsules, son bouton et sa trappe. Le jeu lui-même est dans `gacha.rs`.
use crate::{
    decors::{glow, luck},
    pass::star,
    ui::{self, text},
};
use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, emath::Rot2, pos2, vec2};
use std::f32::consts::{PI, TAU};

const GOLD: Color32 = Color32::from_rgb(240, 184, 72);

/// Ce que fait la machine, de 0 à 1, sauf `turn`, en radians.
#[derive(Clone, Copy, Default)]
pub struct Act {
    pub turn: f32,
    pub stir: f32,
    pub flap: f32,
    pub lit: f32,
}

/// La couleur, éclairée (`light` au-dessus de zéro) ou dans l'ombre.
fn shade(color: Color32, light: f32) -> Color32 {
    let goal = if light > 0.0 { Color32::WHITE } else { Color32::BLACK };
    let [r, g, b, _] = color.lerp_to_gamma(goal, light.abs().min(1.0)).to_array();
    let a = color.a() as f32 / 255.0;
    Color32::from_rgba_unmultiplied((r as f32 / a.max(0.01)).min(255.0) as u8, (g as f32 / a.max(0.01)).min(255.0) as u8, (b as f32 / a.max(0.01)).min(255.0) as u8, color.a())
}

/// Un secteur de boule, de l'angle `from` sur `wide` : la lumière vient d'en haut à gauche, comme partout dans la machine.
fn ball(p: &Painter, c: Pos2, s: f32, (from, wide): (f32, f32), color: Color32, fade: f32) {
    let n = if s < 16.0 { 12u32 } else { 40 };
    let mut mesh = Mesh::default();
    let lit = |u: eframe::egui::Vec2| shade(color, u.dot(vec2(-0.5, -0.8)) * 0.52 - u.length().powi(4) * 0.16).gamma_multiply(fade);
    mesh.colored_vertex(c, lit(vec2(0.0, 0.0)));
    let mut rim = vec![];
    for i in 0..=n {
        let a = from + wide * i as f32 / n as f32;
        let u = vec2(a.cos(), a.sin());
        mesh.colored_vertex(c + u * s * 0.62, lit(u * 0.62));
        mesh.colored_vertex(c + u * s, lit(u));
        rim.push(c + u * s);
        if i > 0 {
            let (b, q) = (2 * i + 1, 2 * i - 1);
            mesh.add_triangle(0, b, q);
            mesh.add_triangle(q, b, q + 1);
            mesh.add_triangle(b, q + 1, b + 1);
        }
    }
    p.add(Shape::mesh(mesh));
    p.line(rim, Stroke::new((s * 0.03).max(1.0), shade(color, -0.3).gamma_multiply(fade * 0.8)));
}

/// Une capsule ; `open`, de 0 à 1, écarte ses deux moitiés.
pub fn capsule(p: &Painter, c: Pos2, s: f32, turn: f32, color: Color32, open: f32) {
    let fade = 1.0 - open;
    let away = Rot2::from_angle(turn) * vec2(0.0, s * 1.9 * open);
    ball(p, c + away, s, (turn + open * 0.7, PI), color, fade);
    ball(p, c - away, s, (turn + PI - open * 0.7, PI), Color32::from_rgba_unmultiplied(214, 234, 250, 190), fade);
    if open == 0.0 {
        let along = Rot2::from_angle(turn) * vec2(s, 0.0);
        let below = vec2(0.0, s * 0.055);
        p.line_segment([c - along + below, c + along + below], Stroke::new(s * 0.1, shade(color, -0.35)));
        p.line_segment([c - along - below * 0.5, c + along - below * 0.5], Stroke::new(s * 0.1, shade(color, 0.35)));
        p.add(Shape::ellipse_filled(c + vec2(-0.36, -0.46) * s, vec2(0.24, 0.15) * s, Color32::from_white_alpha(200)));
        p.circle_filled(c + vec2(0.42, 0.5) * s, s * 0.07, Color32::from_white_alpha(90));
    }
}

/// Une pièce rondelette de face (`turned` à 1) ou par la tranche.
pub fn coin(p: &Painter, c: Pos2, s: f32, turned: f32) {
    let wide = turned.abs().max(0.12);
    p.add(Shape::ellipse_filled(c + vec2(s * 0.09, 0.0), vec2(wide, 1.0) * s, shade(GOLD, -0.4)));
    p.add(Shape::ellipse_filled(c, vec2(wide, 1.0) * s, GOLD));
    p.add(Shape::ellipse_stroke(c, vec2(wide, 1.0) * s * 0.78, Stroke::new(s * 0.09, shade(GOLD, 0.45))));
    if wide > 0.5 {
        star(p, c, s * 0.42 * wide, 0.0, shade(GOLD, 0.6));
    }
}

/// Une pièce ronde et haute vue de face, plus claire à gauche : le corps, un anneau, un pied. `shine` : son éclat de métal.
fn drum(p: &Painter, c: Pos2, (top, bottom): (f32, f32), tall: f32, color: Color32, shine: f32) {
    const N: u32 = 24;
    let mut mesh = Mesh::default();
    for i in 0..=N {
        let u = i as f32 / N as f32 * 2.0 - 1.0;
        let v = (u.asin() + 0.6).cos();
        let lit = shade(color, (v - 0.72) * 0.75 + shine * v.max(0.0).powi(40));
        mesh.colored_vertex(c + vec2(u * top, 0.0), shade(lit, 0.06));
        mesh.colored_vertex(c + vec2(u * bottom, tall), shade(lit, -0.2));
        if i > 0 {
            mesh.add_triangle(2 * i, 2 * i + 1, 2 * i - 2);
            mesh.add_triangle(2 * i + 1, 2 * i - 2, 2 * i - 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Une guirlande d'ampoules : la lumière y court, plus vite quand la machine travaille.
fn bulbs(p: &Painter, from: Pos2, to: Pos2, s: f32, time: f32, lit: f32) {
    let step = (time * (1.6 + 7.0 * lit)) as usize;
    for i in 0..9 {
        let at = from.lerp(to, i as f32 / 8.0);
        let on = (i + 2 * step).is_multiple_of(3);
        if on {
            glow(p, at, s * 3.4, Color32::from_rgb(255, 224, 140).gamma_multiply(0.55));
        }
        p.circle(at, s, if on { Color32::from_rgb(255, 246, 206) } else { Color32::from_rgb(150, 112, 60) }, Stroke::new(s * 0.25, shade(GOLD, -0.45)));
        p.circle_filled(at - vec2(0.3, 0.3) * s, s * 0.3, Color32::from_white_alpha(if on { 255 } else { 90 }));
    }
}

/// Où sont la trappe et la fente à pièces d'une machine dessinée dans `r`.
pub fn places(r: Rect) -> (Pos2, Pos2) {
    let at = |x: f32, y: f32| pos2(r.center().x + x * r.height(), r.top() + y * r.height());
    (at(0.0, 0.872), at(0.135, 0.665))
}

pub fn machine(p: &Painter, r: Rect, time: f32, act: Act, price: u32, [main, second]: [Color32; 2]) {
    let k = r.height();
    let at = |x: f32, y: f32| pos2(r.center().x + x * k, r.top() + y * k);
    let body = shade(main, -0.08);
    p.add(Shape::ellipse_filled(at(0.0, 0.988), vec2(0.36, 0.022) * k, Color32::from_black_alpha(80)));

    // Le globe : le fond, les capsules du fond puis celles de devant, et le verre par-dessus.
    let (c, round) = (at(0.0, 0.35), 0.262 * k);
    glow(p, c, round * 1.35, main.gamma_multiply(0.35 + 0.3 * act.lit));
    ball(p, c, round, (0.0, TAU), Color32::from_rgba_unmultiplied(150, 190, 224, 90), 1.0);
    let size = 0.05 * k;
    let tints = [main, second, Color32::from_rgb(246, 96, 108), Color32::from_rgb(250, 196, 70), Color32::from_rgb(84, 204, 138), Color32::from_rgb(120, 150, 250)];
    let mut n = 0;
    for back in [true, false] {
        for row in 0..if back { 6 } else { 5 } {
            let y = round - size * 1.12 - row as f32 * size * 1.62 - if back { size * 0.8 } else { 0.0 };
            let wide = (round * round - y * y).max(0.0).sqrt() - size * 1.12;
            let count = (wide * 2.0 / (size * 1.96)) as i32 + 1;
            for i in 0..count.max(0) {
                let rest = vec2((i as f32 - (count - 1) as f32 / 2.0) * size * 1.98, y + (luck(n, 6.0) - 0.5) * size * 0.35);
                // Brassées, elles tournent en rond dans le globe, chacune à son pas.
                let (a, far) = (luck(n, 2.0) * TAU + time * (5.0 + 4.0 * luck(n, 3.0)), (0.25 + 0.7 * luck(n, 4.0)) * (round - size * 1.15));
                let spot = c + rest + (vec2(a.cos(), a.sin()) * far - rest) * act.stir;
                let tint = tints[(luck(n, 9.0) * 6.0) as usize % 6];
                capsule(p, spot, size, luck(n, 1.0) * TAU + act.stir * time * 9.0 * (luck(n, 5.0) - 0.5), if back { shade(tint, -0.38) } else { tint }, 0.0);
                n += 1;
            }
        }
    }
    let arc = |from: f32, to: f32, far: f32| (0..=20).map(move |i| from + (to - from) * i as f32 / 20.0).map(|a| c + vec2(a.cos(), a.sin()) * round * far).collect::<Vec<_>>();
    let mut rim = Mesh::default();
    for (i, (out, into)) in arc(0.0, TAU, 1.0).into_iter().zip(arc(0.0, TAU, 0.8)).enumerate() {
        rim.colored_vertex(out, Color32::from_rgba_unmultiplied(24, 44, 92, 120));
        rim.colored_vertex(into, Color32::TRANSPARENT);
        if let Some(j) = (i as u32).checked_sub(1) {
            rim.add_triangle(2 * j, 2 * j + 1, 2 * j + 2);
            rim.add_triangle(2 * j + 1, 2 * j + 2, 2 * j + 3);
        }
    }
    p.add(Shape::mesh(rim));
    // Le reflet d'une fenêtre, en croissant, et un rappel de l'autre côté.
    let mut shine = Mesh::default();
    for (i, (a, b)) in arc(PI * 1.03, PI * 1.62, 0.93).into_iter().zip(arc(PI * 1.03, PI * 1.62, 0.74)).enumerate() {
        let force = (i as f32 / 20.0 * PI).sin();
        shine.colored_vertex(a, Color32::from_white_alpha((190.0 * force) as u8));
        shine.colored_vertex(b, Color32::from_white_alpha((40.0 * force) as u8));
        if let Some(j) = (i as u32).checked_sub(1) {
            shine.add_triangle(2 * j, 2 * j + 1, 2 * j + 2);
            shine.add_triangle(2 * j + 1, 2 * j + 2, 2 * j + 3);
        }
    }
    p.add(Shape::mesh(shine));
    p.line(arc(0.25, 0.95, 0.9), Stroke::new(k * 0.012, Color32::from_white_alpha(70)));
    p.circle_stroke(c, round, Stroke::new(k * 0.009, Color32::from_white_alpha(170)));

    // Le chapeau.
    ball(p, at(0.0, 0.122), 0.105 * k, (PI, PI), body, 1.0);
    drum(p, at(0.0, 0.112), (0.112 * k, 0.118 * k), 0.022 * k, GOLD, 0.7);
    ball(p, at(0.0, 0.012), 0.018 * k, (0.0, TAU), GOLD, 1.0);
    star(p, at(0.0, 0.074), 0.026 * k, 0.0, shade(GOLD, 0.35));

    // Le corps, entre deux anneaux dorés.
    drum(p, at(-0.17, 0.955), (0.045 * k, 0.038 * k), 0.034 * k, shade(body, -0.6), 0.0);
    drum(p, at(0.17, 0.955), (0.045 * k, 0.038 * k), 0.034 * k, shade(body, -0.6), 0.0);
    drum(p, at(0.0, 0.6), (0.226 * k, 0.246 * k), 0.34 * k, body, 0.16);
    for (x, y, s) in [(-0.2, 0.84, 0.022), (0.205, 0.87, 0.018), (-0.205, 0.905, 0.012), (0.2, 0.79, 0.011)] {
        star(p, at(x, y), s * k, 0.2, Color32::from_white_alpha(120));
    }
    drum(p, at(0.0, 0.572), (0.238 * k, 0.25 * k), 0.036 * k, GOLD, 0.7);
    drum(p, at(0.0, 0.93), (0.256 * k, 0.266 * k), 0.034 * k, GOLD, 0.7);
    bulbs(p, at(-0.205, 0.59), at(0.205, 0.59), 0.0088 * k, time, act.lit);
    bulbs(p, at(0.22, 0.947), at(-0.22, 0.947), 0.0088 * k, time, act.lit);

    // La façade : le prix, le bouton, la fente.
    let plate = Rect::from_min_max(at(-0.175, 0.626), at(0.175, 0.8));
    ui::gradient(p, plate, 0.022 * k, [shade(body, -0.52), shade(body, -0.32)]);
    p.rect_stroke(plate, 0.022 * k, Stroke::new(0.005 * k, shade(body, 0.3)), StrokeKind::Outside);
    let label = Rect::from_center_size(at(-0.131, 0.668), vec2(0.066, 0.05) * k);
    p.rect_filled(label, 0.012 * k, Color32::from_rgb(255, 244, 214));
    text(p, label.center(), Align2::CENTER_CENTER, &price.to_string(), 0.032 * k, true, ui::INK, label.width());
    star(p, at(-0.131, 0.725), 0.017 * k, 0.0, GOLD);
    let (hatch, slot) = places(r);
    let mouth = Rect::from_center_size(slot, vec2(0.036, 0.062) * k);
    ui::gradient(p, mouth, 0.01 * k, [shade(GOLD, 0.35), shade(GOLD, -0.25)]);
    p.rect_filled(Rect::from_center_size(slot, vec2(0.008, 0.042) * k), 0.003 * k, Color32::from_rgb(24, 18, 28));
    p.circle_filled(at(0.135, 0.73), 0.012 * k, if act.lit > 0.0 { Color32::from_rgb(120, 250, 150) } else { Color32::from_rgb(240, 90, 90) });

    let knob = at(0.0, 0.712);
    p.circle_filled(knob + vec2(0.0, 0.008 * k), 0.08 * k, Color32::from_black_alpha(90));
    ball(p, knob, 0.079 * k, (0.0, TAU), GOLD, 1.0);
    for i in 0..16 {
        let a = act.turn + i as f32 / 16.0 * TAU;
        p.circle_filled(knob + vec2(a.cos(), a.sin()) * 0.069 * k, 0.0045 * k, shade(GOLD, -0.45));
    }
    ball(p, knob, 0.058 * k, (0.0, TAU), Color32::from_rgb(236, 238, 246), 1.0);
    let arm = Rot2::from_angle(act.turn) * vec2(0.05 * k, 0.0);
    for (width, color, lift) in [(0.04, shade(second, -0.45), 0.006), (0.034, second, 0.0), (0.01, shade(second, 0.5), -0.008)] {
        let up = vec2(0.0, lift * k);
        p.line_segment([knob - arm + up, knob + arm + up], Stroke::new(width * k, color));
        [-arm, arm].iter().for_each(|a| _ = p.circle_filled(knob + *a + up, width * k / 2.0, color));
    }
    ball(p, knob, 0.013 * k, (0.0, TAU), GOLD, 1.0);

    // La trappe : un trou noir, et sa porte de plastique qui se relève.
    let hole = Rect::from_center_size(hatch, vec2(0.2, 0.108) * k);
    p.rect_filled(hole.expand(0.011 * k), 0.03 * k, shade(GOLD, -0.1));
    p.rect_stroke(hole.expand(0.011 * k), 0.03 * k, Stroke::new(0.004 * k, shade(GOLD, 0.5)), StrokeKind::Inside);
    ui::gradient(p, hole, 0.022 * k, [Color32::from_rgb(10, 8, 16), Color32::from_rgb(46, 38, 58)]);
    let door = hole.with_max_y(hole.top() + hole.height() * (1.0 - 0.8 * act.flap));
    ui::gradient(p, door, 0.022 * k, [Color32::from_white_alpha(120), Color32::from_white_alpha(46)]);
    p.line_segment([door.left_bottom() + vec2(0.02 * k, -0.012 * k), door.right_bottom() - vec2(0.02 * k, 0.012 * k)], Stroke::new(0.006 * k, Color32::from_white_alpha(150)));
}
