//! Les thèmes de jeux cultes : seize habillages (`habillage.rs`), chacun avec son décor, ses effets vivants et son air
//! (`airs.rs`). Le programme ne contient aucune image de jeu : le décor est dessiné, sauf si le joueur met les siennes.

use crate::{
    consoles,
    decors::{glow, hill, luck, ramp, rgb},
    mondes,
    pass::star,
    style, ui,
};
use std::{
    f32::consts::TAU,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use eframe::egui::{Color32, ColorImage, Context, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};

/// Le premier décor de jeu vidéo, à la suite de ceux des consoles, et combien.
pub const FIRST: u8 = consoles::FIRST + consoles::COUNT;
pub const COUNT: u8 = 16;

/// Les images que le joueur a mises dans son dossier `univers` : « 00 Nom du jeu.jpg » pour le décor du premier thème,
/// « 00 Nom du jeu.png » pour son logo. Decompii n'en fournit aucune ; sans elles, le décor est dessiné et le thème a son propre nom.
#[derive(Default)]
struct Own {
    title: String,
    art: Option<PathBuf>,
    logo: Option<PathBuf>,
}

static OWN: OnceLock<Vec<Own>> = OnceLock::new();

/// Lit ces noms de fichiers, une fois, au démarrage : le premier de ces dossiers qui existe.
pub fn look_in(dirs: impl IntoIterator<Item = PathBuf>) {
    let found = dirs.into_iter().find_map(|d| std::fs::read_dir(d.join("univers")).ok());
    let _ = OWN.set(sorted(found.into_iter().flatten().flatten().map(|f| f.path())));
}

fn sorted(files: impl Iterator<Item = PathBuf>) -> Vec<Own> {
    let mut all: Vec<Own> = (0..COUNT).map(|_| Own::default()).collect();
    for path in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let Some((rank, title)) = name.split_once(' ') else { continue };
        let Some(own) = rank.parse::<usize>().ok().and_then(|n| all.get_mut(n)) else { continue };
        own.title = title.trim().chars().take(40).collect();
        match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
            Some("jpg" | "jpeg") => own.art = Some(path),
            Some("png") => own.logo = Some(path),
            _ => {}
        }
    }
    all
}

fn own(idx: usize) -> Option<&'static Own> {
    OWN.get()?.get(idx).filter(|o| o.art.is_some())
}

/// Le nom que le joueur donne à ce thème par ses fichiers.
pub fn title(idx: usize) -> Option<&'static str> {
    own(idx).map(|o| &*o.title).filter(|t| !t.is_empty())
}

/// Ce décor montre-t-il une image du joueur ?
pub fn shown(which: u8) -> bool {
    (FIRST..FIRST + COUNT).contains(&which) && own((which - FIRST) as usize).is_some()
}

/// Une image du joueur, lue à côté : rien tant qu'elle n'est pas prête.
fn texture(ctx: &Context, path: &Path, small: bool) -> Option<TextureHandle> {
    let id = Id::unique(("univers", path, small));
    if let Some(ready) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return ready;
    }
    ctx.data_mut(|d| d.insert_temp(id, None::<TextureHandle>));
    let (ctx, path) = (ctx.clone(), path.to_path_buf());
    std::thread::spawn(move || {
        let Some(img) = style::open(&path) else { return };
        let most = if small { 480 } else { 2560 };
        let img = if img.width().max(img.height()) > most { img.thumbnail(most, most) } else { img }.to_rgba8();
        let image = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let tex = ctx.load_texture("univers", image, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, Some(tex)));
        ctx.request_repaint();
    });
    None
}

/// Les couleurs et le motif du décor dessiné : le haut, le bas, la lumière.
enum Motif {
    Rays,
    Rings,
    Hills,
    Blocks,
    Bands,
}

