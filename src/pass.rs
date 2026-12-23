//! Le pass de combat : jouer donne de l'XP, l'XP monte les paliers, chaque palier offre une récompense.
//! Tout est gratuit, rien n'expire, et rien de ce que Decompii offrait déjà n'est derrière un palier.
use crate::{
    App,
    screens::scroll,
    style::DUOS,
    ui::{self, GREEN, gradient, text},
};
use chrono::Datelike;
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

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Goal {
    Total(u32),
    Games(u32),
    Long(u32),
    Favourite(u32),
    Days(u32),
}

impl Goal {
    fn label(self) -> String {
        match self {
            Goal::Total(n) => tr!("Joue {0} minutes en tout", n),
            Goal::Games(n) => tr!("Joue à {0} jeux, 5 minutes chacun", n),
            Goal::Long(n) => tr!("Joue {0} minutes d'affilée", n),
            Goal::Favourite(n) => tr!("Joue {0} minutes à tes favoris", n),
            Goal::Days(n) => tr!("Joue {0} jours différents", n),
        }
    }

    fn wanted(self) -> u32 {
        let (Goal::Total(n) | Goal::Games(n) | Goal::Long(n) | Goal::Favourite(n) | Goal::Days(n)) = self;
        n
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
    favourite: u64,
    days: BTreeSet<i32>,
}

impl Round {
    fn done(&self, goal: Goal) -> u32 {
        let n = match goal {
            Goal::Total(_) => self.games.values().sum::<u64>() / 60,
            Goal::Games(_) => self.games.values().filter(|s| **s >= 300).count() as u64,
            Goal::Long(_) => self.longest / 60,
            Goal::Favourite(_) => self.favourite / 60,
            Goal::Days(_) => self.days.len() as u64,
        };
        (n as u32).min(goal.wanted())
    }

    /// Ajoute une partie, et rend le nombre de défis qu'elle termine.
    fn play(&mut self, key: &str, secs: u64, favourite: bool, day: i32) -> u32 {
        *self.games.entry(key.into()).or_default() += secs;
        self.longest = self.longest.max(secs);
        self.favourite += if favourite { secs } else { 0 };
        if secs >= 300 {
            self.days.insert(day);
        }
        let fresh: Vec<usize> = (0..self.goals.len()).filter(|i| !self.won.contains(i) && self.done(self.goals[*i]) >= self.goals[*i].wanted()).collect();
        self.won.extend(&fresh);
        fresh.len() as u32
    }
}

/// Trois défis de sortes différentes, tirés de la date : jamais « joue à cinq jeux » à qui n'en a que deux.
fn draw(at: i32, pool: &[[Goal; 2]], owned: usize) -> Vec<Goal> {
    let at = at.max(0) as usize;
    let possible = |g: &Goal| !matches!(g, Goal::Games(n) if *n as usize > owned);
    (0..pool.len()).map(|i| pool[(at + i) % pool.len()][(at / pool.len() + i) % 2]).filter(possible).take(3).collect()
}

const DAY_POOL: [[Goal; 2]; 4] = [[Goal::Total(30), Goal::Total(45)], [Goal::Games(2), Goal::Games(3)], [Goal::Long(20), Goal::Long(30)], [Goal::Favourite(15), Goal::Favourite(20)]];
const WEEK_POOL: [[Goal; 2]; 5] =
    [[Goal::Total(180), Goal::Total(240)], [Goal::Games(4), Goal::Games(5)], [Goal::Long(60), Goal::Long(45)], [Goal::Favourite(60), Goal::Favourite(90)], [Goal::Days(3), Goal::Days(4)]];

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Pass {
    xp: u32,
    today: Round,
    week: Round,
    /// Le cadre et le titre portés ; 0 : aucun. Les amis les voient.
    pub frame: u8,
    pub title: u8,
}

impl Pass {
    /// Un nouveau jour ou une nouvelle semaine apporte ses défis.
    fn renew(&mut self, day: i32, owned: usize) {
        // Le jour 1 du calendrier était un lundi.
        for (round, at, pool) in [(&mut self.today, day, &DAY_POOL[..]), (&mut self.week, (day - 1) / 7, &WEEK_POOL[..])] {
            if round.at != at || round.goals.is_empty() {
                *round = Round { at, goals: draw(at, pool, owned), ..Round::default() };
            }
        }
    }

    /// Une partie finie : l'XP gagnée, et les défis terminés.
    fn played(&mut self, key: &str, secs: u64, favourite: bool, day: i32, owned: usize) -> (u32, u32) {
        self.renew(day, owned);
        let secs = secs.min(LONGEST);
        let (daily, weekly) = (self.today.play(key, secs, favourite, day), self.week.play(key, secs, favourite, day));
        let xp = (secs / 60 * PER_MINUTE) as u32 + daily * DAILY + weekly * WEEKLY;
        self.xp = self.xp.saturating_add(xp);
        (xp, daily + weekly)
    }

    pub fn owns_color(&self, color: usize) -> bool {
        REWARDS.iter().position(|r| *r == Color(color)).is_none_or(|n| n < level(self.xp).0)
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

fn padlock(p: &Painter, c: Pos2, color: Color32) {
    p.circle_stroke(c - vec2(0.0, 5.0), 5.0, Stroke::new(2.2, color));
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 2.0), vec2(15.0, 11.0)), 3.0, color);
}

