//! Le test des boutons : la manette dessinée selon sa famille (Xbox, PlayStation, Nintendo), et ce qu'on y appuie s'allume.
//! Le corps est une silhouette lisse rendue une fois en image (relief, lumière du haut, ombre portée), les boutons sont
//! dessinés par-dessus, en volume. Pas de logo : la forme, la disposition et le nom des boutons suffisent.
use crate::pad::{Brand, Live};
use eframe::egui::{Align2, Color32, ColorImage, Id, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};

/// Le nom d'un bouton sur cette manette ; `name` est son nom Xbox, qui dit sa place.
pub fn label(brand: Brand, name: &'static str) -> &'static str {
    match (brand, name) {
        (Brand::PlayStation, "A") => "×",
        (Brand::PlayStation, "B") => "○",
        (Brand::PlayStation, "X") => "□",
        (Brand::PlayStation, "Y") => "△",
        (Brand::PlayStation, "LB") => "L1",
        (Brand::PlayStation, "RB") => "R1",
        (Brand::PlayStation, "LT") => "L2",
        (Brand::PlayStation, "RT") => "R2",
        (Brand::PlayStation, "Select") => "Share",
        (Brand::PlayStation, "Start") => "Options",
        (Brand::PlayStation, "Home") => "PS",
        // Même place, autre lettre : en bas B, à droite A.
        (Brand::Nintendo, "A") => "B",
        (Brand::Nintendo, "B") => "A",
        (Brand::Nintendo, "X") => "Y",
        (Brand::Nintendo, "Y") => "X",
        (Brand::Nintendo, "LB") => "L",
        (Brand::Nintendo, "RB") => "R",
        (Brand::Nintendo, "LT") => "ZL",
        (Brand::Nintendo, "RT") => "ZR",
        (Brand::Nintendo, "Select") => "−",
        (Brand::Nintendo, "Start") => "+",
        // Pas de Select : Z en tient lieu.
        (Brand::GameCube, "LB" | "LT") => "L",
        (Brand::GameCube, "RB" | "RT") => "R",
        (Brand::GameCube, "Select") => "Z",
        (Brand::Xbox, "Select") => "View",
        (Brand::Xbox, "Start") => "Menu",
        _ => name,
    }
}

/// Les couleurs d'une famille : corps, pièces (boutons, sticks), marques sur les pièces, couleur des quatre boutons de face.
struct Look {
    body: Color32,
    part: Color32,
    mark: Color32,
    faces: [Color32; 4],
}

fn look(brand: Brand) -> Look {
    let rgb = Color32::from_rgb;
    match brand {
        Brand::Xbox => Look { body: rgb(46, 48, 54), part: rgb(30, 31, 36), mark: rgb(225, 228, 235), faces: [rgb(110, 205, 95), rgb(235, 85, 85), rgb(75, 145, 240), rgb(245, 200, 70)] },
        Brand::PlayStation => Look { body: rgb(236, 238, 243), part: rgb(34, 36, 44), mark: rgb(225, 228, 235), faces: [rgb(130, 165, 245), rgb(240, 100, 115), rgb(230, 135, 205), rgb(85, 205, 175)] },
        Brand::Nintendo => Look { body: rgb(36, 37, 42), part: rgb(58, 60, 68), mark: rgb(235, 235, 240), faces: [Color32::from_gray(235); 4] },
        Brand::GameCube => Look { body: rgb(98, 86, 160), part: rgb(176, 178, 188), mark: rgb(240, 240, 248), faces: [Color32::WHITE, Color32::WHITE, rgb(60, 62, 72), rgb(60, 62, 72)] },
        Brand::Other => Look { body: rgb(96, 92, 124), part: rgb(52, 50, 68), mark: rgb(235, 235, 245), faces: [Color32::from_gray(235); 4] },
    }
}

/// La moitié droite de la silhouette, du haut au bas du milieu ; x de −0,5 à 0,5, y vers le bas, en largeurs de manette.
fn half(brand: Brand) -> &'static [(f32, f32)] {
    match brand {
        Brand::PlayStation => &[(0.0, -0.19), (0.16, -0.2), (0.3, -0.205), (0.38, -0.165), (0.415, -0.08), (0.44, 0.05), (0.47, 0.19), (0.46, 0.29), (0.4, 0.335), (0.33, 0.305), (0.275, 0.21), (0.2, 0.125), (0.08, 0.11), (0.0, 0.11)],
        Brand::Nintendo => &[(0.0, -0.19), (0.2, -0.205), (0.33, -0.19), (0.395, -0.13), (0.425, -0.03), (0.45, 0.12), (0.452, 0.24), (0.405, 0.305), (0.33, 0.295), (0.27, 0.215), (0.2, 0.135), (0.1, 0.105), (0.0, 0.105)],
        Brand::GameCube => &[(0.0, -0.165), (0.1, -0.175), (0.2, -0.195), (0.31, -0.185), (0.395, -0.12), (0.43, -0.02), (0.445, 0.11), (0.44, 0.24), (0.4, 0.31), (0.345, 0.3), (0.3, 0.2), (0.235, 0.13), (0.16, 0.15), (0.08, 0.13), (0.0, 0.09)],
        _ => &[(0.0, -0.2), (0.18, -0.212), (0.3, -0.2), (0.372, -0.15), (0.413, -0.05), (0.44, 0.08), (0.462, 0.2), (0.435, 0.285), (0.36, 0.305), (0.29, 0.25), (0.22, 0.15), (0.12, 0.105), (0.0, 0.105)],
    }
}

