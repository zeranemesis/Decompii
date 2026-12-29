//! Les petits sons de l'interface. Tous sont calculés ici : aucun fichier, aucun son repris d'une console.
use crate::banner::Sound;
use crate::opening::{CLICK, FALL, LIFT, OPEN};
use rodio::{DeviceSinkBuilder, Player, Source, buffer::SamplesBuffer};
use std::{
    f32::consts::TAU,
    num::NonZero,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::Duration,
};

const RATE: u32 = 44_100;
/// La sortie reste ouverte un moment : rouverte à chaque fois, elle avalait le premier son. Moins longtemps sur batterie.
const IDLE: Duration = Duration::from_secs(if cfg!(target_os = "android") { 10 } else { 300 });

/// Le jeu de sons choisi dans Personnaliser (voir `CHIMES`), lu à chaque note.
pub static CHIME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub const CHIMES: [&str; 8] = [later!("Clochette"), later!("Bulle"), later!("Bois"), later!("Rétro"), later!("Les miens"), later!("Cristal"), later!("Harpe"), later!("Synthé")];
/// La force des sons de l'interface, et celle des airs (jingles, allumage des consoles), sur 100.
pub static LOUD: [std::sync::atomic::AtomicU8; 2] = [const { std::sync::atomic::AtomicU8::new(100) }; 2];
/// Les sons fournis par le joueur, pour le jeu « Les miens » (voir `perso::CUES`).
static MINE: std::sync::RwLock<Vec<(&str, Sound)>> = std::sync::RwLock::new(vec![]);

fn loud(which: usize) -> f32 {
    (LOUD[which].load(std::sync::atomic::Ordering::Relaxed).min(100) as f32 / 100.0).powi(2)
}

/// Relit les sons du joueur, deux secondes au plus chacun.
pub fn read_mine(dir: std::path::PathBuf) {
    std::thread::spawn(move || {
        let found = crate::perso::CUES.into_iter().filter_map(|name| {
            let mut s = own(&dir, name)?;
            let most = s.rate as usize * 2;
            s.channels.iter_mut().for_each(|c| c.truncate(most));
            Some((name, s))
        });
        let found = found.collect();
        if let Ok(mut mine) = MINE.write() {
            *mine = found;
        }
    });
}

fn mine(cue: &Cue) -> Option<SamplesBuffer> {
    let name = match cue {
        Cue::Move => "curseur",
        Cue::Press => "appui",
        Cue::Back => "retour",
        Cue::Tab => "onglet",
        Cue::Message => "message",
        _ => return None,
    };
    let all = MINE.read().ok().filter(|_| CHIME.load(std::sync::atomic::Ordering::Relaxed) == 4)?;
    let s = &all.iter().find(|s| s.0 == name)?.1;
    Some(buffer(s, 0.5 * loud(0)))
}

