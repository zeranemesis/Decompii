//! Le pass de combat : jouer donne de l'XP, l'XP monte les paliers, chaque palier offre une récompense.
//! Tout est gratuit, rien n'expire, et rien de ce que Decompii offrait déjà n'est derrière un palier.
use crate::{
    App,
    engines::ENGINES,
    library::Game,
    screens::scroll,
    style::DUOS,
    ui::{self, GREEN, gradient, text},
};
use chrono::{Datelike, Timelike};
use eframe::egui::{Align2, Color32, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, ecolor::Hsva, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::{FRAC_PI_2, TAU},
};

/// Une couleur de `DUOS`, un cadre de portrait, un titre, ou un fond animé ; les trois derniers comptent à partir de 1.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reward {
    Color(usize),
    Frame(u8),
    Title(u8),
    Effect(u8),
}
use Reward::{Color, Effect, Frame, Title};

const REWARDS: [Reward; 30] = [
    Title(1), Frame(1), Color(8), Effect(1), Title(2), Frame(2), Color(9), Title(3), Effect(2), Frame(3),
    Title(4), Color(10), Frame(4), Title(5), Effect(3), Color(11), Title(6), Frame(5), Effect(4), Title(7),
    Frame(6), Color(12), Title(8), Effect(5), Frame(7), Title(9), Color(13), Effect(6), Frame(8), Title(10),
];

const FRAMES: [&str; 8] = [later!("Bronze"), later!("Argent"), later!("Feuillage"), later!("Constellation"), later!("Or royal"), later!("Flammes"), later!("Cristal"), later!("Arc-en-ciel")];
const TITLES: [&str; 10] = [
    later!("Débutant"), later!("Curieux"), later!("Habitué"), later!("Chasseur de défis"), later!("Collectionneur"),
    later!("Passionné"), later!("Marathonien"), later!("Expert"), later!("Maître du jeu"), later!("Légende"),
];
const EFFECTS: [&str; 6] = [later!("Bulles"), later!("Neige"), later!("Étoiles"), later!("Pixels"), later!("Lucioles"), later!("Aurore")];

const PER_MINUTE: u64 = 10;
pub const PER_SUCCESS: u32 = 100;
/// Une partie oubliée toute la nuit ne vaut pas une nuit de jeu.
const LONGEST: u64 = 4 * 3600;
const DAILY: u32 = 100;
const WEEKLY: u32 = 400;

/// Ce que coûte le palier `n` (le premier est 0) : vite au début, puis de plus en plus long.
fn cost(n: usize) -> u32 {
    [300, 500, 800][(n / 10).min(2)]
}

