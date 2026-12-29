//! Les habillages d'interface : chaque thème de jeu transforme les panneaux, les boutons, les couleurs de police,
//! les icônes du dock, les tuiles d'action, le curseur de la souris et l'atmosphère de l'écran.
use crate::{
    consoles, decors, mondes, univers,
    pass::star,
    ui::{self, INK, Icon, Kind, Pal, gradient},
};
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Skin {
    #[default]
    Standard,
    /// Super Mario 64 : cadres de tableaux dorés du château de Peach, rivets étoilés et reliefs N64.
    Paint64,
    /// The Legend of Zelda (NES) : boîtes 8-bit à coins pixelisés, bordure or sur fond noir de donjon.
    Nes8Bit,
    /// Sonic the Hedgehog (Mega Drive) : panneaux biseautés façon carte-titre SEGA, bandes bleu et or.
    MegaDrive,
    /// Metal Gear Solid (Solid Snake) : fenêtres tactiques chanfreinées du Codec, fil vert phosphore et radar.
    Codec,
    /// Alundra (PS1) : fenêtres RPG bleu nuit profond à double filigrane argent/or et losanges oniriques.
    DreamStone,
    /// Zelda: Ocarina of Time : dalles translucides du Temple du Temps, losanges hyliens dorés.
    Ocarina,
    /// Final Fantasy VII : l'emblématique fenêtre bleue dégradée à bordure argentée et éclats Mako.
    Mako,
    /// Chrono Trigger : cadre saphir 16-bit avec rivets d'horlogerie en laiton.
    Chrono,
    /// Super Metroid : plaques de visière Chozo inclinées et repères télémétriques.
    Zebes,
    /// Castlevania: SotN : velours sombre, double bordure gothique cramoisie/argent et pointes forgées.
    Gothic,
    /// Pokémon : cadre double PokéGear net avec liseré rouge/or.
    PokeGear,
    /// Kirby : panneaux bonbon très arrondis à double contour crème et reflet brillant.
    Dreamland,
    /// Donkey Kong Country : planches de bois tropical sculptées à clous de laiton.
    Jungle,
    /// Silent Hill : plaques sombres voilées de brume, bordure rouillée et grain de pellicule.
    SilentFog,
    /// Pac-Man / Arcade : borne noire à double tube néon lumineux et lignes CRT.
    ArcadeCRT,
    /// Minecraft : dalles de pierre biseautées à arêtes franches (clair haut-gauche, ombre bas-droite).
    Voxel,
    /// Wii / Wii U / 3DS : verre brillant lumineux à reflet supérieur et liseré cyan.
    WiiGlass,
    /// Game Boy : écran matriciel quatre verts et cadre pixelisé.
    GameBoyLcd,
    /// Atelier de cuivre : plaques rivetées en cuivre et laiton.
    Steampunk,
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Un octogone chanfreiné : coins coupés à 45°, typique des HUD tactiques et 16-bit.
fn chamfer(r: Rect, cut: f32) -> Vec<Pos2> {
    let c = cut.min(r.width() * 0.25).min(r.height() * 0.42);
    vec![
        pos2(r.left() + c, r.top()),
        pos2(r.right() - c, r.top()),
        pos2(r.right(), r.top() + c),
        pos2(r.right(), r.bottom() - c),
        pos2(r.right() - c, r.bottom()),
        pos2(r.left() + c, r.bottom()),
        pos2(r.left(), r.bottom() - c),
        pos2(r.left(), r.top() + c),
    ]
}

fn fill_chamfer(p: &Painter, r: Rect, cut: f32, fill: Color32, stroke: Stroke) {
    let pts = chamfer(r, cut);
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    if stroke.width > 0.0 {
        p.add(Shape::closed_line(pts, stroke));
    }
}

/// Un losange centré en `c`.
fn diamond(p: &Painter, c: Pos2, s: f32, color: Color32) {
    p.add(Shape::convex_polygon(
        vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)],
        color,
        Stroke::NONE,
    ));
}

/// Une bordure pixelisée 8-bit avec encoches dans les quatre coins.
fn pixel_box(p: &Painter, r: Rect, fill: Color32, outer: Color32, inner: Color32) {
    let px = 3.0;
    let body = r.shrink(px);
    p.rect_filled(body, 0.0, fill);
    p.rect_filled(Rect::from_min_max(pos2(r.left() + px, r.top()), pos2(r.right() - px, r.top() + px)), 0.0, outer);
    p.rect_filled(Rect::from_min_max(pos2(r.left() + px, r.bottom() - px), pos2(r.right() - px, r.bottom())), 0.0, outer);
    p.rect_filled(Rect::from_min_max(pos2(r.left(), r.top() + px), pos2(r.left() + px, r.bottom() - px)), 0.0, outer);
    p.rect_filled(Rect::from_min_max(pos2(r.right() - px, r.top() + px), pos2(r.right(), r.bottom() - px)), 0.0, outer);
    for corner in [
        pos2(r.left() + px, r.top() + px),
        pos2(r.right() - 2.0 * px, r.top() + px),
        pos2(r.left() + px, r.bottom() - 2.0 * px),
        pos2(r.right() - 2.0 * px, r.bottom() - 2.0 * px),
    ] {
        p.rect_filled(Rect::from_min_size(corner, vec2(px, px)), 0.0, outer);
    }
    p.rect_stroke(body.shrink(1.5), 0.0, Stroke::new(1.5, inner), StrokeKind::Inside);
}

/// Dalle biseautée à la Minecraft / bloc 16-bit : arêtes claires en haut à gauche, sombres en bas à droite.
fn bevel_box(p: &Painter, r: Rect, base: Color32, light: Color32, dark: Color32, outline: Color32, thick: f32) {
    let t = thick.min(r.width() * 0.2).min(r.height() * 0.25);
    let i = r.shrink(t);
    let mut mesh = Mesh::default();
    let (a, b, c, d) = (r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom());
    consoles::quad(&mut mesh, [a, b, i.right_top(), i.left_top()], light);
    consoles::quad(&mut mesh, [a, i.left_top(), i.left_bottom(), d], light.lerp_to_gamma(base, 0.25));
    consoles::quad(&mut mesh, [b, c, i.right_bottom(), i.right_top()], dark.lerp_to_gamma(base, 0.25));
    consoles::quad(&mut mesh, [d, i.left_bottom(), i.right_bottom(), c], dark);
    consoles::quad(&mut mesh, [i.left_top(), i.right_top(), i.right_bottom(), i.left_bottom()], base);
    p.add(Shape::mesh(mesh));
    p.rect_stroke(r, 0.0, Stroke::new(1.5, outline), StrokeKind::Inside);
}

/// Lignes fines de balayage (CRT / Codec) dans `r`.
fn scanlines(p: &Painter, r: Rect, step: f32, color: Color32) {
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    let count = ((r.height() / step) as i32).min(420);
    if count <= 0 {
        return;
    }
    let mut mesh = Mesh::default();
    for n in 0..count {
        let y = r.top() + n as f32 * step;
        consoles::quad(&mut mesh, [pos2(r.left(), y), pos2(r.right(), y), pos2(r.right(), y + 1.0), pos2(r.left(), y + 1.0)], color);
    }
    p.add(Shape::mesh(mesh));
}

/// Petite icône en grille de pixels centrée en `c`.
fn pixels(p: &Painter, c: Pos2, s: f32, rows: &[&str], color: Color32) {
    let h = rows.len() as f32;
    let w = rows.first().map_or(1, |r| r.len()) as f32;
    let px = (2.0 * s / w.max(h)).max(1.2);
    for (row, line) in rows.iter().enumerate() {
        for (col, ch) in line.bytes().enumerate() {
            if ch == b'X' {
                let at = c + vec2((col as f32 - w / 2.0) * px, (row as f32 - h / 2.0) * px);
                p.rect_filled(Rect::from_min_size(at, vec2(px + 0.2, px + 0.2)), 0.0, color);
            }
        }
    }
}

/// Un petit engrenage stylisé pour les icônes de réglages.
fn mini_gear(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let line = Stroke::new(s * 0.22, color);
    p.circle_stroke(c, s * 0.62, line);
    for i in 0..8 {
        let dir = Vec2::angled(TAU * i as f32 / 8.0);
        p.line_segment([c + dir * s * 0.65, c + dir * s * 1.02], Stroke::new(s * 0.24, color));
    }
    p.circle_filled(c, s * 0.22, color);
}

/// Une épée stylisée en diagonale.
fn sword(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * s;
    p.line_segment([at(-0.78, 0.78), at(0.82, -0.82)], Stroke::new(s * 0.24, color));
    p.line_segment([at(-0.62, 0.14), at(-0.14, 0.62)], Stroke::new(s * 0.22, color));
    p.circle_filled(at(-0.84, 0.84), s * 0.18, color);
}

/// Une clé stylisée (château, donjon, gothique).
fn key_icon(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * s;
    let line = Stroke::new(s * 0.19, color);
    p.circle_stroke(at(-0.46, 0.0), s * 0.42, line);
    p.line_segment([at(-0.04, 0.0), at(0.95, 0.0)], line);
    p.line_segment([at(0.55, 0.0), at(0.55, 0.42)], line);
    p.line_segment([at(0.88, 0.0), at(0.88, 0.34)], line);
}

