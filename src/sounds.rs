//! Les petits sons de l'interface. Tous sont calculés ici : aucun fichier, aucun son repris d'une console.
use crate::banner::Sound;
use crate::opening::{CLICK, FALL, LIFT, OPEN};
use rodio::{DeviceSinkBuilder, Player, buffer::SamplesBuffer};
use std::{
    f32::consts::TAU,
    num::NonZero,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::Duration,
};

const RATE: u32 = 44_100;
/// La sortie reste ouverte un moment : rouverte à chaque fois, elle avalait le premier son. Moins longtemps sur batterie.
const IDLE: Duration = Duration::from_secs(if cfg!(target_os = "android") { 10 } else { 300 });

/// Le jeu de sons choisi dans Personnaliser (0 clochette, 1 bulle, 2 bois, 3 rétro), lu à chaque note.
pub static CHIME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub const CHIMES: [&str; 4] = [later!("Clochette"), later!("Bulle"), later!("Bois"), later!("Rétro")];

#[derive(Clone, Debug, PartialEq)]
pub enum Cue {
    Move,
    Press,
    Back,
    Tab,
    Message,
    /// Les tuiles de l'accueil surgissent, une note chacune.
    Arrive,
    /// Un ami gagne un succès.
    Trophy,
    /// Deco : une syllabe de sa voix (0 à 6, du grave à l'aigu), une bulle qui s'ouvre, un pas, un atterrissage.
    Voice(u8),
    Pop,
    Step,
    Land,
    /// Le boîtier s'ouvre, puis la carte s'enclenche (`card`) ou le disque descend et se met à tourner.
    Case { card: bool },
    /// L'air que la bannière d'un jeu joue ; il remplace le précédent.
    Tune(std::sync::Arc<Sound>),
}