/// Le palier atteint, l'XP dans le suivant, et ce qu'il demande.
fn level(xp: u32) -> (usize, u32, u32) {
    let mut left = xp;
    for n in 0..REWARDS.len() {
        if left < cost(n) {
            return (n, left, cost(n));
        }
        left -= cost(n);
    }
    (REWARDS.len(), 0, 0)
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
enum Goal {
    Total(u32),
    Games(u32),
    Long(u32),
    Favourite(u32),
    Days(u32),
    /// Un jeu précis : sa clé, son titre.
    Game(String, String, u32),
    /// Une console, par son moteur.
    Console(String, u32),
    /// Un jeu jamais lancé.
    New(u32),
    Evening(u32),
}

impl Goal {
    fn label(&self) -> String {
        match self {
            Goal::Total(n) => tr!("Joue {0} minutes en tout", n),
            Goal::Games(n) => tr!("Joue à {0} jeux, 5 minutes chacun", n),
            Goal::Long(n) => tr!("Joue {0} minutes d'affilée", n),
            Goal::Favourite(n) => tr!("Joue {0} minutes à tes favoris", n),
            Goal::Days(n) => tr!("Joue {0} jours différents", n),
            Goal::Game(_, title, n) => tr!("Joue {0} minutes à {1}", n, title),
            Goal::Console(id, n) => tr!("Joue {0} minutes sur {1}", n, ENGINES.iter().find(|e| e.id == id).map_or("", |e| e.console)),
            Goal::New(n) => tr!("Essaie un nouveau jeu {0} minutes", n),
            Goal::Evening(n) => tr!("Joue {0} minutes après 18 h", n),
        }
    }

    fn wanted(&self) -> u32 {
        use Goal::*;
        let (Total(n) | Games(n) | Long(n) | Favourite(n) | Days(n) | Game(.., n) | Console(_, n) | New(n) | Evening(n)) = self;
        *n
    }
}

/// Un jour, ou une semaine : ses trois défis, et ce qui a été joué depuis son début.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
struct Round {
    /// Le rang du jour ou de la semaine dans le calendrier.
    at: i32,
    goals: Vec<Goal>,
    /// Les défis déjà payés, par leur rang.
    won: BTreeSet<usize>,
    games: BTreeMap<String, u64>,
    longest: u64,
    /// Le temps passé d'une certaine façon : « favori », « neuf », « soir », ou l'identifiant d'un moteur.
    ways: BTreeMap<String, u64>,
    days: BTreeSet<i32>,
}

impl Round {
    fn done(&self, goal: &Goal) -> u32 {
        let way = |name: &str| self.ways.get(name).map_or(0, |s| s / 60);
        let n = match goal {
            Goal::Total(_) => self.games.values().sum::<u64>() / 60,
            Goal::Games(_) => self.games.values().filter(|s| **s >= 300).count() as u64,
            Goal::Long(_) => self.longest / 60,
            Goal::Favourite(_) => way("favori"),
            Goal::Days(_) => self.days.len() as u64,
            Goal::Game(key, ..) => self.games.get(key).map_or(0, |s| s / 60),
            Goal::Console(id, _) => way(id),
            Goal::New(_) => way("neuf"),
            Goal::Evening(_) => way("soir"),
        };
        (n as u32).min(goal.wanted())
    }

    /// Ajoute une partie, et rend le nombre de défis qu'elle termine.
    fn play(&mut self, key: &str, secs: u64, ways: &[&str], day: i32) -> u32 {
        *self.games.entry(key.into()).or_default() += secs;
        self.longest = self.longest.max(secs);
        ways.iter().for_each(|w| *self.ways.entry(w.to_string()).or_default() += secs);
        if secs >= 300 {
            self.days.insert(day);
        }
        let fresh: Vec<usize> = (0..self.goals.len()).filter(|i| !self.won.contains(i) && self.done(&self.goals[*i]) >= self.goals[*i].wanted()).collect();
        self.won.extend(&fresh);
        fresh.len() as u32
    }
}

/// Ce que la bibliothèque permet : jamais « joue à cinq jeux » à qui n'en a que deux.
#[derive(Default)]
struct Choices {
    owned: usize,
    /// Les jeux prêts à lancer dont le titre tient dans un défi.
    ready: Vec<(String, String)>,
    /// Les moteurs de ces jeux, s'il y en a plusieurs.
    consoles: Vec<&'static str>,
    favourites: bool,
    fresh: bool,
}

/// Les sortes de défis possibles, chacune avec ses variantes.
fn kinds(choices: &Choices, week: bool) -> Vec<Vec<Goal>> {
    let some = |make: fn(u32) -> Goal, day: &[u32], long: &[u32]| if week { long } else { day }.iter().map(|n| make(*n)).collect::<Vec<_>>();
    let games = some(Goal::Games, &[2, 3, 4], &[4, 5, 6, 7]).into_iter().filter(|g| g.wanted() as usize <= choices.owned).collect();
    let minutes: &[u32] = if week { &[60, 90, 120] } else { &[10, 15, 20, 25] };
    let each = |make: &dyn Fn(u32) -> Goal| minutes.iter().map(|n| make(*n)).collect::<Vec<_>>();
    let mut all = vec![
        some(Goal::Total, &[20, 30, 40, 45, 60], &[150, 180, 240, 300]),
        some(Goal::Long, &[15, 20, 25, 30, 40], &[45, 60, 75, 90]),
        some(Goal::Evening, &[10, 15, 20, 30], &[60, 90, 120]),
        games,
        if week { some(Goal::Days, &[], &[3, 4, 5]) } else { vec![] },
        if choices.favourites { some(Goal::Favourite, &[10, 15, 20, 30], &[60, 90, 120]) } else { vec![] },
        if choices.fresh { some(Goal::New, &[5, 10, 15], &[30, 45, 60]) } else { vec![] },
        choices.ready.iter().flat_map(|(key, title)| each(&|n| Goal::Game(key.clone(), title.clone(), n))).collect(),
        choices.consoles.iter().flat_map(|id| each(&|n| Goal::Console(id.to_string(), n))).collect(),
    ];
    all.retain(|k| !k.is_empty());
    all
}

/// Trois défis de sortes différentes, tirés au sort par la date, sans reprendre ceux d'avant.
fn draw(at: i32, mut kinds: Vec<Vec<Goal>>, before: &[Goal]) -> Vec<Goal> {
    // SplitMix64 : le même jour donne toujours le même tirage.
    let mut seed = at as u64;
    let mut luck = |n: usize| {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (seed ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    };
    for i in (1..kinds.len()).rev() {
        kinds.swap(i, luck(i + 1));
    }
    // Les sortes de la veille passent en dernier : elles ne reviennent que si la bibliothèque n'en permet pas d'autres.
    kinds.sort_by_key(|k| before.iter().any(|b| std::mem::discriminant(b) == std::mem::discriminant(&k[0])));
    let pick = |mut kind: Vec<Goal>| {
        kind.retain(|g| !before.contains(g));
        (!kind.is_empty()).then(|| kind.swap_remove(luck(kind.len())))
    };
    kinds.into_iter().filter_map(pick).take(3).collect()
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Pass {
    xp: u32,
    today: Round,
    week: Round,
    /// Le cadre et le titre portés ; 0 : aucun. Les amis les voient.
    pub frame: u8,
    pub title: u8,
    /// La carte du profil : ses couleurs (rang dans `DUOS`) et son fond animé, à part du thème des menus.
    pub color: u8,
    pub effect: u8,
}

impl Pass {
    /// Un nouveau jour ou une nouvelle semaine apporte ses défis.
    fn renew(&mut self, day: i32, choices: impl Fn() -> Choices) {
        // Le jour 1 du calendrier était un lundi.
        for (round, at, week) in [(&mut self.today, day, false), (&mut self.week, (day - 1) / 7, true)] {
            if round.at != at || round.goals.is_empty() {
                *round = Round { at, goals: draw(at, kinds(&choices(), week), &round.goals), ..Round::default() };
            }
        }
    }

    /// Une partie finie : l'XP gagnée, et les défis terminés.
    fn played(&mut self, key: &str, secs: u64, ways: &[&str], day: i32) -> (u32, u32) {
        let secs = secs.min(LONGEST);
        let (daily, weekly) = (self.today.play(key, secs, ways, day), self.week.play(key, secs, ways, day));
        let xp = (secs / 60 * PER_MINUTE) as u32 + daily * DAILY + weekly * WEEKLY;
        self.xp = self.xp.saturating_add(xp);
        (xp, daily + weekly)
    }

    pub fn owns_color(&self, color: usize) -> bool {
        self.owns(Color(color))
    }

    /// Ce que le pass n'offre pas est à tout le monde.
    fn owns(&self, reward: Reward) -> bool {
        REWARDS.iter().position(|r| *r == reward).is_none_or(|n| n < level(self.xp).0)
    }

    /// L'XP qui manque pour le palier de rang `n`.
    fn missing(&self, n: usize) -> u32 {
        let (tier, inside, wanted) = level(self.xp);
        wanted - inside + (tier + 1..=n).map(cost).sum::<u32>()
    }
}

/// Le titre porté par un joueur ; vide sans titre, ou pour un titre d'une version plus récente.
pub fn title(n: u8) -> &'static str {
    TITLES.get((n as usize).wrapping_sub(1)).map_or("", |t| crate::langue::t(t))
}

fn star(p: &Painter, c: Pos2, r: f32, turn: f32, color: Color32) {
    let at = |k: usize| {
        let a = turn - FRAC_PI_2 + k as f32 * TAU / 10.0;
        c + vec2(a.cos(), a.sin()) * if k.is_multiple_of(2) { r } else { r * 0.45 }
    };
    // Un polygone creux ne se remplit pas d'un coup : dix triangles sans couture, puis un trait qui lisse le bord.
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    for k in 0..10 {
        mesh.colored_vertex(at(k), color);
        mesh.add_triangle(0, k as u32 + 1, (k as u32 + 1) % 10 + 1);
    }
    p.add(Shape::mesh(mesh));
    if color.is_opaque() {
        p.add(Shape::closed_line((0..10).map(at).collect(), Stroke::new(1.0, color)));
    }
}

/// Le cadre d'un portrait de rayon `r`, par-dessus son bord.
pub fn frame(p: &Painter, c: Pos2, r: f32, which: u8) {
    let time = p.ctx().input(|i| i.time) as f32;
    let rgb = Color32::from_rgb;
    let spot = |k: usize, of: usize, far: f32, turn: f32| {
        let a = turn + k as f32 * TAU / of as f32;
        (c + vec2(a.cos(), a.sin()) * r * far, a)
    };
    let ring = |far: f32, wide: f32, color| _ = p.circle_stroke(c, r * far, Stroke::new(r * wide, color));
    match which {
        1 => {
            ring(1.04, 0.13, rgb(176, 112, 66));
            ring(1.09, 0.03, rgb(226, 170, 122));
        }
        2 => {
            ring(1.04, 0.13, rgb(168, 178, 194));
            ring(1.0, 0.03, rgb(240, 244, 250));
            ring(1.09, 0.03, rgb(240, 244, 250));
        }
        3 => {
            ring(1.03, 0.07, rgb(74, 138, 78));
            for k in 0..14 {
                let (at, a) = spot(k, 14, 1.07, 0.0);
                let (along, out) = (vec2(-a.sin(), a.cos()) * r * 0.2, vec2(a.cos(), a.sin()) * r * if k % 2 == 0 { 0.1 } else { -0.08 });
                p.add(Shape::convex_polygon(vec![at - along * 0.5, at + out, at + along, at - out * 0.4], if k % 2 == 0 { rgb(122, 200, 112) } else { rgb(88, 168, 92) }, Stroke::NONE));
            }
        }
        4 => {
            ring(1.03, 0.05, rgb(108, 124, 220));
            for k in 0..6 {
                let (at, a) = spot(k, 6, 1.05, time * 0.25);
                star(p, at, r * if k % 2 == 0 { 0.2 } else { 0.13 }, a, rgb(250, 194, 62));
            }
        }
        5 => {
            ring(1.05, 0.15, rgb(214, 158, 46));
            ring(1.05, 0.04, rgb(255, 228, 140));
            for k in 0..8 {
                p.circle(spot(k, 8, 1.05, 0.0).0, r * 0.1, rgb(255, 214, 96), Stroke::new(r * 0.03, rgb(150, 98, 22)));
            }
        }
        6 => {
            for k in 0..18 {
                let flick = 0.24 + 0.1 * (time * 7.0 + k as f32 * 2.4).sin();
                let (at, a) = spot(k, 18, 1.0, 0.0);
                let (along, out) = (vec2(-a.sin(), a.cos()) * r * 0.2, vec2(a.cos(), a.sin()) * r);
                p.add(Shape::convex_polygon(vec![at - along, at + out * flick, at + along], rgb(244, 98, 42), Stroke::NONE));
                p.add(Shape::convex_polygon(vec![at - along * 0.6, at + out * flick * 0.6, at + along * 0.6], rgb(255, 204, 84), Stroke::NONE));
            }
            ring(1.0, 0.07, rgb(250, 140, 50));
        }
        7 => {
            ring(1.02, 0.06, rgb(126, 206, 240));
            for k in 0..10 {
                let (at, a) = spot(k, 10, 1.07, 0.0);
                let (along, out) = (vec2(-a.sin(), a.cos()) * r * 0.1, vec2(a.cos(), a.sin()) * r * if k % 2 == 0 { 0.2 } else { 0.12 });
                p.add(Shape::convex_polygon(vec![at - out, at + along, at + out], rgb(168, 226, 250), Stroke::NONE));
                p.add(Shape::convex_polygon(vec![at - out, at - along, at + out], rgb(84, 168, 220), Stroke::NONE));
            }
        }
        8 => {
            for k in 0..48 {
                let (from, to) = (spot(k, 48, 1.05, 0.0).0, spot(k + 1, 48, 1.05, 0.0).0);
                p.line_segment([from, to], Stroke::new(r * 0.15, Color32::from(Hsva::new((k as f32 / 48.0 + time * 0.12).fract(), 0.62, 1.0, 1.0))));
            }
        }
        _ => {}
    }
}

/// Le fond animé d'un écran : 0, les vagues d'origine ; sinon celui gagné dans le pass.
pub fn effect(p: &Painter, rect: Rect, time: f32, color: Color32, which: u8) {
    // Un hasard fixe par grain : chacun garde sa place et son allure d'une image à l'autre.
    let luck = |k: usize, salt: f32| ((k as f32 * 12.9898 + salt * 78.233).sin() * 43758.547).rem_euclid(1.0);
    let at = |x: f32, y: f32| pos2(rect.left() + x.rem_euclid(1.0) * rect.width(), rect.top() + y * rect.height());
    // Plus de grains sur une grande surface, moins sur une petite vignette.
    let small = rect.width() < 300.0;
    let count = |n: usize| if small { n / 4 } else { n };
    let size = if small { 0.45 } else { 1.0 };
    // De `from` à `to` et retour au départ, les bords fondus.
    let fall = |k: usize, speed: f32| (luck(k, 3.0) + time * speed * (0.6 + luck(k, 4.0))).rem_euclid(1.0);
    let soft = |y: f32| (y.min(1.0 - y) * 6.0).clamp(0.0, 1.0);
    let light = color.lerp_to_gamma(Color32::WHITE, 0.45);
    match which {
        1 => {
            for k in 0..count(44) {
                let y = fall(k, 0.045);
                let r = (5.0 + luck(k, 2.0) * 20.0) * size;
                let c = at(luck(k, 1.0) + 0.012 * (time * 0.8 + k as f32).sin(), 1.0 - y);
                p.circle(c, r, light.gamma_multiply(0.07 * soft(y)), Stroke::new(1.5 * size, light.gamma_multiply(0.3 * soft(y))));
                p.circle_filled(c - vec2(r, r) * 0.35, r * 0.16, light.gamma_multiply(0.4 * soft(y)));
            }
        }
        2 => {
            for k in 0..count(110) {
                let y = fall(k, 0.05);
                p.circle_filled(at(luck(k, 1.0) + 0.02 * (time * 0.6 + k as f32).sin(), y), (1.5 + luck(k, 2.0) * 3.0) * size, light.gamma_multiply(0.5 * soft(y)));
            }
        }
        3 => {
            for k in 0..count(90) {
                let blink = 0.5 + 0.5 * (time * (0.6 + luck(k, 3.0)) + k as f32 * 1.7).sin();
                star(p, at(luck(k, 1.0), luck(k, 2.0)), (2.0 + luck(k, 4.0) * 5.0) * size, 0.0, light.gamma_multiply(0.12 + 0.45 * blink));
            }
        }
        4 => {
            for k in 0..count(60) {
                let y = fall(k, 0.05);
                let side = (6.0 + (luck(k, 2.0) * 3.0).floor() * 5.0) * size;
                let c = at(luck(k, 1.0), 1.0 - y);
                // Posés sur une grille, comme sur une vieille console.
                let c = pos2((c.x / side).floor() * side, (c.y / side).floor() * side);
                p.rect_filled(Rect::from_min_size(c, vec2(side, side)), 0.0, if k % 3 == 0 { light } else { color }.gamma_multiply(0.34 * soft(y)));
            }
        }
        5 => {
            for k in 0..count(34) {
                let (a, b) = (time * (0.10 + 0.12 * luck(k, 3.0)), k as f32 * 2.1);
                let c = at(luck(k, 1.0) + 0.05 * (a * 2.0 + b).sin(), 0.1 + 0.8 * luck(k, 2.0) + 0.05 * (a * 3.0 + b).cos());
                let glow = 0.25 + 0.75 * (time * 1.3 + b).sin().max(0.0);
                let gold = Color32::from_rgb(255, 226, 120);
                for (r, alpha) in [(14.0, 0.07), (7.0, 0.16), (2.6, 0.9)] {
                    p.circle_filled(c, r * size, gold.gamma_multiply(alpha * glow));
                }
            }
        }
        6 => ui::aurora(p, rect, time, color),
        _ => ui::waves(p, rect, time, color),
    }
}

/// Le fond de la carte d'un joueur. Les rangs viennent parfois d'une autre machine, ou d'une version plus récente.
pub fn card(p: &Painter, r: Rect, radius: f32, color: u8, effect: u8) {
    let (_, accent, second) = DUOS[if (color as usize) < DUOS.len() { color as usize } else { 0 }];
    gradient(p, r, radius, [accent.lerp_to_gamma(Color32::BLACK, 0.5), second.lerp_to_gamma(Color32::BLACK, 0.68)]);
    if (1..=EFFECTS.len()).contains(&(effect as usize)) {
        let time = p.ctx().input(|i| i.time) as f32;
        self::effect(&p.with_clip_rect(r.shrink(2.0).intersect(p.clip_rect())), r, time, accent, effect);
    }
}

/// Une récompense en image, au milieu de `art`.
fn draw_reward(p: &Painter, pal: &ui::Pal, art: Rect, reward: Reward, open: bool) {
    let (c, r) = (art.center(), art.height() * 0.34);
    match reward {
        Color(i) => {
            let (_, accent, second) = DUOS[i];
            p.circle_filled(c, r, accent);
            p.with_clip_rect(art.with_min_x(c.x).intersect(p.clip_rect())).circle_filled(c, r, second);
        }
        Frame(i) => {
            p.circle_filled(c, r * 0.92, pal.text.gamma_multiply(0.14));
            frame(p, c, r * 0.92, i);
        }
        Title(_) => {
            star(p, c, 27.0, 0.0, pal.accent.gamma_multiply(if open { 1.0 } else { 0.6 }));
        }
        Effect(i) => {
            gradient(p, art, 12.0, [pal.accent.lerp_to_gamma(Color32::BLACK, 0.55), pal.second.lerp_to_gamma(Color32::BLACK, 0.75)]);
            effect(&p.with_clip_rect(art.intersect(p.clip_rect())), art, p.ctx().input(|i| i.time) as f32, pal.accent, i);
        }
    }
}

fn padlock(p: &Painter, c: Pos2, color: Color32) {
    p.circle_stroke(c - vec2(0.0, 5.0), 5.0, Stroke::new(2.2, color));
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 2.0), vec2(15.0, 11.0)), 3.0, color);
}