/// Le contour fermé, lissé (Catmull-Rom), en largeurs de manette.
fn outline(brand: Brand) -> Vec<Vec2> {
    let h = half(brand);
    let mut keys: Vec<Vec2> = h.iter().map(|&(x, y)| vec2(x, y)).collect();
    keys.extend(h[1..h.len() - 1].iter().rev().map(|&(x, y)| vec2(-x, y)));
    let n = keys.len();
    let mut out = Vec::with_capacity(n * 16);
    for i in 0..n {
        let [p0, p1, p2, p3] = [keys[(i + n - 1) % n], keys[i], keys[(i + 1) % n], keys[(i + 2) % n]];
        for s in 0..16 {
            let t = s as f32 / 16.0;
            let (t2, t3) = (t * t, t * t * t);
            out.push(((p1 * 2.0) + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3) * 0.5);
        }
    }
    out
}

/// Ce que couvre l'image du corps, en largeurs de manette, sous le centre.
const TOP: f32 = 0.24;
const TALL: f32 = 0.64;

/// Le corps en image : bord lissé, lumière venue du haut, relief sur la tranche, ombre douce dessous.
fn body_image(brand: Brand, width: usize) -> ColorImage {
    let height = (width as f32 * TALL) as usize;
    let scale = width as f32;
    let poly: Vec<Vec2> = outline(brand).into_iter().map(|p| vec2(p.x + 0.5, p.y + TOP) * scale).collect();
    let base = look(brand).body;
    // Distance signée au bord (positive dedans) et normale vers dehors, pour chaque pixel.
    let mut sd = vec![0f32; width * height];
    let mut normal = vec![Vec2::ZERO; width * height];
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let (mut best, mut toward, mut inside) = (f32::MAX, Vec2::ZERO, false);
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0);
                let d = (a + ab * t - p).length_sq();
                if d < best {
                    (best, toward) = (d, a + ab * t - p);
                }
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                    inside = !inside;
                }
            }
            let d = best.sqrt();
            sd[y * width + x] = if inside { d } else { -d };
            normal[y * width + x] = if d > 0.0 { if inside { toward / d } else { -toward / d } } else { Vec2::ZERO };
        }
    }
    let light = vec2(-0.35, -1.0).normalized();
    let (rim, soft, drop) = (0.04 * scale, 0.035 * scale, (0.022 * scale) as usize);
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let d = sd[i];
            let cover = (d + 0.5).clamp(0.0, 1.0);
            // Lumière : plus claire en haut, la tranche tournée vers le haut brille, celle du bas s'assombrit.
            let edge = (1.0 - d / rim).clamp(0.0, 1.0).powi(2);
            let facing = normal[i].dot(light);
            let vertical = 1.07 - 0.16 * (y as f32 / height as f32);
            let shine = 1.0 + edge * facing * 0.45;
            let gloss = ((facing - 0.55).max(0.0) * edge * 0.6).min(0.25);
            let tone = |c: u8| ((c as f32 * vertical * shine) + 255.0 * gloss).clamp(0.0, 255.0);
            let body = [tone(base.r()), tone(base.g()), tone(base.b())];
            // L'ombre : le corps vu un peu plus haut, flou par la distance.
            let above = y.checked_sub(drop).map_or(-soft, |y| sd[y * width + x]);
            let shadow = ((above + soft) / (soft * 2.0)).clamp(0.0, 1.0).powi(2) * 0.5 * (1.0 - cover);
            let alpha = cover + shadow;
            let mix = |c: f32| if alpha > 0.0 { (c * cover / alpha) as u8 } else { 0 };
            pixels.push(Color32::from_rgba_unmultiplied(mix(body[0]), mix(body[1]), mix(body[2]), (alpha * 255.0) as u8));
        }
    }
    ColorImage::new([width, height], pixels)
}

