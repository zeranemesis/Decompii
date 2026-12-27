//! Au lancement d'un jeu : son boîtier s'ouvre, le disque en sort et descend dans la fente ; une carte 3DS s'y enclenche.
use crate::{
    App,
    banner::Banner,
    engines::Engine,
    library::Game,
    sounds::Cue,
    ui::{self, text},
};
use eframe::egui::{
    Align2, Color32, Id, LayerId, Mesh, Order, Painter, Pos2, Rangef, Rect, Shadow, Shape, Stroke, StrokeKind, TextureId, Vec2, emath::Rot2,
    epaint::Vertex,
    pos2, vec2,
};
use std::{f32::consts::TAU, time::{Duration, Instant}};

const END: f32 = 2.4;
/// Un jeu qui s'ouvre aussitôt recouvrirait tout : il attend que la carte soit enclenchée.
const GO: f32 = 2.05;

/// Début et fin de chaque temps fort, en secondes. Les sons suivent les mêmes.
pub const OPEN: (f32, f32) = (0.3, 1.0);
pub const LIFT: (f32, f32) = (0.95, 1.2);
pub const FALL: (f32, f32) = (1.2, 1.75);
/// La dernière poussée, qui enclenche la carte.
pub const CLICK: (f32, f32) = (1.82, 1.9);

/// Avancement d'une étape, de 0 à 1, en douceur.
fn step(t: f32, from: f32, to: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Place un point d'un panneau (0 à 1 dans chaque sens) à l'écran.
type Panel<'a> = &'a dyn Fn(f32, f32) -> Pos2;

/// Un rectangle aux coins arrondis posé sur un panneau, donc déformé avec lui.
fn patch(p: &Painter, at: Panel, (u0, v0): (f32, f32), (u1, v1): (f32, f32), round: f32, color: Color32) {
    let r = round * (u1 - u0).min(v1 - v0);
    let corners = [(u1 - r, v1 - r, 0.0), (u0 + r, v1 - r, 0.25), (u0 + r, v0 + r, 0.5), (u1 - r, v0 + r, 0.75)];
    let points = corners.iter().flat_map(|&(u, v, turn)| (0..=4).map(move |i| (u, v, (turn + i as f32 / 16.0) * TAU)));
    let points = points.map(|(u, v, a)| at(u + r * a.cos(), v + r * a.sin())).collect();
    p.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Une image posée sur un panneau, entre ces bords ; `flip` quand on regarde le panneau par derrière.
fn print(p: &Painter, at: Panel, (u0, v0): (f32, f32), (u1, v1): (f32, f32), tex: TextureId, flip: bool, tint: Color32) {
    let mut mesh = Mesh::with_texture(tex);
    for i in 0..=16u32 {
        let k = i as f32 / 16.0;
        for (v, y) in [(v0, 0.0), (v1, 1.0)] {
            mesh.vertices.push(Vertex { pos: at(u0 + (u1 - u0) * k, v), uv: pos2(if flip { 1.0 - k } else { k }, y), color: tint });
        }
        if i > 0 {
            let b = 2 * i;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b, b - 1, b + 1);
        }
    }
    p.add(mesh);
}

/// Les trous carrés qui allègent un boîtier 3DS.
fn holes(p: &Painter, at: Panel, rows: &[f32], color: Color32) {
    for (u, v) in rows.iter().flat_map(|&v| [0.17, 0.385, 0.60].map(|u| (u, v))) {
        patch(p, at, (u - 0.057, v - 0.063), (u + 0.057, v + 0.063), 0.2, color);
    }
}

/// Le volet du boîtier, qui tourne autour de son bord gauche. `turn` : 0 fermé, 1 rabattu à plat.
fn lid(p: &Painter, shut: Rect, turn: f32, face: Option<TextureId>, color: Color32, card: bool) {
    let (sin, cos) = (turn * TAU / 2.0).sin_cos();
    let at = |u: f32, v: f32| {
        // Ce qui s'approche de l'œil grandit.
        let near = 1.0 / (1.0 - 0.28 * u * sin);
        pos2(shut.left() + shut.width() * u * cos * near, shut.center().y + (v - 0.5) * shut.height() * near)
    };
    let lit = |c: Color32| c.lerp_to_gamma(Color32::BLACK, sin * 0.45);
    let gray = |n: u8| lit(Color32::from_gray(n));
    if cos >= 0.0 {
        match face {
            Some(tex) => print(p, &at, (0.0, 0.0), (1.0, 1.0), tex, false, lit(Color32::WHITE)),
            None => patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.03, lit(color)),
        }
        return;
    }
    // Passé la verticale, on en voit l'intérieur. Dessiné d'après des photos de boîtiers ouverts.
    if card {
        patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.04, gray(190));
        patch(p, &at, (0.02, 0.015), (0.98, 0.985), 0.03, gray(224));
        holes(p, &at, &[0.15, 0.38, 0.61, 0.84], gray(150));
        for v in [0.21, 0.78] {
            patch(p, &at, (0.75, v - 0.06), (0.92, v + 0.06), 0.2, gray(150));
            patch(p, &at, (0.78, v - 0.035), (0.90, v + 0.035), 0.3, gray(238));
        }
    } else {
        patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.04, gray(52));
        patch(p, &at, (0.02, 0.012), (0.985, 0.988), 0.03, gray(30));
        // La notice, sous ses deux attaches ; sa couverture reprenait le visuel de la boîte.
        if let Some(tex) = face {
            patch(p, &at, (0.055, 0.095), (0.885, 0.918), 0.01, gray(10));
            print(p, &at, (0.06, 0.09), (0.88, 0.91), tex, true, gray(226));
        }
        for v in [0.13, 0.87] {
            patch(p, &at, (0.89, v - 0.03), (0.975, v + 0.03), 0.3, gray(8));
            patch(p, &at, (0.80, v - 0.02), (0.96, v + 0.02), 0.5, gray(64));
        }
    }
}

