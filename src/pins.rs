//! La forge des pin's : une plaque d'émail à motif, un contour de métal en relief, et le personnage découpé par-dessus.
//! `assets/pins.txt` ne garde que des formes : où est le personnage sur sa jaquette, et son contour. L'image, elle, reste chez
//! la banque de jaquettes, et n'est là que pour les badges gagnés.

use crate::{covers::Art, decors::luck};
use eframe::egui::{Color32, ColorImage};
use image::{DynamicImage, RgbImage};
use std::f32::consts::{PI, TAU};

type V3 = [f32; 3];
type Outline = Vec<[f32; 2]>;

/// Le dessin déborde un peu du rond de rayon 1.
pub const WIDE: f32 = 1.12;
/// Contour du personnage, bord de la plaque, filets du motif.
const EDGE: f32 = 0.034;
const RIM: f32 = 0.05;
const LINE: f32 = 0.014;

struct Pin {
    /// La fenêtre sur la jaquette : centre et demi-côté, en parts de sa largeur (de sa hauteur pour le centre en y).
    window: V3,
    shape: u8,
    enamel: [V3; 2],
    motif: u8,
    /// Le contour du personnage dans cette fenêtre.
    outline: Outline,
}

/// Une ligne par badge, dans l'ordre de `gacha::BADGES` : x y demi-côté forme émail émail motif x,y x,y…
fn read(n: usize) -> Option<Pin> {
    let mut words = include_str!("../assets/pins.txt").lines().nth(n)?.split(' ');
    let mut number = || words.next()?.parse::<f32>().ok();
    let window = [number()?, number()?, number()?];
    let shape = *words.next()?.as_bytes().first()?;
    let mut color = || u32::from_str_radix(words.next()?, 16).ok().map(|c| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0));
    let enamel = [color()?, color()?];
    let motif = *words.next()?.as_bytes().first()?;
    let outline = words.filter_map(|w| w.split_once(',')).filter_map(|(x, y)| Some([x.parse::<f32>().ok()? / 1000.0, y.parse::<f32>().ok()? / 1000.0])).collect();
    Some(Pin { window, shape, enamel, motif, outline })
}

/// La distance à un contour fermé, négative dedans.
fn poly(x: f32, y: f32, points: &[[f32; 2]]) -> f32 {
    let (mut near, mut sign) = (f32::MAX, 1.0);
    for (i, &[ax, ay]) in points.iter().enumerate() {
        let [bx, by] = points[(i + points.len() - 1) % points.len()];
        let (ex, ey, wx, wy) = (bx - ax, by - ay, x - ax, y - ay);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey + 1e-12)).clamp(0.0, 1.0);
        near = near.min((wx - ex * t).powi(2) + (wy - ey * t).powi(2));
        let side = [y >= ay, y < by, ex * wy > ey * wx];
        if side == [true; 3] || side == [false; 3] {
            sign = -sign;
        }
    }
    sign * near.sqrt()
}

/// Un polygone régulier, ou une étoile quand `inner` diffère de `outer`.
fn star(points: usize, outer: f32, inner: f32, turn: f32) -> Outline {
    (0..2 * points).map(|i| (PI * i as f32 / points as f32 + turn, if i % 2 == 0 { outer } else { inner })).map(|(a, r)| [a.sin() * r, -a.cos() * r]).collect()
}

fn regular(sides: usize, r: f32, turn: f32) -> Outline {
    (0..sides).map(|i| TAU * i as f32 / sides as f32 + turn).map(|a| [a.sin() * r, -a.cos() * r]).collect()
}

/// La plaque : ses points, et de combien ses coins s'arrondissent. Le rond et la fleur se calculent sans.
fn plate(shape: u8) -> (Outline, f32) {
    match shape {
        b's' => (star(5, 0.80, 0.50, 0.0), 0.12),
        b'e' => (star(12, 0.80, 0.66, 0.0), 0.04),
        b'k' => (star(8, 0.82, 0.60, 0.0), 0.06),
        b'h' => (regular(6, 0.74, 0.0), 0.09),
        b'd' => (regular(4, 0.80, 0.0), 0.09),
        b'g' => (regular(8, 0.75, PI / 8.0), 0.06),
        b'b' => (vec![[-0.62, -0.66], [0.0, -0.72], [0.62, -0.66], [0.64, 0.12], [0.42, 0.52], [0.0, 0.78], [-0.42, 0.52], [-0.64, 0.12]], 0.09),
        _ => (vec![], 0.0),
    }
}