fn buffer(s: &Sound, gain: f32) -> SamplesBuffer {
    let samples: Vec<f32> = (0..s.channels.first().map_or(0, Vec::len)).flat_map(|i| s.channels.iter().map(move |c| c[i] as f32 / 32768.0 * gain)).collect();
    SamplesBuffer::new(NonZero::new(s.channels.len() as u16).unwrap_or(NonZero::<u16>::MIN), NonZero::new(s.rate).unwrap_or(NonZero::<u32>::MIN), samples)
}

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
    /// La machine à capsules, geste par geste (voir `gacha.rs`) : la pièce, le réveil, le brassage, la capsule qui sort, le
    /// rebond, l'attente, l'ouverture, le carillon, et une rareté de plus.
    Machine(u8),
    /// Un badge se pose sur l'accueil : il fend l'air, cogne, rebondit, et tinte d'autant plus qu'il est rare (0 à 3).
    Pin(u8),
    /// Trois coups à la porte d'un ami ; ou elle s'ouvre.
    Door(bool),
    /// L'obturateur : une capture est prise.
    Shutter,
    /// Un bruitage lu dans la copie d'un jeu, par-dessus le reste.
    Clip(std::sync::Arc<Sound>),
    /// Le boîtier s'ouvre, puis la carte s'enclenche (`card`) ou le disque descend et se met à tourner.
    Case { card: bool },
    /// L'allumage d'une console : un air à nous qui en a la couleur. Le sien, chaque joueur peut le fournir.
    Console(&'static str),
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
                            player.set_volume(0.5 * loud(1));
                            player.append(SamplesBuffer::new(channels, rate, samples));
                            _tune = Some(player);
                        }
                        continue;
                    }
                    if let (Cue::Clip(s), Some(out)) = (&cue, &out) {
                        out.mixer().add(buffer(s, 0.4 * loud(0)));
                        continue;
                    }
                    if let (Some(out), Some(own)) = (&out, mine(&cue)) {
                        out.mixer().add(own);
                    } else if let (Some(out), Some(rate)) = (&out, NonZero::new(RATE)) {
                        let loud = loud(usize::from(matches!(cue, Cue::Console(_))));
                        out.mixer().add(SamplesBuffer::new(NonZero::<u16>::MIN, rate, render(cue).into_iter().map(|s| s * loud).collect::<Vec<_>>()));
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
        // Cristal : un verre qu'on effleure, deux octaves qui battent.
        5 => mix(out, from, fade * 7.0, |t| {
            let wave = |k: f32| (t * freq * k * TAU).sin();
            gain * (0.6 * wave(1.0) + 0.3 * wave(1.006) + 0.35 * wave(2.76) * (-t * 2.0 / fade).exp()) * (-t / (fade * 1.6)).exp()
        }),
        // Harpe : une corde pincée, ses harmoniques s'éteignent l'une après l'autre.
        6 => mix(out, from, fade * 6.0, |t| {
            let string: f32 = (1..6).map(|k| k as f32).map(|k| (t * freq * 0.5 * k * TAU).sin() / k * (-t * k * 0.7 / fade).exp()).sum();
            gain * string
        }),
        // Synthé : deux scies un peu désaccordées, adoucies.
        7 => mix(out, from, fade * 4.0, |t| {
            let saw = |f: f32| (1..5).map(|k| k as f32).map(|k| (t * f * k * TAU).sin() / k).sum::<f32>();
            gain * 0.45 * (saw(freq * 0.5) + saw(freq * 0.503)) * (-t / fade).exp()
        }),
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

/// Une voix d'allumage : `wave` prend une phase (en tours) et le temps ; elle monte en `rise` et perd les deux tiers de sa force en `fade`.
fn voice(out: &mut Vec<f32>, (from, freq): (f32, f32), (rise, fade): (f32, f32), gain: f32, wave: impl Fn(f32, f32) -> f32) {
    mix(out, from, rise + fade * 4.0, |t| gain * wave(t * freq, t) * (t / rise).min(1.0) * (-(t - rise).max(0.0) / fade).exp());
}

fn console(out: &mut Vec<f32>, short: &str) {
    let sine = |x: f32| (x * TAU).sin();
    // Impulsion des vieilles puces sonores : la part haute de l'onde fait son timbre.
    let pulse = |high: f32| move |x: f32, _: f32| if x.fract() < high { 1.0 } else { -1.0 };
    match short {
        // Des perles qui montent, sur un souffle doux.
        "3DS" => {
            let bell = move |x: f32, t: f32| sine(x) + 0.35 * sine(x * 3.01) * (-t * 9.0).exp();
            [(0.0, 740.0), (0.11, 988.0), (0.22, 1109.0), (0.4, 1480.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.004, 0.24), 0.11, bell));
            [185.0, 277.0, 370.0].iter().for_each(|f| voice(out, (0.0, *f), (0.4, 0.35), 0.045, |x, _| sine(x)));
        }
        // Un cube qui rebondit de plus en plus vite, puis se pose.
        "GC" => {
            let wood = move |x: f32, t: f32| sine(x) + 0.5 * sine(x * 4.0) * (-t * 40.0).exp();
            [(0.0, 392.0), (0.2, 523.0), (0.36, 440.0), (0.49, 659.0), (0.59, 587.0), (0.67, 784.0), (0.73, 880.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.003, 0.06), 0.16, wood));
            [98.0, 294.0, 440.0, 587.0, 740.0].iter().for_each(|f| voice(out, (0.9, *f), (0.006, 0.38), 0.085, wood));
        }
        // Une basse ronde, puis des cuivres.
        "N64" => {
            let brass = move |x: f32, t: f32| (1..6).map(|k| sine(x * k as f32) / k as f32 * (-(k as f32) * t * 1.2).exp()).sum::<f32>();
            [(0.0, 73.0), (0.16, 110.0), (0.32, 98.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.005, 0.12), 0.2, brass));
            [147.0, 294.0, 370.0, 440.0, 554.0].iter().for_each(|f| voice(out, (0.48, *f), (0.05, 0.3), 0.07, brass));
        }
        // Un arpège carré, une basse dessous.
        "SMS" => {
            [(0.0, 440.0), (0.07, 554.0), (0.14, 659.0), (0.21, 880.0), (0.28, 1109.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.002, 0.07), 0.06, pulse(0.5)));
            [(0.36, 1319.0, 0.06), (0.36, 220.0, 0.05)].iter().for_each(|&(t, f, gain)| voice(out, (t, f), (0.002, 0.24), gain, pulse(0.5)));
        }
        // Deux accords métalliques, en modulation de fréquence comme sa puce.
        "MD" => {
            let metal = move |x: f32, t: f32| (x * TAU + 3.2 * (-t * 3.0).exp() * (x * 2.0 * TAU).sin()).sin();
            [131.0, 196.0, 294.0].iter().for_each(|f| voice(out, (0.0, *f), (0.01, 0.13), 0.12, metal));
            [147.0, 220.0, 330.0, 494.0].iter().for_each(|f| voice(out, (0.3, *f), (0.02, 0.36), 0.1, metal));
        }
        // Deux voix carrées qui se répondent, et le triangle de la basse.
        "NES" => {
            let triangle = |x: f32, _: f32| 1.0 - 4.0 * (x.fract() - 0.5).abs();
            [(0.0, 523.0), (0.08, 659.0), (0.16, 784.0), (0.28, 659.0), (0.36, 1047.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.002, 0.08), 0.06, pulse(0.25)));
            [(0.0, 131.0), (0.16, 165.0), (0.36, 131.0)].iter().for_each(|&(t, f)| voice(out, (t, f), (0.003, 0.2), 0.14, triangle));
            voice(out, (0.36, 1319.0), (0.002, 0.26), 0.05, pulse(0.5));
        }
        // Des cordes échantillonnées qui s'ouvrent, une cloche, et l'écho de sa puce.
        "SNES" => {
            let strings = move |x: f32, t: f32| (1..5).map(|k| sine(x * k as f32 + 0.03 * sine(t * 5.0)) / (k * k) as f32).sum::<f32>();
            let bell = move |x: f32, t: f32| sine(x) + 0.4 * sine(x * 2.76) * (-t * 12.0).exp();
            [175.0, 262.0, 349.0, 440.0].iter().for_each(|f| voice(out, (0.0, *f), (0.12, 0.3), 0.07, strings));
            for (late, gain) in [(0.0, 0.1), (0.13, 0.045), (0.26, 0.02)] {
                [(0.12, 698.0), (0.24, 880.0), (0.36, 1047.0), (0.5, 1397.0)].iter().for_each(|&(t, f)| voice(out, (t + late, f), (0.003, 0.16), gain, bell));
            }
        }
        // Trois gouttes de petite puce.
        "GB" => {
            [(0.0, 784.0, 0.05), (0.09, 1175.0, 0.05), (0.18, 1568.0, 0.3)].iter().for_each(|&(t, f, fade)| voice(out, (t, f), (0.002, fade), 0.09, pulse(0.25)));
        }
        _ => {}
    }
}