/// Le fond du boîtier. Rend le centre du logement du disque ou de la carte.
fn tray(p: &Painter, shut: Rect, seat: f32, card: bool, sega: bool) -> Pos2 {
    let at = |u: f32, v: f32| shut.lerp_inside(vec2(u, v));
    let gray = Color32::from_gray;
    if sega {
        // Noir, et vide autour d'un cadre qui serre la cartouche.
        patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.04, gray(50));
        patch(p, &at, (0.02, 0.015), (0.98, 0.985), 0.03, gray(31));
        let nest = Rect::from_center_size(at(0.5, 0.5), vec2(2.06, 1.36) * seat);
        p.rect(nest, 6.0, gray(20), Stroke::new(2.0, gray(62)), StrokeKind::Inside);
        for (u, v) in [(0.2, 0.09), (0.8, 0.09), (0.2, 0.91), (0.8, 0.91)] {
            patch(p, &at, (u - 0.07, v - 0.012), (u + 0.07, v + 0.012), 0.5, gray(56));
        }
        return nest.center();
    }
    if card {
        patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.04, gray(186));
        patch(p, &at, (0.02, 0.015), (0.98, 0.985), 0.03, gray(218));
        holes(p, &at, &[0.15, 0.38], gray(146));
        let c = at(0.52, 0.68);
        let nest = Rect::from_center_size(c, vec2(1.72, 1.84) * seat);
        p.rect_filled(nest, 5.0, gray(172));
        p.rect_filled(nest.shrink(4.0), 4.0, gray(196));
        for side in [nest.left_center(), nest.right_center()] {
            p.rect_filled(Rect::from_center_size(side, vec2(7.0, seat * 0.5)), 3.0, gray(236));
        }
        return c;
    }
    patch(p, &at, (0.0, 0.0), (1.0, 1.0), 0.04, gray(48));
    patch(p, &at, (0.015, 0.012), (0.87, 0.988), 0.03, gray(33));
    patch(p, &at, (0.885, 0.012), (0.985, 0.988), 0.05, gray(27));
    for v in [0.07, 0.29, 0.71, 0.93] {
        patch(p, &at, (0.90, v - 0.028), (0.97, v + 0.028), 0.15, gray(7));
    }
    // Le logement de la carte mémoire.
    patch(p, &at, (0.30, 0.105), (0.58, 0.25), 0.08, gray(66));
    patch(p, &at, (0.325, 0.122), (0.555, 0.26), 0.06, gray(25));
    for u in [0.30, 0.545] {
        patch(p, &at, (u, 0.19), (u + 0.035, 0.235), 0.1, gray(7));
    }
    patch(p, &at, (0.33, 0.285), (0.55, 0.295), 0.5, gray(58));
    // Quatre arcs tiennent le bord du disque, un moyeu fendu son centre.
    let c = at(0.44, 0.625);
    let arc = |turn: f32, r: f32| (-6..=6).map(|i| c + r * seat * Vec2::angled((turn + i as f32 * 0.0125) * TAU)).collect::<Vec<_>>();
    for turn in [0.0, 0.25, 0.5, 0.75] {
        p.line(arc(turn, 1.15), Stroke::new(seat * 0.2, gray(14)));
        p.line(arc(turn, 1.16), Stroke::new(seat * 0.15, gray(50)));
        p.line(arc(turn, 1.10), Stroke::new(1.2, gray(88)));
    }
    p.circle(c, seat * 0.29, gray(44), Stroke::new(1.2, gray(74)));
    for i in 0..8 {
        let way = Vec2::angled((i as f32 + 0.5) / 8.0 * TAU) * seat;
        p.line_segment([c + way * 0.11, c + way * 0.26], Stroke::new(seat * 0.035, gray(8)));
    }
    p.circle(c, seat * 0.08, gray(30), Stroke::new(1.2, gray(92)));
    c
}