impl App {
    /// Le jour d'aujourd'hui, dans le calendrier de l'appareil.
    fn pass_day() -> i32 {
        chrono::Local::now().date_naive().num_days_from_ce()
    }

    /// Une partie vient de finir : l'XP, les défis, et les paliers atteints.
    pub fn pass_played(&mut self, key: &str, secs: u64) {
        let before = level(self.cfg.pass.xp).0;
        let favourite = self.cfg.favourites.contains(key);
        let (xp, goals) = self.cfg.pass.played(key, secs, favourite, Self::pass_day(), self.games.len());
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
        self.cfg.pass.renew(Self::pass_day(), self.games.len());
        let left = area.with_max_x(area.left() + 342.0);
        self.ux.glass(ui.painter(), left, 28.0);
        self.pass_card(ui, left.shrink2(vec2(24.0, 18.0)));
        let (tier, inside, wanted) = level(self.cfg.pass.xp);
        scroll(ui, area.with_min_x(area.left() + 360.0), "pass", |ui, space| {
            let columns = ((space.width() + 12.0) / 142.0).floor().max(2.0) as usize;
            let step = vec2((space.width() + 12.0) / columns as f32, 144.0);
            for (n, reward) in REWARDS.into_iter().enumerate() {
                let r = Rect::from_min_size(space.min + vec2((n % columns) as f32 * step.x, (n / columns) as f32 * step.y), step - vec2(12.0, 12.0));
                if self.reward_card(ui, r, n, reward, n < tier) {
                    if n < tier {
                        self.wear(reward);
                    } else {
                        let missing = wanted - inside + (tier + 1..=n).map(cost).sum::<u32>();
                        self.toast(tr!("Palier {0} : encore {1} XP", n + 1, missing));
                    }
                }
            }
            ui.allocate_space(vec2(1.0, REWARDS.len().div_ceil(columns) as f32 * step.y + 8.0));
        });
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
        for (name, round, xp) in [(tr!("Défis du jour"), &self.cfg.pass.today, DAILY), (tr!("Défis de la semaine"), &self.cfg.pass.week, WEEKLY)] {
            text(&p, pos2(area.left(), y), Align2::LEFT_CENTER, name, 15.0, true, pal.text, area.width() - 90.0);
            text(&p, pos2(area.right(), y), Align2::RIGHT_CENTER, &format!("+{xp} XP"), 13.0, true, pal.ink(pal.second), 80.0);
            y += 25.0;
            for (i, goal) in round.goals.iter().enumerate() {
                let (won, done) = (round.won.contains(&i), round.done(*goal));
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
        match reward {
            Color(i) => {
                let (_, accent, second) = DUOS[i];
                p.circle_filled(c, 26.0, accent);
                p.with_clip_rect(art.with_min_x(c.x).intersect(p.clip_rect())).circle_filled(c, 26.0, second);
            }
            Frame(i) => {
                p.circle_filled(c, 24.0, pal.text.gamma_multiply(0.14));
                frame(&p, c, 24.0, i);
            }
            Title(_) => {
                star(&p, c, 27.0, 0.0, pal.accent.gamma_multiply(if open { 1.0 } else { 0.6 }));
            }
            Effect(i) => {
                gradient(&p, art, 12.0, [pal.accent.lerp_to_gamma(Color32::BLACK, 0.55), pal.second.lerp_to_gamma(Color32::BLACK, 0.75)]);
                effect(&p.with_clip_rect(art.intersect(p.clip_rect())), art, ui.input(|i| i.time) as f32, pal.accent, i);
            }
        }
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

    #[test]
    fn a_challenge_pays_once_and_comes_back_the_next_day() {
        let day = 739_000;
        let mut pass = Pass::default();
        pass.renew(day, 50);
        (pass.today.goals, pass.week.goals) = (vec![Goal::Total(30), Goal::Games(2)], vec![Goal::Days(2)]);
        assert_eq!(pass.played("a", 20 * 60, false, day, 50), (200, 0));
        assert_eq!(pass.played("b", 15 * 60, false, day, 50), (150 + 2 * DAILY, 2));
        assert_eq!(pass.played("b", 60, false, day, 50), (10, 0), "déjà payés");
        // Le même jour de la semaine : un nouveau jour, pas une nouvelle semaine.
        pass.renew(day + 1, 50);
        assert!(pass.today.won.is_empty() && pass.week.days.len() == 1);
        // Une nuit oubliée est bornée.
        assert!(pass.played("c", 20 * 3600, false, day + 1, 50).0 <= 2400 + 3 * DAILY + 3 * WEEKLY);
    }

    #[test]
    fn small_libraries_get_possible_challenges() {
        for at in 0..40 {
            for (pool, owned) in [(&DAY_POOL[..], 1), (&DAY_POOL[..], 80), (&WEEK_POOL[..], 1), (&WEEK_POOL[..], 80)] {
                let goals = draw(at, pool, owned);
                assert_eq!(goals.len(), 3);
                assert!(!goals.iter().any(|g| matches!(g, Goal::Games(n) if *n as usize > owned)));
            }
        }
    }

    #[test]
    fn a_config_without_pass_starts_at_zero() {
        let pass: Pass = serde_json::from_str("{}").unwrap();
        assert!(level(pass.xp).0 == 0 && pass.owns_color(0) && !pass.owns_color(8) && title(0).is_empty() && title(200).is_empty());
    }
}