impl App {
    /// Le jour d'aujourd'hui, dans le calendrier de l'appareil.
    fn pass_day() -> i32 {
        chrono::Local::now().date_naive().num_days_from_ce()
    }

    /// Les défis du jour, tirés dans ce que le joueur peut vraiment lancer.
    fn pass_renew(&mut self) {
        let (games, cfg) = (&self.games, &self.cfg);
        let choices = || {
            // Un jeu à compiler d'abord n'est pas un défi de quinze minutes.
            let able = |g: &&Game| !g.encrypted && (cfg!(target_os = "android") || g.engine.is_steam() || cfg.engines.contains_key(g.engine.id));
            let quick = |g: &&Game| g.engine.is_steam() || g.engine.is_program() || cfg.built.contains_key(&g.key) || cfg.stats.get(&g.key).is_some_and(|s| s.secs > 0);
            let ready: Vec<&Game> = games.iter().filter(able).filter(quick).collect();
            let mut consoles: Vec<&'static str> = ready.iter().map(|g| g.engine.id).collect();
            consoles.sort_unstable();
            consoles.dedup();
            Choices {
                owned: games.iter().filter(able).count(),
                favourites: ready.iter().any(|g| cfg.favourites.contains(&g.key)),
                fresh: games.iter().filter(able).any(|g| cfg.stats.get(&g.key).is_none_or(|s| s.secs == 0)),
                ready: ready.iter().filter(|g| ui::breadth(&g.title) <= 18.0).map(|g| (g.key.clone(), g.title.clone())).collect(),
                consoles: if consoles.len() > 1 { consoles } else { vec![] },
            }
        };
        let mut pass = self.cfg.pass.clone();
        pass.renew(Self::pass_day(), choices);
        self.cfg.pass = pass;
    }

