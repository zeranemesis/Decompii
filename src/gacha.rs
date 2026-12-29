//! La machine à capsules : contre des points gagnés en jouant, et jamais de l'argent, un des quarante badges de la
//! collection, au hasard et par rareté ; jamais deux fois le même. La collection est la même pour tout le monde, jeux ou
//! pas : Decompii ne contient aucune image. Un badge gagné se forge (voir `pins.rs`) avec la jaquette du jeu, prise dans la
//! banque qui sert déjà ; les autres restent des silhouettes.

use crate::{
    App, Event, Plan, Tab, covers,
    decors::{glow, luck},
    machine::{Act, capsule, coin, machine, places},
    pass,
    perso::{Piece, What},
    pins,
    sounds::Cue,
    ui::{self, Kind, text},
};
use eframe::egui::{Align2, Color32, Context, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureId, Ui, ecolor::Hsva, epaint::Vertex, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    f32::consts::{PI, TAU},
    time::Instant,
};

const PRICE: u32 = 30;
/// Un badge posé sur l'accueil touche sa case après ces secondes, et tout est fini après `SETTLED`.
pub const LANDS: f32 = 0.3;
const SETTLED: f32 = 1.3;

/// Les raretés, de la plus courante à la plus rare : leur nom, leurs chances sur cent, et combien de badges.
const RARITIES: [(&str, u64, usize); 4] = [(later!("Commun"), 50, 20), (later!("Rare"), 30, 11), (later!("Épique"), 15, 6), (later!("Légendaire"), 5, 3)];
pub const ALL: usize = BADGES.len();

/// La rareté de la place `n` : les trois légendaires d'abord, les communs à la fin.
fn rarity(n: usize) -> u8 {
    match n {
        0..3 => 3,
        3..9 => 2,
        9..20 => 1,
        _ => 0,
    }
}

pub const N64: &str = "Nintendo_-_Nintendo_64";
pub const GC: &str = "Nintendo_-_GameCube";
pub const GBA: &str = "Nintendo_-_Game_Boy_Advance";
pub const DS: &str = "Nintendo_-_Nintendo_DS";
pub const MD: &str = "Sega_-_Mega_Drive_-_Genesis";
const PS1: &str = "Sony_-_PlayStation";

/// La collection, des légendaires aux communs : le personnage, la console et la jaquette où il est ; `assets/pins.txt` a leur
/// forme, dans le même ordre. L'ordre ne change plus : un badge gagné est gardé par son rang.
const BADGES: [(&str, &str, &str); 40] = [
    ("Mario", N64, "Super Mario 64 (USA)"),
    ("Link", GBA, "Legend of Zelda, The - The Minish Cap (USA)"),
    ("Pikachu", N64, "Hey You, Pikachu! (USA)"),
    ("Sonic", MD, "Sonic The Hedgehog (USA, Europe)"),
    ("Samus", GC, "Metroid Prime (USA)"),
    ("Kirby", N64, "Kirby 64 - The Crystal Shards (USA)"),
    ("Donkey Kong", GC, "Donkey Kong Jungle Beat (USA)"),
    ("Luigi", GC, "Luigi's Mansion (USA, Canada)"),
    (later!("Dracaufeu"), GBA, "Pokemon - FireRed Version (USA, Europe)"),
    ("Yoshi", N64, "Yoshi's Story (USA) (En,Ja)"),
    ("Wario", GC, "Wario World (USA)"),
    ("Fox McCloud", GC, "Star Fox Adventures (USA)"),
    ("Mega Man", N64, "Mega Man 64 (USA)"),
    ("Crash Bandicoot", PS1, "Crash Bandicoot (USA)"),
    ("Spyro", PS1, "Spyro the Dragon (USA)"),
    ("Captain Falcon", GC, "F-Zero GX (USA)"),
    ("Peach", DS, "Super Princess Peach (USA)"),
    ("Bowser", DS, "Mario _ Luigi - Bowser's Inside Story (USA) (En,Fr,Es)"),
    ("Pikmin", GC, "Pikmin (USA)"),
    ("Son Goku", GC, "Dragon Ball Z - Sagas (USA)"),
    ("Rayman", N64, "Rayman 2 - The Great Escape (USA) (En,Fr,De,Es,It)"),
    ("Lara Croft", PS1, "Tomb Raider (USA)"),
    ("Banjo", N64, "Banjo-Kazooie (USA)"),
    ("Rayquaza", GBA, "Pokemon - Emerald Version (USA, Europe)"),
    ("Tails", MD, "Sonic The Hedgehog 2 (World)"),
    ("Knuckles", MD, "Sonic _ Knuckles (World)"),
    (later!("Professeur Layton"), DS, "Professor Layton and the Curious Village (USA, Australia)"),
    ("Phoenix Wright", DS, "Phoenix Wright - Ace Attorney (USA)"),
    ("Bomberman", N64, "Bomberman 64 (USA)"),
    ("Leon Kennedy", GC, "Resident Evil 4 (USA)"),
    ("AiAi", GC, "Super Monkey Ball (USA)"),
    ("Abe", PS1, "Oddworld - Abe's Oddysee (USA)"),
    ("PaRappa", PS1, "PaRappa the Rapper (USA) (En,Fr,De,Es,It)"),
    ("Croc", PS1, "Croc - Legend of the Gobbos (USA)"),
    ("Earthworm Jim", MD, "Earthworm Jim (USA)"),
    ("Ecco", MD, "Ecco the Dolphin (USA)"),
    ("Jin Kazama", PS1, "Tekken 3 (USA)"),
    ("Alex Kidd", MD, "Alex Kidd in the Enchanted Castle (USA)"),
    ("Sora", GBA, "Kingdom Hearts - Chain of Memories (USA)"),
    ("Zero", GBA, "Mega Man Zero (USA, Europe)"),
];

/// Un badge gagné : le jour où il l'a été, et celui de son dernier coup de chiffon.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug)]
#[serde(default)]
pub struct Badge {
    won: i32,
    clean: i32,
}

impl Badge {
    /// La poussière, de 0 à 1 : elle se pose au bout d'une semaine, puis s'épaissit pendant trois.
    fn dust(self, day: i32) -> f32 {
        let days = day - self.clean;
        if days < 7 { 0.0 } else { (0.4 + (days - 7) as f32 * 0.6 / 21.0).min(1.0) }
    }
}

/// Un badge regardé de près : sa poussière, case par case, le chiffon passé au bouton, le dernier frottement.
pub struct Look {
    n: usize,
    dust: Vec<f32>,
    swipe: Option<Instant>,
    swipes: usize,
    rubbed: (Pos2, Option<Instant>),
    shone: Option<Instant>,
}

/// Les cases de poussière d'un côté à l'autre du badge.
const GRAIN: usize = 17;

/// La place d'une case, de -1 à 1.
fn grain(i: usize) -> eframe::egui::Vec2 {
    vec2((i % GRAIN) as f32, (i / GRAIN) as f32) * (2.0 / (GRAIN - 1) as f32) - vec2(1.0, 1.0)
}

/// Passe le chiffon en `at` (de -1 à 1), plus ou moins fort.
fn rub(dust: &mut [f32], at: eframe::egui::Vec2, force: f32) {
    for (i, d) in dust.iter_mut().enumerate() {
        let near = 1.0 - (grain(i) - at).length() / 0.42;
        *d = (*d - near.max(0.0) * force).max(0.0);
    }
}

