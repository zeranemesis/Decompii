//! Les surprises de Deco : il surgit du bas de l'écran quand on le chatouille, le cherche, l'endort ou connaît le code.
use crate::{
    App, Tab,
    guide::{Pose, confetti, deco, sentences_voice, spring},
    sounds::Cue,
    ui::{self, Icon, TEAL, paragraph},
};
use eframe::egui::{Align2, Color32, Context, Event, Id, Key, LayerId, Modifiers, Order, Painter, Rect, Shape, Stroke, pos2, vec2};
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surprise {
    /// Le vieux code des manettes : haut, haut, bas, bas, gauche, droite, gauche, droite, B, A.
    Code,
    /// Cinq appuis sur le numéro de version, dans les réglages.
    Tickled,
    /// « deco » dans la recherche.
    Called,
    /// Plus personne depuis un moment.
    Nap,
    /// Une touche pendant sa sieste.
    Woken,
}

/// Sans un geste pendant ce temps, Deco vient dormir ; une fois par ouverture.
const IDLE: Duration = Duration::from_secs(90);

#[derive(Default)]
pub struct Surprises {
    on: Option<(Surprise, Instant)>,
    /// Les lettres déjà dites, pour sa voix.
    voiced: usize,
    code: usize,
    pokes: u8,
    called: bool,
    napped: bool,
}

impl Surprise {
    fn secs(self) -> f32 {
        match self {
            Surprise::Code => 8.0,
            Surprise::Nap => 14.0,
            _ => 4.5,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Surprise::Code => tr!("Tu connais le code ! Alors, on danse !"),
            Surprise::Tickled => tr!("Hé, ça chatouille !"),
            Surprise::Called => tr!("Tu me cherches ? Je suis là !"),
            Surprise::Nap => "",
            Surprise::Woken => tr!("Hein ? Non, non, je ne dormais pas !"),
        }
    }
}

/// Où en est le code après cette touche.
fn follow(at: usize, key: Key) -> usize {
    use Key::{A, ArrowDown as Down, ArrowLeft as Left, ArrowRight as Right, ArrowUp as Up, B, Enter, Escape};
    let key = match key {
        Escape => B,
        Enter => A,
        key => key,
    };
    match [Up, Up, Down, Down, Left, Right, Left, Right, B, A].get(at) {
        Some(&next) if next == key => at + 1,
        // Un « haut » de trop en laisse toujours deux.
        _ if key == Up => if at == 2 { 2 } else { 1 },
        _ => 0,
    }
}

impl App {
    pub fn surprise(&mut self, what: Surprise) {
        self.surprises.on = Some((what, Instant::now()));
        self.surprises.voiced = 0;
        self.sound(if what == Surprise::Code { Cue::Trophy } else { Cue::Pop });
    }

    /// Un appui sur le numéro de version.
    pub fn poke(&mut self) {
        self.surprises.pokes += 1;
        if self.surprises.pokes == 5 {
            self.surprises.pokes = 0;
            self.surprise(Surprise::Tickled);
        }
    }

    /// Suit le code. Son B et son A ne font alors rien d'autre.
    pub fn follow_code(&mut self) {
        let keys: Vec<Key> = self.ctx.input(|i| i.events.iter().filter_map(|e| if let Event::Key { key, pressed: true, repeat: false, .. } = e { Some(*key) } else { None }).collect());
        for key in keys {
            self.surprises.code = follow(self.surprises.code, key);
            if self.surprises.code >= 9 {
                self.ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            }
            if self.surprises.code == 10 {
                self.surprises.code = 0;
                self.surprise(Surprise::Code);
            }
        }
    }