/// La distance au dessin du motif ; négative dans le second émail.
fn motif(kind: u8, x: f32, y: f32) -> f32 {
    let r = x.hypot(y);
    let wave = |v: f32, long: f32| ((v / long).rem_euclid(1.0) - 0.5).abs() * long;
    match kind {
        b'c' => wave(r, 0.34) - 0.085,
        b'l' => wave(x + y, 0.36) - 0.09,
        b'b' => wave(x * 0.55 + y, 0.5) * 0.88 - 0.11,
        b'o' => {
            let row = (y / 0.32).floor().rem_euclid(2.0);
            wave(x + row * 0.18, 0.36).hypot(wave(y, 0.32)) - 0.085
        }
        b'h' => {
            const S: f32 = 0.2;
            const W: f32 = 1.732_050_8;
            let near = |dx: f32, dy: f32| {
                let (u, v) = (((x / S + dx).rem_euclid(W) - W / 2.0).abs(), ((y / S + dy).rem_euclid(3.0) - 1.5).abs());
                u.max(u * 0.5 + v * W / 2.0)
            };
            (near(0.0, 1.5).min(near(W / 2.0, 0.0)) - 0.72) * S
        }
        _ => {
            let turn = x.atan2(-y) / TAU * 12.0;
            ((turn.rem_euclid(1.0) - 0.5).abs() - 0.25) * TAU / 12.0 * r
        }
    }
}

fn blur(v: &mut Vec<f32>, s: usize, sigma: f32) {
    let reach = (sigma * 2.6).ceil() as isize;
    let mut kernel: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= sum);
    // Une passe par sens : la première rend l'image couchée, la seconde la redresse.
    for _ in 0..2 {
        let mut out = vec![0.0; s * s];
        for (y, row) in v.chunks_exact(s).enumerate() {
            for x in 0..s {
                out[x * s + y] = kernel.iter().enumerate().map(|(k, w)| w * row[(x as isize + k as isize - reach).clamp(0, s as isize - 1) as usize]).sum();
            }
        }
        *v = out;
    }
}

fn mix(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn grey(c: V3) -> f32 {
    c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
}

fn sample(img: &RgbImage, x: f32, y: f32) -> V3 {
    let (x, y) = (x.clamp(0.0, img.width() as f32 - 1.0), y.clamp(0.0, img.height() as f32 - 1.0));
    let (x0, y0) = (x as u32, y as u32);
    let at = |dx: u32, dy: u32| img.get_pixel((x0 + dx).min(img.width() - 1), (y0 + dy).min(img.height() - 1)).0.map(|c| c as f32 / 255.0);
    mix(mix(at(0, 0), at(1, 0), x.fract()), mix(at(0, 1), at(1, 1), x.fract()), y.fract())
}

/// Des aplats comme coulés à la main : chaque point prend la moyenne du quart le plus uni autour de lui (Kuwahara).
fn pour(art: &[V3], s: usize) -> Vec<V3> {
    let r = ((s as f32 * 0.005).round() as isize).max(1);
    let last = s as isize - 1;
    let mut out = Vec::with_capacity(art.len());
    for y in 0..=last {
        for x in 0..=last {
            let mut best = (f32::MAX, V3::default());
            for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (mut sum, mut light, mut square) = (V3::default(), 0.0, 0.0);
                for i in 0..=r {
                    for j in 0..=r {
                        let c = art[((y + sy * j).clamp(0, last) * s as isize + (x + sx * i).clamp(0, last)) as usize];
                        sum = [0, 1, 2].map(|k| sum[k] + c[k]);
                        light += grey(c);
                        square += grey(c).powi(2);
                    }
                }
                let count = ((r + 1) * (r + 1)) as f32;
                let spread = square / count - (light / count).powi(2);
                if spread < best.0 {
                    best = (spread, sum.map(|c| c / count));
                }
            }
            // Plus vif et plus franc, comme un émail.
            let g = grey(best.1);
            out.push(best.1.map(|c| (((g + (c - g) * 1.25) - 0.5) * 1.08 + 0.53).clamp(0.0, 1.0)));
        }
    }
    out
}