const DRAWN: [([u8; 3], [u8; 3], [u8; 3], Motif); COUNT as usize] = [
    ([92, 164, 246], [196, 226, 255], [255, 255, 255], Motif::Rays),
    ([22, 20, 30], [74, 56, 22], [246, 206, 86], Motif::Rays),
    ([20, 84, 214], [70, 190, 240], [255, 226, 90], Motif::Hills),
    ([4, 18, 18], [10, 62, 50], [72, 236, 168], Motif::Rings),
    ([18, 14, 52], [84, 62, 150], [252, 204, 116], Motif::Rays),
    ([10, 46, 44], [48, 96, 62], [242, 214, 120], Motif::Rays),
    ([4, 14, 20], [18, 66, 60], [96, 246, 190], Motif::Bands),
    ([10, 26, 58], [36, 84, 134], [248, 206, 120], Motif::Rings),
    ([22, 12, 26], [104, 52, 30], [255, 150, 84], Motif::Rings),
    ([16, 6, 18], [92, 18, 36], [250, 120, 110], Motif::Hills),
    ([250, 226, 200], [255, 246, 232], [250, 130, 96], Motif::Rays),
    ([176, 208, 255], [255, 210, 232], [255, 246, 190], Motif::Hills),
    ([14, 46, 22], [98, 116, 40], [255, 222, 110], Motif::Hills),
    ([44, 44, 44], [120, 118, 114], [220, 218, 210], Motif::Bands),
    ([8, 8, 34], [26, 20, 74], [255, 222, 60], Motif::Rings),
    ([112, 182, 250], [206, 234, 255], [116, 186, 86], Motif::Blocks),
];

/// Le décor de Decompii pour ce thème : une lumière à droite, et un motif aux couleurs de l'habillage.
fn drawn(p: &Painter, r: Rect, time: f32, idx: usize, k: f32, lean: Vec2) {
    let (top, bottom, light, motif) = &DRAWN[idx];
    let [top, bottom, light] = [top, bottom, light].map(|c| rgb(c[0], c[1], c[2]));
    let at = |x: f32, y: f32| r.min + vec2(x, y) * r.size() - lean * 14.0 * k;
    let sun = at(0.76, 0.46);
    ramp(p, r, &[(0.0, top), (1.0, bottom)]);
    glow(p, sun, r.width() * 0.5, light.gamma_multiply(0.42));
    match motif {
        Motif::Rays => {
            let mut mesh = Mesh::default();
            for n in 0..14 {
                let a = TAU * n as f32 / 14.0 + time * 0.012;
                let i = mesh.vertices.len() as u32;
                mesh.colored_vertex(sun, light.gamma_multiply(0.26));
                mesh.colored_vertex(sun + Vec2::angled(a) * r.width() * 1.3, light.gamma_multiply(0.05));
                mesh.colored_vertex(sun + Vec2::angled(a + 0.22) * r.width() * 1.3, light.gamma_multiply(0.05));
                mesh.add_triangle(i, i + 1, i + 2);
            }
            p.add(Shape::mesh(mesh));
        }
        Motif::Rings => {
            for n in 1..6 {
                p.circle_stroke(sun, r.height() * (0.14 * n as f32 + 0.012 * (time * 0.5 + n as f32).sin()), Stroke::new(1.6 * k, light.gamma_multiply(0.42 - 0.06 * n as f32)));
            }
            for i in 0..24 {
                let (dir, long) = (Vec2::angled(TAU * i as f32 / 24.0 + time * 0.03), if i % 6 == 0 { 0.07 } else { 0.03 });
                p.line_segment([sun + dir * r.height() * 0.42, sun + dir * r.height() * (0.42 + long)], Stroke::new(2.0 * k, light.gamma_multiply(0.5)));
            }
        }
        Motif::Hills => {
            for n in 0..3 {
                let (deep, far) = (n as f32, lean.x * 0.006 * (n + 1) as f32);
                let color = bottom.lerp_to_gamma(top, 0.45 + 0.22 * deep);
                hill(p, r, color.lerp_to_gamma(light, 0.16), color, move |x| 0.62 + 0.11 * deep + 0.05 * ((x + far) * (5.0 + 2.0 * deep) + deep * 2.1).sin());
            }
        }
        Motif::Blocks => {
            let side = r.width() / 26.0;
            for n in 0..3 {
                let color = bottom.lerp_to_gamma(light, 0.5 + 0.25 * n as f32);
                for i in 0..28 {
                    let up = (luck(i / 2 + n * 31, 1.0) * 3.0).floor() - n as f32 * 1.6 + 6.0;
                    let x = r.left() + (i as f32 - 0.5) * side - lean.x * (4.0 + 5.0 * n as f32) * k;
                    let cube = Rect::from_min_max(pos2(x, r.bottom() - up * side), pos2(x + side + 0.5, r.bottom()));
                    p.rect_filled(cube, 0.0, color.lerp_to_gamma(Color32::BLACK, 0.08 * luck(i + n * 7, 2.0)));
                    p.rect_filled(cube.with_max_y(cube.top() + side * 0.22), 0.0, color.lerp_to_gamma(Color32::WHITE, 0.25));
                }
            }
        }
        Motif::Bands => {
            for n in 0..7 {
                let x = (luck(n, 1.0) + time * 0.006 * (0.5 + luck(n, 4.0))).rem_euclid(1.3) - 0.15;
                glow(p, at(x, 0.25 + 0.1 * n as f32), r.width() * (0.16 + 0.12 * luck(n, 3.0)), light.gamma_multiply(0.16));
            }
        }
    }
}