/// Le disque d'origine, qui tourne sur lui-même ; argenté et sans dessin si sa photo n'existe pas.
fn disc(p: &Painter, c: Pos2, r: f32, spin: f32, scan: Option<TextureId>) {
    p.add(Shadow { offset: [0, 6], blur: 14, spread: 0, color: Color32::from_black_alpha(120) }.as_shape(Rect::from_center_size(c, Vec2::splat(2.0 * r)), r));
    if let Some(tex) = scan {
        let mut mesh = Mesh::with_texture(tex);
        mesh.add_rect_with_uv(Rect::from_center_size(c, Vec2::splat(2.0 * r)), ui::FULL, Color32::WHITE);
        mesh.rotate(Rot2::from_angle(spin), c);
        p.add(mesh);
    } else {
        // Un anneau : le trou laisse voir le boîtier.
        p.circle_stroke(c, r * 0.67, Stroke::new(r * 0.66, Color32::from_gray(204)));
    }
    // Reflets fixes : c'est la lumière qui reste en place, pas le disque.
    for (from, alpha) in [(0.55f32, 44), (0.55 + TAU / 2.0, 28)] {
        let arc = |k: f32| (0..=6).map(move |i| c + r * k * Vec2::angled(from + i as f32 * 0.07));
        let mut mesh = Mesh::default();
        arc(0.34).zip(arc(0.98)).for_each(|(a, b)| [a, b].iter().for_each(|q| mesh.colored_vertex(*q, Color32::from_white_alpha(alpha))));
        (0..6).for_each(|i| (mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2), mesh.add_triangle(2 * i + 2, 2 * i + 1, 2 * i + 3)).0);
        p.add(mesh);
    }
}

/// Une forme pleine, plus claire en haut, bordée par deux courbes : `edges` donne haut et bas pour une abscisse de 0 à 1.
fn shell(p: &Painter, x: Rangef, edges: impl Fn(f32) -> (f32, f32), [top, low]: [Color32; 2]) {
    const N: u32 = 96;
    let mut mesh = Mesh::default();
    for i in 0..=N {
        // Plus serré près des bords, où les coins tournent.
        let u = 0.5 - 0.5 * (i as f32 / N as f32 * TAU / 2.0).cos();
        let ((y0, y1), x) = (edges(u), x.min + u * x.span());
        [(y0 - 1.0, Color32::TRANSPARENT), (y0, top), (y1, low), (y1 + 1.0, Color32::TRANSPARENT)].iter().for_each(|&(y, c)| mesh.colored_vertex(pos2(x, y), c));
        if i > 0 {
            (4 * i - 4..4 * i - 1).for_each(|k| (mesh.add_triangle(k, k + 1, k + 4), mesh.add_triangle(k + 1, k + 5, k + 4)).0);
        }
    }
    p.add(mesh);
}

/// De combien un coin de rayon `round` creuse le bord d'une forme large de `wide`, à cette abscisse.
fn corner(u: f32, wide: f32, round: f32) -> f32 {
    let inside = (round - u.min(1.0 - u) * wide).max(0.0);
    round - (round * round - inside * inside).max(0.0).sqrt()
}