    /// Une partie vient de finir : l'XP, les défis, et les paliers atteints.
    pub fn pass_played(&mut self, key: &str, secs: u64) {
        let before = level(self.cfg.pass.xp).0;
        self.pass_renew();
        let engine = self.games.iter().find(|g| g.key == key).map(|g| g.engine.id);
        let ways = [
            self.cfg.favourites.contains(key).then_some("favori"),
            self.cfg.stats.get(key).is_none_or(|s| s.secs == 0).then_some("neuf"),
            (chrono::Local::now().hour() >= 18).then_some("soir"),
            engine,
        ];
        let ways: Vec<&str> = ways.into_iter().flatten().collect();
        let (xp, goals) = self.cfg.pass.played(key, secs, &ways, Self::pass_day());
        if goals > 0 {
            self.toast(tr!("Défi réussi ! +{0} XP pour cette partie", xp));
        }
        self.pass_climbed(before);
    }

    pub fn pass_success(&mut self, count: u32) {
        let before = level(self.cfg.pass.xp).0;
        self.cfg.pass.xp = self.cfg.pass.xp.saturating_add(count.min(20) * PER_SUCCESS);
        self.pass_climbed(before);
    }

    fn pass_climbed(&mut self, before: usize) {
        let now = level(self.cfg.pass.xp).0;
        if now > before {
            self.toast(tr!("Palier {0} atteint ! Nouvelle récompense : {1}", now, reward_name(REWARDS[now - 1])));
        }
    }