/// Range à part les voies d'un son mélangé. Un fichier peut s'arrêter au milieu d'un instant.
fn part(samples: impl Iterator<Item = f32>, count: usize, rate: u32) -> Option<Sound> {
    let mut channels = vec![vec![]; count];
    samples.enumerate().for_each(|(i, s)| channels[i % count].push((s * 32767.0) as i16));
    let len = channels.iter().map(Vec::len).min().filter(|n| *n > 0)?;
    channels.iter_mut().for_each(|c| c.truncate(len));
    Some(Sound { rate, channels })
}

/// Le son du joueur pour cette console : le morceau choisi dans Musique, sinon « gc.wav » ou « gc.mp3 ». Dix secondes au plus.
pub fn own(dir: &std::path::Path, short: &str) -> Option<Sound> {
    let short = short.to_lowercase();
    ["-musique.wav", ".wav", ".mp3"].iter().find_map(|end| {
        let data = std::fs::read(dir.join(format!("{short}{end}"))).ok()?;
        let len = data.len() as u64;
        let decoder = rodio::Decoder::builder().with_data(std::io::Cursor::new(data)).with_byte_len(len).build().ok()?;
        let (count, rate) = (decoder.channels().get() as usize, decoder.sample_rate().get());
        part(decoder.take(rate as usize * count * 10), count, rate)
    })
}