/// La cartouche Nintendo 64 : le dos bombé, deux rainures, et l'étiquette entière, telle qu'elle était collée.
fn n64_cartridge(p: &Painter, c: Pos2, wide: f32, face: Option<(TextureId, Vec2)>, color: Color32) {
    let gray = Color32::from_gray;
    let body = Rect::from_center_size(c, vec2(wide, wide * 0.65));
    let outline = |r: Rect, grow: f32| move |u: f32| {
        let (arch, k) = ((2.0 * u - 1.0).powi(2) * wide * 0.035, wide * 0.075);
        (r.top() - grow + arch + corner(u, r.width(), k), r.bottom() + grow - corner(u, r.width(), wide * 0.015))
    };
    let shade = body.translate(vec2(0.0, wide * 0.02)).expand2(vec2(2.0, 0.0));
    shell(p, shade.x_range(), outline(shade, 2.0), [Color32::from_black_alpha(110); 2]);
    shell(p, body.x_range(), outline(body, 0.0), [gray(150), gray(112)]);
    for (x, light) in [(0.055, 88), (0.945, 88), (0.061, 172), (0.951, 172)] {
        p.vline(body.left() + wide * x, Rangef::new(body.top() + wide * 0.12, body.bottom() - wide * 0.02), Stroke::new(1.5, gray(light)));
    }
    // Le creux de l'étiquette, puis elle.
    let label = Rect::from_center_size(c + vec2(0.0, wide * 0.005), vec2(wide * 0.75, wide * 0.535));
    p.rect_filled(label.expand(wide * 0.012), wide * 0.03, gray(96));
    match face {
        Some((tex, size)) => {
            let fill = label.size() / size;
            ui::picture(p, label, wide * 0.022, tex, Rect::from_center_size(pos2(0.5, 0.5), fill / fill.max_elem()), Color32::WHITE);
        }
        None => drop(p.rect_filled(label, wide * 0.022, color)),
    }
}

/// La console vue de face, sa trappe en haut de `at`. `power` : l'interrupteur monte et le voyant s'allume.
fn n64_console(p: &Painter, at: Pos2, wide: f32, power: f32, logo: Option<TextureId>) {
    let gray = Color32::from_gray;
    let body = Rect::from_min_size(at - vec2(wide / 2.0, 0.0), vec2(wide, wide * 0.29));
    let on = |u: f32, v: f32| body.lerp_inside(vec2(u, v));
    let mark = |u: f32, v: f32, w: f32, h: f32, round: f32, c: Color32| {
        p.rect_filled(Rect::from_center_size(on(u, v), vec2(w, h) * wide), round * wide, c);
    };
    // Interrupteur à gauche, remise à zéro à droite : ils dépassent derrière la façade.
    for (u, up) in [(0.225, power), (0.775, 0.0)] {
        mark(u, 0.085 - 0.07 * up, 0.075, 0.05, 0.008, gray(92));
        mark(u, 0.05 - 0.07 * up, 0.075, 0.012, 0.004, gray(128));
    }
    // Le dessus : plat au milieu, puis deux épaules qui descendent.
    let top = |u: f32| {
        let x = (2.0 * u - 1.0).abs();
        body.top() + wide * (0.042 * step(x, 0.5, 0.7) + 0.022 * step(x, 0.72, 1.0)) + corner(u, wide, wide * 0.036)
    };
    shell(p, body.x_range(), |u| (top(u), body.bottom()), [gray(62), gray(24)]);
    let ridge: Vec<Pos2> = (3..=61).map(|i| i as f32 / 64.0).map(|u| pos2(body.left() + u * wide, top(u) + 1.0)).collect();
    p.line(ridge, Stroke::new(1.5, gray(104)));
    // Le bord de la trappe.
    mark(0.5, 0.03, 0.47, 0.01, 0.005, gray(14));
    if let Some(tex) = logo {
        ui::picture(p, Rect::from_center_size(on(0.5, 0.3), Vec2::splat(wide * 0.075)), 0.0, tex, ui::FULL, Color32::WHITE);
    }
    for u in [0.27, 0.42, 0.58, 0.73] {
        mark(u, 0.68, 0.098, 0.082, 0.036, gray(12));
        mark(u, 0.68, 0.088, 0.072, 0.032, gray(104));
        mark(u, 0.68, 0.064, 0.048, 0.022, gray(16));
        for k in [-1.0, 0.0, 1.0] {
            p.circle_filled(on(u, 0.68) + vec2(k * wide * 0.015, 0.0), wide * 0.0035, gray(150));
        }
    }
    let light = on(0.5, 0.52);
    p.circle_filled(light, wide * 0.006, Color32::from_rgb(70, 14, 14).lerp_to_gamma(Color32::from_rgb(255, 62, 48), power));
    p.circle_filled(light, wide * 0.02, Color32::from_rgb(255, 40, 30).gamma_multiply(0.3 * power));
}