    fn worn(&self, reward: Reward) -> bool {
        let (style, pass) = (&self.cfg.style, &self.cfg.pass);
        match reward {
            Color(n) => style.colors == n,
            Frame(n) => pass.frame == n,
            Title(n) => pass.title == n,
            Effect(n) => style.waves && style.effect == n,
        }
    }

    /// Met une récompense, ou la retire si elle était mise.
    fn wear(&mut self, reward: Reward) {
        let on = !self.worn(reward);
        let (style, pass) = (&mut self.cfg.style, &mut self.cfg.pass);
        match reward {
            Color(n) => style.colors = if on { n } else { 0 },
            Frame(n) => pass.frame = if on { n } else { 0 },
            Title(n) => pass.title = if on { n } else { 0 },
            Effect(n) => (style.effect, style.waves) = (if on { n } else { 0 }, true),
        }
        self.restyle();
        self.save();
        self.tell_friends();
    }

    pub fn pass_screen(&mut self, ui: &mut Ui, area: Rect) {
        self.pass_renew();
        let left = area.with_max_x(area.left() + 342.0);
        self.ux.glass(ui.painter(), left, 28.0);
        self.pass_card(ui, left.shrink2(vec2(24.0, 18.0)));
        let tier = level(self.cfg.pass.xp).0;
        scroll(ui, area.with_min_x(area.left() + 360.0), "pass", |ui, space| {
            let columns = ((space.width() + 12.0) / 142.0).floor().max(2.0) as usize;
            let step = vec2((space.width() + 12.0) / columns as f32, 144.0);
            for (n, reward) in REWARDS.into_iter().enumerate() {
                let r = Rect::from_min_size(space.min + vec2((n % columns) as f32 * step.x, (n / columns) as f32 * step.y), step - vec2(12.0, 12.0));
                if self.reward_card(ui, r, n, reward, n < tier) {
                    if n < tier {
                        self.wear(reward);
                    } else {
                        self.toast(tr!("Palier {0} : encore {1} XP", n + 1, self.cfg.pass.missing(n)));
                    }
                }
            }
            ui.allocate_space(vec2(1.0, REWARDS.len().div_ceil(columns) as f32 * step.y + 8.0));
        });
    }