/// L'image du corps, faite une fois par famille et gardée par egui.
fn body(p: &Painter, brand: Brand) -> TextureHandle {
    let id = Id::unique(("manette dessinée", brand as u8));
    if let Some(tex) = p.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return tex;
    }
    let tex = p.ctx().load_texture(format!("manette {brand:?}"), body_image(brand, 720), TextureOptions::LINEAR);
    p.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Un bouton rond en volume : creux autour, dôme éclairé d'en haut, reflet ; appuyé, il s'enfonce et s'allume.
fn round_button(p: &Painter, c: Pos2, r: f32, color: Color32, pressed: bool, accent: Color32) {
    p.circle_filled(c, r * 1.2, Color32::from_black_alpha(90));
    if pressed {
        p.circle_filled(c, r * 1.55, accent.gamma_multiply(0.18));
    }
    let fill = if pressed { accent } else { color };
    let sink = if pressed { r * 0.06 } else { 0.0 };
    p.circle_filled(c + vec2(0.0, r * 0.08 + sink), r, fill.lerp_to_gamma(Color32::BLACK, 0.35));
    p.circle_filled(c + vec2(0.0, sink), r * 0.93, fill);
    p.circle_filled(c + vec2(-r * 0.12, -r * 0.16 + sink), r * 0.7, fill.lerp_to_gamma(Color32::WHITE, 0.07));
    p.circle_filled(c + vec2(-r * 0.32, -r * 0.4 + sink), r * 0.2, Color32::from_white_alpha(if pressed { 70 } else { 28 }));
}

/// Une pièce allongée (gâchette, tranche, Select) : dégradé de haut en bas, comme un plastique arrondi.
fn bar(p: &Painter, r: Rect, radius: f32, color: Color32) {
    p.rect_filled(r.translate(vec2(0.0, r.height() * 0.08)), radius, color.lerp_to_gamma(Color32::BLACK, 0.4));
    p.rect_filled(r, radius, color);
    let top = Rect::from_min_max(r.min + vec2(r.height() * 0.15, r.height() * 0.1), pos2(r.max.x - r.height() * 0.15, r.center().y));
    p.rect_filled(top, radius * 0.7, Color32::from_white_alpha(22));
}