/// Le début d'un morceau, sans son silence : cinq secondes, dont une pour s'éteindre.
pub fn excerpt(song: &crate::music::Sound) -> Option<Sound> {
    let count = song.channels as usize;
    let from = song.samples.iter().position(|v| v.abs() > 0.01)? / count * count;
    let all = &song.samples[from..song.samples.len().min(from + song.rate as usize * count * 5)];
    let fade = song.rate as usize * count;
    part(all.iter().enumerate().map(|(i, v)| v * ((all.len() - i) as f32 / fade as f32).min(1.0)), count, song.rate)
}

/// Un bruitage décodé, tel quel.
pub fn clip(s: &crate::music::Sound) -> Option<Sound> {
    part(s.samples.iter().copied(), s.channels as usize, s.rate)
}

pub fn wav(s: &Sound) -> Vec<u8> {
    let (count, bytes) = (s.channels.len() as u32, (s.channels.len() * s.channels[0].len() * 2) as u32);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    [16, 1 | (count << 16), s.rate, s.rate * count * 2, (count * 2) | (16 << 16)].iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    (0..s.channels[0].len()).for_each(|i| s.channels.iter().for_each(|c| out.extend(c[i].to_le_bytes())));
    out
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

/// Les bruits de la machine à capsules : des jouets, du plastique et un peu de magie.
fn machine(out: &mut Vec<f32>, n: u8) {
    let sine = |x: f32| (x * TAU).sin();
    let ring = |out: &mut Vec<f32>, t: f32, f: f32, fade: f32, gain: f32| mix(out, t, fade * 5.0, |t| gain * (sine(t * f) + 0.3 * sine(t * f * 2.76) * (-t / fade * 3.0).exp()) * (-t / fade).exp());
    // Une note qui glisse de `a` à `b`.
    let slip = |out: &mut Vec<f32>, t: f32, long: f32, (a, b): (f32, f32), gain: f32| {
        let mut phase = 0.0;
        mix(out, t, long, |t| {
            phase += (a * (b / a).powf(t / long)) / RATE as f32;
            gain * (sine(phase) + 0.25 * sine(phase * 2.0)) * (1.0 - t / long)
        });
    };
    match n {
        0 => [(0.0, 1568.0, 0.03), (0.07, 2093.0, 0.16)].iter().for_each(|&(t, f, fade)| ring(out, t, f, fade, 0.13)),
        1 => (0..4).for_each(|i| {
            slip(out, i as f32 * 0.15, 0.13, (150.0, 330.0), 0.2);
            clack(out, i as f32 * 0.15, 0.8, 0.05);
        }),
        2 => (0..26).for_each(|i| {
            let k = i as f32;
            clack(out, k * 0.041 + 0.012 * (k * 2.4).sin(), 0.9 + 0.5 * (k * 1.7).sin().abs(), 0.05 + 0.03 * (k * 3.1).sin().abs());
        }),
        3 => (0..6).for_each(|i| slip(out, i as f32 * 0.1, 0.09, (900.0 - i as f32 * 110.0, 430.0 - i as f32 * 45.0), 0.13 - i as f32 * 0.012)),
        4 => clack(out, 0.0, 1.3, 0.16),
        5 => {
            slip(out, 0.0, 1.7, (170.0, 900.0), 0.05);
            (0..14).for_each(|i| ring(out, 0.2 + 1.4 * (1.0 - (1.0 - i as f32 / 14.0).powf(1.6)), 660.0 * (i as f32 / 12.0).exp2(), 0.05, 0.03 + i as f32 * 0.003));
        }
        6 => {
            slide(out, 0.0, 0.5, 0.5, 0.35);
            [2637.0, 2093.0, 3136.0, 1760.0, 2349.0, 1568.0].iter().enumerate().for_each(|(i, f)| ring(out, i as f32 * 0.07, *f, 0.12, 0.05));
        }
        7 => {
            [523.0, 659.0, 784.0, 1047.0, 1319.0, 1568.0, 2093.0].iter().enumerate().for_each(|(i, f)| ring(out, i as f32 * 0.075, *f, 0.35, 0.075));
            [1047.0, 1319.0, 1568.0].iter().for_each(|f| ring(out, 0.62, *f, 0.5, 0.05));
        }
        _ => [(0.0, 784.0), (0.06, 1175.0), (0.12, 1568.0)].iter().for_each(|&(t, f)| ring(out, t, f, 0.12, 0.09)),
    }
}

fn render(cue: Cue) -> Vec<f32> {
    let mut out = vec![];
    match cue {
        Cue::Tune(_) | Cue::Clip(_) => {}
        Cue::Machine(n) => machine(&mut out, n),
        Cue::Console(short) => console(&mut out, short),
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
        // Le rideau s'ouvre, puis se referme, plus sec.
        Cue::Shutter => {
            clack(&mut out, 0.0, 1.5, 0.2);
            clack(&mut out, 0.075, 1.05, 0.28);
        }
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
        Cue::Pin(rare) => {
            slide(&mut out, 0.0, crate::gacha::LANDS, 0.6, 0.12);
            // Le choc du métal, puis son petit rebond.
            for (from, gain) in [(crate::gacha::LANDS, 1.0), (crate::gacha::LANDS + 0.13, 0.35)] {
                clack(&mut out, from, 0.6, 0.3 * gain);
                mix(&mut out, from, 0.6, |t| {
                    let ring = |f: f32, fade: f32| (t * f * TAU).sin() * (-t / fade).exp();
                    gain * (0.07 * ring(1865.0, 0.13) + 0.05 * ring(3010.0, 0.08) + 0.035 * ring(4720.0, 0.05))
                });
            }
            let song = [1047.0, 1319.0, 1568.0, 2093.0, 2637.0, 3136.0];
            song.iter().take(2 + rare.min(3) as usize + (rare > 2) as usize).enumerate().for_each(|(i, f)| note(&mut out, crate::gacha::LANDS + 0.1 + i as f32 * 0.07, *f, 0.12 + i as f32 * 0.03, 0.08));
        }
        Cue::Door(false) => {
            for from in [0.30, 0.52, 0.74] {
                clack(&mut out, from, 0.42, 0.42);
                mix(&mut out, from, 0.2, |t| 0.2 * (t * 128.0 * TAU).sin() * (-t / 0.035).exp());
            }
        }
        Cue::Door(true) => {
            // La poignée, le battant qui balaie l'air, et la chaleur de la maison.
            clack(&mut out, 0.0, 1.5, 0.26);
            clack(&mut out, 0.09, 0.9, 0.22);
            slide(&mut out, 0.12, 0.9, 0.08, 0.2);
            [523.0, 659.0, 784.0, 1047.0].iter().enumerate().for_each(|(i, f)| note(&mut out, 0.3 + i as f32 * 0.1, *f, 0.16 + i as f32 * 0.05, 0.08));
        }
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
        for cue in (0..9).map(Cue::Machine).chain((0..4).map(Cue::Pin)).chain([Cue::Move, Cue::Press, Cue::Back, Cue::Tab, Cue::Message, Cue::Arrive, Cue::Trophy, Cue::Voice(0), Cue::Voice(6), Cue::Pop, Cue::Step, Cue::Land, Cue::Shutter, Cue::Door(false), Cue::Door(true), Cue::Case { card: true }, Cue::Case { card: false }]) {
            let sound = render(cue.clone());
            let top = loudest(&sound);
            assert!(sound.iter().all(|v| v.is_finite()) && top > 0.04 && top < 0.9, "{cue:?} : {top}");
            // Ni le début ni la fin ne claquent.
            assert!(sound[0].abs() < 0.01 && sound[sound.len() - 1].abs() < 0.01, "{cue:?}");
        }
    }

    #[test]
    fn each_console_has_its_own_start() {
        let all: Vec<_> = crate::engines::ENGINES.iter().map(|e| render(Cue::Console(e.short))).collect();
        for (e, sound) in crate::engines::ENGINES.iter().zip(&all) {
            let top = loudest(sound);
            assert!(top > 0.1 && top < 0.9 && sound.len() < 4 * RATE as usize, "{} : {top}, {} s", e.short, sound.len() / RATE as usize);
            assert!(sound[0].abs() < 0.01 && sound[sound.len() - 1].abs() < 0.01, "{}", e.short);
        }
        assert!((1..all.len()).all(|i| all[..i].iter().all(|other| *other != all[i])));
    }

    #[test]
    fn a_players_own_sound_replaces_ours() {
        let dir = std::env::temp_dir().join(format!("decompii-allumage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let given = Sound { rate: 8000, channels: vec![vec![1000; 4], vec![-1000; 4]] };
        std::fs::write(dir.join("gc.wav"), wav(&given)).unwrap();
        std::fs::write(dir.join("n64.mp3"), "pas un son").unwrap();
        let near = |a: &Sound, b: &Sound| a.rate == b.rate && a.channels.len() == b.channels.len() && a.channels.iter().zip(&b.channels).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 3));
        assert!(near(&own(&dir, "GC").unwrap(), &given));
        assert!(own(&dir, "N64").is_none() && own(&dir, "MD").is_none());
        // Un extrait de morceau passe devant : sans le silence du début, et éteint à la fin.
        let song = crate::music::Sound { rate: 100, channels: 2, samples: [vec![0.0; 200], vec![0.5; 2000]].concat() };
        let cut = excerpt(&song).unwrap();
        assert_eq!((cut.channels.len(), cut.channels[0].len()), (2, 500));
        assert!(cut.channels[0][0] > 16000 && cut.channels[1][399] > 16000 && cut.channels[1][499] < 400);
        std::fs::write(dir.join("gc-musique.wav"), wav(&cut)).unwrap();
        assert!(near(&own(&dir, "GC").unwrap(), &cut));
        assert!(excerpt(&crate::music::Sound { rate: 100, channels: 1, samples: vec![0.0; 50] }).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_card_clicks_when_it_locks() {
        let sound = render(Cue::Case { card: true });
        let around = |t: f32| loudest(&sound[(t * RATE as f32) as usize..][..RATE as usize / 50]);
        assert!(around(CLICK.1) > 3.0 * around(CLICK.0 - 0.05), "{} {}", around(CLICK.1), around(CLICK.0 - 0.05));
    }
}