impl Skin {
    /// Depuis un identifiant numérique enregistré dans `Style::skin` (0 = automatique selon le décor).
    pub fn from_id(id: u8) -> Option<Skin> {
        Some(match id {
            1 => Skin::Paint64,
            2 => Skin::Nes8Bit,
            3 => Skin::MegaDrive,
            4 => Skin::Codec,
            5 => Skin::DreamStone,
            6 => Skin::Ocarina,
            7 => Skin::Mako,
            8 => Skin::Chrono,
            9 => Skin::Zebes,
            10 => Skin::Gothic,
            11 => Skin::PokeGear,
            12 => Skin::Dreamland,
            13 => Skin::Jungle,
            14 => Skin::SilentFog,
            15 => Skin::ArcadeCRT,
            16 => Skin::Voxel,
            17 => Skin::WiiGlass,
            18 => Skin::GameBoyLcd,
            19 => Skin::Steampunk,
            _ => return None,
        })
    }

    /// Depuis un nom lisible dans le `pack.json` d'un pack Kame (`.ibxpack`).
    pub fn parse_id(name: &str) -> u8 {
        match name.trim().to_ascii_lowercase().as_str() {
            "paint64" | "mario64" | "n64" => 1,
            "nes" | "nes8bit" | "8bit" | "zelda" | "zelda1" => 2,
            "megadrive" | "genesis" | "sonic" | "16bit" => 3,
            "codec" | "mgs" | "snake" | "tactical" => 4,
            "dreamstone" | "alundra" | "rpg" | "ps1" => 5,
            "ocarina" | "temple" | "gamecube" => 6,
            "mako" | "ff7" | "ps2" => 7,
            "chrono" | "snes" => 8,
            "zebes" | "metroid" | "visor" => 9,
            "gothic" | "castlevania" => 10,
            "pokegear" | "pokemon" => 11,
            "dreamland" | "kirby" | "pastel" => 12,
            "jungle" | "dkc" | "wood" => 13,
            "silentfog" | "silenthill" | "fog" => 14,
            "arcade" | "arcadecrt" | "crt" | "pacman" | "neon" => 15,
            "voxel" | "minecraft" | "stone" => 16,
            "wii" | "wiiu" | "3ds" | "wiiglass" | "aero" => 17,
            "gameboy" | "gb" | "lcd" => 18,
            "steampunk" | "copper" => 19,
            _ => 0,
        }
    }

    /// L'habillage associé au décor actif ; `Standard` pour les fonds ordinaires.
    pub fn of(scene: u8) -> Skin {
        if scene == 15 {
            return Skin::ArcadeCRT;
        }
        if (mondes::FIRST..mondes::FIRST + mondes::COUNT).contains(&scene) {
            return match scene - mondes::FIRST {
                0 => Skin::Ocarina,
                1 => Skin::DreamStone,
                2 => Skin::WiiGlass,
                _ => Skin::Steampunk,
            };
        }
        if (univers::FIRST..univers::FIRST + univers::COUNT).contains(&scene) {
            return match scene - univers::FIRST {
                0 => Skin::Paint64,
                1 => Skin::Nes8Bit,
                2 => Skin::MegaDrive,
                3 => Skin::Codec,
                4 => Skin::DreamStone,
                5 => Skin::Ocarina,
                6 => Skin::Mako,
                7 => Skin::Chrono,
                8 => Skin::Zebes,
                9 => Skin::Gothic,
                10 => Skin::PokeGear,
                11 => Skin::Dreamland,
                12 => Skin::Jungle,
                13 => Skin::SilentFog,
                14 => Skin::ArcadeCRT,
                _ => Skin::Voxel,
            };
        }
        if (consoles::FIRST..consoles::FIRST + consoles::COUNT).contains(&scene) {
            return match scene - consoles::FIRST {
                0..=2 | 10 | 11 => Skin::WiiGlass,
                4 => Skin::Ocarina,
                5 => Skin::Paint64,
                6 => Skin::Chrono,
                7 => Skin::GameBoyLcd,
                8 => Skin::Mako,
                _ => Skin::Standard,
            };
        }
        Skin::Standard
    }