/// Comme `decors::veil` : un décor clair sous une interface sombre, ou l'inverse, se voile.
pub fn veil(which: u8, dark: bool) -> f32 {
    if matches!(which - FIRST, 0 | 2 | 10 | 11 | 15) == dark { 0.72 } else { 0.0 }
}

/// Où est le sujet principal de chaque décor (0 gauche, 0.5 milieu, 1 droite), pour cadrer les affiches.
pub fn focus(which: u8) -> f32 {
    match which.checked_sub(FIRST) {
        Some(n) => [
            0.74, // Super Mario 64 : Wing Mario à droite
            0.74, // The Legend of Zelda : Link 1986 à droite
            0.66, // Sonic : Sonic & amis au centre-droit
            0.75, // Metal Gear Solid : Solid Snake à droite
            0.72, // Alundra : Alundra à droite
            0.74, // Ocarina of Time : Link adulte à droite
            0.66, // Final Fantasy VII : Cloud devant Midgar
            0.72, // Chrono Trigger : équipe Toriyama à droite
            0.75, // Super Metroid : Samus Aran à droite
            0.58, // Castlevania: SotN : Alucard au centre-droit
            0.72, // Pokémon : Dracaufeu & Pikachu à droite
            0.74, // Kirby : Kirby sur Étoile Warp à droite
            0.74, // Donkey Kong Country : DK & Diddy à droite
            0.5,  // Silent Hill : rue dans la brume
            0.72, // Pac-Man : Pac-Man à droite
            0.54, // Minecraft : Steve & Alex au centre
        ][n as usize % COUNT as usize],
        None => 0.8,
    }
}

fn shape(p: &Painter, points: &[(f32, f32)], c: Pos2, s: f32, color: Color32) {
    p.add(Shape::convex_polygon(points.iter().map(|(x, y)| c + vec2(*x, *y) * s).collect(), color, Stroke::NONE));
}