    /// Son profil : les cadres, titres, couleurs et fonds du pass, et rien de plus à choisir.
    pub fn decorate(&mut self, ui: &Ui, at: &mut Pos2, width: f32) {
        let pal = self.ux.pal;
        let titles = (0..=TITLES.len() as u8).map(Title).collect();
        let kinds: [(f32, Vec<Reward>); 4] = [(66.0, (0..=FRAMES.len() as u8).map(Frame).collect()), (168.0, titles), (66.0, (0..DUOS.len()).map(Color).collect()), (66.0, (0..=EFFECTS.len() as u8).map(Effect).collect())];
        for (wide, rewards) in kinds {
            text(ui.painter(), *at + vec2(4.0, 0.0), Align2::LEFT_TOP, sort(rewards[0]), 14.0, true, pal.text, width);
            at.y += 26.0;
            let (tall, columns) = (if wide > 100.0 { 40.0 } else { 58.0 }, ((width + 8.0) / (wide + 8.0)).floor().max(1.0) as usize);
            for (i, &reward) in rewards.iter().enumerate() {
                let r = Rect::from_min_size(*at + vec2((i % columns) as f32 * (wide + 8.0), (i / columns) as f32 * (tall + 8.0)), vec2(wide, tall));
                self.decoration(ui, r, reward);
            }
            at.y += rewards.len().div_ceil(columns) as f32 * (tall + 8.0) + 10.0;
        }
        at.y += 8.0;
    }