/// Le haut-parleur vit dans son fil : l'ouvrir prend un instant, et l'interface n'attend pas. Il est rendu après dix
/// secondes de silence, car un son ouvert empêche Windows de se mettre en veille.
pub fn speaker() -> Sender<Cue> {
    let (tx, rx) = channel::<Cue>();
    std::thread::spawn(move || {
        let mut out = None;
        let mut _tune: Option<Player> = None;
        loop {
            let next = if out.is_some() { rx.recv_timeout(IDLE) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match next {
                Ok(cue) => {
                    if out.is_none() {
                        out = DeviceSinkBuilder::open_default_sink().ok().map(|mut o| (o.log_on_drop(false), o).1);
                    }
                    if let (Cue::Tune(s), Some(out)) = (&cue, &out) {
                        let samples: Vec<f32> = (0..s.channels[0].len()).flat_map(|i| s.channels.iter().map(move |c| c[i] as f32 / 32768.0)).collect();
                        if let (Some(channels), Some(rate)) = (NonZero::new(s.channels.len() as u16), NonZero::new(s.rate)) {
                            let player = Player::connect_new(out.mixer());
                            player.set_volume(0.5);
                            player.append(SamplesBuffer::new(channels, rate, samples));
                            _tune = Some(player);
                        }
                        continue;
                    }
                    if let (Some(out), Some(rate)) = (&out, NonZero::new(RATE)) {
                        out.mixer().add(SamplesBuffer::new(NonZero::<u16>::MIN, rate, render(cue)));
                    }
                }
                Err(RecvTimeoutError::Timeout) => out = None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}

/// Mélange `f(temps depuis le début, échantillon)` au morceau, de `from` pendant `long` secondes.
fn mix(out: &mut Vec<f32>, from: f32, long: f32, mut f: impl FnMut(f32) -> f32) {
    let (start, len) = ((from * RATE as f32) as usize, (long * RATE as f32) as usize);
    out.resize(out.len().max(start + len), 0.0);
    for (i, s) in out[start..start + len].iter_mut().enumerate() {
        // Deux millisecondes de montée et de descente : sans elles, chaque bord claquerait.
        let edge = (i.min(len - i) as f32 / (RATE as f32 * 0.002)).min(1.0);
        *s += f(i as f32 / RATE as f32) * edge;
    }
}

/// Une note douce, entre marimba et clochette. `fade` : temps pour perdre les deux tiers de sa force.
fn note(out: &mut Vec<f32>, from: f32, freq: f32, fade: f32, gain: f32) {
    match CHIME.load(std::sync::atomic::Ordering::Relaxed) {
        // Bulle : une note ronde qui glisse un peu vers le haut.
        1 => {
            let mut phase = 0.0;
            mix(out, from, fade * 4.0, |t| {
                phase += freq * 0.6 * (1.0 + 0.5 * (1.0 - (-t / 0.02).exp())) / RATE as f32;
                gain * 1.2 * (phase * TAU).sin() * (-t / (fade * 1.3)).exp()
            });
        }
        // Bois : plus grave, sec, avec la résonance d'une lame de xylophone.
        2 => mix(out, from, fade * 3.0, |t| {
            let wave = |k: f32| (t * freq * 0.5 * k * TAU).sin();
            gain * 1.3 * (wave(1.0) + 0.5 * wave(4.0) * (-t * 6.0 / fade).exp()) * (-t / (fade * 0.7)).exp()
        }),
        // Rétro : une onde carrée de vieille console, courte.
        3 => mix(out, from, fade * 3.0, |t| gain * 0.45 * (t * freq * TAU).sin().signum() * (-t / fade).exp()),
        _ => mix(out, from, fade * 5.0, |t| {
            let wave = |k: f32| (t * freq * k * TAU).sin();
            gain * (wave(1.0) * (-t / fade).exp() + 0.3 * wave(3.93) * (-t * 5.0 / fade).exp())
        }),
    }
}

fn noise() -> impl FnMut() -> f32 {
    let mut x = 0x2545_F491u32;
    move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Deux morceaux de plastique qui se touchent : un choc bref, et les pièces qui sonnent.
fn clack(out: &mut Vec<f32>, from: f32, pitch: f32, gain: f32) {
    let mut rough = noise();
    mix(out, from, 0.09, |t| {
        let ring: f32 = [(310.0, 0.016, 0.9), (1270.0, 0.007, 0.6), (2890.0, 0.004, 0.4)].iter().map(|(f, fade, g)| g * (t * f * pitch * TAU).sin() * (-t / fade).exp()).sum();
        gain * (ring + 0.8 * rough() * (-t / 0.0015).exp())
    });
}

/// Un frottement, plus ou moins clair, qui enfle puis s'éteint.
fn slide(out: &mut Vec<f32>, from: f32, to: f32, bright: f32, gain: f32) {
    let (mut rough, mut low, mut lower) = (noise(), 0.0, 0.0);
    mix(out, from, to - from, |t| {
        low += (rough() - low) * bright;
        lower += (low - lower) * bright * 0.25;
        gain * (low - lower) * (t / (to - from) * TAU / 2.0).sin()
    });
}

fn render(cue: Cue) -> Vec<f32> {
    let mut out = vec![];
    match cue {
        Cue::Tune(_) => {}
        Cue::Move => note(&mut out, 0.0, 1180.0, 0.032, 0.15),
        Cue::Press => [(0.0, 784.0), (0.055, 1175.0)].iter().for_each(|&(t, f)| note(&mut out, t, f, 0.05, 0.13)),
        Cue::Back => [(0.0, 784.0), (0.055, 523.0)].iter().for_each(|&(t, f)| note(&mut out, t, f, 0.045, 0.12)),
        Cue::Tab => [(0.0, 659.0), (0.0, 988.0)].iter().for_each(|&(t, f)| note(&mut out, t, f, 0.035, 0.08)),
        Cue::Voice(n) => {
            // Une syllabe de dessin animé : une note qui glisse vers le bas, avec un peu de nasillard.
            let base = 340.0 * 2f32.powf([0.0, 2.0, 4.0, 7.0, 9.0, 12.0, 14.0][n.min(6) as usize] / 12.0);
            let mut phase = 0.0;
            mix(&mut out, 0.0, 0.075, |t| {
                phase += base * (1.0 - t * 2.2) / RATE as f32;
                let v = (phase * TAU).sin() + 0.45 * (phase * 2.0 * TAU).sin() + 0.25 * (phase * 3.0 * TAU).sin().signum();
                0.075 * v * (1.0 - t / 0.075)
            });
        }
        Cue::Pop => {
            let mut phase = 0.0;
            mix(&mut out, 0.0, 0.07, |t| {
                phase += (500.0 + 9000.0 * t) / RATE as f32;
                0.16 * (phase * TAU).sin() * (-t / 0.03).exp()
            });
        }
        Cue::Step => clack(&mut out, 0.0, 0.42, 0.07),
        Cue::Land => {
            mix(&mut out, 0.0, 0.14, |t| 0.3 * (t * 110.0 * TAU).sin() * (-t / 0.04).exp());
            clack(&mut out, 0.0, 0.6, 0.12);
        }
        Cue::Message => [(0.0, 784.0), (0.1, 988.0), (0.2, 1319.0)].iter().for_each(|&(t, f)| note(&mut out, t, f, 0.14, 0.13)),
        // Cinq notes qui montent en boucle, au pas des tuiles, de plus en plus douces.
        Cue::Arrive => [523.0, 587.0, 659.0, 784.0, 880.0, 1047.0, 1175.0, 1319.0, 1568.0].iter().enumerate().for_each(|(i, f)| {
            let i = i as f32;
            note(&mut out, 0.04 + i * 0.085, *f, 0.05 + i * 0.012, 0.085 - i * 0.004);
        }),
        // Une montée qui se pose sur un accord : une petite fanfare.
        Cue::Trophy => [(0.0, 659.0, 0.09), (0.09, 784.0, 0.09), (0.18, 1047.0, 0.1), (0.32, 1319.0, 0.24), (0.32, 1047.0, 0.24), (0.32, 1568.0, 0.24)].iter().for_each(|&(t, f, fade)| note(&mut out, t, f, fade, 0.12)),
        Cue::Case { card } => {
            // Le fermoir cède, le volet tourne et se pose à plat.
            clack(&mut out, OPEN.0, 1.0, 0.30);
            slide(&mut out, OPEN.0 + 0.05, OPEN.1, 0.10, 0.22);
            clack(&mut out, OPEN.1 - 0.04, 0.55, 0.26);
            clack(&mut out, LIFT.0 + 0.04, 1.7, 0.14);
            if card {
                slide(&mut out, FALL.0 + 0.2, FALL.1, 0.35, 0.16);
                clack(&mut out, CLICK.0 + 0.03, 1.35, 0.30);
                clack(&mut out, CLICK.1, 1.9, 0.42);
            } else {
                slide(&mut out, FALL.0 + 0.1, FALL.1 + 0.05, 0.16, 0.24);
                clack(&mut out, FALL.1 + 0.05, 0.45, 0.30);
                // Le moteur prend son élan.
                let mut turn = 0.0;
                mix(&mut out, FALL.1 + 0.1, 0.8, |t| {
                    turn += (60.0 + 150.0 * t) / RATE as f32;
                    0.09 * ((turn * TAU).sin() + 0.4 * (turn * 2.0 * TAU).sin()) * (t / 0.8 * TAU / 2.0).sin()
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudest(s: &[f32]) -> f32 {
        s.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn every_sound_is_heard_without_clipping() {
        for cue in [Cue::Move, Cue::Press, Cue::Back, Cue::Tab, Cue::Message, Cue::Arrive, Cue::Trophy, Cue::Voice(0), Cue::Voice(6), Cue::Pop, Cue::Step, Cue::Land, Cue::Case { card: true }, Cue::Case { card: false }] {
            let sound = render(cue.clone());
            let top = loudest(&sound);
            assert!(sound.iter().all(|v| v.is_finite()) && top > 0.04 && top < 0.9, "{cue:?} : {top}");
            // Ni le début ni la fin ne claquent.
            assert!(sound[0].abs() < 0.01 && sound[sound.len() - 1].abs() < 0.01, "{cue:?}");
        }
    }

    #[test]
    fn the_card_clicks_when_it_locks() {
        let sound = render(Cue::Case { card: true });
        let around = |t: f32| loudest(&sound[(t * RATE as f32) as usize..][..RATE as usize / 50]);
        assert!(around(CLICK.1) > 3.0 * around(CLICK.0 - 0.05), "{} {}", around(CLICK.1), around(CLICK.0 - 0.05));
    }
}