/// Une vignette douce sur les bords pour mettre l'interface et le décor en valeur.
fn vignette(p: &Painter, r: Rect, color: Color32) {
    let (mut mesh, inside) = (Mesh::default(), r.shrink2(r.size() * vec2(0.18, 0.24)));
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

/// Petits effets vivants posés par-dessus les visuels officiels (étoiles, braises, radar Soliton, fées, Rivière de la Vie, chauves-souris…).
fn living_overlay(p: &Painter, r: Rect, time: f32, idx: usize, k: f32) {
    let at = |x: f32, y: f32| r.min + vec2(x, y) * r.size();
    let white = |a: f32| Color32::WHITE.gamma_multiply(a);
    let drift = |n: usize, speed: f32| (luck(n, 1.0) + time * speed * (0.6 + luck(n, 4.0))).rem_euclid(1.0) * 1.3 - 0.15;
    match idx {
        // Super Mario 64 : poussières d'Étoiles dorées.
        0 => {
            for n in 0..12 {
                let y = 0.72 - (luck(n, 2.0) + time * 0.018 * (0.5 + luck(n, 4.0))).rem_euclid(0.72);
                let x = luck(n, 1.0) + 0.015 * (time * 0.7 + n as f32).sin();
                let a = 0.28 + 0.48 * (time * 2.2 + n as f32).sin().abs();
                star(p, at(x, y), (4.5 + 3.5 * luck(n, 3.0)) * k, time * 0.5 + n as f32, rgb(255, 226, 92).gamma_multiply(a));
            }
        }
        // The Legend of Zelda (1986) : braises dorées de donjon.
        1 => {
            for n in 0..18 {
                let y = 0.9 - (luck(n, 2.0) + time * 0.04 * (0.5 + luck(n, 4.0))).rem_euclid(0.7);
                let x = 0.45 + 0.48 * luck(n, 1.0) + 0.02 * (time * 1.4 + n as f32).sin();
                let a = 0.35 + 0.55 * (time * 3.0 + n as f32).sin().abs();
                p.circle_filled(at(x, y), (1.8 + 1.8 * luck(n, 3.0)) * k, rgb(255, 196, 86).gamma_multiply(a));
            }
        }
        // Sonic : éclats de soleil dorés.
        2 => {
            for n in 0..10 {
                let c = at(0.2 + 0.7 * luck(n, 1.0), 0.25 + 0.55 * luck(n, 2.0));
                let blink = (time * 2.6 + n as f32 * 1.9).sin().max(0.0).powi(3);
                if blink > 0.05 {
                    star(p, c, (6.0 + 5.0 * luck(n, 3.0)) * k, 0.0, rgb(255, 244, 160).gamma_multiply(0.85 * blink));
                }
            }
        }
        // Metal Gear Solid : balayage radar Soliton + neige de Shadow Moses.
        3 => {
            let radar = at(0.735, 0.5);
            let green = rgb(72, 236, 168);
            let sweep = time * 0.85;
            p.line_segment([radar, radar + Vec2::angled(sweep) * 280.0 * k], Stroke::new(1.8 * k, green.gamma_multiply(0.45)));
            for n in 0..34 {
                let y = (luck(n, 2.0) + time * 0.09 * (0.6 + luck(n, 4.0))).rem_euclid(1.0);
                let x = (luck(n, 1.0) + time * 0.045 * (0.6 + luck(n, 3.0))).rem_euclid(1.0);
                let c = at(x, y);
                p.line_segment([c, c + vec2(4.0, 8.0) * k], Stroke::new((1.2 * k).max(0.7), white(0.16 + 0.24 * luck(n, 5.0))));
            }
        }
        // Alundra : lucarnes oniriques améthyste & or qui flottent.
        4 => {
            for n in 0..22 {
                let y = 1.0 - (luck(n, 2.0) + time * 0.02 * (0.5 + luck(n, 4.0))).rem_euclid(1.0);
                let x = luck(n, 1.0) + 0.025 * (time * 0.6 + n as f32).sin();
                let c = at(x, y);
                let col = if n % 2 == 0 { rgb(198, 146, 255) } else { rgb(255, 214, 126) };
                let pulse = 0.4 + 0.6 * (time * 1.6 + n as f32).sin().abs();
                glow(p, c, (12.0 + 10.0 * luck(n, 3.0)) * k, col.gamma_multiply(0.28 * pulse));
                p.circle_filled(c, 2.2 * k, white(0.8 * pulse));
            }
        }
        // Ocarina of Time : fées Navi (cyan) et Tatl (or) ailées.
        5 => {
            for n in 0..8 {
                let t = time * 0.25 * (0.6 + luck(n, 4.0)) + n as f32 * 1.7;
                let fc = at(luck(n, 1.0) + 0.06 * t.sin(), 0.3 + 0.55 * luck(n, 2.0) + 0.05 * (t * 1.6).cos());
                let col = if n % 2 == 0 { rgb(146, 242, 255) } else { rgb(255, 232, 136) };
                glow(p, fc, 22.0 * k, col.gamma_multiply(0.6));
                let flap = 0.4 + 0.6 * (time * 14.0 + n as f32).sin().abs();
                for side in [-1.0f32, 1.0] {
                    p.add(Shape::ellipse_filled(fc + vec2(side * 5.5 * flap, -2.0) * k, vec2(5.5 * flap, 2.6) * k, white(0.65)));
                }
                p.circle_filled(fc, 2.8 * k, white(0.95));
            }
        }
        // Final Fantasy VII : particules montantes de la Rivière de la Vie (Lifestream).
        6 => {
            for n in 0..32 {
                let y = 1.05 - (luck(n, 2.0) + time * 0.045 * (0.5 + luck(n, 4.0))).rem_euclid(1.1);
                let x = luck(n, 1.0) + 0.03 * (time * 0.8 + y * 9.0 + n as f32).sin();
                let c = at(x, y);
                let s = (1.8 + 2.8 * luck(n, 3.0)) * k;
                glow(p, c, s * 5.5, rgb(76, 246, 188).gamma_multiply(0.32));
                p.circle_filled(c, s, rgb(196, 255, 232).gamma_multiply(0.85));
            }
        }
        // Chrono Trigger : poussières temporelles bleues & dorées.
        7 => {
            for n in 0..20 {
                let a = time * 0.3 * (0.5 + luck(n, 3.0)) + n as f32 * 1.4;
                let c = at(luck(n, 1.0) + 0.025 * a.cos(), luck(n, 2.0) + 0.025 * a.sin());
                let col = if n % 3 == 0 { rgb(255, 218, 128) } else { rgb(138, 226, 255) };
                let blink = 0.35 + 0.65 * (time * 1.8 + n as f32).sin().abs();
                p.circle_filled(c, (1.8 + 2.2 * luck(n, 4.0)) * k, col.gamma_multiply(0.75 * blink));
            }
        }
        // Super Metroid : pluie acide de Crateria.
        8 => {
            for n in 0..34 {
                let y = (luck(n, 2.0) + time * 0.28 * (0.8 + luck(n, 4.0))).rem_euclid(1.0);
                let x = (luck(n, 1.0) - y * 0.09).rem_euclid(1.0);
                let rc = at(x, y);
                p.line_segment([rc, rc + vec2(-4.0, 18.0) * k], Stroke::new(1.1 * k, rgb(146, 236, 224).gamma_multiply(0.2)));
            }
        }
        // Castlevania: SotN : chauves-souris traversant la nuit.
        9 => {
            let dark = rgb(16, 6, 18);
            for n in 0..8 {
                let bc = at(1.15 - drift(n, 0.02) * 0.99, 0.14 + 0.45 * luck(n, 2.0)) + vec2(0.0, 14.0 * k * (time * 1.4 + n as f32).sin());
                let (s, flap) = ((8.0 + 9.0 * luck(n, 3.0)) * k, (time * 9.0 + n as f32 * 1.9).sin());
                for side in [-1.0, 1.0] {
                    shape(p, &[(0.0, -0.1), (side * 0.9, -0.55 - 0.5 * flap), (side * 0.85, 0.05 - 0.3 * flap), (side * 0.4, 0.22)], bc, s, dark);
                    shape(p, &[(side * 0.9, -0.55 - 0.5 * flap), (side * 1.7, -0.2 + 0.4 * flap), (side * 0.85, 0.05 - 0.3 * flap)], bc, s, dark);
                }
                p.circle_filled(bc, s * 0.22, dark);
            }
        }
        // Pokémon : braises et étincelles légères.
        10 => {
            for n in 0..16 {
                let x = (luck(n, 1.0) + time * 0.014 * (0.6 + luck(n, 4.0))).rem_euclid(1.0);
                let y = 0.35 + 0.55 * luck(n, 2.0) + 0.02 * (time * 1.1 + n as f32).sin();
                let col = if n % 2 == 0 { rgb(255, 198, 72) } else { rgb(255, 120, 82) };
                p.circle_filled(at(x, y), (2.0 + 1.8 * luck(n, 3.0)) * k, col.gamma_multiply(0.55));
            }
        }
        // Kirby : étoiles pastel scintillantes.
        11 => {
            for n in 0..14 {
                let c = at(drift(n + 8, 0.005), 0.08 + 0.6 * luck(n, 2.0));
                let blink = 0.4 + 0.6 * (time * 2.0 + n as f32).sin().abs();
                star(p, c, (5.0 + 5.0 * luck(n, 3.0)) * k, time * 0.4 + n as f32, rgb(255, 240, 146).gamma_multiply(0.8 * blink));
            }
        }
        // Donkey Kong Country : poussières dorées dans la jungle.
        12 => {
            for n in 0..18 {
                let y = (luck(n, 2.0) + time * 0.015 * (0.5 + luck(n, 4.0))).rem_euclid(1.0);
                let x = luck(n, 1.0) + 0.02 * (time * 0.5 + n as f32).sin();
                p.circle_filled(at(x, y), (1.8 + 2.2 * luck(n, 3.0)) * k, rgb(255, 232, 146).gamma_multiply(0.5));
            }
        }
        // Silent Hill : cendres qui tombent lentement dans le brouillard.
        13 => {
            for n in 0..32 {
                let y = (luck(n, 2.0) + time * 0.03 * (0.5 + luck(n, 4.0))).rem_euclid(1.0);
                let x = (luck(n, 1.0) + 0.025 * (time * 0.6 + n as f32).sin()).rem_euclid(1.0);
                p.circle_filled(at(x, y), (1.4 + 2.0 * luck(n, 3.0)) * k, white(0.28 + 0.35 * luck(n, 5.0)));
            }
        }
        // Pac-Man : éclats néon arcade.
        14 => {
            for n in 0..12 {
                let c = at(0.1 + 0.8 * luck(n, 1.0), 0.15 + 0.7 * luck(n, 2.0));
                let blink = (time * 3.0 + n as f32 * 1.7).sin().max(0.0).powi(2);
                p.circle_filled(c, (2.2 + 2.4 * luck(n, 3.0)) * k, rgb(255, 224, 72).gamma_multiply(0.65 * blink));
            }
        }
        // Minecraft : petits pixels dorés flottants.
        _ => {
            for n in 0..14 {
                let y = 0.85 - (luck(n, 2.0) + time * 0.022 * (0.5 + luck(n, 4.0))).rem_euclid(0.8);
                let x = luck(n, 1.0);
                let s = (3.5 + 2.5 * luck(n, 3.0)) * k;
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(s, s)), 0.0, rgb(255, 250, 186).gamma_multiply(0.45));
            }
        }
    }
}