    /// Le nom de l'habillage, affiché dans les fiches de thèmes.
    pub fn label(self) -> &'static str {
        match self {
            Skin::Standard => later!("Verre"),
            Skin::Paint64 => later!("Tableau 64"),
            Skin::Nes8Bit => later!("Pixel 8-bit"),
            Skin::MegaDrive => later!("Arcade 16-bit"),
            Skin::Codec => later!("Codec tactique"),
            Skin::DreamStone => later!("Fenêtre RPG"),
            Skin::Ocarina => later!("Temple sacré"),
            Skin::Mako => later!("Fenêtre bleue"),
            Skin::Chrono => later!("Horloge 16-bit"),
            Skin::Zebes => later!("Visière"),
            Skin::Gothic => later!("Gothique"),
            Skin::PokeGear => later!("Carnet rouge"),
            Skin::Dreamland => later!("Pastel"),
            Skin::Jungle => later!("Bois sculpté"),
            Skin::SilentFog => later!("Brume"),
            Skin::ArcadeCRT => later!("Borne néon"),
            Skin::Voxel => later!("Pierre taillée"),
            Skin::WiiGlass => later!("Verre brillant"),
            Skin::GameBoyLcd => later!("Écran matriciel"),
            Skin::Steampunk => later!("Cuivre riveté"),
        }
    }

    /// Adapte les couleurs de police (`text`, `muted`) et les surfaces au langage visuel du thème,
    /// en garantissant toujours un contraste fort et parfaitement lisible.
    pub fn tune_pal(self, mut pal: Pal) -> Pal {
        match (self, pal.dark) {
            (Skin::Paint64, false) => {
                pal.text = rgb(24, 34, 72);
                pal.muted = rgb(58, 74, 118);
                pal.glass = rgba(248, 250, 255, 226);
                pal.plate = [rgb(255, 252, 244), rgb(238, 236, 224)];
            }
            (Skin::Nes8Bit, true) => {
                pal.text = rgb(255, 244, 212);
                pal.muted = rgb(222, 200, 138);
                pal.plate = [rgb(28, 26, 42), rgb(16, 16, 26)];
            }
            (Skin::MegaDrive, false) => {
                pal.text = rgb(14, 34, 86);
                pal.muted = rgb(36, 68, 132);
                pal.glass = rgba(238, 248, 255, 228);
                pal.plate = [rgb(248, 252, 255), rgb(224, 238, 252)];
            }
            (Skin::Codec, true) => {
                pal.text = rgb(212, 255, 236);
                pal.muted = rgb(134, 220, 186);
                pal.plate = [rgb(14, 46, 38), rgb(8, 30, 24)];
            }
            (Skin::DreamStone, true) => {
                pal.text = rgb(246, 238, 255);
                pal.muted = rgb(198, 182, 236);
                pal.plate = [rgb(40, 32, 92), rgb(24, 18, 58)];
            }
            (Skin::Ocarina, true) => {
                pal.text = rgb(252, 246, 224);
                pal.muted = rgb(186, 218, 198);
                pal.plate = [rgb(26, 62, 54), rgb(14, 40, 36)];
            }
            (Skin::Mako, true) => {
                pal.text = rgb(244, 250, 255);
                pal.muted = rgb(174, 206, 238);
                pal.plate = [rgb(22, 54, 142), rgb(10, 24, 78)];
            }
            (Skin::Chrono, true) => {
                pal.text = rgb(246, 248, 255);
                pal.muted = rgb(176, 210, 234);
                pal.plate = [rgb(22, 58, 90), rgb(12, 34, 58)];
            }
            (Skin::Zebes, true) => {
                pal.text = rgb(224, 252, 246);
                pal.muted = rgb(140, 210, 200);
                pal.plate = [rgb(18, 48, 56), rgb(10, 30, 38)];
            }
            (Skin::Gothic, true) => {
                pal.text = rgb(252, 236, 238);
                pal.muted = rgb(214, 174, 180);
                pal.plate = [rgb(68, 20, 38), rgb(38, 10, 24)];
            }
            (Skin::PokeGear, false) => {
                pal.text = rgb(30, 36, 56);
                pal.muted = rgb(78, 88, 114);
                pal.glass = rgba(252, 252, 255, 226);
            }
            (Skin::Dreamland, false) => {
                pal.text = rgb(70, 28, 62);
                pal.muted = rgb(118, 62, 104);
                pal.glass = rgba(255, 246, 252, 224);
            }
            (Skin::Jungle, true) => {
                pal.text = rgb(255, 244, 218);
                pal.muted = rgb(220, 196, 148);
                pal.plate = [rgb(78, 48, 26), rgb(48, 30, 16)];
            }
            (Skin::SilentFog, true) => {
                pal.text = rgb(238, 230, 218);
                pal.muted = rgb(216, 206, 192);
                pal.plate = [rgb(50, 46, 44), rgb(32, 30, 28)];
            }
            (Skin::ArcadeCRT, true) => {
                pal.text = rgb(252, 250, 234);
                pal.muted = rgb(156, 186, 248);
                pal.plate = [rgb(18, 22, 60), rgb(10, 12, 36)];
            }
            (Skin::Voxel, false) => {
                pal.text = rgb(28, 30, 32);
                pal.muted = rgb(68, 72, 76);
                pal.plate = [rgb(220, 220, 218), rgb(196, 196, 194)];
            }
            (Skin::GameBoyLcd, false) => {
                pal.text = rgb(18, 46, 20);
                pal.muted = rgb(44, 78, 32);
                pal.plate = [rgb(202, 222, 124), rgb(174, 198, 94)];
            }
            (Skin::Steampunk, true) => {
                pal.text = rgb(254, 242, 220);
                pal.muted = rgb(218, 188, 146);
            }
            _ => {}
        }
        pal
    }

    /// Peint un panneau (verre, barre du haut, dock, fenêtre) avec la matière du thème.
    pub fn panel(self, p: &Painter, rect: Rect, radius: f32, pal: &Pal, shadow: impl Fn(&Painter, Rect, f32, u8)) {
        match self {
            Skin::Standard => {
                shadow(p, rect, radius, 12);
                p.rect_filled(rect, radius, pal.glass);
                p.rect_stroke(rect, radius, Stroke::new(1.5, pal.edge), StrokeKind::Inside);
            }
            Skin::Paint64 => {
                let r = radius.min(14.0);
                shadow(p, rect, r, 14);
                p.rect_filled(rect, r, pal.glass);
                p.rect_stroke(rect, r, Stroke::new(3.0, rgb(216, 166, 56)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.2, rgb(255, 232, 140).gamma_multiply(0.85)), StrokeKind::Inside);
                if rect.width() > 110.0 && rect.height() > 54.0 {
                    for c in [rect.left_top() + vec2(12.0, 12.0), rect.right_top() + vec2(-12.0, 12.0), rect.left_bottom() + vec2(12.0, -12.0), rect.right_bottom() + vec2(-12.0, -12.0)] {
                        star(p, c, 4.5, 0.0, rgb(255, 214, 76));
                    }
                }
            }
            Skin::Nes8Bit => {
                shadow(p, rect, 0.0, 8);
                let fill = rgba(10, 12, 18, 232);
                pixel_box(p, rect, fill, rgb(236, 198, 92), rgb(118, 176, 86).gamma_multiply(0.65));
            }
            Skin::MegaDrive => {
                let cut = radius.min(14.0);
                shadow(p, rect, cut * 0.6, 12);
                let fill = if pal.dark { rgba(14, 26, 62, 214) } else { rgba(240, 248, 255, 232) };
                fill_chamfer(p, rect, cut, fill, Stroke::new(2.2, rgb(40, 122, 238)));
                p.line_segment([pos2(rect.left() + cut, rect.top() + 3.0), pos2(rect.right() - cut, rect.top() + 3.0)], Stroke::new(2.5, rgb(252, 206, 56)));
            }
            Skin::Codec => {
                let cut = radius.min(12.0);
                let fill = rgba(6, 24, 18, 224);
                let wire = rgb(72, 236, 168);
                fill_chamfer(p, rect, cut, fill, Stroke::new(1.8, wire.gamma_multiply(0.88)));
                scanlines(p, rect.shrink(2.0), 4.0, wire.gamma_multiply(0.06));
                if rect.width() > 90.0 {
                    let b = 10.0;
                    let s = Stroke::new(2.2, rgb(144, 255, 206));
                    for (c, dx, dy) in [
                        (rect.left_top() + vec2(4.0, 4.0), 1.0, 1.0),
                        (rect.right_top() + vec2(-4.0, 4.0), -1.0, 1.0),
                        (rect.left_bottom() + vec2(4.0, -4.0), 1.0, -1.0),
                        (rect.right_bottom() + vec2(-4.0, -4.0), -1.0, -1.0),
                    ] {
                        p.line(vec![c + vec2(dx * b, 0.0), c, c + vec2(0.0, dy * b)], s);
                    }
                }
            }
            Skin::DreamStone => {
                let r = radius.min(12.0);
                shadow(p, rect, r, 14);
                gradient(p, rect, r, [rgba(26, 22, 70, 230), rgba(11, 10, 36, 240)]);
                p.rect_stroke(rect, r, Stroke::new(2.4, rgb(196, 178, 228)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.1, rgb(246, 198, 114).gamma_multiply(0.82)), StrokeKind::Inside);
                if rect.width() > 80.0 && rect.height() > 48.0 {
                    for c in [rect.left_top() + vec2(8.0, 8.0), rect.right_top() + vec2(-8.0, 8.0), rect.left_bottom() + vec2(8.0, -8.0), rect.right_bottom() + vec2(-8.0, -8.0)] {
                        diamond(p, c, 4.2, rgb(248, 204, 120));
                    }
                }
            }
            Skin::Ocarina => {
                let r = radius.min(16.0);
                shadow(p, rect, r, 14);
                gradient(p, rect, r, [rgba(18, 46, 44, 222), rgba(10, 26, 30, 234)]);
                p.rect_stroke(rect, r, Stroke::new(2.0, rgb(232, 196, 98).gamma_multiply(0.88)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.0, rgb(134, 224, 196).gamma_multiply(0.38)), StrokeKind::Inside);
                if rect.width() > 100.0 && rect.height() > 50.0 {
                    for c in [rect.left_top() + vec2(10.0, 10.0), rect.right_top() + vec2(-10.0, 10.0)] {
                        diamond(p, c, 4.0, rgb(252, 218, 114));
                    }
                }
            }
            Skin::Mako => {
                let r = radius.min(8.0);
                shadow(p, rect, r, 12);
                gradient(p, rect, r, [rgba(14, 42, 134, 232), rgba(5, 10, 44, 242)]);
                p.rect_stroke(rect, r, Stroke::new(2.5, rgb(228, 236, 248)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(2.5), (r - 2.0).max(1.0), Stroke::new(1.2, rgb(92, 130, 196)), StrokeKind::Inside);
                if rect.width() > 90.0 && rect.height() > 48.0 {
                    p.circle_filled(rect.right_top() + vec2(-11.0, 11.0), 3.6, rgb(92, 240, 186));
                }
            }
            Skin::Chrono => {
                let r = radius.min(10.0);
                shadow(p, rect, r, 12);
                gradient(p, rect, r, [rgba(16, 48, 76, 230), rgba(10, 24, 48, 240)]);
                p.rect_stroke(rect, r, Stroke::new(2.4, rgb(218, 174, 96)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.0), (r - 2.5).max(1.0), Stroke::new(1.0, rgb(120, 214, 236).gamma_multiply(0.65)), StrokeKind::Inside);
                if rect.width() > 80.0 && rect.height() > 48.0 {
                    for c in [rect.left_top() + vec2(9.0, 9.0), rect.right_top() + vec2(-9.0, 9.0), rect.left_bottom() + vec2(9.0, -9.0), rect.right_bottom() + vec2(-9.0, -9.0)] {
                        p.circle_filled(c, 3.0, rgb(246, 206, 120));
                    }
                }
            }
            Skin::Zebes => {
                let cut = radius.min(12.0);
                fill_chamfer(p, rect, cut, rgba(10, 28, 36, 224), Stroke::new(2.0, rgb(96, 232, 190).gamma_multiply(0.88)));
                p.line_segment([pos2(rect.left() + cut, rect.bottom() - 2.5), pos2(rect.right() - cut, rect.bottom() - 2.5)], Stroke::new(2.0, rgb(252, 146, 76).gamma_multiply(0.8)));
            }
            Skin::Gothic => {
                let r = radius.min(8.0);
                shadow(p, rect, r, 16);
                gradient(p, rect, r, [rgba(46, 12, 26, 230), rgba(16, 6, 16, 242)]);
                p.rect_stroke(rect, r, Stroke::new(2.4, rgb(196, 168, 140)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(4.0), (r - 3.0).max(1.0), Stroke::new(1.2, rgb(224, 72, 82).gamma_multiply(0.82)), StrokeKind::Inside);
                if rect.width() > 100.0 && rect.height() > 48.0 {
                    for c in [rect.left_top() + vec2(10.0, 10.0), rect.right_top() + vec2(-10.0, 10.0), rect.left_bottom() + vec2(10.0, -10.0), rect.right_bottom() + vec2(-10.0, -10.0)] {
                        diamond(p, c, 4.5, rgb(236, 92, 92));
                    }
                }
            }
            Skin::PokeGear => {
                let r = radius.min(18.0);
                shadow(p, rect, r, 10);
                p.rect_filled(rect, r, pal.glass);
                p.rect_stroke(rect, r, Stroke::new(2.6, rgb(234, 76, 76)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.2, if pal.dark { Color32::from_white_alpha(110) } else { rgb(48, 52, 68).gamma_multiply(0.45) }), StrokeKind::Inside);
            }
            Skin::Dreamland => {
                let r = radius.min(26.0);
                shadow(p, rect, r, 10);
                p.rect_filled(rect, r, pal.glass);
                let sheen = Rect::from_min_max(rect.min + vec2(8.0, 3.0), pos2(rect.right() - 8.0, rect.top() + (rect.height() * 0.25).min(18.0)));
                p.rect_filled(sheen, (r * 0.5).max(4.0), Color32::from_white_alpha(if pal.dark { 22 } else { 95 }));
                p.rect_stroke(rect, r, Stroke::new(2.5, rgb(255, 146, 188)), StrokeKind::Inside);
            }
            Skin::Jungle => {
                let r = radius.min(12.0);
                shadow(p, rect, r, 14);
                gradient(p, rect, r, [rgba(68, 42, 22, 232), rgba(40, 24, 14, 242)]);
                p.rect_stroke(rect, r, Stroke::new(2.8, rgb(214, 162, 66)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.0, rgb(120, 186, 72).gamma_multiply(0.55)), StrokeKind::Inside);
                if rect.width() > 90.0 && rect.height() > 48.0 {
                    for c in [rect.left_top() + vec2(10.0, 10.0), rect.right_top() + vec2(-10.0, 10.0), rect.left_bottom() + vec2(10.0, -10.0), rect.right_bottom() + vec2(-10.0, -10.0)] {
                        p.circle_filled(c, 3.2, rgb(244, 198, 84));
                    }
                }
            }
            Skin::SilentFog => {
                let r = radius.min(6.0);
                shadow(p, rect, r, 16);
                gradient(p, rect, r, [rgba(36, 34, 32, 224), rgba(20, 19, 18, 236)]);
                p.rect_stroke(rect, r, Stroke::new(1.6, rgb(156, 98, 68).gamma_multiply(0.88)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(2.5), (r - 2.0).max(0.0), Stroke::new(0.8, Color32::from_white_alpha(26)), StrokeKind::Inside);
            }
            Skin::ArcadeCRT => {
                let r = radius.min(10.0);
                p.rect_filled(rect, r, rgba(5, 6, 18, 232));
                p.rect_stroke(rect, r, Stroke::new(2.4, rgb(56, 104, 255)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(4.0), (r - 3.5).max(2.0), Stroke::new(1.2, pal.accent.gamma_multiply(0.82)), StrokeKind::Inside);
                scanlines(p, rect.shrink(3.0), 4.0, Color32::from_black_alpha(55));
            }
            Skin::Voxel => {
                let (base, light, dark) = if pal.dark {
                    (rgba(52, 52, 58, 236), rgb(94, 94, 102), rgb(26, 26, 30))
                } else {
                    (rgba(218, 218, 216, 238), rgb(248, 248, 246), rgb(134, 134, 132))
                };
                bevel_box(p, rect, base, light, dark, rgb(28, 28, 30), 3.5);
            }
            Skin::WiiGlass => {
                shadow(p, rect, radius, 10);
                p.rect_filled(rect, radius, pal.glass);
                let top = Rect::from_min_max(rect.min + vec2(6.0, 2.0), pos2(rect.right() - 6.0, rect.top() + (rect.height() * 0.32).min(24.0)));
                p.rect_filled(top, (radius * 0.5).max(4.0), Color32::from_white_alpha(if pal.dark { 24 } else { 115 }));
                p.rect_stroke(rect, radius, Stroke::new(1.8, pal.accent.gamma_multiply(0.75)), StrokeKind::Inside);
            }
            Skin::GameBoyLcd => {
                pixel_box(p, rect, rgba(196, 214, 118, 236), rgb(34, 62, 34), rgb(96, 132, 52));
            }
            Skin::Steampunk => {
                let r = radius.min(12.0);
                shadow(p, rect, r, 14);
                gradient(p, rect, r, [rgba(62, 38, 30, 232), rgba(34, 20, 18, 242)]);
                p.rect_stroke(rect, r, Stroke::new(2.5, rgb(206, 138, 76)), StrokeKind::Inside);
                p.rect_stroke(rect.shrink(3.5), (r - 3.0).max(2.0), Stroke::new(1.0, rgb(242, 202, 128).gamma_multiply(0.55)), StrokeKind::Inside);
                if rect.width() > 80.0 && rect.height() > 44.0 {
                    for c in [rect.left_top() + vec2(9.0, 9.0), rect.right_top() + vec2(-9.0, 9.0), rect.left_bottom() + vec2(9.0, -9.0), rect.right_bottom() + vec2(-9.0, -9.0)] {
                        p.circle(c, 3.2, rgb(224, 166, 94), Stroke::new(1.0, rgb(56, 30, 20)));
                    }
                }
            }
        }
    }

    /// Peint un bouton dans la matière du thème et renvoie la couleur d'encre lisible pour son texte.
    pub fn button(self, p: &Painter, r: Rect, radius: f32, kind: Kind, pal: &Pal, shadow: impl Fn(&Painter, Rect, f32, u8)) -> Color32 {
        let primary = kind == Kind::Primary;
        let fill = if primary {
            [pal.accent.lerp_to_gamma(Color32::WHITE, 0.14), pal.accent]
        } else {
            pal.plate
        };
        let ink = if primary { INK } else { pal.text };
        match self {
            Skin::Standard => {
                shadow(p, r, radius, 8);
                gradient(p, r, radius, fill);
                p.rect_stroke(r, radius, Stroke::new(1.0, pal.edge), StrokeKind::Inside);
            }
            Skin::Paint64 => {
                let rad = (r.height() * 0.28).min(12.0);
                shadow(p, r, rad, 8);
                gradient(p, r, rad, fill);
                p.rect_filled(r.with_max_y(r.top() + r.height() * 0.36).shrink2(vec2(5.0, 2.0)), rad * 0.5, Color32::from_white_alpha(if primary { 70 } else { 32 }));
                p.rect_stroke(r, rad, Stroke::new(2.0, if primary { rgb(255, 224, 96) } else { rgb(214, 168, 66).gamma_multiply(0.85) }), StrokeKind::Inside);
            }
            Skin::Nes8Bit => {
                let bg = if primary { pal.accent } else { rgb(18, 20, 30) };
                let rim = if primary { Color32::WHITE } else { rgb(236, 198, 92) };
                pixel_box(p, r, bg, rim, pal.second.gamma_multiply(0.5));
            }
            Skin::MegaDrive => {
                let cut = (r.height() * 0.28).min(10.0);
                let bg = if primary { pal.accent } else { pal.plate[0] };
                let rim = if primary { rgb(255, 218, 64) } else { rgb(56, 134, 246) };
                fill_chamfer(p, r, cut, bg, Stroke::new(2.0, rim));
            }
            Skin::Codec => {
                let cut = (r.height() * 0.26).min(9.0);
                let bg = if primary { pal.accent } else { rgba(10, 34, 26, 226) };
                let wire = rgb(72, 236, 168);
                fill_chamfer(p, r, cut, bg, Stroke::new(1.6, if primary { Color32::WHITE } else { wire.gamma_multiply(0.8) }));
                if !primary {
                    p.rect_filled(Rect::from_min_size(r.left_top() + vec2(4.0, 8.0), vec2(3.0, (r.height() - 16.0).max(4.0))), 0.0, wire);
                }
            }
            Skin::DreamStone | Skin::Ocarina | Skin::Chrono => {
                let rad = (r.height() * 0.22).min(9.0);
                shadow(p, r, rad, 8);
                gradient(p, r, rad, fill);
                let rim = match self {
                    Skin::DreamStone => rgb(218, 192, 138),
                    Skin::Ocarina => rgb(232, 196, 98),
                    _ => rgb(218, 174, 96),
                };
                p.rect_stroke(r, rad, Stroke::new(1.8, if primary { Color32::WHITE } else { rim }), StrokeKind::Inside);
            }
            Skin::Mako => {
                let rad = 5.0;
                shadow(p, r, rad, 6);
                let grad = if primary { fill } else { [rgb(22, 56, 152), rgb(10, 22, 74)] };
                gradient(p, r, rad, grad);
                p.rect_stroke(r, rad, Stroke::new(1.8, if primary { Color32::WHITE } else { rgb(220, 232, 248) }), StrokeKind::Inside);
            }
            Skin::Zebes => {
                let cut = (r.height() * 0.25).min(9.0);
                let bg = if primary { pal.accent } else { rgb(18, 44, 52) };
                fill_chamfer(p, r, cut, bg, Stroke::new(1.8, if primary { Color32::WHITE } else { rgb(100, 236, 194) }));
            }
            Skin::Gothic => {
                let rad = 5.0;
                shadow(p, r, rad, 10);
                gradient(p, r, rad, if primary { fill } else { [rgb(62, 18, 34), rgb(30, 10, 22)] });
                p.rect_stroke(r, rad, Stroke::new(1.8, if primary { rgb(255, 212, 132) } else { rgb(196, 168, 140) }), StrokeKind::Inside);
            }
            Skin::PokeGear => {
                let rad = radius.min(14.0);
                shadow(p, r, rad, 6);
                gradient(p, r, rad, fill);
                p.rect_stroke(r, rad, Stroke::new(2.0, if primary { Color32::WHITE } else { rgb(232, 82, 82) }), StrokeKind::Inside);
            }
            Skin::Dreamland | Skin::WiiGlass => {
                shadow(p, r, radius, 8);
                gradient(p, r, radius, fill);
                let gloss = Rect::from_min_max(r.min + vec2(8.0, 2.0), pos2(r.right() - 8.0, r.top() + r.height() * 0.4));
                p.rect_filled(gloss, (radius * 0.6).max(4.0), Color32::from_white_alpha(if primary { 85 } else { 65 }));
                p.rect_stroke(r, radius, Stroke::new(1.5, pal.accent.gamma_multiply(0.75)), StrokeKind::Inside);
            }
            Skin::Jungle | Skin::Steampunk => {
                let rad = 8.0;
                shadow(p, r, rad, 8);
                gradient(p, r, rad, fill);
                let rim = if self == Skin::Jungle { rgb(224, 174, 72) } else { rgb(214, 148, 84) };
                p.rect_stroke(r, rad, Stroke::new(2.0, rim), StrokeKind::Inside);
            }
            Skin::SilentFog => {
                let rad = 4.0;
                gradient(p, r, rad, fill);
                p.rect_stroke(r, rad, Stroke::new(1.4, if primary { rgb(240, 212, 164) } else { rgb(156, 98, 68) }), StrokeKind::Inside);
            }
            Skin::ArcadeCRT => {
                let rad = 6.0;
                let bg = if primary { pal.accent } else { rgb(12, 14, 34) };
                p.rect_filled(r, rad, bg);
                p.rect_stroke(r, rad, Stroke::new(2.0, if primary { Color32::WHITE } else { rgb(66, 114, 255) }), StrokeKind::Inside);
            }
            Skin::Voxel => {
                let base = if primary { pal.accent } else { pal.plate[0] };
                let light = base.lerp_to_gamma(Color32::WHITE, 0.32);
                let dark = base.lerp_to_gamma(Color32::BLACK, 0.36);
                bevel_box(p, r, base, light, dark, rgb(28, 28, 30), 3.0);
            }
            Skin::GameBoyLcd => {
                let bg = if primary { pal.accent } else { rgb(188, 210, 108) };
                pixel_box(p, r, bg, rgb(34, 62, 34), rgb(96, 132, 52));
            }
        }
        ink
    }

    /// Met en valeur l'onglet actif dans le dock avec la forme et la couleur du thème.
    pub fn dock_active(self, p: &Painter, cell: Rect, pal: &Pal, fallback: Color32) -> Color32 {
        if self == Skin::Standard {
            p.rect_filled(cell, 16.0, fallback.gamma_multiply(0.22));
            return pal.ink(fallback);
        }
        let tint = pal.accent;
        match self {
            Skin::Nes8Bit | Skin::GameBoyLcd => {
                p.rect_filled(cell.shrink(2.0), 0.0, tint.gamma_multiply(0.24));
                p.rect_stroke(cell.shrink(2.0), 0.0, Stroke::new(2.0, tint), StrokeKind::Inside);
            }
            Skin::Codec | Skin::MegaDrive | Skin::Zebes => {
                fill_chamfer(p, cell.shrink(2.0), 8.0, tint.gamma_multiply(0.22), Stroke::new(1.8, tint));
            }
            Skin::Voxel => {
                bevel_box(p, cell.shrink(2.0), tint.gamma_multiply(0.28), Color32::from_white_alpha(80), Color32::from_black_alpha(90), tint, 2.5);
            }
            _ => {
                p.rect_filled(cell.shrink(2.0), 12.0, tint.gamma_multiply(0.24));
                p.rect_stroke(cell.shrink(2.0), 12.0, Stroke::new(1.8, tint.gamma_multiply(0.85)), StrokeKind::Inside);
            }
        }
        pal.ink(tint)
    }

    /// Petite pastille `PgUp` / `PgDn` assortie à l'habillage du dock.
    pub fn chip(self, p: &Painter, chip: Rect, pal: &Pal) -> Color32 {
        match self {
            Skin::Standard => {
                p.rect_filled(chip, 7.0, pal.text);
                pal.bg[0]
            }
            Skin::Nes8Bit => {
                p.rect_filled(chip, 0.0, rgb(12, 14, 22));
                p.rect_stroke(chip, 0.0, Stroke::new(1.5, rgb(236, 198, 92)), StrokeKind::Inside);
                rgb(255, 240, 190)
            }
            Skin::Codec => {
                fill_chamfer(p, chip, 4.0, rgb(8, 30, 22), Stroke::new(1.4, rgb(72, 236, 168)));
                rgb(176, 255, 222)
            }
            Skin::Mako => {
                p.rect_filled(chip, 3.0, rgb(14, 42, 134));
                p.rect_stroke(chip, 3.0, Stroke::new(1.5, rgb(228, 236, 248)), StrokeKind::Inside);
                Color32::WHITE
            }
            Skin::Voxel | Skin::GameBoyLcd => {
                p.rect_filled(chip, 0.0, pal.accent);
                p.rect_stroke(chip, 0.0, Stroke::new(1.5, INK), StrokeKind::Inside);
                INK
            }
            _ => {
                p.rect_filled(chip, 6.0, pal.accent);
                p.rect_stroke(chip, 6.0, Stroke::new(1.2, if pal.dark { Color32::from_white_alpha(120) } else { pal.text.gamma_multiply(0.4) }), StrokeKind::Inside);
                INK
            }
        }
    }

    /// Badge d'icône personnalisé sur une tuile d'action de l'accueil (`Big Picture`, `Personnaliser`, `Ajouter`).
    pub fn action_badge(self, p: &Painter, c: Pos2, size: f32, sign: &str, default_color: Color32, pal: &Pal) {
        let color = if self == Skin::Standard {
            default_color
        } else if sign == "TV" {
            pal.accent
        } else if sign == "*" {
            pal.second
        } else {
            pal.accent.lerp_to_gamma(pal.second, 0.5)
        };
        let box_r = Rect::from_center_size(c, vec2(size * 2.0, size * 2.0));
        match self {
            Skin::Nes8Bit | Skin::Voxel | Skin::GameBoyLcd => {
                p.rect_filled(box_r, 0.0, color);
                p.rect_stroke(box_r, 0.0, Stroke::new(2.0, INK), StrokeKind::Inside);
            }
            Skin::Codec | Skin::MegaDrive | Skin::Zebes => {
                fill_chamfer(p, box_r, size * 0.45, color, Stroke::new(1.8, if pal.dark { Color32::from_white_alpha(150) } else { INK.gamma_multiply(0.5) }));
            }
            Skin::DreamStone | Skin::Gothic | Skin::Ocarina => {
                diamond(p, c, size * 1.15, color);
            }
            _ => {
                p.circle_filled(c, size, color);
                if self == Skin::Paint64 || self == Skin::Mako || self == Skin::Chrono {
                    p.circle_stroke(c, size, Stroke::new(2.0, if self == Skin::Mako { rgb(232, 240, 252) } else { rgb(255, 224, 110) }));
                }
            }
        }
        if sign == "photo" {
            // Un appareil photo : le boîtier, son viseur, son objectif.
            let s = size * 0.5;
            let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(c + vec2(x0, y0) * s, c + vec2(x1, y1) * s);
            p.rect_filled(part(-0.4, -0.85, 0.4, -0.3), s * 0.15, INK);
            p.rect_filled(part(-1.05, -0.6, 1.05, 0.8), s * 0.25, INK);
            p.circle_filled(c + vec2(0.0, 0.1) * s, s * 0.46, color);
            p.circle_filled(c + vec2(0.0, 0.1) * s, s * 0.24, INK);
            return;
        }
        let icon = match sign {
            "TV" => Some(Icon::Screen),
            "*" => Some(Icon::Sliders),
            "étoile" => Some(Icon::Star),
            _ => None,
        };
        match icon {
            Some(ic) if self != Skin::Standard || ic == Icon::Star => self.icon(p, c, size * 0.52, ic, INK),
            _ => _ = ui::text(p, c, eframe::egui::Align2::CENTER_CENTER, sign, size * 1.15, true, INK, 40.0),
        }
    }

    /// Icônes personnalisées par univers de jeu pour le dock et la barre du haut.
    pub fn icon(self, p: &Painter, c: Pos2, s: f32, which: Icon, color: Color32) {
        let at = |x: f32, y: f32| c + vec2(x, y) * s;
        let line = Stroke::new(s * 0.17, color);
        let rect = |x0, y0, x1, y1| Rect::from_min_max(at(x0, y0), at(x1, y1));

        // Ces icônes sont trop celles d'un jeu : elles ne viennent qu'avec les images du joueur.
        let known = match (self, which) {
            (Skin::Ocarina, Icon::Star) => 5,
            (Skin::PokeGear, Icon::Home | Icon::Pad) => 10,
            (Skin::ArcadeCRT, Icon::Home | Icon::Pad) => 14,
            _ => u8::MAX,
        };
        if known < univers::COUNT && !univers::shown(univers::FIRST + known) {
            return ui::icon(p, c, s, which, color);
        }
        match (self, which) {
            // ---- Super Mario 64 : château, bloc ?, champignon, étoile de puissance, clé dorée ----
            (Skin::Paint64, Icon::Home) => {
                // Tour centrale et créneaux du château de Peach.
                p.rect_stroke(rect(-0.82, -0.2, 0.82, 0.88), s * 0.1, line, StrokeKind::Middle);
                p.add(Shape::convex_polygon(vec![at(0.0, -1.05), at(0.55, -0.2), at(-0.55, -0.2)], color, Stroke::NONE));
                p.rect_filled(rect(-0.22, 0.28, 0.22, 0.88), s * 0.12, color);
            }
            (Skin::Paint64, Icon::Pad) => {
                // Bloc « ? ».
                p.rect_stroke(rect(-0.88, -0.88, 0.88, 0.88), s * 0.18, line, StrokeKind::Middle);
                ui::text(p, c + vec2(0.0, s * 0.05), eframe::egui::Align2::CENTER_CENTER, "?", s * 1.35, true, color, s * 2.0);
            }
            (Skin::Paint64, Icon::Banana) => {
                // Champignon classique.
                p.add(Shape::ellipse_filled(at(0.0, -0.2), vec2(0.95, 0.65) * s, color));
                p.rect_stroke(rect(-0.42, 0.28, 0.42, 0.88), s * 0.16, line, StrokeKind::Middle);
            }
            (Skin::Paint64, Icon::Star) => {
                star(p, c, s * 1.05, 0.0, color);
            }
            (Skin::Paint64, Icon::Sliders) => key_icon(p, c, s, color),

            // ---- The Legend of Zelda (NES, 1986) : icônes pixel-art 8-bit ----
            (Skin::Nes8Bit, Icon::Home) => pixels(p, c, s, &["__XXXX__", "_X____X_", "X_XXXX_X", "X_X__X_X", "X_X__X_X", "X_X__X_X", "XXXXXXXX"], color),
            (Skin::Nes8Bit, Icon::Pad) => pixels(p, c, s, &["______X", "_____XX", "____XX_", "_X_XX__", "__XX___", "_X_X___", "X______"], color),
            (Skin::Nes8Bit, Icon::Banana) => pixels(p, c, s, &["___X___", "__XXX__", "_XXXXX_", "_XXXXX_", "_XXXXX_", "__XXX__", "___X___"], color),
            (Skin::Nes8Bit, Icon::Note) => pixels(p, c, s, &["___XXXX", "___X__X", "___X__X", "___X__X", "_XXX_XX", "XXXX_XX", "_XX____"], color),
            (Skin::Nes8Bit, Icon::Star) => pixels(p, c, s, &["___X___", "__XXX__", "_XXXXX_", "__X_X__", "_XX_XX_", "XXX_XXX"], color),
            (Skin::Nes8Bit, Icon::Smile) => pixels(p, c, s, &["_XX_XX_", "XXXXXXX", "XXXXXXX", "_XXXXX_", "__XXX__", "___X___"], color),
            (Skin::Nes8Bit, Icon::Sliders) => pixels(p, c, s, &["_XX____", "X__XXXX", "_XX_X_X"], color),

            // ---- Sonic the Hedgehog (1991) : palmier, anneau d'or, Émeraude du Chaos, aile ----
            (Skin::MegaDrive, Icon::Home) => {
                p.line(vec![at(0.0, 0.92), at(-0.1, 0.1), at(0.05, -0.35)], Stroke::new(s * 0.22, color));
                for a in [-2.6f32, -2.0, -1.1, -0.5] {
                    p.line(vec![at(0.05, -0.35), at(0.05 + a.cos() * 0.55, -0.5 + a.sin() * 0.4), at(0.05 + a.cos() * 0.95, -0.1 + a.sin() * 0.4)], Stroke::new(s * 0.18, color));
                }
            }
            (Skin::MegaDrive, Icon::Pad) => {
                // Anneau (Ring) iconique.
                p.circle_stroke(c, s * 0.82, Stroke::new(s * 0.3, color));
                p.line_segment([at(-0.45, -0.45), at(-0.2, -0.2)], Stroke::new(s * 0.12, Color32::WHITE.gamma_multiply(0.8)));
            }
            (Skin::MegaDrive, Icon::Banana) => {
                // Émeraude du Chaos.
                p.add(Shape::convex_polygon(vec![at(-0.55, -0.78), at(0.55, -0.78), at(0.95, -0.18), at(0.0, 0.95), at(-0.95, -0.18)], color, Stroke::NONE));
            }
            (Skin::MegaDrive, Icon::Star) => {
                star(p, c, s * 1.0, 0.0, color);
            }
            (Skin::MegaDrive, Icon::Sliders) => mini_gear(p, c, s, color),

            // ---- Metal Gear Solid (Solid Snake) : Radar Soliton, Alerte !, Carton, Ondes Codec, Casque, Réticule ----
            (Skin::Codec, Icon::Home) => {
                p.circle_stroke(c, s * 0.88, line);
                p.circle_stroke(c, s * 0.45, Stroke::new(s * 0.11, color.gamma_multiply(0.75)));
                p.line_segment([c, at(0.62, -0.62)], Stroke::new(s * 0.18, color));
                p.circle_filled(at(-0.28, 0.26), s * 0.14, color);
            }
            (Skin::Codec, Icon::Pad) => {
                // L'emblématique point d'exclamation « ! » d'alerte MGS.
                p.rect_filled(rect(-0.18, -0.95, 0.18, 0.25), s * 0.06, color);
                p.rect_filled(rect(-0.18, 0.52, 0.18, 0.9), s * 0.06, color);
            }
            (Skin::Codec, Icon::Banana) => {
                // La mythique boîte en carton d'infiltration !
                p.rect_stroke(rect(-0.85, -0.42, 0.85, 0.82), 0.0, line, StrokeKind::Middle);
                p.line(vec![at(-0.85, -0.42), at(-0.5, -0.85), at(0.5, -0.85), at(0.85, -0.42)], line);
                p.line_segment([at(0.0, -0.85), at(0.0, 0.0)], line);
            }
            (Skin::Codec, Icon::Note) => {
                // Fréquence radio Codec.
                for (dx, h) in [(-0.72, 0.35), (-0.36, 0.72), (0.0, 0.95), (0.36, 0.6), (0.72, 0.3)] {
                    p.line_segment([at(dx, -h), at(dx, h)], Stroke::new(s * 0.18, color));
                }
            }
            (Skin::Codec, Icon::Star) => {
                // Plaque militaire (Dog Tag).
                p.rect_stroke(rect(-0.58, -0.86, 0.58, 0.86), s * 0.3, line, StrokeKind::Middle);
                p.circle_filled(at(0.0, -0.46), s * 0.14, color);
                p.line_segment([at(-0.28, 0.1), at(0.28, 0.1)], line);
                p.line_segment([at(-0.22, 0.42), at(0.22, 0.42)], line);
            }
            (Skin::Codec, Icon::Smile) => {
                // Casque radio Codec.
                let arc: Vec<Pos2> = (0..=14).map(|i| PI + PI * i as f32 / 14.0).map(|a| c + Vec2::angled(a) * s * 0.75).collect();
                p.line(arc, line);
                p.rect_filled(rect(-0.92, -0.1, -0.56, 0.58), s * 0.12, color);
                p.rect_filled(rect(0.56, -0.1, 0.92, 0.58), s * 0.12, color);
                p.line(vec![at(0.68, 0.55), at(0.25, 0.85), at(-0.05, 0.85)], line);
            }
            (Skin::Codec, Icon::Sliders) => {
                // Réticule tactique.
                p.circle_stroke(c, s * 0.72, line);
                p.line_segment([at(-1.05, 0.0), at(-0.4, 0.0)], line);
                p.line_segment([at(0.4, 0.0), at(1.05, 0.0)], line);
                p.line_segment([at(0.0, -1.05), at(0.0, -0.4)], line);
                p.line_segment([at(0.0, 0.4), at(0.0, 1.05)], line);
            }

            // ---- Alundra (PS1) : clocher d'Inoa, épée onirique, cristal améthyste, harpe, lune, lanterne ----
            (Skin::DreamStone, Icon::Home) => {
                p.add(Shape::convex_polygon(vec![at(0.0, -1.05), at(0.42, -0.1), at(-0.42, -0.1)], color, Stroke::NONE));
                p.rect_stroke(rect(-0.56, -0.1, 0.56, 0.9), s * 0.06, line, StrokeKind::Middle);
                p.rect_filled(rect(-0.16, 0.25, 0.16, 0.9), s * 0.08, color);
            }
            (Skin::DreamStone, Icon::Pad) => sword(p, c, s, color),
            (Skin::DreamStone, Icon::Banana) => {
                // Cristal de rêve facetté.
                p.add(Shape::convex_polygon(vec![at(0.0, -1.0), at(0.56, -0.22), at(0.42, 0.55), at(0.0, 1.0), at(-0.42, 0.55), at(-0.56, -0.22)], color, Stroke::NONE));
            }
            (Skin::DreamStone, Icon::Note) => {
                // Harpe des rêves.
                p.line(vec![at(-0.55, 0.85), at(-0.55, -0.85), at(0.68, -0.45), at(0.28, 0.85), at(-0.55, 0.85)], line);
                for x in [-0.22, 0.06, 0.3] {
                    p.line_segment([at(x, -0.58), at(x, 0.78)], Stroke::new(s * 0.1, color));
                }
            }
            (Skin::DreamStone, Icon::Star) => {
                // Croissant de lune & étoile.
                let arc: Vec<Pos2> = (0..=16).map(|i| -0.6 + i as f32 / 16.0 * 4.4).map(|a| at(-0.1, 0.0) + Vec2::angled(a) * s * 0.75).collect();
                p.line(arc, Stroke::new(s * 0.24, color));
                star(p, at(0.48, -0.32), s * 0.36, 0.0, color);
            }
            (Skin::DreamStone, Icon::Smile) => {
                // Lanterne d'Inoa.
                p.rect_stroke(rect(-0.48, -0.45, 0.48, 0.72), s * 0.14, line, StrokeKind::Middle);
                p.line(vec![at(-0.56, -0.45), at(0.0, -0.92), at(0.56, -0.45)], line);
                p.circle_filled(at(0.0, 0.12), s * 0.22, color);
            }
            (Skin::DreamStone, Icon::Sliders) => {
                diamond(p, c, s * 0.88, color.gamma_multiply(0.25));
                p.circle_stroke(c, s * 0.78, line);
                p.line_segment([at(-0.45, 0.45), at(0.45, -0.45)], Stroke::new(s * 0.22, color));
            }

            // ---- Zelda: Ocarina of Time ----
            (Skin::Ocarina, Icon::Pad) => sword(p, c, s, color),
            (Skin::Ocarina, Icon::Banana) => {
                p.add(Shape::convex_polygon(vec![at(0.0, -0.96), at(0.58, -0.35), at(0.58, 0.35), at(0.0, 0.96), at(-0.58, 0.35), at(-0.58, -0.35)], color, Stroke::NONE));
            }
            (Skin::Ocarina, Icon::Star) => {
                // Triforce.
                for (dx, dy) in [(0.0, -0.82), (-0.48, 0.04), (0.48, 0.04)] {
                    p.add(Shape::convex_polygon(vec![at(dx, dy), at(dx + 0.44, dy + 0.78), at(dx - 0.44, dy + 0.78)], color, Stroke::NONE));
                }
            }
            (Skin::Ocarina, Icon::Smile) => {
                // Fée ailée (Navi).
                p.circle_filled(c, s * 0.36, color);
                for side in [-1.0f32, 1.0] {
                    p.add(Shape::ellipse_stroke(at(side * 0.62, -0.22), vec2(0.45, 0.24) * s, line));
                    p.add(Shape::ellipse_stroke(at(side * 0.46, 0.28), vec2(0.32, 0.18) * s, line));
                }
            }

            // ---- Final Fantasy VII : Midgar, Épée Broyeuse, Matéria, Météore, Engrenage ----
            (Skin::Mako, Icon::Home) => {
                p.rect_filled(rect(-0.24, -0.95, 0.24, 0.82), s * 0.05, color);
                p.rect_filled(rect(-0.92, 0.35, 0.92, 0.82), s * 0.06, color);
                p.rect_filled(rect(-0.78, -0.15, -0.52, 0.35), 0.0, color);
                p.rect_filled(rect(0.52, -0.15, 0.78, 0.35), 0.0, color);
            }
            (Skin::Mako, Icon::Pad) => {
                // Épée Broyeuse (lame large caractéristique).
                p.add(Shape::convex_polygon(vec![at(-0.35, 0.45), at(0.68, -0.88), at(0.95, -0.56), at(0.0, 0.72)], color, Stroke::NONE));
                p.line_segment([at(-0.85, 0.85), at(-0.18, 0.56)], Stroke::new(s * 0.22, color));
            }
            (Skin::Mako, Icon::Banana) => {
                // Orbe de Matéria.
                p.circle_stroke(c, s * 0.8, Stroke::new(s * 0.2, color));
                p.circle_filled(c, s * 0.5, color.gamma_multiply(0.55));
                p.circle_filled(at(-0.24, -0.24), s * 0.18, Color32::WHITE.gamma_multiply(0.85));
            }
            (Skin::Mako, Icon::Star) => {
                // Météore.
                p.circle_filled(at(-0.28, 0.32), s * 0.48, color);
                p.line_segment([at(-0.05, 0.05), at(0.9, -0.86)], Stroke::new(s * 0.24, color));
                p.line_segment([at(0.18, 0.24), at(0.95, -0.45)], Stroke::new(s * 0.14, color));
            }
            (Skin::Mako, Icon::Sliders) => mini_gear(p, c, s, color),

            // ---- Chrono Trigger ----
            (Skin::Chrono, Icon::Home) => {
                for rad in [0.85, 0.52] {
                    p.circle_stroke(c, s * rad, line);
                }
                p.circle_filled(c, s * 0.2, color);
            }
            (Skin::Chrono, Icon::Pad) => sword(p, c, s, color),
            (Skin::Chrono, Icon::Banana) => {
                // Sablier du temps.
                p.add(Shape::closed_line(vec![at(-0.62, -0.84), at(0.62, -0.84), at(-0.62, 0.84), at(0.62, 0.84)], line));
            }
            (Skin::Chrono, Icon::Sliders) => mini_gear(p, c, s, color),

            // ---- Super Metroid ----
            (Skin::Zebes, Icon::Home) => {
                // Visière du casque de Samus.
                p.add(Shape::closed_line(vec![at(-0.85, -0.35), at(0.0, -0.88), at(0.85, -0.35), at(0.7, 0.72), at(0.0, 0.92), at(-0.7, 0.72)], line));
                p.add(Shape::convex_polygon(vec![at(-0.62, -0.15), at(0.62, -0.15), at(0.45, 0.28), at(0.0, 0.12), at(-0.45, 0.28)], color, Stroke::NONE));
            }
            (Skin::Zebes, Icon::Banana) => {
                // Morph Ball.
                p.circle_stroke(c, s * 0.82, line);
                p.circle_filled(c, s * 0.34, color);
                p.line_segment([at(-0.78, 0.0), at(0.78, 0.0)], line);
            }
            (Skin::Zebes, Icon::Sliders) => {
                p.circle_stroke(c, s * 0.78, line);
                p.line_segment([at(-1.0, 0.0), at(1.0, 0.0)], line);
                p.line_segment([at(0.0, -1.0), at(0.0, 1.0)], line);
            }

            // ---- Castlevania: SotN ----
            (Skin::Gothic, Icon::Home) => {
                p.rect_stroke(rect(-0.8, -0.05, 0.8, 0.88), 0.0, line, StrokeKind::Middle);
                for (dx, h) in [(-0.56, -0.78), (0.0, -1.02), (0.56, -0.78)] {
                    p.add(Shape::convex_polygon(vec![at(dx, h), at(dx + 0.28, -0.05), at(dx - 0.28, -0.05)], color, Stroke::NONE));
                }
            }
            (Skin::Gothic, Icon::Pad) => sword(p, c, s, color),
            (Skin::Gothic, Icon::Banana) => {
                // Calice gothique.
                p.add(Shape::convex_polygon(vec![at(-0.62, -0.8), at(0.62, -0.8), at(0.32, 0.05), at(-0.32, 0.05)], color, Stroke::NONE));
                p.line_segment([at(0.0, 0.05), at(0.0, 0.82)], Stroke::new(s * 0.22, color));
                p.line_segment([at(-0.48, 0.82), at(0.48, 0.82)], Stroke::new(s * 0.22, color));
            }
            (Skin::Gothic, Icon::Star) => {
                let arc: Vec<Pos2> = (0..=16).map(|i| -0.5 + i as f32 / 16.0 * 4.3).map(|a| c + Vec2::angled(a) * s * 0.78).collect();
                p.line(arc, Stroke::new(s * 0.26, color));
            }
            (Skin::Gothic, Icon::Smile) => {
                // Chauve-souris.
                p.circle_filled(c, s * 0.26, color);
                for side in [-1.0f32, 1.0] {
                    p.add(Shape::convex_polygon(vec![c, at(side * 0.95, -0.52), at(side * 0.78, 0.28), at(side * 0.35, 0.1)], color, Stroke::NONE));
                }
            }
            (Skin::Gothic, Icon::Sliders) => key_icon(p, c, s, color),

            // ---- Pokémon ----
            (Skin::PokeGear, Icon::Home) | (Skin::PokeGear, Icon::Pad) => {
                p.circle_stroke(c, s * 0.84, line);
                p.line_segment([at(-0.84, 0.0), at(-0.28, 0.0)], line);
                p.line_segment([at(0.28, 0.0), at(0.84, 0.0)], line);
                p.circle_stroke(c, s * 0.28, line);
            }
            (Skin::PokeGear, Icon::Sliders) => mini_gear(p, c, s, color),

            // ---- Kirby ----
            (Skin::Dreamland, Icon::Home) | (Skin::Dreamland, Icon::Star) => star(p, c, s * 1.02, 0.0, color),
            (Skin::Dreamland, Icon::Banana) => ui::heart(p, c, s * 0.82, color),

            // ---- Donkey Kong ----
            (Skin::Jungle, Icon::Home) => {
                p.rect_stroke(rect(-0.68, -0.82, 0.68, 0.82), s * 0.34, line, StrokeKind::Middle);
                p.line_segment([at(-0.68, -0.3), at(0.68, -0.3)], line);
                p.line_segment([at(-0.68, 0.3), at(0.68, 0.3)], line);
            }
            (Skin::Jungle, Icon::Sliders) => mini_gear(p, c, s, color),

            // ---- Pac-Man ----
            (Skin::ArcadeCRT, Icon::Home) => {
                let mut pac = Mesh::default();
                pac.colored_vertex(c, color);
                for i in 0..=20u32 {
                    let a = 0.55 + (TAU - 1.1) * i as f32 / 20.0;
                    pac.colored_vertex(c + Vec2::angled(a) * s * 0.88, color);
                    if i > 0 {
                        pac.add_triangle(0, i, i + 1);
                    }
                }
                p.add(Shape::mesh(pac));
            }
            (Skin::ArcadeCRT, Icon::Pad) => {
                // Fantôme arcade.
                p.circle_filled(at(0.0, -0.18), s * 0.68, color);
                p.rect_filled(rect(-0.68, -0.18, 0.68, 0.78), 0.0, color);
            }

            // ---- Minecraft ----
            (Skin::Voxel, Icon::Home) => pixels(p, c, s, &["__XXX__", "_XXXXX_", "XXXXXXX", "XX_X_XX", "XX_X_XX", "XXXXXXX"], color),
            (Skin::Voxel, Icon::Pad) => pixels(p, c, s, &["_XXXXX_", "____XX_", "___X_X_", "__X____", "_X_____", "X______"], color),
            (Skin::Voxel, Icon::Banana) => pixels(p, c, s, &["__XXX__", "_XXXXX_", "XXXXXXX", "_XXXXX_", "__XXX__", "___X___"], color),
            (Skin::Voxel, Icon::Sliders) => pixels(p, c, s, &["X_X_X", "_____", "X_X_X", "_____", "X_X_X"], color),

            // ---- Par défaut : l'icône dessinée d'origine de Decompii ----
            _ => ui::icon(p, c, s, which, color),
        }
    }

    /// Curseur de souris dédié à l'univers du thème actif.
    pub fn pointer(self, p: &Painter, at: Pos2, pal: &Pal, dark: bool) {
        let edge = Stroke::new(2.0, if dark { Color32::WHITE } else { INK });
        match self {
            Skin::Paint64 => {
                star(p, at + vec2(4.0, 4.0), 15.0, 0.0, rgb(186, 128, 22));
                star(p, at + vec2(4.0, 4.0), 11.5, 0.0, rgb(255, 222, 74));
            }
            Skin::Nes8Bit | Skin::Voxel | Skin::GameBoyLcd => {
                // Curseur épée / flèche pixelisée.
                let col = if self == Skin::GameBoyLcd { rgb(24, 52, 24) } else { rgb(255, 214, 72) };
                pixels(p, at + vec2(9.0, 9.0), 11.0, &["X_____", "XX____", "XXX___", "XXXX__", "XXXXX_", "XX_XX_", "X___XX"], col);
            }
            Skin::Codec | Skin::Zebes => {
                // Réticule tactique phosphore.
                let col = if self == Skin::Codec { rgb(72, 246, 174) } else { rgb(110, 236, 190) };
                p.circle_stroke(at, 11.0, Stroke::new(2.0, col));
                p.line_segment([at + vec2(-16.0, 0.0), at + vec2(-6.0, 0.0)], Stroke::new(2.0, col));
                p.line_segment([at + vec2(6.0, 0.0), at + vec2(16.0, 0.0)], Stroke::new(2.0, col));
                p.line_segment([at + vec2(0.0, -16.0), at + vec2(0.0, -6.0)], Stroke::new(2.0, col));
                p.line_segment([at + vec2(0.0, 6.0), at + vec2(0.0, 16.0)], Stroke::new(2.0, col));
                p.circle_filled(at, 2.5, Color32::WHITE);
            }
            Skin::DreamStone | Skin::Gothic => {
                // Cristal / dague pointée.
                let col = if self == Skin::DreamStone { rgb(198, 146, 255) } else { rgb(236, 86, 92) };
                let pts = vec![at, at + vec2(17.0, 9.0), at + vec2(9.0, 11.0), at + vec2(7.0, 19.0)];
                p.add(Shape::convex_polygon(pts.clone(), col, Stroke::NONE));
                p.add(Shape::closed_line(pts, edge));
            }
            Skin::Mako => {
                // Flèche argentée FF7 avec éclat Mako.
                let pts = vec![at, at + vec2(20.0, 10.0), at + vec2(10.0, 12.0), at + vec2(6.0, 21.0)];
                p.add(Shape::convex_polygon(pts.clone(), rgb(236, 244, 255), Stroke::NONE));
                p.add(Shape::closed_line(pts, Stroke::new(2.0, rgb(64, 236, 174))));
            }
            _ => {
                let pts = vec![at, at + vec2(18.0, 12.0), at + vec2(8.0, 13.5), at + vec2(4.0, 21.0)];
                p.add(Shape::convex_polygon(vec![pts[0], pts[1], pts[2]], pal.accent, Stroke::NONE));
                p.add(Shape::convex_polygon(vec![pts[0], pts[2], pts[3]], pal.second, Stroke::NONE));
                p.add(Shape::closed_line(pts, edge));
            }
        }
    }

    /// Ornements propres au jeu sur le dock du bas.
    pub fn dock_ornaments(self, p: &Painter, bar: Rect, pal: &Pal, time: f32) {
        let mid_y = bar.center().y;
        match self {
            Skin::Paint64 => {
                for x in [bar.left() + 10.0, bar.right() - 10.0] {
                    star(p, pos2(x, mid_y), 6.5, time * 0.4, rgb(255, 216, 72));
                }
            }
            Skin::Nes8Bit => {
                for (x, c) in [(bar.left() + 11.0, rgb(232, 64, 64)), (bar.right() - 11.0, rgb(246, 206, 76))] {
                    p.rect_filled(Rect::from_center_size(pos2(x, mid_y), vec2(7.0, 7.0)), 0.0, c);
                }
            }
            Skin::MegaDrive => {
                for side in [-1.0f32, 1.0] {
                    let x = if side < 0.0 { bar.left() + 8.0 } else { bar.right() - 8.0 };
                    for (k, c) in [rgb(240, 62, 56), rgb(252, 206, 56)].into_iter().enumerate() {
                        let dx = x - side * k as f32 * 5.0;
                        p.line_segment([pos2(dx, bar.top() + 14.0), pos2(dx + side * 6.0, bar.bottom() - 14.0)], Stroke::new(2.5, c));
                    }
                }
            }
            Skin::Codec => {
                let wire = rgb(72, 236, 168);
                let sweep = ((time * 0.4).fract()) * (bar.width() - 40.0);
                p.line_segment([pos2(bar.left() + 20.0 + sweep, bar.bottom() - 4.0), pos2(bar.left() + 54.0 + sweep, bar.bottom() - 4.0)], Stroke::new(2.0, wire));
                for i in 0..9 {
                    let x = bar.left() + 28.0 + i as f32 * ((bar.width() - 56.0) / 8.0);
                    p.line_segment([pos2(x, bar.top() + 2.0), pos2(x, bar.top() + 6.0)], Stroke::new(1.2, wire.gamma_multiply(0.55)));
                }
            }
            Skin::DreamStone => {
                for x in [bar.left() + 11.0, bar.right() - 11.0] {
                    diamond(p, pos2(x, mid_y), 6.0, rgb(186, 140, 255));
                    diamond(p, pos2(x, mid_y), 3.0, rgb(255, 224, 146));
                }
            }
            Skin::Mako => {
                for (i, c) in [rgb(82, 236, 164), rgb(96, 176, 255), rgb(246, 108, 120), rgb(248, 210, 82)].into_iter().enumerate() {
                    let x = bar.left() + 24.0 + i as f32 * 13.0;
                    p.circle(pos2(x, bar.top() + 1.0), 4.0, c, Stroke::new(1.0, rgb(228, 236, 248)));
                }
            }
            Skin::Gothic => {
                for x in [bar.left() + 11.0, bar.right() - 11.0] {
                    diamond(p, pos2(x, mid_y), 5.5, rgb(232, 74, 82));
                }
            }
            Skin::Chrono | Skin::Steampunk => {
                for x in [bar.left() + 11.0, bar.right() - 11.0] {
                    p.circle_stroke(pos2(x, mid_y), 5.5, Stroke::new(2.0, rgb(244, 198, 96)));
                    p.circle_filled(pos2(x, mid_y), 2.0, pal.accent);
                }
            }
            _ => {}
        }
    }

    /// Bordure signature sur une case de jeu de l'accueil (discrète, ne gêne jamais la jaquette).
    pub fn tile_frame(self, p: &Painter, r: Rect, round: f32, pal: &Pal) {
        let style = match self {
            Skin::Paint64 => Some((round, Stroke::new(2.2, rgb(232, 184, 68).gamma_multiply(0.85)))),
            Skin::Nes8Bit => Some((0.0, Stroke::new(2.0, rgb(236, 198, 92).gamma_multiply(0.75)))),
            Skin::Codec => Some((2.0, Stroke::new(1.5, rgb(72, 236, 168).gamma_multiply(0.6)))),
            Skin::DreamStone => Some((round, Stroke::new(1.8, rgb(214, 186, 244).gamma_multiply(0.7)))),
            Skin::Mako => Some((round.min(6.0), Stroke::new(1.8, rgb(220, 232, 248).gamma_multiply(0.75)))),
            Skin::Gothic => Some((round.min(6.0), Stroke::new(1.8, rgb(214, 78, 86).gamma_multiply(0.7)))),
            Skin::Voxel => Some((0.0, Stroke::new(2.0, Color32::from_black_alpha(120)))),
            Skin::ArcadeCRT => Some((round.min(8.0), Stroke::new(1.8, pal.second.gamma_multiply(0.65)))),
            _ => None,
        };
        if let Some((rad, stroke)) = style {
            p.rect_stroke(r, rad, stroke, StrokeKind::Inside);
        }
    }

    /// Voile d'atmosphère subtil sur tout l'écran (lignes CRT, trame LCD, balayage Codec).
    pub fn atmosphere(self, p: &Painter, screen: Rect, time: f32, _pal: &Pal, still: bool) {
        match self {
            Skin::Nes8Bit | Skin::ArcadeCRT => {
                scanlines(p, screen, 4.0, Color32::from_black_alpha(26));
            }
            Skin::MegaDrive => {
                scanlines(p, screen, 4.0, Color32::from_black_alpha(14));
            }
            Skin::Codec => {
                scanlines(p, screen, 4.0, rgba(48, 224, 152, 16));
                if !still {
                    let y = screen.top() + (time * 0.14).fract() * screen.height();
                    p.rect_filled(Rect::from_min_max(pos2(screen.left(), y), pos2(screen.right(), y + 3.0)), 0.0, rgba(96, 255, 192, 28));
                }
            }
            Skin::GameBoyLcd => {
                scanlines(p, screen, 4.0, rgba(24, 48, 24, 24));
            }
            Skin::SilentFog if !still => {
                for n in 0..24 {
                    let y = (decors::luck(n, 2.0) + time * 0.025 * (0.5 + decors::luck(n, 4.0))).rem_euclid(1.0);
                    let x = (decors::luck(n, 1.0) + 0.02 * (time * 0.4 + n as f32).sin()).rem_euclid(1.0);
                    let c = screen.min + vec2(x, y) * screen.size();
                    p.circle_filled(c, 1.4 + 1.8 * decors::luck(n, 3.0), Color32::from_white_alpha(64));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_universe_has_a_distinct_skin_and_draws() {
        let ctx = eframe::egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let base = crate::style::Style::default().pal(true);
            let r = Rect::from_min_size(Pos2::ZERO, vec2(420.0, 120.0));
            let b = Rect::from_min_size(pos2(20.0, 20.0), vec2(140.0, 40.0));
            for i in 0..univers::COUNT {
                let skin = Skin::of(univers::FIRST + i);
                assert_ne!(skin, Skin::Standard, "univers {i} doit avoir un habillage dédié");
                let pal = skin.tune_pal(base);
                skin.panel(ui.painter(), r, 24.0, &pal, |_, _, _, _| {});
                skin.button(ui.painter(), b, 20.0, Kind::Primary, &pal, |_, _, _, _| {});
                skin.button(ui.painter(), b, 20.0, Kind::Plain, &pal, |_, _, _, _| {});
                skin.dock_active(ui.painter(), b, &pal, ui::IRIS);
                skin.chip(ui.painter(), b, &pal);
                skin.action_badge(ui.painter(), b.center(), 20.0, "TV", ui::IRIS, &pal);
                for ic in [Icon::Home, Icon::Pad, Icon::Banana, Icon::Note, Icon::Star, Icon::Smile, Icon::Sliders] {
                    skin.icon(ui.painter(), b.center(), 16.0, ic, pal.text);
                }
                skin.pointer(ui.painter(), b.center(), &pal, true);
                skin.dock_ornaments(ui.painter(), r, &pal, 12.0);
                skin.tile_frame(ui.painter(), b, 10.0, &pal);
                skin.atmosphere(ui.painter(), r, 12.0, &pal, false);
            }
        });
        out.textures_delta.clear();
    }
}