/// Ce qui reste de poussière, en moyenne ; les coins, hors du rond, ne comptent pas.
fn remaining(dust: &[f32]) -> f32 {
    let inside: Vec<f32> = dust.iter().enumerate().filter(|(i, _)| grain(*i).length() <= 1.0).map(|(_, d)| *d).collect();
    inside.iter().sum::<f32>() / inside.len().max(1) as f32
}

/// Le tour : la pièce entre, le bouton tourne, tout se brasse, une capsule sort, rebondit, vient, puis chauffe.
const TURN: f32 = 0.45;
const STIR: f32 = 1.05;
const OUT: f32 = 2.15;
const BOUNCE: f32 = 2.4;
const COME: f32 = 2.95;
const HEAT: f32 = 3.5;

/// Chauffée, elle monte d'une rareté à la fois jusqu'à la sienne : le moment de chaque marche, puis celui où elle s'ouvre.
fn climb(n: u8) -> f32 {
    HEAT + 0.5 + 0.42 * n as f32
}

fn open_at(finish: u8) -> f32 {
    climb(finish) + 0.5
}

/// Quel son, et quand : les rangs de `Cue::Machine`.
fn cues(finish: u8) -> Vec<(f32, u8)> {
    let mut all = vec![(0.3, 0), (TURN, 1), (STIR, 2), (OUT, 3), (BOUNCE, 4), (HEAT, 5)];
    all.extend((1..=finish).map(|n| (climb(n), 8)));
    all.extend([(open_at(finish), 6), (open_at(finish) + 0.3, 7)]);
    all
}

/// Les mêmes gestes dans Mario Party 5 : le rang de leurs bruitages sur son disque.
const PARTY: [usize; 8] = [7, 775, 776, 777, 774, 788, 851, 850];

/// Les sons de la machine lus dans le Mario Party 5 du joueur : le jeu dont ils viennent, et eux.
#[derive(Default)]
pub struct Party {
    key: String,
    pub clips: Vec<std::sync::Arc<crate::banner::Sound>>,
}

/// Un tour de machine : le badge gagné, sa finition, et les sons déjà joués.
pub struct Pull {
    n: usize,
    at: Instant,
    voiced: usize,
}

fn step(t: f32, from: f32, to: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Un badge qui se pose, `t` secondes après : sa taille, sa hauteur (en parts de sa case), et sa face (1 de face).
fn landing(t: f32) -> (f32, f32, f32) {
    let after = t - LANDS;
    if after < 0.0 {
        let left = 1.0 - (t / LANDS).max(0.0).powi(2);
        return (1.0 + 0.9 * left, 0.55 * left, (left * TAU).cos());
    }
    // Il s'écrase un peu, rebondit une fois, puis tremble de moins en moins.
    let hop = (after / 0.13).min(1.0);
    (1.0 - 0.2 * (-after * 9.0).exp() * (after * 24.0).cos(), 0.22 * hop * (1.0 - hop), 1.0)
}

/// L'onde de ce qui vient de se poser ; `after` : de 0 à 1.
fn ripple(p: &Painter, c: Pos2, side: f32, color: Color32, after: f32) {
    let fade = (1.0 - after).powi(2);
    glow(p, c, side * (0.6 + 0.5 * after), color.gamma_multiply(0.7 * fade * fade));
    p.circle_stroke(c, side * (0.45 + 0.65 * after.sqrt()), Stroke::new(1.0 + side * 0.05 * fade, color.lerp_to_gamma(Color32::WHITE, 0.4).gamma_multiply(fade)));
}

fn sparks(p: &Painter, c: Pos2, side: f32, color: Color32, after: f32, stars: usize) {
    for i in 0..stars {
        let a = (i as f32 + luck(i, 3.0) * 0.6) / stars as f32 * TAU;
        let far = side * (0.42 + (0.45 + 0.35 * luck(i, 4.0)) * after.sqrt());
        let at = c + vec2(a.cos(), a.sin()) * far + vec2(0.0, side * 0.25 * after * after);
        pass::star(p, at, side * (0.05 + 0.05 * luck(i, 5.0)) * (1.0 - after), a + after * 4.0, color.lerp_to_gamma(Color32::WHITE, 0.55));
    }
}

/// Dépasse un peu son but avant d'y revenir.
fn spring(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * x * x * x + 1.7 * x * x
}

/// Le badge gagné : la rareté se tire d'abord, parmi celles qui en ont encore un à donner.
fn pick(won: &BTreeMap<usize, Badge>, rolls: [u64; 2]) -> Option<usize> {
    let left = |r: usize| (0..ALL).filter(move |n| rarity(*n) as usize == r && !won.contains_key(n)).collect::<Vec<_>>();
    let open: Vec<(u64, Vec<usize>)> = RARITIES.iter().enumerate().map(|(r, x)| (x.1, left(r))).filter(|x| !x.1.is_empty()).collect();
    let mut roll = rolls[0] % open.iter().map(|x| x.0).sum::<u64>().max(1);
    for (chance, places) in open {
        if roll < chance {
            return Some(places[(rolls[1] % places.len() as u64) as usize]);
        }
        roll -= chance;
    }
    None
}

/// Où est la jaquette d'un personnage dans la banque : sa console et son nom exact.
pub fn jacket(n: usize) -> Option<(&'static str, &'static str)> {
    BADGES.get(n).map(|b| (b.1, b.2))
}

/// Le personnage, et le jeu de sa jaquette.
pub fn badge_name(n: usize) -> (&'static str, &'static str) {
    BADGES.get(n).map_or(("", ""), |b| (crate::langue::t(b.0), b.2.split(" (").next().unwrap_or_default()))
}

fn finish_name(finish: u8) -> &'static str {
    crate::langue::t(RARITIES[finish.min(3) as usize].0)
}

/// Un hasard que rien ne prédit.
fn chance() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::hash::RandomState::new().build_hasher().finish()
}

fn metal(finish: u8, turn: f32) -> Color32 {
    match finish {
        0 => Color32::from_rgb(196, 128, 78),
        1 => Color32::from_rgb(190, 200, 216),
        2 => Color32::from_rgb(246, 192, 62),
        _ => Color32::from(Hsva::new(turn.rem_euclid(1.0), 0.6, 1.0, 1.0)),
    }
}