fn cartridge(p: &Painter, c: Pos2, r: f32, face: Option<(TextureId, Vec2)>, color: Color32, engine: &Engine) {
    let body = Rect::from_center_size(c, vec2(r * 1.5, r * 1.62));
    if engine.is_sega() {
        // Plus large que haute ; les épaules de celle de la Mega Drive sont arrondies, sa tranche est striée.
        let mega = engine.is_mega_drive();
        let body = Rect::from_center_size(c, vec2(r * 1.9, r * 1.2));
        let [top, low] = [if mega { 0.3 } else { 0.08 }, 0.06].map(|k| (r * k) as u8);
        let round = eframe::egui::CornerRadius { nw: top, ne: top, sw: low, se: low };
        p.rect_filled(body.translate(vec2(0.0, r * 0.06)).expand(2.0), round, Color32::from_black_alpha(110));
        p.rect(body, round, Color32::from_gray(38), Stroke::new(1.5, Color32::from_gray(78)), StrokeKind::Inside);
        for i in 0..4 {
            let y = if mega { body.bottom() - r * (0.06 + 0.045 * i as f32) } else { body.top() + r * (0.06 + 0.045 * i as f32) };
            p.hline(body.x_range().shrink(r * 0.16), y, Stroke::new(1.5, Color32::from_gray(66)));
        }
        let label = Rect::from_center_size(body.center() + vec2(0.0, r * if mega { -0.06 } else { 0.1 }), vec2(r * 1.36, r * 0.86));
        match face {
            Some((tex, size)) => {
                let fill = label.size() / size;
                ui::picture(p, label, r * 0.05, tex, Rect::from_center_size(pos2(0.5, 0.5), fill / fill.max_elem()), Color32::WHITE);
            }
            None => drop(p.rect_filled(label, r * 0.05, color)),
        }
        return;
    }
    if engine.is_nes() {
        // Presque carrée ; l'étiquette en haut à droite, des stries à gauche et une flèche en bas.
        let gray = Color32::from_gray;
        let body = Rect::from_center_size(c, vec2(r * 1.62, r * 1.8));
        p.rect_filled(body.translate(vec2(0.0, r * 0.06)).expand(2.0), r * 0.06, Color32::from_black_alpha(100));
        p.rect(body, r * 0.05, gray(150), Stroke::new(1.5, gray(184)), StrokeKind::Inside);
        let on = |u: f32, v: f32| body.lerp_inside(vec2(u, v));
        for i in 0..7 {
            let y = on(0.0, 0.08 + 0.085 * i as f32).y;
            p.hline(on(0.05, 0.0).x..=on(0.2, 0.0).x, y, Stroke::new(r * 0.035, gray(112)));
        }
        p.hline(body.x_range().shrink(r * 0.04), on(0.0, 0.74).y, Stroke::new(1.5, gray(112)));
        p.add(eframe::egui::Shape::convex_polygon(vec![on(0.43, 0.82), on(0.57, 0.82), on(0.5, 0.92)], gray(118), Stroke::NONE));
        let label = Rect::from_min_max(on(0.26, 0.05), on(0.94, 0.68));
        match face {
            Some((tex, size)) => {
                let fill = label.size() / size;
                ui::picture(p, label, r * 0.02, tex, Rect::from_center_size(pos2(0.5, 0.5), fill / fill.max_elem()), Color32::WHITE);
            }
            None => drop(p.rect_filled(label, r * 0.02, color)),
        }
        return;
    }
    if engine.is_snes() {
        // Celle d'Europe et du Japon : large, le haut arrondi, l'étiquette au milieu entre deux joues striées.
        let gray = Color32::from_gray;
        let body = Rect::from_center_size(c, vec2(r * 1.96, r * 1.26));
        let [top, low] = [0.2, 0.05].map(|k| (r * k) as u8);
        let round = eframe::egui::CornerRadius { nw: top, ne: top, sw: low, se: low };
        p.rect_filled(body.translate(vec2(0.0, r * 0.06)).expand(2.0), round, Color32::from_black_alpha(100));
        p.rect(body, round, gray(168), Stroke::new(1.5, gray(204)), StrokeKind::Inside);
        let on = |u: f32, v: f32| body.lerp_inside(vec2(u, v));
        for side in [0.035, 0.885] {
            for i in 0..6 {
                p.hline(on(side, 0.0).x..=on(side + 0.08, 0.0).x, on(0.0, 0.34 + 0.09 * i as f32).y, Stroke::new(r * 0.03, gray(132)));
            }
        }
        // Le creux du bas, où passe le loquet de la console.
        p.rect_filled(Rect::from_min_max(on(0.3, 0.89), on(0.7, 1.0)), r * 0.02, gray(136));
        let label = Rect::from_min_max(on(0.15, 0.08), on(0.85, 0.82));
        match face {
            Some((tex, size)) => {
                let fill = label.size() / size;
                ui::picture(p, label, r * 0.05, tex, Rect::from_center_size(pos2(0.5, 0.5), fill / fill.max_elem()), Color32::WHITE);
            }
            None => drop(p.rect_filled(label, r * 0.05, color)),
        }
        return;
    }
    // Sans ergot hors de la 3DS : grise pour la Game Boy.
    let (shell, line) = if engine.by_name() { (158, 128) } else { (226, 196) };
    p.rect_filled(body.translate(vec2(0.0, r * 0.06)).expand(2.0), r * 0.14, Color32::from_black_alpha(90));
    p.rect_filled(body, r * 0.12, Color32::from_gray(shell));
    if !engine.by_name() {
        p.rect_filled(Rect::from_min_size(body.right_top() + vec2(-r * 0.15, r * 0.1), vec2(r * 0.24, r * 0.3)), r * 0.05, Color32::from_gray(shell)); // l'ergot
    }
    let label = Rect::from_min_max(body.min + vec2(r * 0.12, r * 0.34), body.max - vec2(r * 0.12, r * 0.14));
    match face {
        Some((tex, size)) => {
            let fill = label.size() / size;
            ui::picture(p, label, r * 0.06, tex, Rect::from_center_size(pos2(0.5, 0.5), fill / fill.max_elem()), Color32::WHITE);
        }
        None => drop(p.rect_filled(label, r * 0.06, color)),
    }
    p.rect_filled(Rect::from_center_size(pos2(c.x, body.top() + r * 0.17), vec2(r * 0.9, r * 0.07)), r * 0.03, Color32::from_gray(line));
}