/// Un logo du joueur, le plus grand possible dans `r`, contre son bord gauche, avec son ombre.
fn mark(p: &Painter, r: Rect, idx: usize, small: bool, low: bool) {
    let Some(tex) = own(idx).and_then(|o| texture(p.ctx(), o.logo.as_ref()?, small)) else { return };
    let nat = tex.resolution_vec2();
    let size = nat * (r.width() / nat.x).min(r.height() / nat.y).max(0.0);
    let at = Rect::from_min_size(if low { pos2(r.left(), r.center().y - size.y / 2.0) } else { r.min }, size);
    ui::picture(p, at.translate(vec2(1.5, 2.5)), 0.0, tex.id(), ui::FULL, Color32::from_black_alpha(120));
    ui::picture(p, at, 0.0, tex.id(), ui::FULL, Color32::WHITE);
}

/// Le logo du thème porté, dans la place libre `r` à gauche de la barre du bas.
pub fn sign(p: &Painter, r: Rect, which: u8) {
    if shown(which) && r.width() > 60.0 && r.height() > 20.0 {
        mark(p, r, (which - FIRST) as usize, true, true);
    }
}

pub fn scene(p: &Painter, r: Rect, time: f32, which: u8) {
    let idx = (which.saturating_sub(FIRST) as usize) % COUNT as usize;
    let k = (r.width() / 1200.0).min(r.height() / 560.0).clamp(0.16, 1.4);
    let small = k < 0.4;
    let lean: Vec2 = if small { Vec2::ZERO } else { p.ctx().data(|d| d.get_temp(Id::unique(mondes::LEAN))).unwrap_or_default() };
    match own(idx).and_then(|o| texture(p.ctx(), o.art.as_ref()?, small)) {
        Some(tex) => {
            let dest = if small { r } else { framed(r, focus(which)).translate(-lean * 14.0 * k) };
            ui::picture(p, dest, 0.0, tex.id(), style::fill(tex.resolution_vec2(), dest.size()), Color32::WHITE);
        }
        None => drawn(p, r, time, idx, k, lean),
    }
    if !small {
        living_overlay(p, r, time, idx, k);
        if !matches!(idx, 0 | 2 | 10 | 11 | 15) {
            vignette(p, r, Color32::from_black_alpha(95));
        }
    } else {
        // Une affiche ne montre qu'un morceau du décor : le logo se met dans ce morceau, ou pas du tout.
        let (left, right) = (r.left().max(p.clip_rect().left()), r.right().min(p.clip_rect().right()));
        if right - left >= 140.0 {
            mark(p, Rect::from_min_size(pos2(left + 10.0, r.top() + 8.0), vec2(right - left, r.height()) * vec2(0.48, 0.42)), idx, true, false);
        }
    }
}