/// Dessine la manette dans `r` (le dessin garde ses proportions et se centre).
pub fn draw(p: &Painter, r: Rect, live: &Live, accent: Color32) {
    let brand = live.brand.unwrap_or(Brand::Other);
    let lk = look(brand);
    let w = r.width().min(r.height() / 0.7);
    let c = r.center() + vec2(0.0, w * 0.01);
    let at = |x: f32, y: f32| c + vec2(x, y) * w;
    let on = |name: &str| live.pressed.contains(&name);
    let ps = brand == Brand::PlayStation;
    let gc = brand == Brand::GameCube;
    // Tranches et gâchettes : de la couleur du corps, un peu plus sombres.
    let shell = lk.body.lerp_to_gamma(Color32::BLACK, if ps { 0.12 } else { 0.25 });
    let shell_ink = if ps { Color32::from_rgb(60, 62, 72) } else { lk.mark };

    // Gâchettes (remplies selon l'appui) puis tranches, derrière le corps.
    for (side, (shoulder, trigger, value)) in [(-1.0, ("LB", "LT", live.triggers[0])), (1.0, ("RB", "RT", live.triggers[1]))] {
        let t = Rect::from_center_size(at(side * 0.255, -0.3), vec2(0.13, 0.075) * w);
        bar(p, t, 0.035 * w, shell);
        if value > 0.02 {
            let fill = Rect::from_min_max(pos2(t.left(), t.bottom() - t.height() * value.min(1.0)), t.max);
            p.rect_filled(fill, 0.035 * w, accent);
        }
        p.text(t.center() - vec2(0.0, 0.012 * w), Align2::CENTER_CENTER, label(brand, trigger), crate::ui::font(w * 0.024, true), if value > 0.5 { Color32::WHITE } else { shell_ink });
        // GameCube : les gâchettes seules, et Z devant celle de droite.
        let shoulder = match gc {
            true if side < 0.0 => continue,
            true => "Select",
            false => shoulder,
        };
        let shell = if gc { Color32::from_rgb(70, 58, 140) } else { shell };
        let s = Rect::from_center_size(at(side * 0.26, -0.236), vec2(0.2, 0.045) * w);
        bar(p, s, 0.022 * w, if on(shoulder) { accent } else { shell.lerp_to_gamma(Color32::WHITE, 0.05) });
        p.text(s.center(), Align2::CENTER_CENTER, label(brand, shoulder), crate::ui::font(w * 0.022, true), if on(shoulder) { Color32::WHITE } else { shell_ink });
    }

    // Le corps.
    let image = Rect::from_min_size(c - vec2(0.5, TOP) * w, vec2(1.0, TALL) * w);
    p.image(body(p, brand).id(), image, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

    let (left_stick, dpad, face, right_stick) = if ps {
        (at(-0.11, 0.045), at(-0.24, -0.055), at(0.24, -0.055), at(0.11, 0.045))
    } else if gc {
        (at(-0.27, -0.055), at(-0.155, 0.065), at(0.262, -0.055), at(0.155, 0.065))
    } else {
        (at(-0.245, -0.065), at(-0.13, 0.045), at(0.245, -0.065), at(0.13, 0.045))
    };

    // PlayStation : le pavé tactile.
    if ps {
        let pad = Rect::from_center_size(at(0.0, -0.11), vec2(0.22, 0.12) * w);
        p.rect_filled(pad.translate(vec2(0.0, 0.004 * w)), 0.03 * w, Color32::from_black_alpha(120));
        p.rect_filled(pad, 0.03 * w, Color32::from_rgb(44, 46, 56));
        p.rect_filled(Rect::from_min_max(pad.min + vec2(0.01, 0.008) * w, pos2(pad.max.x - 0.01 * w, pad.center().y)), 0.02 * w, Color32::from_white_alpha(8));
    }

    // Sticks : creux, puis la tête qui suit le stick, bord cranté et centre creusé.
    for (center, (x, y), press) in [(left_stick, (live.sticks[0], live.sticks[1]), "L3"), (right_stick, (live.sticks[2], live.sticks[3]), "R3")] {
        let rad = 0.05 * w;
        p.circle_filled(center, rad * 1.42, Color32::from_black_alpha(110));
        p.circle_filled(center, rad * 1.32, lk.part.lerp_to_gamma(Color32::BLACK, 0.4));
        let cap = center + vec2(x, -y) * 0.03 * w;
        let pressed = on(press);
        let color = match pressed {
            true => accent,
            false if gc && press == "R3" => Color32::from_rgb(235, 190, 50),
            false => lk.part,
        };
        p.circle_filled(cap + vec2(0.0, rad * 0.12), rad, Color32::from_black_alpha(120));
        p.circle_filled(cap, rad, color.lerp_to_gamma(Color32::WHITE, 0.1));
        p.circle_stroke(cap, rad * 0.86, Stroke::new(rad * 0.12, color.lerp_to_gamma(Color32::WHITE, 0.22)));
        p.circle_filled(cap + vec2(0.0, rad * 0.06), rad * 0.62, color.lerp_to_gamma(Color32::BLACK, 0.25));
        p.circle_filled(cap - vec2(rad * 0.35, rad * 0.45), rad * 0.18, Color32::from_white_alpha(25));
        if x.abs() > 0.15 || y.abs() > 0.15 {
            p.circle_filled(cap + vec2(0.0, rad * 0.06), rad * 0.16, accent);
        }
    }

    // La croix : creux, branches en volume, petites flèches.
    let arm = 0.04 * w;
    p.circle_filled(dpad, 0.075 * w, Color32::from_black_alpha(70));
    for (horizontal, shadow) in [(false, true), (true, true), (false, false), (true, false)] {
        let size = if horizontal { vec2(arm * 3.0, arm) } else { vec2(arm, arm * 3.0) };
        let (offset, color) = if shadow { (vec2(0.0, 0.004 * w), Color32::from_black_alpha(160)) } else { (Vec2::ZERO, lk.part) };
        p.rect_filled(Rect::from_center_size(dpad + offset, size), 0.01 * w, color);
    }
    for (name, dir) in [("Haut", vec2(0.0, -1.0)), ("Bas", vec2(0.0, 1.0)), ("Gauche", vec2(-1.0, 0.0)), ("Droite", vec2(1.0, 0.0))] {
        let tip = dpad + dir * arm;
        if on(name) {
            p.rect_filled(Rect::from_center_size(tip, Vec2::splat(arm)), 0.01 * w, accent);
        }
        let side = vec2(-dir.y, dir.x) * arm * 0.22;
        let (point, back) = (tip + dir * arm * 0.2, tip - dir * arm * 0.12);
        p.add(Shape::convex_polygon(vec![point, back + side, back - side], if on(name) { Color32::WHITE } else { lk.mark.gamma_multiply(0.35) }, Stroke::NONE));
    }

    if gc {
        return cube_buttons(p, face, at(0.0, -0.055), w, &lk, live, accent);
    }

    // Les quatre boutons de face, par place : bas, droite, gauche, haut.
    let gap = 0.06 * w;
    for (i, (name, dir)) in [("A", vec2(0.0, 1.0)), ("B", vec2(1.0, 0.0)), ("X", vec2(-1.0, 0.0)), ("Y", vec2(0.0, -1.0))].into_iter().enumerate() {
        let spot = face + dir * gap;
        let pressed = on(name);
        round_button(p, spot, 0.032 * w, lk.part, pressed, accent);
        let mark = if pressed { Color32::WHITE } else { lk.faces[i] };
        let spot = spot + vec2(0.0, if pressed { 0.002 * w } else { 0.0 });
        if ps {
            symbol(p, spot, i, 0.015 * w, mark);
        } else {
            p.text(spot, Align2::CENTER_CENTER, label(brand, name), crate::ui::font(w * 0.03, true), mark);
        }
    }

    // Select, Start et Home, au milieu ; PlayStation les met aux coins du pavé, nom au-dessus.
    let (select, start, home) = if ps { (at(-0.145, -0.155), at(0.145, -0.155), at(0.0, 0.015)) } else { (at(-0.07, -0.085), at(0.07, -0.085), at(0.0, -0.165)) };
    for (center, name) in [(select, "Select"), (start, "Start")] {
        let pill = Rect::from_center_size(center, vec2(0.028, 0.034) * w);
        bar(p, pill, 0.014 * w, if on(name) { accent } else { lk.part });
        let below = if ps { -0.035 } else { 0.04 };
        p.text(center + vec2(0.0, below * w), Align2::CENTER_CENTER, label(brand, name), crate::ui::font(w * 0.018, true), if ps { shell_ink } else { lk.mark.gamma_multiply(0.75) });
    }
    round_button(p, home, 0.024 * w, lk.part, on("Home"), accent);
    p.circle_stroke(home, 0.024 * w, Stroke::new(0.003 * w, lk.mark.gamma_multiply(0.3)));
}

/// GameCube : le grand A vert, B rouge en bas à gauche, X et Y en haricot autour, et Start seul au milieu.
fn cube_buttons(p: &Painter, a: Pos2, start: Pos2, w: f32, lk: &Look, live: &Live, accent: Color32) {
    let on = |name: &str| live.pressed.contains(&name);
    let ink = |name: &str, i: usize| if on(name) { Color32::WHITE } else { lk.faces[i] };
    round_button(p, a, 0.042 * w, Color32::from_rgb(40, 160, 130), on("A"), accent);
    round_button(p, a + vec2(-0.072, 0.036) * w, 0.026 * w, Color32::from_rgb(205, 50, 65), on("B"), accent);
    p.text(a, Align2::CENTER_CENTER, "A", crate::ui::font(w * 0.036, true), ink("A", 0));
    p.text(a + vec2(-0.072, 0.036) * w, Align2::CENTER_CENTER, "B", crate::ui::font(w * 0.024, true), ink("B", 1));
    // Un haricot est un arc épais aux bouts ronds, centré sur A.
    for (name, i, middle) in [("X", 2, -0.15_f32), ("Y", 3, -1.75)] {
        let arc = |r: f32, push: Vec2| -> Vec<Pos2> { (0..=12).map(|k| a + Vec2::angled(middle - 0.42 + k as f32 * 0.07) * r + push).collect() };
        for (push, thick, color) in [(vec2(0.0, 0.004 * w), 0.046, Color32::from_black_alpha(110)), (Vec2::ZERO, 0.04, if on(name) { accent } else { lk.part })] {
            let line = arc(0.078 * w, push);
            for end in [line[0], line[12]] {
                p.circle_filled(end, thick * w / 2.0, color);
            }
            p.add(Shape::line(line, Stroke::new(thick * w, color)));
        }
        p.text(a + Vec2::angled(middle) * 0.078 * w, Align2::CENTER_CENTER, name, crate::ui::font(w * 0.024, true), ink(name, i));
    }
    round_button(p, start, 0.018 * w, lk.part, on("Start"), accent);
    p.text(start + vec2(0.0, 0.034 * w), Align2::CENTER_CENTER, "Start", crate::ui::font(w * 0.018, true), lk.mark.gamma_multiply(0.75));
}

/// Les symboles PlayStation dessinés, sans dépendre de la police : croix, rond, carré, triangle.
fn symbol(p: &Painter, c: Pos2, at: usize, s: f32, color: Color32) {
    let line = Stroke::new(s * 0.26, color);
    match at {
        0 => {
            p.line_segment([c + vec2(-s, -s) * 0.75, c + vec2(s, s) * 0.75], line);
            p.line_segment([c + vec2(-s, s) * 0.75, c + vec2(s, -s) * 0.75], line);
        }
        1 => drop(p.circle_stroke(c, s * 0.82, line)),
        2 => drop(p.rect_stroke(Rect::from_center_size(c, Vec2::splat(s * 1.45)), 0.0, line, eframe::egui::StrokeKind::Middle)),
        _ => drop(p.add(Shape::closed_line(vec![c + vec2(0.0, -s * 0.95), c + vec2(s * 0.95, s * 0.68), c + vec2(-s * 0.95, s * 0.68)], line))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nintendo_swaps_the_letters_by_place() {
        assert_eq!([label(Brand::Nintendo, "A"), label(Brand::Nintendo, "B")], ["B", "A"]);
        assert_eq!(label(Brand::PlayStation, "LT"), "L2");
        assert_eq!(label(Brand::Xbox, "A"), "A");
    }

    #[test]
    fn the_body_is_drawn_inside_its_image() {
        for brand in [Brand::Xbox, Brand::PlayStation, Brand::Nintendo, Brand::GameCube, Brand::Other] {
            let image = body_image(brand, 120);
            let [w, _] = image.resolution();
            // Le milieu est plein, les coins vides : la silhouette tient dans l'image.
            assert_eq!(image[(w / 2, (TOP * w as f32) as usize)].a(), 255, "{brand:?}");
            assert_eq!(image[(0, 0)].a(), 0, "{brand:?}");
            assert!(outline(brand).iter().all(|p| p.x.abs() < 0.5 && p.y > -TOP && p.y < TALL - TOP), "{brand:?}");
        }
    }
}