impl App {
    pub fn open_case(&mut self, game: &Game) {
        self.boarding = None;
        self.opening = self.cfg.style.case.then(|| (game.clone(), Instant::now()));
        if self.cfg.style.case {
            self.cue = Some(Cue::Case { card: game.engine.id != "dolnative" });
        }
        if self.cfg.style.boot && self.cfg.style.sounds {
            let wait = if self.cfg.style.case { CLICK.1 } else { 0.0 };
            let (dir, speaker, game) = (self.boot_sounds(), self.speaker.clone(), game.clone());
            self.background(async move {
                let (at, short) = (tokio::time::Instant::now() + Duration::from_secs_f32(wait), game.engine.short);
                // Celui du joueur, sinon le jingle que le jeu 3DS porte lui-même, sinon le nôtre : aussi quand la lecture traîne.
                let jingle = move || (game.engine.id == "ctrnative").then(|| Banner::open(&game.rom, crate::langue::code())?.sound).flatten();
                let find = tokio::task::spawn_blocking(move || crate::sounds::own(&dir, short).or_else(jingle));
                let found = tokio::time::timeout(Duration::from_secs_f32(wait.max(0.4)), find).await.ok().and_then(Result::ok).flatten();
                tokio::time::sleep_until(at).await;
                let _ = speaker.send(found.map_or(Cue::Console(short), |s| Cue::Tune(s.into())));
                None
            });
        }
    }