    fn decoration(&mut self, ui: &Ui, r: Rect, reward: Reward) {
        let (pal, pass) = (self.ux.pal, &self.cfg.pass);
        let open = pass.owns(reward);
        let (worn, none) = match reward {
            Frame(n) => (pass.frame == n, n == 0),
            Title(n) => (pass.title == n, n == 0),
            Color(n) => (pass.color as usize == n, false),
            Effect(n) => (pass.effect == n, n == 0),
        };
        let name = if none { tr!("Aucun") } else { reward_name(reward) };
        let resp = self.ux.hit(ui, r, Id::unique(("carte", format!("{reward:?}"))), &format!("{}  ·  {name}", sort(reward)));
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r.expand(3.0)));
        gradient(&p, r, 14.0, if open { pal.plate } else { pal.plate.map(|c| c.gamma_multiply(0.45)) });
        let words = matches!(reward, Title(_));
        if none || words {
            text(&p, r.center(), Align2::CENTER_CENTER, name, 13.0, true, if open { pal.text } else { pal.muted }, r.width() - if open { 14.0 } else { 52.0 });
        } else {
            draw_reward(&p, &pal, r.shrink(5.0), reward, open);
        }
        if !open {
            if !words {
                p.rect_filled(r, 14.0, pal.plate[1].gamma_multiply(0.55));
            }
            padlock(&p, if words { r.right_center() - vec2(16.0, 0.0) } else { r.center() }, pal.text);
        }
        p.rect_stroke(r, 14.0, if worn { Stroke::new(3.0, pal.accent) } else { Stroke::new(1.0, pal.edge) }, StrokeKind::Inside);
        if resp.has_focus() {
            self.ux.ring(ui, r, 14.0);
        }
        if !resp.clicked() {
            return;
        }
        if let Some(n) = REWARDS.iter().position(|r| *r == reward).filter(|_| !open) {
            return self.toast(tr!("Palier {0} : encore {1} XP", n + 1, self.cfg.pass.missing(n)));
        }
        let pass = &mut self.cfg.pass;
        match reward {
            Frame(n) => pass.frame = n,
            Title(n) => pass.title = n,
            Color(n) => pass.color = n as u8,
            Effect(n) => pass.effect = n,
        }
        self.save();
        self.tell_friends();
    }

    /// À gauche : le joueur, son palier, et ses défis.
    fn pass_card(&mut self, ui: &Ui, area: Rect) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let (tier, inside, wanted) = level(self.cfg.pass.xp);
        let face = area.min + vec2(38.0, 40.0);
        let look = self.mii.as_ref().map(crate::mii::Mii::look);
        self.portrait(&p, face, 32.0, self.social.id().as_bytes(), look.as_deref(), false);
        frame(&p, face, 32.0, self.cfg.pass.frame);
        let width = area.width() - 90.0;
        text(&p, face + vec2(52.0, -14.0), Align2::LEFT_CENTER, &self.cfg.name, 18.0, true, pal.text, width);
        let worn = title(self.cfg.pass.title);
        text(&p, face + vec2(52.0, 10.0), Align2::LEFT_CENTER, if worn.is_empty() { tr!("Pass de combat") } else { worn }, 14.0, false, pal.ink(pal.accent), width);

        let bar = |y: f32, height: f32, part: f32, color: Color32| {
            let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), height));
            p.rect_filled(r, height / 2.0, pal.text.gamma_multiply(0.12));
            if part > 0.0 {
                p.rect_filled(r.with_max_x(r.left() + (r.width() * part.min(1.0)).max(height)), height / 2.0, color);
            }
        };
        let y = area.top() + 100.0;
        text(&p, pos2(area.left(), y), Align2::LEFT_CENTER, &tr!("Palier {0} sur {1}", tier, REWARDS.len()), 15.0, true, pal.text, 170.0);
        let count = if wanted > 0 { format!("{inside} / {wanted} XP") } else { tr!("Pass terminé !").into() };
        text(&p, pos2(area.right(), y), Align2::RIGHT_CENTER, &count, 13.0, false, pal.muted, 120.0);
        bar(y + 14.0, 10.0, if wanted > 0 { inside as f32 / wanted as f32 } else { 1.0 }, pal.accent);

        let mut y = y + 50.0;
        let hours = 24 - chrono::Local::now().hour();
        for (name, round, xp, left) in [(tr!("Défis du jour"), &self.cfg.pass.today, DAILY, Some(hours)), (tr!("Défis de la semaine"), &self.cfg.pass.week, WEEKLY, None)] {
            let name = text(&p, pos2(area.left(), y), Align2::LEFT_CENTER, name, 15.0, true, pal.text, area.width() - 90.0);
            if let Some(h) = left {
                text(&p, name.right_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &tr!("encore {0} h", h), 12.0, false, pal.muted, area.right() - name.right() - 85.0);
            }
            text(&p, pos2(area.right(), y), Align2::RIGHT_CENTER, &format!("+{xp} XP"), 13.0, true, pal.ink(pal.second), 80.0);
            y += 25.0;
            for (i, goal) in round.goals.iter().enumerate() {
                let (won, done) = (round.won.contains(&i), round.done(goal));
                let done = if won { goal.wanted() } else { done };
                text(&p, pos2(area.left(), y), Align2::LEFT_CENTER, &goal.label(), 13.0, false, if won { pal.muted } else { pal.text }, area.width() - 64.0);
                text(&p, pos2(area.right(), y), Align2::RIGHT_CENTER, &format!("{done}/{}", goal.wanted()), 13.0, true, if won { pal.ink(GREEN) } else { pal.muted }, 60.0);
                bar(y + 12.0, 5.0, done as f32 / goal.wanted() as f32, if won { GREEN } else { pal.second });
                y += 37.0;
            }
            y += 14.0;
        }
        let note = tr!("10 XP par minute de jeu, comptés quand tu quittes le jeu ; {0} XP par succès RetroAchievements.", PER_SUCCESS);
        ui::paragraph(&p, pos2(area.left(), y - 8.0), &note, 12.0, false, pal.muted, area.width(), 3);
    }

    fn reward_card(&mut self, ui: &Ui, r: Rect, n: usize, reward: Reward, open: bool) -> bool {
        let (pal, name) = (self.ux.pal, reward_name(reward));
        let worn = open && self.worn(reward);
        let resp = self.ux.hit(ui, r, Id::unique(("palier", n)), &tr!("Palier {0}  ·  {1}", n + 1, name));
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r.expand(3.0)));
        gradient(&p, r, 18.0, if open { pal.plate } else { pal.plate.map(|c| c.gamma_multiply(0.45)) });
        let art = Rect::from_min_max(r.min + vec2(8.0, 26.0), r.max - vec2(8.0, 30.0));
        let c = art.center();
        draw_reward(&p, &pal, art, reward, open);
        if !open {
            p.rect_filled(art, 12.0, pal.plate[1].gamma_multiply(0.55));
            padlock(&p, c, pal.text);
        }
        text(&p, r.min + vec2(12.0, 14.0), Align2::LEFT_CENTER, &(n + 1).to_string(), 13.0, true, if open { pal.ink(pal.accent) } else { pal.muted }, 40.0);
        text(&p, r.right_top() + vec2(-12.0, 14.0), Align2::RIGHT_CENTER, sort(reward), 11.0, false, pal.muted, r.width() - 50.0);
        text(&p, pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, name, 13.0, true, if open { pal.text } else { pal.muted }, r.width() - 14.0);
        p.rect_stroke(r, 18.0, if worn { Stroke::new(3.0, pal.accent) } else { Stroke::new(1.0, pal.edge) }, StrokeKind::Inside);
        if resp.has_focus() {
            self.ux.ring(ui, r, 18.0);
        }
        resp.clicked()
    }
}