    pub fn draw_surprise(&mut self, ctx: &Context, screen: Rect) {
        let called = self.tab == Tab::Games && self.search.trim().eq_ignore_ascii_case("deco");
        if called && !self.surprises.called {
            self.surprise(Surprise::Called);
        }
        self.surprises.called = called;
        let idle = self.stirred.elapsed();
        if self.surprises.on.is_none() && !self.surprises.napped && idle > IDLE && self.running.is_none() && self.tour.is_none() && ctx.input(|i| i.focused) {
            self.surprises.napped = true;
            self.surprise(Surprise::Nap);
        }
        let Some((what, since)) = self.surprises.on else { return };
        let age = since.elapsed().as_secs_f32();
        if what == Surprise::Nap && ctx.input(|i| !i.events.is_empty()) && age > 0.5 {
            return self.surprise(Surprise::Woken);
        }
        if age > what.secs() {
            self.surprises.on = None;
            return;
        }
        // Le temps d'une surprise, l'image reste fluide, même sur la console au repos.
        self.stirred = Instant::now();

        let pal = self.ux.pal;
        let p = Painter::new(ctx.clone(), LayerId::new(Order::Tooltip, Id::unique("surprise")), screen);
        let t = ctx.input(|i| i.time) as f32;
        let s = (screen.height() * 0.24).clamp(110.0, 190.0);
        // Il monte du bas de l'écran, et y redescend ; réveillé, il est déjà là.
        let rise = if what == Surprise::Woken { 1.0 } else { spring(age / 0.45) } * ((what.secs() - age) / 0.3).clamp(0.0, 1.0);
        let x = if what == Surprise::Code { screen.center().x } else { screen.right() - screen.width() * 0.2 };
        let foot = pos2(x, screen.bottom() - 14.0 + (1.0 - rise) * s * 1.3);
        let words = what.words();
        let (typed, talking) = sentences_voice(words, age - 0.6);
        if typed >= self.surprises.voiced + 2 {
            self.surprises.voiced = typed;
            let c = words.chars().nth(typed - 1).unwrap_or('a');
            self.sound(Cue::Voice((c as u32 % 7) as u8));
        }

        let mut pose = Pose { arms: [2.3, 0.85], talk: talking, happy: !talking, ..Pose::default() };
        match what {
            Surprise::Code => {
                confetti(&p, screen, t, pal.accent);
                pose.hop = (t * 7.0).sin().abs() * 0.18;
                pose.look = (t * 3.5).sin();
                pose.arms = [-2.3 + (t * 9.0).sin() * 0.6, -0.85 + (t * 9.0).sin() * 0.6];
            }
            Surprise::Tickled => {
                pose.look = (t * 24.0).sin() * 0.6;
                pose.squash = 1.0 + (t * 24.0).sin() * 0.04;
            }
            Surprise::Called => pose.arms = [2.3, -1.1 + (t * 9.0).sin() * 0.4],
            Surprise::Nap => {
                pose.squash = 0.96 + (t * 1.6).sin() * 0.025;
                for k in 0..3 {
                    let phase = (t * 0.35 + k as f32 / 3.0) % 1.0;
                    let at = foot + vec2(s * (0.3 + phase * 0.3 + (phase * 6.0).sin() * 0.04), -s * (0.85 + phase * 0.6) - (1.0 - rise) * s);
                    ui::text(&p, at, Align2::CENTER_CENTER, "Z", s * (0.09 + phase * 0.09), true, pal.text.gamma_multiply((phase * PI).sin()), 60.0);
                }
            }
            Surprise::Woken => pose.hop = ((age / 0.35).min(1.0) * PI).sin() * 0.25,
        }
        deco(&p, foot, s, t, pal.accent, pal.second, &pose);
        if what == Surprise::Code {
            for side in [-1.0f32, 1.0] {
                let sway = (t * 4.0 + side).sin() * s * 0.06;
                ui::icon(&p, foot + vec2(side * s * 0.75 + sway, -s * 0.9), s * 0.09, Icon::Note, TEAL);
            }
        }
        if age < 0.6 || words.is_empty() || rise < 0.9 {
            return;
        }
        let said: String = words.chars().take(typed).collect();
        let width = (screen.width() - 80.0).min(420.0);
        let size = paragraph(&p, pos2(0.0, screen.top() - 400.0), words, 20.0, true, Color32::TRANSPARENT, width - 44.0, 3).size();
        let wide = size.x + 44.0;
        let left = (foot.x - wide / 2.0).min(screen.right() - 16.0 - wide).max(screen.left() + 16.0);
        let bubble = Rect::from_min_size(pos2(left, foot.y - s * 1.2 - size.y - 28.0), vec2(wide, size.y + 28.0));
        let tail = pos2(foot.x, bubble.bottom());
        p.add(Shape::convex_polygon(vec![tail + vec2(-13.0, -2.0), tail + vec2(0.0, 20.0), tail + vec2(13.0, -2.0)], pal.plate[0], Stroke::NONE));
        p.rect_filled(bubble, 22.0, pal.plate[0]);
        paragraph(&p, bubble.min + vec2(22.0, 14.0), &said, 20.0, true, pal.text, width - 44.0, 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_code_is_recognised() {
        use Key::{A, ArrowDown as D, ArrowLeft as L, ArrowRight as R, ArrowUp as U, B, Enter, Escape};
        let end = |keys: &[Key]| keys.iter().fold(0, |at, &k| follow(at, k));
        assert_eq!(end(&[U, U, D, D, L, R, L, R, B, A]), 10);
        assert_eq!(end(&[U, U, U, D, D, L, R, L, R, Escape, Enter]), 10, "à la manette, et un haut de trop");
        assert_eq!(end(&[U, U, D, D, L, R, L, R, A]), 0);
        assert_eq!(end(&[U, U, D, U]), 1);
        assert_eq!(end(&[D, Enter]), 0);
    }
}