    /// Là où le joueur pose ses propres sons d'allumage.
    pub fn boot_sounds(&self) -> std::path::PathBuf {
        self.dir.join("sons-consoles")
    }

    /// Un jeu prêt recouvrirait aussitôt son boîtier et le son de sa console ; les autres se préparent pendant ce temps.
    pub fn waits(&self, game: &Game) -> bool {
        self.opening.is_some() && (cfg!(target_os = "android") || game.engine.is_built(game))
    }

    pub fn draw_opening(&mut self, screen: Rect) {
        let Some((_, since)) = &self.opening else { return };
        let t = since.elapsed().as_secs_f32();
        // Avant la fin : une image qui tarde ne doit pas faire oublier le jeu.
        if t > GO && let Some(game) = self.boarding.take() {
            self.start_game(&game);
        }
        if t > END {
            self.opening = None;
            return;
        }
        let Some((game, _)) = &self.opening else { return };
        let mut p = Painter::new(self.ctx.clone(), LayerId::new(Order::Tooltip, Id::unique("boîtier")), screen);
        p.set_opacity(step(t, 0.0, 0.22) * (1.0 - step(t, END - 0.35, END)));
        p.rect_filled(screen, 0.0, Color32::from_black_alpha(236));

        let cover = self.covers.get(&game.key).and_then(Option::as_ref);
        let face = cover.map(|c| (c.tex.id(), c.tex.resolution_vec2()));
        let [r, g, b] = game.engine.color;
        let color = Color32::from_rgb(r, g, b);
        if game.engine.is_n64() {
            // Aux proportions d'origine : boîte de 190 mm, cartouche de 116, console de 260.
            let unit = screen.height().min(screen.width() * 0.62) / 720.0;
            let (cart, console) = (300.0 * unit, 672.0 * unit);
            let slot = pos2(screen.center().x, screen.bottom() - 172.0 * unit + 220.0 * unit * (1.0 - step(t, LIFT.0 - 0.35, FALL.0)));
            // La boîte s'écarte et laisse la cartouche au milieu, qui se soulève puis descend dans la trappe.
            let (away, size) = (step(t, OPEN.0, OPEN.1 + 0.15), face.map_or(vec2(1.4, 1.0), |(_, s)| s / s.y) * 350.0 * unit);
            let start = pos2(slot.x, screen.top() + 300.0 * unit);
            let rest = slot.y - cart * (0.325 - 0.16 * step(t, CLICK.0, CLICK.1));
            let fall = step(t, FALL.0, FALL.1);
            let at = pos2(start.x, start.y - 14.0 * unit * step(t, LIFT.0, LIFT.1)).lerp(pos2(slot.x, rest), fall * fall);
            n64_cartridge(&p, at, cart, face, color);
            let mut q = p.clone();
            q.multiply_opacity(1.0 - step(t, OPEN.1, FALL.1));
            let shut = Rect::from_center_size(start - vec2(away * (size.x * 0.5 + cart * 0.78), 0.0), size);
            match face {
                Some((tex, size)) => {
                    let out = shut.height() * ui::CARTON;
                    ui::carton(&q, Rect::from_min_max(shut.left_top() - vec2(0.0, out.y), shut.right_bottom() + vec2(out.x, 0.0)), tex, size, self.sides(game, cover.map_or(color, |c| c.frank)));
                }
                None => drop(q.rect_filled(shut, 4.0, color)),
            }
            n64_console(&p, slot, console, step(t, CLICK.1, CLICK.1 + 0.1), self.logos.get(game.engine.id).map(|l| l.id()));
            if !self.dual {
                text(&p, pos2(screen.center().x, screen.top() + 60.0), Align2::CENTER_CENTER, &game.title, 26.0, true, Color32::WHITE, 900.0);
            }
            return;
        }
        // Une boîte en carton reste fermée, et la cartouche en sort par le bas.
        let (carton, sega) = (game.engine.cardboard(), game.engine.is_sega());
        let (open, lift, fall) = (if carton { 0.0 } else { step(t, OPEN.0, OPEN.1) }, step(t, LIFT.0, LIFT.1), step(t, FALL.0, FALL.1));

        let height = 400.0 * (screen.height() / 720.0).min(1.0) * (0.92 + 0.08 * step(t, 0.0, 0.3));
        let ratio = face.map_or(game.engine.box_ratio, |(_, s)| (s.x / s.y).clamp(0.6, 1.5));
        // Le boîtier glisse à droite pour laisser la place à son volet.
        let shut = Rect::from_center_size(screen.center() + vec2(height * ratio * 0.5 * open, -44.0), vec2(height * ratio, height));
        self.ux.shadow(&p, shut, 10.0, 26);
        // Aux proportions d'origine : disque de 80 mm dans un boîtier de 135, carte de 35 dans un boîtier haut de 125.
        let card = game.engine.id != "dolnative";
        let seat = if sega || game.engine.is_nes() || game.engine.is_snes() { height * 0.3 } else if game.engine.by_name() { height * 0.22 } else if card { height * 35.0 / 125.0 / 1.5 } else { shut.width() * 80.0 / 135.0 / 2.0 };
        let home = if carton { shut.center() } else { tray(&p, shut, seat, card, sega) };
        // La tranche, visible une fois ouvert.
        let spine = shut.width() * 0.07 * open;
        p.rect_filled(Rect::from_min_max(shut.left_top() - vec2(spine, 0.0), shut.left_bottom()), 0.0, Color32::from_gray(if card && !sega { 176 } else { 22 }));

        // La fente : ce qui y descend disparaît derrière son bord.
        let slot = Rect::from_center_size(pos2(screen.center().x + if carton { 0.0 } else { height * ratio * 0.5 } + home.x - shut.center().x, screen.bottom() - 74.0), vec2(seat * if card { 1.9 } else { 2.4 }, 12.0));
        let slot_light = step(t, 0.9, 1.2);
        if card {
            // Le bord de la console, où la carte s'enfonce.
            let edge = Rect::from_min_max(pos2(slot.left() - seat * 1.3, slot.top() - 16.0), pos2(slot.right() + seat * 1.3, screen.bottom() + 30.0));
            ui::gradient(&p, edge, 22.0, [66, 34].map(|n| Color32::from_gray(n).gamma_multiply(slot_light)));
            p.rect_stroke(edge, 22.0, Stroke::new(1.5, Color32::from_gray(96).gamma_multiply(slot_light)), StrokeKind::Inside);
        }
        p.rect_filled(slot, 6.0, Color32::BLACK.gamma_multiply(slot_light));
        let lock = if card { step(t, CLICK.0, CLICK.1) } else { step(t, 1.7, 1.85) };
        let glow = self.ux.pal.second.gamma_multiply(slot_light * (0.4 + 0.6 * lock));
        p.rect_stroke(slot, 6.0, Stroke::new(2.0, glow), StrokeKind::Outside);

        let from = home - vec2(0.0, 12.0 * lift);
        // Le disque est avalé. La carte s'arrête à mi-corps, puis une poussée l'enclenche et elle remonte d'un rien.
        let push = seat * (if sega { 0.36 } else { 0.62 } * lock - 0.07 * step(t, CLICK.1, CLICK.1 + 0.07));
        let to = pos2(slot.center().x, slot.center().y + if card { push } else { seat * 1.15 });
        let at = from.lerp(to, fall * fall);
        let size = seat * (1.0 + 0.06 * lift);
        let above = p.with_clip_rect(screen.with_max_y(slot.center().y));
        if card {
            cartridge(&above, at, size, face, color, game.engine);
        } else {
            let scan = self.covers.get(&format!("disque:{}", game.key)).and_then(Option::as_ref);
            disc(&above, at, size, 6.0 * step(t, 0.95, 1.9), scan.map(|c| c.tex.id()));
        }
        // Par-dessus : fermé, le volet cache le disque.
        if let (true, Some((tex, size))) = (carton, face) {
            let out = shut.height() * ui::CARTON;
            ui::carton(&p, Rect::from_min_max(shut.left_top() - vec2(0.0, out.y), shut.right_bottom() + vec2(out.x, 0.0)), tex, size, self.sides(game, cover.map_or(color, |c| c.frank)));
        } else {
            lid(&p, shut.translate(vec2(-spine, 0.0)), open * 0.96, face.map(|f| f.0), color, card && !sega);
        }
        if self.dual {
            return; // le bandeau porte déjà le titre
        }
        text(&p, pos2(screen.center().x, screen.top() + 60.0), Align2::CENTER_CENTER, &game.title, 26.0, true, Color32::WHITE, 900.0);
    }
}