fn reward_name(reward: Reward) -> &'static str {
    crate::langue::t(match reward {
        Color(n) => DUOS[n].0,
        Frame(n) => FRAMES[n as usize - 1],
        Title(n) => TITLES[n as usize - 1],
        Effect(n) => EFFECTS[n as usize - 1],
    })
}

pub fn effect_name(n: u8) -> &'static str {
    EFFECTS.get((n as usize).wrapping_sub(1)).map_or(tr!("Vagues"), |e| crate::langue::t(e))
}

fn sort(reward: Reward) -> &'static str {
    match reward {
        Color(_) => tr!("Couleurs"),
        Frame(_) => tr!("Cadre"),
        Title(_) => tr!("Titre de joueur"),
        Effect(_) => tr!("Fond animé"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reward_is_given_once() {
        let count = |f: fn(&Reward) -> bool| REWARDS.iter().filter(|r| f(r)).count();
        assert_eq!(count(|r| matches!(r, Color(_))), DUOS.len() - crate::style::FREE);
        assert_eq!([count(|r| matches!(r, Frame(_))), count(|r| matches!(r, Title(_))), count(|r| matches!(r, Effect(_)))], [FRAMES.len(), TITLES.len(), EFFECTS.len()]);
        for (i, r) in REWARDS.iter().enumerate() {
            assert!(!REWARDS[..i].contains(r), "{r:?}");
            reward_name(*r);
        }
    }

    #[test]
    fn levels_follow_the_costs() {
        assert_eq!([level(0), level(299), level(300), level(3000), level(8000)], [(0, 0, 300), (0, 299, 300), (1, 0, 300), (10, 0, 500), (20, 0, 800)]);
        assert_eq!([level(16_000), level(u32::MAX)], [(30, 0, 0); 2]);
    }

    fn choices(owned: usize) -> Choices {
        let ready = (0..owned).map(|n| (format!("jeu{n}"), format!("Jeu {n}"))).collect();
        Choices { owned, ready, consoles: if owned > 5 { vec!["ctrnative", "dolnative"] } else { vec![] }, favourites: owned > 5, fresh: owned > 0 }
    }

    #[test]
    fn a_challenge_pays_once_and_comes_back_the_next_day() {
        let day = 739_000;
        let mut pass = Pass::default();
        pass.renew(day, || choices(50));
        (pass.today.goals, pass.week.goals) = (vec![Goal::Total(30), Goal::Game("b".into(), "B".into(), 15), Goal::Console("steam".into(), 40)], vec![Goal::Days(2)]);
        assert_eq!(pass.played("a", 20 * 60, &["steam"], day), (200, 0));
        assert_eq!(pass.played("b", 15 * 60, &["favori"], day), (150 + 2 * DAILY, 2));
        assert_eq!(pass.played("b", 60, &["favori"], day), (10, 0), "déjà payés");
        // Le même jour de la semaine : un nouveau jour, pas une nouvelle semaine.
        pass.renew(day + 1, || choices(50));
        assert!(pass.today.won.is_empty() && pass.week.days.len() == 1);
        // Une nuit oubliée est bornée.
        assert!(pass.played("c", 20 * 3600, &[], day + 1).0 <= 2400 + 3 * DAILY + 3 * WEEKLY);
    }

    #[test]
    fn challenges_change_every_time_and_stay_possible() {
        for (owned, week) in [(1, false), (1, true), (3, false), (80, false), (80, true)] {
            let mut before: Vec<Goal> = vec![];
            let mut seen = vec![];
            for at in 739_000..739_365 {
                let goals = draw(at, kinds(&choices(owned), week), &before);
                assert_eq!(goals.len(), 3);
                assert!(!goals.iter().any(|g| before.contains(g)), "{before:?} {goals:?}");
                assert!(!goals.iter().any(|g| matches!(g, Goal::Games(n) if *n as usize > owned)));
                if owned > 5 {
                    let same = |a: &Goal, b: &Goal| std::mem::discriminant(a) == std::mem::discriminant(b);
                    assert!(!goals.iter().any(|g| before.iter().any(|b| same(g, b))), "même sorte deux jours de suite");
                }
                seen.push(goals.clone());
                before = goals;
            }
            if owned > 5 && !week {
                // Sur un an, un même trio ne revient presque jamais.
                let trios: std::collections::HashSet<String> = seen.iter().map(|g| format!("{g:?}")).collect();
                assert!(trios.len() > 350, "{}", trios.len());
            }
        }
    }

    #[test]
    fn a_config_without_pass_starts_at_zero() {
        let pass: Pass = serde_json::from_str("{}").unwrap();
        assert!(level(pass.xp).0 == 0 && pass.owns_color(0) && !pass.owns_color(8) && title(0).is_empty() && title(200).is_empty());
    }
}