/// L'image agrandie juste assez pour que son sujet, à `focus` de sa largeur, vienne dans la place que les jeux lui laissent.
fn framed(r: Rect, focus: f32) -> Rect {
    let zoom = (0.81 / focus).clamp(1.06, 1.2);
    let size = r.size() * zoom;
    let left = (r.width() * 0.81 - focus * size.x).clamp(r.width() - size.x, 0.0);
    Rect::from_min_size(r.min + vec2(left, (r.height() - size.y) * 0.3), size).expand2(r.size() * 0.026)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_scene_draws_at_any_size_with_parallax() {
        let ctx = eframe::egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.data_mut(|d| d.insert_temp(Id::unique(mondes::LEAN), vec2(0.5, -0.5)));
            for which in FIRST..FIRST + COUNT {
                for size in [vec2(120.0, 90.0), vec2(1280.0, 720.0), vec2(3840.0, 2160.0)] {
                    scene(ui.painter(), Rect::from_min_size(Pos2::ZERO, size), 42.5, which);
                }
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn a_player_gives_a_picture_a_logo_and_a_name() {
        let all = sorted(["03 Mon jeu.jpg", "03 Mon jeu.PNG", "99 Trop loin.jpg", "sans numéro.jpg", "04 Logo seul.png"].iter().map(PathBuf::from));
        assert!(all[3].art.is_some() && all[3].logo.is_some() && all[3].title == "Mon jeu");
        assert!(all[4].art.is_none() && all.iter().filter(|o| o.art.is_some()).count() == 1);
        // L'image couvre toujours l'écran, même penchée.
        let r = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        for f in (0..=10).map(|n| n as f32 / 10.0) {
            assert!(framed(r, f.max(0.01)).contains_rect(r.expand(14.0)), "{f}");
        }
    }
}