/// La poussière, ou une lumière qui passe : `shade` colore chaque case de la forme du pin's, gardée au bout de `glints`.
fn veil(p: &Painter, at: Rect, glints: TextureId, shade: impl Fn(usize) -> Color32) {
    let mut mesh = Mesh::with_texture(glints);
    for i in 0..GRAIN * GRAIN {
        let (g, color) = (grain(i), shade(i));
        let uv = pos2((2.0 + (g.x + 1.0) / 2.0) / 3.0, (g.y + 1.0) / 2.0);
        mesh.vertices.push(Vertex { pos: at.center() + g * at.size() / 2.0, uv, color });
        if i % GRAIN > 0 && i >= GRAIN {
            let (a, b, up) = (i as u32, i as u32 - 1, GRAIN as u32);
            mesh.add_triangle(a, b, a - up);
            mesh.add_triangle(b, a - up, b - up);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn dusty(p: &Painter, at: Rect, glints: TextureId, dust: &[f32]) {
    veil(p, at, glints, |i| Color32::from_rgb(196, 186, 168).gamma_multiply(dust[i] * (0.62 + 0.3 * luck(i, 1.0))));
}

/// Des rayons qui tournent derrière un badge.
fn rays(p: &Painter, c: Pos2, r: f32, time: f32, color: Color32) {
    let mut mesh = Mesh::default();
    for n in 0..14u32 {
        let a = time * 0.35 + n as f32 / 14.0 * TAU;
        mesh.colored_vertex(c, color);
        mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * r, Color32::TRANSPARENT);
        mesh.colored_vertex(c + vec2((a + 0.2).cos(), (a + 0.2).sin()) * r, Color32::TRANSPARENT);
        mesh.add_triangle(3 * n, 3 * n + 1, 3 * n + 2);
    }
    p.add(Shape::mesh(mesh));
}

impl App {
    /// Le pin's `n`, forgé une fois par taille : `badge`, `grand` ou `silhouette`.
    fn want_pin(&mut self, kind: &str, n: usize) -> Option<(TextureId, TextureId)> {
        static FORGES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let key = format!("{kind}:{n}");
        if let Some(there) = self.covers.get(&key) {
            return there.as_ref().map(|c| (c.tex.id(), c.blur.id()));
        }
        let (_, console, name) = *BADGES.get(n)?;
        self.covers.insert(key.clone(), None);
        let (won, finish) = (kind != "silhouette", rarity(n));
        let side = if kind == "grand" { 640 } else if won && !self.light() { 208 } else { 144 };
        let url = covers::boxart(console, name).filter(|_| won);
        let (http, cache, online, queue) = (self.http.clone(), self.dir.join("images"), self.cfg.fetch_covers, self.slots.clone());
        self.background(async move {
            let picture = match url {
                Some(url) => covers::original(http, url, cache, online, queue).await,
                None => None,
            };
            let _turn = FORGES.acquire().await.ok()?;
            Some(Event::Cover(key, tokio::task::spawn_blocking(move || pins::forge(n, finish, picture.as_ref(), won, side)).await.ok()??))
        });
        None
    }

    /// Un pin's de rayon `r`, plus étroit quand il tourne sur lui-même (`turned`, 1 de face), éclairé depuis `light`.
    /// Sans `badge` : pas encore gagné, donc en silhouette.
    fn pin(&mut self, p: &Painter, (c, r): (Pos2, f32), turned: f32, n: usize, badge: Option<Badge>, light: f32) {
        let small = self.want_pin(if badge.is_some() { "badge" } else { "silhouette" }, n);
        let big = if badge.is_some() && r > 70.0 { self.want_pin("grand", n) } else { None };
        let at = Rect::from_center_size(c, vec2(turned.abs().max(0.02), 1.0) * r * 2.0 * pins::WIDE);
        let Some((face, glints)) = big.or(small) else {
            p.circle_filled(c, r * 0.7, Color32::from_black_alpha(50));
            return;
        };
        ui::picture(p, at.translate(vec2(0.02, 0.07) * r), 0.0, face, ui::FULL, Color32::from_black_alpha(100));
        ui::picture(p, at, 0.0, face, ui::FULL, Color32::WHITE);
        let Some(badge) = badge else { return };
        if !self.light() {
            // Le métal s'éclaire du côté d'où vient la lumière.
            for (k, power) in [(0.0, -light.cos()), (1.0, light.cos())] {
                if power > 0.0 {
                    let shine = (power * 255.0) as u8;
                    ui::picture(p, at, 0.0, glints, Rect::from_min_size(pos2(k / 3.0, 0.0), vec2(1.0 / 3.0, 1.0)), Color32::from_rgb_additive(shine, shine, shine));
                }
            }
        }
        let dust = badge.dust(Self::pass_day());
        if dust > 0.0 {
            dusty(p, at, glints, &[dust; GRAIN * GRAIN]);
        }
    }

    /// D'où vient la lumière des badges : elle tourne lentement, sauf si rien ne doit bouger.
    fn light_turn(&self, ui: &Ui) -> f32 {
        let time = if self.light() || self.cfg.style.still { 0.0 } else { ui.input(|i| i.time) as f32 };
        -PI / 2.0 - 0.4 + 1.1 * (time * 0.6).sin()
    }

    /// Le badge porté, épinglé au bas d'un portrait de rayon `r` ; `worn` : son rang plus un, 0 sans badge.
    pub fn worn_badge(&mut self, ui: &Ui, p: &Painter, c: Pos2, r: f32, worn: u8) {
        let Some(n) = (worn as usize).checked_sub(1).filter(|n| *n < ALL) else { return };
        let (day, light) = (Self::pass_day(), self.light_turn(ui));
        self.pin(p, (c + vec2(0.70, 0.62) * r, r * 0.58), 1.0, n, Some(Badge { won: day, clean: day }), light);
    }

    /// La page des badges : la machine à gauche, la collection à droite.
    pub fn badges_screen(&mut self, ui: &mut Ui, space: Rect) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let won = |r: u8| self.cfg.pass.badges.keys().filter(|n| rarity(**n) == r).count();
        let counts = [0, 1, 2, 3].map(won);
        let all: usize = counts.iter().sum();
        let time = ui.input(|i| i.time) as f32;
        let side = 250.0;
        let left = space.with_max_x(space.left() + side);
        self.want_party();
        let tall = (left.height() - 100.0).min(440.0);
        machine(&p, Rect::from_center_size(pos2(left.center().x, left.top() + (left.height() - 92.0) / 2.0), vec2(side, tall)), time, Act::default(), PRICE, [pal.accent, pal.second]);
        let heard = if self.party.clips.is_empty() { tr!("Avec Mario Party 5 dans tes jeux, elle prend ses vrais sons.") } else { tr!("Sons lus dans ton Mario Party 5") };
        ui::paragraph(&p, pos2(left.left(), left.bottom() - 90.0), heard, 12.0, false, pal.muted, side, 2);
        let slot = Rect::from_min_size(pos2(left.left(), left.bottom() - 48.0), vec2(side, 46.0));
        self.ux.first = Some(Id::unique("tourner machine"));
        if all < ALL {
            if self.ux.button(ui, slot, Id::unique("tourner machine"), &tr!("Tourner  ·  {0} points", PRICE), Kind::Primary) {
                self.turn_machine();
            }
        } else {
            self.ux.first = Some(Id::unique(("badge", 0usize)));
            text(&p, slot.center(), Align2::CENTER_CENTER, tr!("Collection complète !"), 18.0, true, pal.text, side);
        }

        let right = space.with_min_x(left.right() + 24.0);
        let head = text(&p, right.min + vec2(4.0, 12.0), Align2::LEFT_CENTER, &tr!("Ma collection  ·  {0} / {1}", all, ALL), 20.0, true, pal.text, 320.0);
        text(&p, pos2(head.right() + 14.0, head.center().y + 1.0), Align2::LEFT_CENTER, tr!("Un badge oublié une semaine prend la poussière : frotte-le."), 13.0, false, pal.muted, right.right() - head.right() - 18.0);
        // Les raretés, leurs chances et ce qu'il en reste.
        for (n, r) in [3u8, 2, 1, 0].into_iter().enumerate() {
            let at = pos2(right.left() + n as f32 * right.width() / 4.0 + 12.0, right.top() + 42.0);
            p.circle_filled(at, 7.0, metal(r, time * 0.1));
            let (_, chance, count) = RARITIES[r as usize];
            text(&p, at + vec2(14.0, 0.0), Align2::LEFT_CENTER, &format!("{}  {} / {count}  ·  {chance} %", finish_name(r), counts[r as usize]), 13.5, true, pal.text, right.width() / 4.0 - 30.0);
        }
        let grid = right.with_min_y(right.top() + 60.0);
        let cell = vec2(grid.width() / 10.0, (grid.height() / 4.0).max(76.0));
        for n in 0..ALL {
            let r = Rect::from_min_size(grid.min + vec2((n % 10) as f32 * cell.x, (n / 10) as f32 * cell.y), cell).shrink(2.0);
            self.badge_cell(ui, r, n);
        }
        ui.allocate_space(vec2(1.0, grid.top() + cell.y * 4.0 - space.top()));
    }

    pub fn badge_cell(&mut self, ui: &Ui, r: Rect, n: usize) {
        let badge = self.cfg.pass.badges.get(&n).copied();
        let worn = self.cfg.pass.badge as usize == n + 1;
        let (name, title) = badge_name(n);
        let resp = self.ux.hit(ui, r, Id::unique(("badge", n)), &format!("{title}  ·  {}", finish_name(rarity(n))));
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        if ui.is_rect_visible(r) {
            if worn {
                p.rect_filled(r, 16.0, pal.accent.gamma_multiply(0.4));
            }
            let size = ((r.height() - 22.0) / 2.0 / pins::WIDE).min(r.width() * 0.45);
            let light = self.light_turn(ui);
            self.pin(&p, (r.center_top() + vec2(0.0, (r.height() - 20.0) / 2.0 + 1.0), size), 1.0, n, badge, light);
            text(&p, r.center_bottom() - vec2(0.0, 9.0), Align2::CENTER_CENTER, name, 11.0, true, if badge.is_some() { pal.text } else { pal.muted }, r.width() - 6.0);
        }
        if resp.has_focus() {
            self.ux.ring(ui, r, 16.0);
        }
        if resp.clicked() {
            self.look_at(n);
        }
    }

    /// Un badge de près ; pas encore gagné, un mot dit où il est.
    pub fn look_at(&mut self, n: usize) {
        let Some(badge) = self.cfg.pass.badges.get(&n).copied() else { return self.toast(tr!("Ce badge est dans la machine : tourne-la pour le gagner.")) };
        self.shown_badge = Some(Look { n, dust: vec![badge.dust(Self::pass_day()); GRAIN * GRAIN], swipe: None, swipes: 0, rubbed: (Pos2::ZERO, None), shone: None });
    }

    /// Le badge qu'est cette case de l'accueil.
    pub fn badge_of(&self, key: &str) -> Option<usize> {
        self.piece(key).filter(|p| p.what == What::Badge)?.text.parse().ok()
    }

    /// La case de l'accueil où ce badge est posé.
    fn stuck_badge(&self, n: usize) -> Option<String> {
        self.cfg.style.pieces.iter().map(|p| p.key()).find(|k| self.badge_of(k) == Some(n))
    }

    pub fn badge_drawn(&mut self, ui: &Ui, p: &Painter, r: Rect, n: usize) {
        let (badge, light) = (self.cfg.pass.badges.get(&n).copied(), self.light_turn(ui));
        if n < ALL {
            self.pin(p, (r.center(), r.width().min(r.height()) / 2.0 / pins::WIDE), 1.0, n, badge, light);
        }
    }

    /// Un badge posé sur l'accueil. Petit, dans un écrin de la couleur de sa rareté, dont il dépasse ; grand, à même le
    /// fond avec son ombre. `Piece::small` : 0 selon sa taille, 1 sans écrin, 2 avec.
    pub fn badge_tile(&mut self, ui: &Ui, rect: Rect, key: &str, piece: &Piece) {
        let (id, case, small) = (Id::unique(("case à soi", key)), piece.small, self.case_size(key) == [1, 1]);
        let n = piece.text.parse().unwrap_or(0).min(ALL - 1);
        let age = self.landed_for(key);
        let (p, color) = (ui.painter().clone(), metal(rarity(n), if self.light() { 0.0 } else { ui.input(|i| i.time) as f32 * 0.05 }));
        let boxed = case == 2 || case == 0 && small;
        let r = if boxed {
            let (r, ..) = self.tile(ui, rect, id, badge_name(n).0);
            let side = r.width().min(r.height());
            // Le même cadre que les icônes des jeux.
            let round = self.round(side);
            let frame = [Color32::from_white_alpha(235), Color32::from_rgb(38, 36, 48)].get(self.cfg.style.frame as usize).copied();
            let edge = if frame.is_some() { (side * 0.06).max(3.0) } else { 0.0 };
            if let Some(c) = frame {
                p.rect_filled(r, round, c);
            }
            let velvet = r.shrink(edge);
            ui::gradient(&p, velvet, (round - edge).max(2.0), [color.lerp_to_gamma(Color32::BLACK, 0.35), color.lerp_to_gamma(Color32::BLACK, 0.78)]);
            glow(&p.with_clip_rect(velvet.intersect(ui.clip_rect())), velvet.center(), side * 0.55, color.gamma_multiply(0.55));
            self.ux.skin.tile_frame(&p, r, round, &self.ux.pal);
            r
        } else {
            let resp = self.ux.hit(ui, rect, id, badge_name(n).0);
            self.touched = Some((id, resp.clicked(), resp.has_focus()));
            let side = rect.width().min(rect.height());
            glow(&p, rect.center(), side * 0.62, color.gamma_multiply(0.22));
            // L'ombre qu'il fait sur le fond, sous lui.
            for k in 0..4 {
                let wide = 0.34 - 0.05 * k as f32;
                p.add(Shape::ellipse_filled(rect.center() + vec2(0.0, side * 0.43), vec2(wide, wide * 0.2) * side, Color32::from_black_alpha(34)));
            }
            if resp.has_focus() { rect.expand(3.0) } else { rect }
        };
        let side = r.width().min(r.height());
        // En mode édition, les deux boutons du haut gardent leur place.
        let (size, up) = if !boxed { (0.49, 0.0) } else if self.arranging.is_some() { (0.47, -0.02) } else { (0.54, 0.02) };
        // Ce qui dépasse de la première rangée reste entier.
        let p = p.with_clip_rect(ui.clip_rect().with_min_y(ui.clip_rect().top() - side * 0.12));
        let (badge, light) = (self.cfg.pass.badges.get(&n).copied(), self.light_turn(ui));
        let c = r.center() - vec2(0.0, up * side);
        if age < SETTLED {
            ui.ctx().request_repaint();
            // Par-dessus les cases voisines, le temps de se poser.
            let over = ui.ctx().layer_painter(eframe::egui::LayerId::new(eframe::egui::Order::Tooltip, Id::unique("badge posé")));
            let ((scale, lift, turned), after) = (landing(age), (age - LANDS) / (SETTLED - LANDS));
            if after > 0.0 {
                ripple(&over, c, side, color, after);
            }
            self.pin(&over, (c - vec2(0.0, lift * side), side * size * scale), turned, n, badge, light);
            if after > 0.0 {
                // Plus il est rare, plus il en jaillit d'étoiles.
                sparks(&over, c, side, color, after, 7 + 4 * rarity(n) as usize);
            }
        } else {
            self.pin(&p, (c, side * size), 1.0, n, badge, light);
        }
        if self.touched.is_some_and(|(.., focus)| focus) {
            self.ux.ring(ui, r, self.round(side));
        }
    }

    /// Depuis combien de secondes cette case se pose ; `SETTLED` : elle l'est.
    fn landed_for(&mut self, key: &str) -> f32 {
        let age = self.landed.as_ref().filter(|(k, _)| k == key).map_or(SETTLED, |(_, at)| at.elapsed().as_secs_f32());
        if age > SETTLED {
            self.landed = None;
        }
        age.min(SETTLED)
    }

    /// Une tuile de personnage sur l'accueil : elle y tombe, rebondit, et des étoiles à la couleur de sa console en jaillissent.
    pub fn character_tile(&mut self, ui: &Ui, rect: Rect, key: &str, piece: &Piece) {
        let (n, age) = (piece.text.parse().unwrap_or(0), self.landed_for(key));
        if age >= SETTLED {
            return self.character(ui.painter(), rect, n, None, piece.tint);
        }
        ui.ctx().request_repaint();
        let over = ui.ctx().layer_painter(eframe::egui::LayerId::new(eframe::egui::Order::Tooltip, Id::unique("tuile posée")));
        let ((scale, lift, _), after) = (landing(age), (age - LANDS) / (SETTLED - LANDS));
        let (c, side) = (rect.center(), rect.width().min(rect.height()));
        let [red, green, blue] = piece.tint.unwrap_or(crate::tuiles::color(n));
        let color = Color32::from_rgb(red, green, blue).lerp_to_gamma(Color32::WHITE, 0.3);
        if after > 0.0 {
            ripple(&over, c, side, color, after);
            sparks(&over, c, side * 1.2, color, after, 14);
        }
        self.character(&over, Rect::from_center_size(c - vec2(0.0, lift * side), rect.size() * scale), n, None, piece.tint);
    }

    /// Le badge, ou la tuile, de cette case vient d'être posé : il tombe à sa place, avec son bruit.
    pub fn land(&mut self, key: &str) {
        let tile = self.piece(key).is_some_and(|p| p.what == What::Tile);
        let Some(n) = self.badge_of(key).or(tile.then_some(ALL - 1)) else { return };
        if !self.cfg.style.still {
            self.landed = Some((key.into(), Instant::now()));
        }
        self.sound(Cue::Pin(rarity(n.min(ALL - 1))));
    }

    /// Ce que le bandeau en dit : sa rareté et son jeu.
    pub fn badge_line(&self, n: usize) -> String {
        let n = n.min(ALL - 1);
        format!("{}  ·  {}", finish_name(rarity(n)), badge_name(n).1)
    }

    /// Pose ce badge sur l'accueil, en main : reste à choisir sa place. Ou l'en retire.
    fn stick_badge(&mut self, n: usize) {
        if let Some(key) = self.stuck_badge(n) {
            self.remove_piece(&key);
            return self.toast(tr!("Retiré de l'accueil"));
        }
        self.close_pull();
        if !matches!(self.plan(), Plan::Grid | Plan::Channels | Plan::Pages) {
            // Les autres accueils n'ont pas de cases.
            self.switch(Tab::Settings);
            (self.styling, self.style_page) = (true, 3);
            return self.toast(tr!("Un badge se pose sur un accueil à cases : choisis Grille, Chaînes ou Pages."));
        }
        self.switch(Tab::Home);
        let key = self.new_piece(What::Badge, &n.to_string());
        // La première case libre, sans pousser ce qui est déjà rangé.
        let grid = &mut self.cfg.style.grid;
        match grid.iter().position(String::is_empty) {
            Some(i) => grid[i] = key.clone(),
            None => grid.push(key.clone()),
        }
        self.arranging = Some(Default::default());
        (self.grid_held, self.grid_follow) = (Some(key.clone()), Some(key));
        self.save();
    }

    /// Dans « Ajouter » : les badges gagnés qui ne sont pas encore sur l'accueil.
    pub fn badge_choices(&mut self, ui: &Ui, space: Rect, y: &mut f32) {
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        let free: Vec<usize> = self.cfg.pass.badges.keys().copied().filter(|n| self.stuck_badge(*n).is_none()).collect();
        text(&p, pos2(space.left() + 4.0, *y + 20.0), Align2::LEFT_CENTER, tr!("Tes badges"), 20.0, true, pal.text, 300.0);
        *y += 42.0;
        if free.is_empty() {
            let hint = if self.cfg.pass.badges.is_empty() { tr!("Gagne-les à la machine à capsules, dans Pass → Badges.") } else { tr!("Ils sont tous sur l'accueil.") };
            text(&p, pos2(space.left() + 4.0, *y + 10.0), Align2::LEFT_CENTER, hint, 14.0, false, pal.muted, space.width());
            *y += 34.0;
            return;
        }
        let (side, gap) = (92.0, 10.0);
        let columns = ((space.width() + gap) / (side + gap)).floor().max(1.0) as usize;
        for (i, n) in free.iter().enumerate() {
            let r = Rect::from_min_size(pos2(space.left() + (i % columns) as f32 * (side + gap), *y + (i / columns) as f32 * (side + gap)), vec2(side, side));
            let resp = self.ux.hit(ui, r, Id::unique(("poser badge", n)), badge_name(*n).0);
            if ui.is_rect_visible(r) {
                ui::gradient(&p, r, 18.0, pal.plate);
                self.badge_drawn(ui, &p, r.shrink(6.0), *n);
            }
            if resp.has_focus() {
                self.ux.ring(ui, r, 18.0);
            }
            if resp.clicked() {
                self.drop_piece(What::Badge, *n, [1, 1]);
            }
        }
        *y += free.len().div_ceil(columns) as f32 * (side + gap);
    }

    fn wear_badge(&mut self, worn: u8) {
        self.cfg.pass.badge = worn;
        self.save();
        self.tell_friends();
    }

    /// Les vrais sons, si le joueur a le jeu ; sans lui, ou si sa copie est compressée, les nôtres.
    fn want_party(&mut self) {
        let Some(game) = self.games.iter().find(|g| g.engine.id == "dolnative" && g.code.starts_with("GP5") && g.key != self.party.key).cloned() else { return };
        if !self.party.clips.is_empty() {
            return;
        }
        self.party.key.clone_from(&game.key);
        let read = move || crate::music::effects(&game, &PARTY)?.iter().map(|s| crate::sounds::clip(s).map(Into::into)).collect::<Option<Vec<_>>>();
        self.background(async move { Some(Event::Party(tokio::task::spawn_blocking(read).await.ok()??)) });
    }

    fn machine_sound(&mut self, n: u8) {
        let cue = self.party.clips.get(n as usize).map_or(Cue::Machine(n), |s| Cue::Clip(s.clone()));
        self.sound(cue);
    }

    /// Un tour : le badge est gagné et gardé avant même que l'animation commence.
    fn turn_machine(&mut self) {
        let pass = &mut self.cfg.pass;
        let Some(n) = pick(&pass.badges, [chance(), chance()]) else { return };
        if !pass.pay(PRICE) {
            let missing = PRICE - pass.points();
            return self.toast(tr!("Il te manque {0} points", missing));
        }
        let day = Self::pass_day();
        pass.badges.insert(n, Badge { won: day, clean: day });
        self.save();
        self.pull = Some(Pull { n, at: Instant::now(), voiced: 0 });
    }

    /// Fermer pendant l'animation montre d'abord le badge.
    pub fn close_pull(&mut self) -> bool {
        if self.pull.is_none() && let Some(look) = self.shown_badge.take() {
            self.covers.remove(&format!("grand:{}", look.n));
            self.ux.refocus = Some(match self.stuck_badge(look.n).filter(|_| self.tab == Tab::Home) {
                Some(key) => Id::unique(("case à soi", &*key)),
                None => Id::unique(("badge", look.n)),
            });
            return true;
        }
        let Some(pull) = &mut self.pull else { return false };
        let (open, sounds) = (open_at(rarity(pull.n)), cues(rarity(pull.n)).len());
        if pull.at.elapsed().as_secs_f32() < open {
            pull.at = Instant::now().checked_sub(std::time::Duration::from_secs_f32(open)).unwrap_or(pull.at);
            pull.voiced = pull.voiced.max(sounds - 2);
        } else {
            self.covers.remove(&format!("grand:{}", pull.n));
            self.pull = None;
            self.ux.refocus = Some(Id::unique("tourner machine"));
        }
        true
    }

    pub fn show_pull(&mut self, ctx: &Context) {
        let Some(pull) = &mut self.pull else { return self.show_look(ctx) };
        let (t, finish) = (pull.at.elapsed().as_secs_f32(), rarity(pull.n));
        let (open, done) = (open_at(finish), open_at(finish) + 0.8);
        let cues = cues(finish);
        let due = cues.iter().filter(|c| t >= c.0).count();
        let cue = (due > pull.voiced).then(|| cues[due - 1].1);
        pull.voiced = pull.voiced.max(due);
        let n = pull.n;
        let (name, title) = badge_name(n);
        if let Some(cue) = cue {
            self.machine_sound(cue);
        }
        ctx.request_repaint();
        (self.ux.first, self.ux.last) = (None, None);
        let whole = self.upper.unwrap_or(ctx.content_rect());
        let size = vec2(640.0, (whole.height() - 40.0).min(620.0));
        let beside = ui::popup(ctx, "capsule", size, 190, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().with_clip_rect(whole));
            let colors = [pal.accent, pal.second];
            let gone = step(t, COME, COME + 0.5);
            let middle = rect.center() - vec2(0.0, 50.0);
            let mut back = p.clone();
            back.set_opacity(1.0 - gone);
            // La couleur ne dit que la rareté déjà montrée.
            let shown = (1..=finish).filter(|n| t >= climb(*n)).count() as u8;
            let color = metal(shown, t * 0.4);
            if gone < 1.0 {
                let full = rect.shrink2(vec2(60.0, 0.0)).with_max_y(rect.bottom() - 66.0);
                // L'image s'approche de la trappe quand la capsule en sort.
                let near = 1.0 + 0.55 * step(t, OUT - 0.35, OUT + 0.1);
                let (hatch, _) = places(full);
                let r = Rect::from_min_max(hatch + (full.min - hatch) * near, hatch + (full.max - hatch) * near).translate(vec2(0.0, -150.0 * (near - 1.0)));
                let act = Act {
                    turn: (0..4).map(|i| step(t, TURN + i as f32 * 0.15, TURN + i as f32 * 0.15 + 0.12)).sum::<f32>() * TAU / 4.0,
                    stir: step(t, STIR, STIR + 0.2) * (1.0 - step(t, OUT - 0.25, OUT + 0.15)),
                    flap: step(t, OUT - 0.1, OUT + 0.1) * (1.0 - step(t, BOUNCE + 0.1, BOUNCE + 0.35)),
                    lit: step(t, 0.3, 0.4),
                };
                let jolt = act.stir * vec2((t * 61.0).sin(), (t * 47.0).cos() * 0.6) * 2.5;
                machine(&back, r.translate(jolt), t, act, PRICE, colors);
                let (hatch, slot) = places(r);
                // Ce que coûte ce tour quitte le compteur, au-dessus de la fente où la pièce entre.
                crate::essai::spent(&p, slot + vec2(190.0, -210.0), t, self.cfg.pass.points() + PRICE, PRICE);
                if t < 0.36 {
                    let x = step(t, 0.0, 0.34);
                    let from = slot + vec2(150.0, -190.0);
                    coin(&p, from.lerp(slot, x) - vec2(0.0, 70.0 * (x * PI).sin()), 24.0 - 10.0 * x, (t * 22.0).cos() * (1.0 - x));
                }
                // Elle tombe de la trappe, rebondit deux fois, roule, puis vient vers le joueur.
                if t > OUT {
                    let k = r.height();
                    let (x, size) = (t - OUT, 0.056 * k);
                    let hop = |from: f32, long: f32, high: f32| if x > from && x < from + long { high * ((x - from) / long * PI).sin() } else { 0.0 };
                    let floor = 0.125 * k * (x / 0.25).min(1.0).powi(2) - hop(0.25, 0.28, 0.085 * k) - hop(0.53, 0.16, 0.025 * k);
                    let start = hatch + vec2(0.17 * k * step(x, 0.05, 0.8), floor);
                    p.add(Shape::ellipse_filled(hatch + vec2(0.17 * k * step(x, 0.05, 0.8), 0.18 * k), vec2(size, size * 0.2), Color32::from_black_alpha((70.0 * (1.0 - gone)) as u8)));
                    glow(&p, start.lerp(middle, gone), size * 2.6 + 90.0 * gone, color.gamma_multiply(0.5));
                    capsule(&p, start.lerp(middle, gone), size + (110.0 - size) * gone, 0.3 + (0.8 - x).max(0.0) * 5.0, color, 0.0);
                }
            } else if t < done {
                // Elle tremble de plus en plus ; à chaque marche, un éclair et une couleur de plus.
                let hot = step(t, HEAT, open);
                let since = (1..=finish).map(|n| t - climb(n)).filter(|x| *x >= 0.0).fold(9.0, f32::min);
                rays(&p, middle, 330.0 * hot + 60.0, t * 2.0, color.gamma_multiply(0.5 * hot * (1.0 - step(t, open, done))));
                glow(&p, middle, 160.0 + 160.0 * hot, color.gamma_multiply(0.7 * hot));
                if since < 0.4 {
                    p.circle_stroke(middle, 110.0 + 420.0 * since, Stroke::new(16.0 * (1.0 - since / 0.4), color.gamma_multiply(1.0 - since / 0.4)));
                }
                let shiver = hot * (t * 46.0).sin() * 0.16;
                let size = 110.0 * (1.0 + 0.16 * (1.0 - (since / 0.25).min(1.0)) + 0.06 * hot * (t * 23.0).sin());
                let (at, turn) = (middle + vec2(shiver * 40.0, 0.0), 0.3 * (1.0 - hot) + shiver);
                capsule(&p, at, size, turn, color, step(t, open, done));
                // La lumière passe par la fente.
                if t < open {
                    let along = eframe::egui::emath::Rot2::from_angle(turn) * vec2(size * 1.02, 0.0);
                    p.line_segment([at - along, at + along], Stroke::new(1.0 + 13.0 * hot * hot, Color32::from_rgb(255, 250, 226).gamma_multiply(hot)));
                }
            }
            if t < open {
                self.ux.spoken = tr!("La capsule arrive…").into();
                if self.ux.button(ui, Rect::from_center_size(rect.center_bottom() - vec2(0.0, 40.0), vec2(150.0, 40.0)), Id::unique("passer capsule"), tr!("Passer"), Kind::Plain) {
                    self.close_pull();
                }
                return;
            }
            let color = metal(finish, t * 0.2);
            rays(&p, middle, 420.0, t, color.gamma_multiply(0.42 * step(t, open, done)));
            glow(&p, middle, 250.0, color.gamma_multiply(0.5));
            let flash = 1.0 - step(t, open, open + 0.35);
            // Le badge fait un tour sur lui-même en arrivant.
            let grown = spring((t - open) / 0.6).max(0.0);
            let turned = (TAU * 1.5 * (1.0 - step(t, open, done + 0.3))).cos();
            let light = -PI / 2.0 + 1.4 * (t * 1.3).sin();
            self.pin(&p, (middle, 128.0 * grown), turned, n, Some(Badge { clean: Self::pass_day(), ..Badge::default() }), light);
            if finish > 1 && !self.light() {
                crate::guide::confetti(&p, whole, t, color);
            }
            for n in 0..18 {
                let a = n as f32 / 18.0 * TAU + luck(n, 2.0);
                let far = step(t, open, open + 0.9);
                pass::star(&p, middle + vec2(a.cos(), a.sin()) * (90.0 + 190.0 * far * (0.6 + luck(n, 3.0))), 10.0 * (1.0 - far), t * 3.0, Color32::from_rgb(255, 236, 170));
            }
            let wave = (t - open) / 0.6;
            if wave < 1.0 {
                p.circle_stroke(middle, 90.0 + 520.0 * wave, Stroke::new(26.0 * (1.0 - wave), Color32::WHITE.gamma_multiply(0.8 * (1.0 - wave))));
            }
            if flash > 0.0 {
                p.rect_filled(whole, 0.0, Color32::WHITE.gamma_multiply(0.7 * flash));
            }
            let low = rect.bottom();
            text(&p, pos2(middle.x, low - 138.0), Align2::CENTER_CENTER, name, 25.0, true, Color32::WHITE, rect.width() - 30.0);
            text(&p, pos2(middle.x, low - 108.0), Align2::CENTER_CENTER, &format!("{}  ·  {title}", finish_name(finish)), 16.0, true, metal(finish, t * 0.2), 600.0);
            self.ux.spoken = tr!("Tu as gagné le badge {0}", name);
            let more = self.cfg.pass.points() >= PRICE && self.cfg.pass.badges.len() < ALL;
            let count = if more { 3.0 } else { 2.0 };
            let slot = |i: f32| Rect::from_min_size(pos2(rect.center().x - count * 100.0 + i * 200.0 + 6.0, low - 64.0), vec2(188.0, 46.0));
            if self.ux.button(ui, slot(0.0), Id::unique("porter badge"), tr!("Le porter"), Kind::Primary) {
                self.wear_badge(n as u8 + 1);
                self.close_pull();
            }
            if self.ux.button(ui, slot(1.0), Id::unique("fermer capsule"), tr!("Fermer"), Kind::Plain) {
                self.close_pull();
            }
            if more && self.ux.button(ui, slot(2.0), Id::unique("encore capsule"), &tr!("Encore  ·  {0} points", PRICE), Kind::Plain) {
                self.turn_machine();
            }
        });
        if beside {
            self.close_pull();
        } else if self.pull.is_some() && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }

    /// Un badge en grand : la lumière suit la souris, et la poussière s'en va en frottant, ou d'un coup de chiffon au bouton.
    fn show_look(&mut self, ctx: &Context) {
        let Some(mut look) = self.shown_badge.take() else { return };
        let Some(badge) = self.cfg.pass.badges.get(&look.n).copied() else { return };
        let ((name, title), finish) = (badge_name(look.n), rarity(look.n));
        ctx.request_repaint();
        (self.ux.first, self.ux.last) = (None, None);
        let whole = self.upper.unwrap_or(ctx.content_rect());
        let size = vec2((whole.width() - 40.0).min(780.0), (whole.height() - 40.0).min(560.0));
        let (mut close, mut stick) = (false, false);
        let beside = ui::popup(ctx, "badge en grand", size, 200, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().with_clip_rect(whole));
            let time = ui.input(|i| i.time) as f32;
            let (c, r) = (rect.center_top() + vec2(0.0, 194.0), 160.0);
            let color = metal(finish, time * 0.1);
            glow(&p, c, 330.0, color.gamma_multiply(0.4));
            let mouse = ui.input(|i| i.pointer.hover_pos().map(|at| (at, i.pointer.delta().length())));
            let near = mouse.filter(|(at, _)| (*at - c).length() < r * 2.2);
            let light = near.map_or(-PI / 2.0 + 1.2 * (time * 0.8).sin(), |(at, _)| (at - c).angle());
            self.pin(&p, (c, r), 1.0, look.n, Some(Badge { clean: Self::pass_day(), ..badge }), light);
            let (at, glints) = (Rect::from_center_size(c, vec2(2.0, 2.0) * r * pins::WIDE), self.want_pin("grand", look.n));
            // Un reflet le traverse de temps en temps.
            let band = (time * 0.45).rem_euclid(3.0) * 3.0 - 2.0;
            if let Some((_, glints)) = glints.filter(|_| band < 2.0) {
                veil(&p, at, glints, |i| {
                    let shine = (90.0 * (1.0 - (grain(i).x + grain(i).y * 0.5 - band).abs() / 0.4).max(0.0)) as u8;
                    Color32::from_rgb_additive(shine, shine, shine)
                });
            }

            let dusty_now = look.shone.is_none() && look.dust.iter().any(|d| *d > 0.0);
            if dusty_now {
                let mut cloth = None;
                if let Some((at, moved)) = mouse.filter(|(at, _)| (*at - c).length() < r * 1.15) {
                    cloth = Some(at);
                    if moved > 0.5 {
                        rub(&mut look.dust, (at - c) / r / pins::WIDE, (moved / 90.0).min(0.5));
                        look.rubbed = (at, Some(Instant::now()));
                    }
                }
                if let Some(since) = look.swipe {
                    // Un passage de gauche à droite, chacun un peu plus bas que le précédent.
                    let x = since.elapsed().as_secs_f32() / 0.4;
                    let at = vec2(step(x, 0.0, 1.0) * 2.4 - 1.2, [-0.66, -0.22, 0.22, 0.66][(look.swipes - 1) % 4]);
                    for n in 0..6 {
                        rub(&mut look.dust, at - vec2(n as f32 * 0.09, 0.0), 0.35);
                    }
                    cloth = Some(c + at * r);
                    look.rubbed = (c + at * r, Some(Instant::now()));
                    if x >= 1.0 {
                        look.swipe = None;
                    }
                }
                if let Some((_, glints)) = glints {
                    dusty(&p, at, glints, &look.dust);
                }
                if let (at, Some(since)) = look.rubbed {
                    let age = since.elapsed().as_secs_f32();
                    for n in 0..12 {
                        let far: eframe::egui::Vec2 = vec2((luck(n, 5.0) - 0.5) * 120.0, -30.0 - 70.0 * luck(n, 6.0)) * (0.3 + age);
                        p.circle_filled(at + far, 1.5 + 2.5 * luck(n, 7.0), Color32::from_rgb(214, 206, 192).gamma_multiply((0.7f32 - age).max(0.0)));
                    }
                }
                if let Some(at) = cloth {
                    let spot = Rect::from_center_size(at, vec2(78.0, 62.0));
                    p.rect(spot, 16.0, pal.second, Stroke::new(2.0, pal.second.lerp_to_gamma(Color32::WHITE, 0.5)), StrokeKind::Inside);
                    for n in 0..3 {
                        p.line_segment([spot.left_top() + vec2(18.0 + n as f32 * 20.0, 10.0), spot.left_bottom() + vec2(14.0 + n as f32 * 20.0, -10.0)], Stroke::new(2.0, Color32::from_white_alpha(70)));
                    }
                }
                // Il n'en reste presque plus : le badge est propre pour une semaine.
                if remaining(&look.dust) < 0.06 {
                    look.shone = Some(Instant::now());
                    if let Some(b) = self.cfg.pass.badges.get_mut(&look.n) {
                        b.clean = Self::pass_day();
                    }
                    self.save();
                    self.sound(Cue::Trophy);
                }
            }
            if let Some(age) = look.shone.map(|s| s.elapsed().as_secs_f32()).filter(|a| *a < 1.4) {
                for n in 0..14 {
                    let a = n as f32 / 14.0 * TAU;
                    pass::star(&p, c + vec2(a.cos(), a.sin()) * r * (0.7 + 0.7 * age), 16.0 * (1.4 - age), age * 2.0, Color32::from_rgb(255, 240, 190));
                }
            }

            let low = rect.bottom();
            text(&p, pos2(c.x, low - 172.0), Align2::CENTER_CENTER, name, 25.0, true, Color32::WHITE, rect.width() - 30.0);
            let when = chrono::NaiveDate::from_num_days_from_ce_opt(badge.won).map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default();
            text(&p, pos2(c.x, low - 142.0), Align2::CENTER_CENTER, &format!("{}  ·  {title}  ·  {when}", finish_name(finish)), 15.0, true, color, 610.0);
            let hint = if dusty_now { tr!("Il a pris la poussière : frotte-le, ou passe le chiffon.") } else if look.shone.is_some() { tr!("Il brille comme au premier jour !") } else { "" };
            text(&p, pos2(c.x, low - 112.0), Align2::CENTER_CENTER, hint, 14.5, false, Color32::from_white_alpha(220), rect.width() - 30.0);
            self.ux.spoken = format!("{name}. {hint}");
            let count = if dusty_now { 4.0 } else { 3.0 };
            let each = (rect.width() / 4.0).min(210.0);
            let slot = |i: f32| Rect::from_min_size(pos2(rect.center().x + (i - count / 2.0) * each + 5.0, low - 70.0), vec2(each - 10.0, 46.0));
            if dusty_now && self.ux.button(ui, slot(0.0), Id::unique("passer le chiffon"), tr!("Dépoussiérer"), Kind::Primary) && look.swipe.is_none() {
                (look.swipe, look.swipes) = (Some(Instant::now()), look.swipes + 1);
                self.sound(Cue::Step);
            }
            let worn = self.cfg.pass.badge as usize == look.n + 1;
            if self.ux.button(ui, slot(count - 3.0), Id::unique("porter badge"), if worn { tr!("Le retirer") } else { tr!("Le porter") }, if dusty_now { Kind::Plain } else { Kind::Primary }) {
                self.wear_badge(if worn { 0 } else { look.n as u8 + 1 });
            }
            let there = self.stuck_badge(look.n).is_some();
            stick = self.ux.button(ui, slot(count - 2.0), Id::unique("coller badge"), if there { tr!("Retirer de l'accueil") } else { tr!("Poser sur l'accueil") }, Kind::Plain);
            close |= self.ux.button(ui, slot(count - 1.0), Id::unique("fermer badge"), tr!("Fermer"), Kind::Plain);
        });
        let n = look.n;
        self.shown_badge = Some(look);
        if stick {
            self.stick_badge(n);
        } else if beside || close {
            self.close_pull();
        } else if !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_collection_has_forty_different_characters() {
        assert_eq!(ALL, 40);
        for (i, (name, console, file)) in BADGES.iter().enumerate() {
            assert!(covers::boxart(console, file).unwrap().starts_with("https://raw.githubusercontent.com/libretro-thumbnails/"));
            assert!(BADGES[..i].iter().all(|b| b.0 != *name && b.2 != *file), "{name}");
        }
    }

    #[test]
    fn the_sounds_of_a_turn_come_in_order() {
        for r in 0..4 {
            let all = cues(r);
            assert!(all.windows(2).all(|w| w[0].0 < w[1].0), "{r}");
            assert_eq!((all.len(), all[all.len() - 2].0), (8 + r as usize, open_at(r)));
        }
    }

    #[test]
    fn a_placed_badge_falls_bounces_and_rests() {
        assert!(landing(0.0).0 > 1.8 && landing(0.0).1 > 0.5);
        assert!(landing(LANDS + 0.01).0 < 0.9, "le choc l'écrase");
        assert!(landing(LANDS + 0.065).1 > 0.05, "il rebondit");
        let (scale, lift, face) = landing(SETTLED);
        assert!((scale - 1.0).abs() < 0.01 && lift == 0.0 && face == 1.0);
    }

    #[test]
    fn dust_settles_after_a_week_and_four_wipes_clean_it() {
        let badge = Badge { won: 100, clean: 100 };
        assert_eq!((badge.dust(106), badge.dust(107) > 0.3, badge.dust(400)), (0.0, true, 1.0));
        assert_eq!(badge.dust(50), 0.0); // une horloge reculée ne salit rien
        let mut dust = vec![1.0; GRAIN * GRAIN];
        for y in [-0.66, -0.22, 0.22, 0.66] {
            (0..40).for_each(|x| rub(&mut dust, vec2(x as f32 * 0.06 - 1.2, y), 0.35));
        }
        assert!(remaining(&dust) < 0.06);
    }

    #[test]
    fn the_odds_are_those_written_and_every_badge_comes_once() {
        assert_eq!(RARITIES.map(|r| r.2), [0, 1, 2, 3].map(|r| (0..ALL).filter(|n| rarity(*n) == r).count()));
        let mut count = [0; 4];
        (0..100).for_each(|n| count[rarity(pick(&BTreeMap::new(), [n, 7]).unwrap()) as usize] += 1);
        assert_eq!(count, RARITIES.map(|r| r.1));
        let mut won = BTreeMap::new();
        for n in 0..ALL as u64 {
            let place = pick(&won, [n * 37, n * 11]).unwrap();
            assert!(won.insert(place, Badge::default()).is_none());
        }
        assert_eq!(pick(&won, [0, 0]), None);
    }
}