/// Ce que la lumière doit savoir d'un point.
#[derive(Clone, Copy, Default)]
struct Dot {
    x: f32,
    y: f32,
    normal: V3,
    color: V3,
    metal: f32,
    /// Une étoile de rareté : sa présence, et son ombre.
    star: (f32, f32),
    alpha: f32,
    raised: bool,
}

fn lit(d: Dot, side: f32, (base, high): (V3, V3), rainbow: bool) -> V3 {
    let unit = |v: V3| v.map(|c| c / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let light = unit([side.sin() * 0.62, -0.55, 0.62]);
    let facing = dot(d.normal, light);
    let shine = dot(d.normal, unit([light[0], light[1], light[2] + 1.0])).max(0.0);
    let mut color = d.color;
    if rainbow && !d.raised {
        let hue = d.x * 0.5 + d.y * 0.35 + side * 0.2;
        color = mix(color, [0.0, 0.33, 0.67].map(|k| 0.5 + 0.5 * (TAU * (hue + k)).cos()), 0.26);
    }
    color = color.map(|c| c * if d.raised { 0.66 + 0.44 * facing.clamp(0.0, 1.0) } else { 0.72 + 0.36 * facing });
    let streak = ((d.x * 0.8 + d.y * 0.6 + 0.42 + 0.1 * (d.x * 3.0).sin()).abs() - 0.05).clamp(-0.02, 0.1);
    let gloss = (1.0 - (streak + 0.02) / 0.12) * 0.10 + shine.powi(60) * 0.35;
    color = color.map(|c| c + gloss * (1.0 - c));
    // Le métal reflète le ciel et l'horizon par bandes.
    let sky = 0.5 + 0.5 * (8.8 * (d.normal[0] * light[0] + d.normal[1] * light[1]) + d.x * 2.2 + d.y * 1.4 + side * 2.0).sin();
    let bright = [0, 1, 2].map(|i| base[i] * 0.55 + high[i] * 0.5);
    let metal = mix(base.map(|c| c * 0.42), bright, sky).map(|c| (c * (0.45 + 0.75 * facing.clamp(0.0, 1.0)) + shine.powi(18) * 0.75).clamp(0.0, 1.0));
    color = mix(color, metal, d.metal);
    let (there, shade) = d.star;
    mix(color, bright.map(|c| (c * shade * 1.05).min(1.0)), there).map(|c| c.clamp(0.0, 1.0))
}

/// Forge le pin's `n`, de `s` points de côté. `cover` : sa jaquette ; sans elle, une silhouette. `won` : sinon tout est terne.
/// `blur` reçoit trois images de moitié plus petites, côte à côte : l'éclat d'une lumière à gauche, à droite, et la forme
/// en blanc, pour la poussière.
pub fn forge(n: usize, rarity: u8, cover: Option<&DynamicImage>, won: bool, s: usize) -> Option<Art> {
    let pin = read(n)?;
    let image = cover.map(DynamicImage::to_rgb8);
    let ends = |k: usize| pin.outline.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
    let ((left, right), (top, bottom)) = (ends(0), ends(1));
    let zoom = 1.62 / (bottom - top).max(right - left);
    let middle = (left + right) / 2.0;
    let who: Outline = pin.outline.iter().map(|p| [(p[0] - middle) * zoom, (p[1] - top) * zoom - 1.02]).collect();
    let (corners, round) = plate(pin.shape);
    let place = |i: usize| {
        let at = |k: usize| ((k as f32 + 0.5) / s as f32 * 2.0 - 1.0) * WIDE;
        (at(i % s), at(i / s) - 0.02)
    };
    let step = 2.0 * WIDE / s as f32;
    let all = 0..s * s;
    let mut body: Vec<f32> = all.clone().map(place).map(|(x, y)| poly(x, y, &who)).collect();
    blur(&mut body, s, s as f32 / 75.0);
    let base: Vec<f32> = all
        .clone()
        .map(place)
        .map(|(x, y)| (x, y - 0.06))
        .map(|(x, y)| match pin.shape {
            b'c' => x.hypot(y) - 0.80,
            b'f' => (0..8).map(|i| PI * i as f32 / 4.0).map(|a| (x - 0.56 * a.sin()).hypot(y + 0.56 * a.cos()) - 0.27).fold(x.hypot(y) - 0.5, f32::min),
            _ => poly(x, y, &corners) - round,
        })
        .collect();
    // En bas, le personnage s'arrête au bord de la plaque ; en haut, il en dépasse.
    body.iter_mut().enumerate().for_each(|(i, d)| *d = d.max((base[i] + RIM + 0.012).min(place(i).1)));

    let bump = |d: f32, wide: f32| (1.0 - (d / wide).powi(2)).max(0.0).sqrt();
    let (mut height, mut metal) = (vec![0.0f32; s * s], vec![0.0f32; s * s]);
    for i in all.clone() {
        let ((x, y), who, base) = (place(i), body[i], base[i]);
        let seam = if base < -RIM { bump(motif(pin.motif, x, y - 0.06), LINE) } else { 0.0 };
        if who < 0.0 {
            height[i] = 0.06 + 0.05 * (1.0 - (who / 0.10).exp());
            continue;
        }
        let rim = if base < 0.0 { bump(base + RIM / 2.0, RIM / 2.0) } else { 0.0 };
        height[i] = (seam * 0.018).max(rim * 0.055).max(bump(who - EDGE / 2.0, EDGE / 2.0) * 0.075);
        metal[i] = if who < EDGE || (base < 0.0 && base > -RIM) || seam > 0.05 { 1.0 } else { 0.0 };
    }
    blur(&mut height, s, s as f32 / 260.0 + 0.35);
    blur(&mut metal, s, s as f32 / 520.0 + 0.3);

    let art = image.map(|img| {
        let ([cx, cy, half], wide) = (pin.window, img.width() as f32);
        let drawn: Vec<V3> = all
            .clone()
            .map(place)
            .map(|(x, y)| (x / zoom + middle, (y + 1.02) / zoom + top))
            .map(|(u, v)| sample(&img, (cx + (u * 2.0 - 1.0) * half) * wide - 0.5, cy * img.height() as f32 + (v * 2.0 - 1.0) * half * wide - 0.5))
            .collect();
        pour(&drawn, s)
    });

    let hex = |c: u32| [16, 8, 0].map(|k| (c >> k & 255) as f32 / 255.0);
    let tones = [(0xb87a4a, 0xffd9b0), (0xaeb7c4, 0xffffff), (0xd9a32e, 0xfff2b8), (0xe0b040, 0xfffbe0)][rarity.min(3) as usize];
    let tones = if won { (hex(tones.0), hex(tones.1)) } else { (hex(0x5c5a66), hex(0x9a98a6)) };
    let little = star(5, 0.095, 0.045, 0.0);
    let dots: Vec<Dot> = all
        .map(|i| {
            let (x, y) = place(i);
            let near = |dx: isize, dy: isize| height[((i / s) as isize + dy).clamp(0, s as isize - 1) as usize * s + ((i % s) as isize + dx).clamp(0, s as isize - 1) as usize];
            let (gx, gy) = ((near(1, 0) - near(-1, 0)) / (2.0 * step), (near(0, 1) - near(0, -1)) / (2.0 * step));
            let long = (gx * gx + gy * gy + 1.0).sqrt();
            let raised = body[i] < 0.0;
            let color = if raised {
                art.as_ref().map_or(if won { pin.enamel[1].map(|c| c * 0.4) } else { [0.10, 0.09, 0.13] }, |a| a[i])
            } else {
                let mut c = mix(pin.enamel[0], pin.enamel[1], (0.5 - motif(pin.motif, x, y - 0.06) / step).clamp(0.0, 1.0));
                if !won {
                    c = [grey(c) * 0.3 + 0.10; 3];
                }
                // Un peu plus sombre au bord, et l'ombre du personnage.
                let shadow = (1.0 - poly(x - 0.03, y - 0.05, &who) / 0.10).clamp(0.0, 1.0) * 0.45;
                // Les épiques et les légendaires sont pailletés.
                let grain = 230.0 / s as f32;
                let spark = if won && rarity > 1 { (luck((i % s) + 977 * (i / s), 3.0) - 0.93).max(0.0) / 0.07 * 0.55 * grain.min(1.0) } else { 0.0 };
                c.map(|c| (c * (1.08 - 0.3 * x.hypot(y).min(1.0)) + spark) * (1.0 - shadow))
            };
            // Une à quatre étoiles en bas : sa rareté.
            let (count, low) = (rarity.min(3) as usize + 1, y - 0.80);
            let near = (0..count).map(|k| poly(x - (k as f32 - (count - 1) as f32 / 2.0) * 0.20, low, &little) - 0.012).fold(f32::MAX, f32::min);
            let there = |d: f32| (0.5 - d / step).clamp(0.0, 1.0);
            let border = there(near - 0.022);
            Dot {
                x,
                y,
                normal: [-gx / long, -gy / long, 1.0 / long],
                color,
                metal: metal[i],
                star: (border, if there(near) > 0.0 { mix([0.35; 3], [1.05 - 2.5 * (low + 0.1); 3], there(near))[0] } else { 0.35 }),
                alpha: there(base[i].min(body[i] - EDGE)).max(border),
                raised,
            }
        })
        .collect();

    let rainbow = won && rarity == 3;
    let paint = |side: f32| -> Vec<V3> { dots.iter().map(|d| lit(*d, side, tones, rainbow)).collect() };
    let byte = |c: f32, alpha: f32| (c * alpha * 255.0 + 0.5) as u8;
    let plain = paint(0.0);
    let pixels = plain.iter().zip(&dots).map(|(c, d)| Color32::from_rgba_premultiplied(byte(c[0], d.alpha), byte(c[1], d.alpha), byte(c[2], d.alpha), byte(1.0, d.alpha))).collect();
    let mut glints = vec![Color32::TRANSPARENT; s / 2 * 3 * (s / 2)];
    let sides = [paint(-1.2), paint(1.2)];
    for y in 0..s / 2 {
        for x in 0..s / 2 {
            let four = [0, 1, s, s + 1].map(|k| 2 * y * s + 2 * x + k);
            let mean = |f: &dyn Fn(usize) -> f32| four.iter().map(|i| f(*i)).sum::<f32>() / 4.0;
            for (k, side) in sides.iter().enumerate() {
                let c = [0, 1, 2].map(|j| byte(mean(&|i| (side[i][j] - plain[i][j]).max(0.0) * dots[i].alpha), 1.0));
                glints[y * s / 2 * 3 + k * (s / 2) + x] = Color32::from_rgba_premultiplied(c[0], c[1], c[2], 0);
            }
            let there = mean(&|i| dots[i].alpha) * (0.72 + 0.28 * luck(x + 531 * y, 2.0));
            glints[y * s / 2 * 3 + 2 * (s / 2) + x] = Color32::from_white_alpha(byte(there, 1.0));
        }
    }
    Some(Art { cover: ColorImage::new([s, s], pixels), blur: ColorImage::new([s / 2 * 3, s / 2], glints), accent: Color32::TRANSPARENT, frank: Color32::TRANSPARENT })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pin_has_its_shape() {
        for n in 0..40 {
            let pin = read(n).unwrap();
            assert!(pin.outline.len() > 20 && pin.outline.iter().flatten().all(|v| (0.0..=1.0).contains(v)), "{n}");
            assert!(b"csekhdgbf".contains(&pin.shape) && b"rclboh".contains(&pin.motif), "{n}");
            let art = forge(n, 1, None, n % 2 == 0, 48).unwrap();
            let there = art.cover.pixels().iter().filter(|c| c.a() > 200).count();
            assert!((700..1700).contains(&there), "{n} : {there}");
            assert_eq!(art.cover.pixels()[0].a(), 0, "{n}");
        }
        assert!(read(40).is_none());
    }

    /// `PINS=dossier de jaquettes nommées 0 à 39 cargo test --release look_at_the_pins -- --ignored` : tous dans `PINS/tous.png`.
    #[test]
    #[ignore]
    fn look_at_the_pins() {
        let dir = std::path::PathBuf::from(std::env::var("PINS").unwrap());
        const S: usize = 240;
        let mut sheet = image::RgbaImage::from_pixel(8 * S as u32, 5 * S as u32, image::Rgba([44, 44, 44, 255]));
        let begun = std::time::Instant::now();
        for n in 0..40 {
            let cover = image::load_from_memory(&std::fs::read(dir.join(n.to_string())).unwrap()).ok();
            let art = forge(n, [3, 2, 1, 0][(n >= 3) as usize + (n >= 9) as usize + (n >= 20) as usize], cover.as_ref(), n != 39, S).unwrap();
            let pixels = art.cover.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            let pin = image::RgbaImage::from_raw(S as u32, S as u32, pixels).unwrap();
            image::imageops::overlay(&mut sheet, &pin, (n % 8 * S) as i64, (n / 8 * S) as i64);
        }
        println!("{} ms chacun", begun.elapsed().as_millis() / 40);
        sheet.save(dir.join("tous.png")).unwrap();
    }
}
