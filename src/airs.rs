//! La petite musique de chaque thème d'univers : douze airs écrits pour Decompii, dans l'esprit de chaque série et sans rien
//! reprendre d'elle, calculés au moment de les jouer. Le joueur qui a un jeu de la série entend le sien (voir `jukebox.rs`).
use crate::{
    music::Sound,
    synth::{RATE, Reverb},
};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
enum Voice {
    /// Une puce : la part haute de son onde.
    Pulse(f32),
    Triangle,
    Bell,
    Piano,
    Pluck,
    Marimba,
    Flute,
    Organ,
    Strings,
}
use Voice::*;

/// Un air, par phrases de quatre mesures. Une note est « do dièse de l'octave 5, quatre doubles croches » : `c#5.4` ; sans
/// durée, une croche ; `-`, un silence. L'accompagnement répète son dessin à chaque mesure sur l'accord du moment : `r`, `t`,
/// `f` et `o` en sont la basse, la tierce, la quinte et l'octave, `x` les trois ensemble.
struct Air {
    /// La double croche, en millisecondes, et combien par mesure.
    pace: (f32, u32),
    /// L'ordre des phrases.
    form: &'static [usize],
    lead: (Voice, f32, &'static str),
    chords: &'static str,
    bass: (Voice, f32, &'static str),
    comp: (Voice, f32, i32, &'static str),
    /// Grosse caisse `k`, caisse claire `s`, cymbale `h`.
    drums: (f32, &'static str),
}

/// Dans l'ordre de `univers.rs`, puis de `mondes.rs`.
pub const COUNT: usize = (crate::univers::COUNT + crate::mondes::COUNT) as usize;
const AIRS: [Air; COUNT] = [
    // 0 : Super Mario 64 : château ensoleillé et sautillant.
    Air {
        pace: (100.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Pulse(0.25), 0.16, "g4 - c5 e5 - c5 g5.4  f5 - d5 f5 - a5 g5.4  e5 - c5 e5 a5.4 g5 e5  d5 - g5 f5 d5 b4 g4.4 / a5.3 g5.1 f5 a5 - f5 a5.4  g5.3 f5.1 e5 g5 - e5 c5.4  f5.3 e5.1 d5 f5 - a5 g5 f5  e5 d5 c5 b4 g4.4 -.4"),
        chords: "C Dm C G / F C Dm G",
        bass: (Triangle, 0.3, "r - f - o - f -"),
        comp: (Marimba, 0.09, 4, "- x - x - x - x"),
        drums: (0.09, "k h s h k k s h"),
    },
    // 1 : The Legend of Zelda (NES, 1986) : marche héroïque 8-bit.
    Air {
        pace: (104.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Pulse(0.5), 0.14, "c5.2 a4.2 e5.4 d5.2 c5.2 b4.4  b4.2 g4.2 d5.4 c5.2 b4.2 g4.4  a4.2 f4.2 c5.4 f5.4 e5.2 c5.2  b4.4 g#4.4 e5.6 -.2 / g5.4 e5.2 c5.2 d5.2 e5.2 g4.4  a4.2 c5.2 f5.4 e5.2 d5.2 c5.4  d5.4 f5.2 a5.2 g5.4 f5.2 d5.2  e5.4 d5.2 b4.2 g#4.4 b4.4"),
        chords: "Am G F E / C F Dm E",
        bass: (Triangle, 0.3, "r - f - r - f -"),
        comp: (Pulse(0.25), 0.05, 4, "- x - x"),
        drums: (0.09, "k - s h k k s -"),
    },
    // 2 : Sonic the Hedgehog : vite, et ça groove.
    Air {
        pace: (96.0, 16),
        form: &[0, 0, 1, 0, 1],
        lead: (Pulse(0.5), 0.12, "e5 g5 a5 - a5 g5 e5 d5  f5.4 c5 a4.6 c5 d5  e5 g5 a5 - c6 b5 a5 g5  b5.6 a5 g5.4 d5.4 / f5.3 f5.1 e5 f5 - a5.4 c6  g5.3 g5.1 f5 g5 - c6.6  a5 g5 f5 e5 d5 e5 f5 g5  b5.4 d6.4 b5.4 g5.4"),
        chords: "Am F C G / F C Dm G",
        bass: (Pluck, 0.3, "r r - o r - f o"),
        comp: (Organ, 0.06, 4, "-.4 x -.4 x.4 -"),
        drums: (0.12, "k h s h k k s h"),
    },
    // 3 : Metal Gear Solid (Solid Snake) : infiltration tendue sous la neige.
    Air {
        pace: (128.0, 16),
        form: &[0, 1, 0, 1],
        lead: (Strings, 0.16, "e4.6 g4.2 f#4.4 d4.4  e4.12 -.4  b4.6 a4.2 g4.4 f#4.4  e4.8 b3.8 / c5.6 b4.2 a4.4 g4.4  f#4.8 d4.8  g4.6 f#4.2 e4.4 d#4.4  e4.12 -.4"),
        chords: "Em Em C B / Am D Em B",
        bass: (Pluck, 0.28, "r - r.1 r.1 - f - o -"),
        comp: (Bell, 0.065, 5, "r -.6 f -.6"),
        drums: (0.11, "k - h - s - h h"),
    },
    // 4 : Alundra : mélodie onirique d'Inoa à trois temps.
    Air {
        pace: (138.0, 12),
        form: &[0, 1, 0, 1],
        lead: (Flute, 0.21, "a4.4 c5.2 e5.4 d5.2  c5.4 b4.2 a4.6  f4.4 a4.2 c5.4 b4.2  e4.12 / e5.4 f5.2 g5.4 e5.2  d5.4 c5.2 b4.6  c5.4 b4.2 a4.4 g#4.2  a4.12"),
        chords: "Am Am F E / C G Am Am",
        bass: (Strings, 0.14, "r.12"),
        comp: (Pluck, 0.13, 4, "r t f o f t"),
        drums: (0.0, "-.12"),
    },
    // 5 : Zelda: Ocarina of Time : une flûte et une harpe, à trois temps.
    Air {
        pace: (140.0, 12),
        form: &[0, 1, 0, 1],
        lead: (Flute, 0.22, "a4.6 d5.4 e5  f5.6 e5.4 d5  c5.6 g4.6  a4.12 / d5.6 f5.4 g5  a5.8 g5 f5  g5.6 e5.4 c5  d5.12"),
        chords: "Dm Bb C Dm / Bb F C Dm",
        bass: (Strings, 0.12, "r.12"),
        comp: (Pluck, 0.13, 4, "r t f o f t"),
        drums: (0.0, "-.12"),
    },
    // 6 : Final Fantasy VII : piano cristallin, cloches et cordes.
    Air {
        pace: (124.0, 16),
        form: &[0, 1, 0, 1],
        lead: (Piano, 0.22, "e5.8 d5.4 c5.4  g4.8 a4.4 b4.4  c5.8 g4.4 c5.4  d5.12 -.4 / g5.8 f5.4 e5.4  d5.8 c5.4 b4.4  a4.8 b4.4 c5.4  b4.12 -.4"),
        chords: "Am Em F G / C G F E",
        bass: (Strings, 0.14, "r.16"),
        comp: (Bell, 0.1, 4, "r t f o f t f o"),
        drums: (0.0, "-.16"),
    },
    // 7 : Chrono Trigger : élan héroïque à travers le temps.
    Air {
        pace: (114.0, 16),
        form: &[0, 1, 0, 1],
        lead: (Flute, 0.2, "e5.4 b4.2 e5.2 f#5.4 g5.4  f#5.4 d5.2 b4.2 d5.8  c5.4 g4.2 c5.2 d5.4 e5.4  d5.4 b4.4 a4.8 / g5.4 f#5.2 e5.2 d5.4 b4.4  e5.4 d5.2 c5.2 b4.8  a4.4 b4.2 c5.2 d5.4 e5.4  f#5.8 e5.8"),
        chords: "Em D C D / G C Am Em",
        bass: (Strings, 0.15, "r.8 f.8"),
        comp: (Pluck, 0.12, 4, "r f t o f t r f"),
        drums: (0.07, "k - h - s - h -"),
    },
    // 8 : Super Metroid : seul, sous une planète.
    Air {
        pace: (150.0, 16),
        form: &[0, 1, 0],
        lead: (Strings, 0.14, "e4.8 g4.8  f#4.16  e4.8 b4.8  a#4.16 / d5.6 c5 b4.8  g4.16  c5.6 b4 a4.8  b4.16"),
        chords: "Em Em C F# / G C Am B",
        bass: (Strings, 0.16, "r.16"),
        comp: (Bell, 0.07, 5, "r -.6 f -.6"),
        drums: (0.14, "k k -.12"),
    },
    // 9 : Castlevania: SotN : un orgue, la nuit.
    Air {
        pace: (102.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Organ, 0.12, "c5 eb5 d5 c5 g5.4 f5 eb5  d5 f5 eb5 d5 ab5.4 g5 f5  eb5 g5 f5 eb5 c6 bb5 ab5 g5  f5 eb5 d5 c5 b4.8 / ab5.4 bb5 ab5 f5.4 g5 f5  eb5.4 f5 eb5 c5.4 d5 c5  c5 d5 eb5 f5 g5 ab5 b5 d6  c6.8 g5.4 c5.4"),
        chords: "Cm Do Cm G / Fm Cm G Cm",
        bass: (Pluck, 0.3, "r r o r"),
        comp: (Pluck, 0.09, 4, "r.1 t.1 f.1 o.1 f.1 t.1 r.1 f.1"),
        drums: (0.1, "k h s h"),
    },
    // 10 : Pokémon : une route, un matin.
    Air {
        pace: (110.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Pulse(0.25), 0.15, "d5 g5 a5 b5.4 a5 g5 a5  e5.4 g5 e5 d5.6 -  c5 e5 g5 c6.4 b5 a5 g5  a5.4 f#5 d5 a5.6 - / b5.4 a5 g5 e5.4 g5.4  a5.4 g5 f#5 d5.8  g5 e5 c5 e5 g5.4 b5.4  a5 a5 - a5 a5.8"),
        chords: "G Em C D / Em D C D",
        bass: (Triangle, 0.3, "r - f - r - f -"),
        comp: (Pulse(0.125), 0.05, 4, "- x - x"),
        drums: (0.08, "k - s - k k s -"),
    },
    // 11 : Kirby : tout rond.
    Air {
        pace: (92.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Pulse(0.25), 0.14, "f5 a5 c6 a5 f5 g5 a5.4  bb5 a5 g5 f5 g5.4 d5.4  f5 a5 c6 d6 c6 a5 f5.4  g5 a5 g5 f5 e5.8 / d6.4 bb5 d6 bb5.4 f5.4  bb5.4 g5 bb5 d6.4 g5.4  g5 a5 bb5 g5 c6 bb5 a5 g5  f5.4 c5.4 f5.4 -.4"),
        chords: "F Gm F C / Bb Gm C F",
        bass: (Triangle, 0.3, "r - f - o - f -"),
        comp: (Marimba, 0.1, 4, "- x - x - x x -"),
        drums: (0.08, "k h s h k h s s"),
    },
    // 12 : Donkey Kong Country : la jungle.
    Air {
        pace: (122.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Flute, 0.2, "c5 eb5 - f5 - g5.4 f5  eb5.4 c5 bb4 c5.8  f5 g5 - bb5 - ab5.4 f5  g5.12 -.4 / bb5.4 g5 f5 g5.8  ab5.4 f5 eb5 f5.8  eb5 f5 eb5 c5 bb4.4 c5.4  c5.16"),
        chords: "Cm Cm Fm Cm / Eb Fm Ab Cm",
        bass: (Pluck, 0.32, "r.3 r.1 - f - o f -"),
        comp: (Marimba, 0.15, 4, "r f t f"),
        drums: (0.13, "k h.1 h.1 s h k k s h"),
    },
    // 13 : Silent Hill : guitare isolée dans la brume.
    Air {
        pace: (162.0, 16),
        form: &[0, 1, 0],
        lead: (Pluck, 0.22, "d4.4 a4.4 f4.8  e4.4 a4.4 g4.8  f4.4 c5.4 a4.8  g4.8 e4.8 / a4.6 g4.2 f4.8  e4.6 d4.2 c4.8  d4.4 f4.4 e4.4 c4.4  d4.12 -.4"),
        chords: "Dm Am Bb A / Dm C Bb Dm",
        bass: (Strings, 0.11, "r.16"),
        comp: (Bell, 0.06, 5, "-.4 r.4 -.4 f.4"),
        drums: (0.0, "-.16"),
    },
    // 14 : Pac-Man : une borne.
    Air {
        pace: (96.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Pulse(0.5), 0.13, "e5 - g5 - a5 g5 e5.4  f5 - a5 - b5 a5 f5.4  e5 g5 c6 b5 a5 g5 e5 c5  d5 g5 d5 b4 g4.4 -.4 / a4 c5 e5 c5 a4 c5 e5.4  g4 b4 d5 b4 g4 b4 d5.4  f4 a4 c5 a4 f4 a4 c5.4  g4 a4 b4 c5 d5 e5 f5 f#5"),
        chords: "C F C G / Am G F G",
        bass: (Pulse(0.25), 0.13, "r - r - f - f -"),
        comp: (Triangle, 0.08, 5, "- t - f"),
        drums: (0.07, "k h k h k h k s"),
    },
    // 15 : Minecraft : un piano, et rien ne presse.
    Air {
        pace: (170.0, 16),
        form: &[0, 1, 2],
        lead: (Piano, 0.26, "f#4.4 a4.4 d5.8  c#5.4 a4.12  b4.4 d5.4 e5.8  d5.4 a4.12 / -.4 g4.4 b4.4 d5.4  e5.12 d5.4  c#5.8 a4.8  b4.16 / a4.4 b4.4 d5.8  f#5.8 e5.8  d5.4 b4.12  a4.16"),
        chords: "D F#m G D / G Em A Bm / D Bm G D",
        bass: (Strings, 0.09, "r.16"),
        comp: (Piano, 0.1, 3, "r.4 f.4 o.4 f.4"),
        drums: (0.0, "-.16"),
    },
    // Phare de brume : une boîte à musique au-dessus d'une houle lente.
    Air {
        pace: (150.0, 12),
        form: &[0, 1, 0, 1],
        lead: (Bell, 0.18, "e5.6 b4.6  c5.4 d5 e5.6  a4.6 c5.6  b4.12 / g5.6 e5.6  f#5.4 e5 d5.6  c5.6 e5.6  b4.12"),
        chords: "Em C Am Em / C D Am Em",
        bass: (Strings, 0.13, "r.12"),
        comp: (Pluck, 0.09, 4, "r f o t o f"),
        drums: (0.0, "-.12"),
    },
    // Train de nuit : le pas des rails, un piano rêveur.
    Air {
        pace: (112.0, 16),
        form: &[0, 1, 0, 1],
        lead: (Piano, 0.2, "f5.6 e5 c5.8  d5.6 c5 a4.8  bb4.4 d5.4 f5.4 d5.4  c5.12 -.4 / a5.6 g5 f5.8  e5.6 f5 g5.8  f5.4 d5.4 bb4.4 d5.4  c5.16"),
        chords: "F Dm Bb C / F C Bb C",
        bass: (Triangle, 0.24, "r.6 r f.8"),
        comp: (Pluck, 0.08, 4, "r f o f t f o f"),
        drums: (0.07, "k h h s h h k h"),
    },
    // Serre suspendue : un marimba clair et une flûte.
    Air {
        pace: (118.0, 16),
        form: &[0, 0, 1, 0],
        lead: (Flute, 0.19, "d5.4 f#5.4 a5.8  g5.4 f#5 e5 d5.8  e5.4 g5.4 b5.4 g5.4  a5.12 -.4 / b5.4 a5 g5 f#5.8  g5.4 f#5 e5 d5.8  e5.4 f#5.4 g5.4 e5.4  a5.12 -.4"),
        chords: "D G Em A / G Bm Em A",
        bass: (Triangle, 0.22, "r.8 f.8"),
        comp: (Marimba, 0.12, 4, "r t f o f t f t"),
        drums: (0.0, "-.16"),
    },
    // Atelier de cuivre : une mécanique qui claque, un orgue de foire en sourdine.
    Air {
        pace: (106.0, 16),
        form: &[0, 1, 0, 1],
        lead: (Marimba, 0.24, "g4 bb4 d5 bb4 g5.4 d5.4  eb5 d5 c5 bb4 c5.8  a4 c5 f5 c5 a5.4 f5.4  d5.12 -.4 / bb5.4 a5 g5 d5.8  g5.4 f5 eb5 c5.8  a4 c5 eb5 c5 f#5.4 eb5.4  d5.12 -.4"),
        chords: "Gm Cm F Gm / Gm Cm D Gm",
        bass: (Pluck, 0.26, "r - f - r - f -"),
        comp: (Organ, 0.04, 4, "- x - x - x - x"),
        drums: (0.08, "k h s h k h s s"),
    },
];

/// Une note, un accord ou un silence, et sa durée en doubles croches.
fn token(s: &str) -> Option<(&str, u32)> {
    match s.split_once('.') {
        Some((what, long)) => Some((what, long.parse().ok()?)),
        None => Some((s, 2)),
    }
}

/// La hauteur d'un nom de note, en demi-tons depuis le do de l'octave 0, et ce qui le suit.
fn name(s: &str) -> Option<(i32, &str)> {
    let step = [9, 11, 0, 2, 4, 5, 7].get((s.bytes().next()?.to_ascii_lowercase() as usize).checked_sub(b'a' as usize)?)?;
    let rest = &s[1..];
    Some(match rest.as_bytes().first() {
        Some(b'#') => (step + 1, &rest[1..]),
        Some(b'b') => (step - 1, &rest[1..]),
        _ => (*step, rest),
    })
}

fn frequency(note: i32) -> f32 {
    440.0 * ((note - 57) as f32 / 12.0).exp2()
}

/// La mélodie d'une phrase : quand, combien de temps, quelle note.
fn melody(phrase: &str) -> Option<(Vec<(u32, u32, i32)>, u32)> {
    let (mut out, mut at) = (vec![], 0);
    for t in phrase.split_whitespace() {
        let (what, long) = token(t)?;
        if what != "-" {
            let (step, octave) = name(what)?;
            out.push((at, long, step + 12 * octave.parse::<i32>().ok()?));
        }
        at += long;
    }
    Some((out, at))
}

/// Un accord : sa basse et ses trois notes.
fn chord(s: &str) -> Option<[i32; 3]> {
    let (root, kind) = name(s)?;
    let (third, fifth) = match kind {
        "" => (4, 7),
        "m" => (3, 7),
        "o" => (3, 6),
        _ => return None,
    };
    Some([root, root + third, root + fifth])
}

fn noise(n: usize) -> f32 {
    let x = (n as u32).wrapping_mul(0x9E37_79B1);
    (x ^ (x >> 15)).wrapping_mul(0x85EB_CA77) as i32 as f32 / i32::MAX as f32
}

/// Ajoute `f(temps)` au tour, dès `from` secondes ; ce qui dépasse la fin revient au début, et la boucle ne s'entend pas.
fn add(out: &mut [f32], from: f32, long: f32, side: f32, f: impl Fn(f32, usize) -> f32) {
    let (start, len, all) = ((from * RATE as f32) as usize, (long * RATE as f32) as usize, out.len() / 2);
    for i in 0..len.min(all) {
        let edge = (i.min(len - i) as f32 / (RATE as f32 * 0.003)).min(1.0);
        let v = f(i as f32 / RATE as f32, i) * edge;
        let at = (start + i) % all * 2;
        out[at] += v * (1.0 - side.max(0.0));
        out[at + 1] += v * (1.0 + side.min(0.0));
    }
}

fn play(out: &mut [f32], voice: Voice, gain: f32, side: f32, (from, long): (f32, f32), freq: f32) {
    let sine = |x: f32| (x * TAU).sin();
    let fade = |t: f32, by: f32| (-t / by).exp();
    match voice {
        Pulse(high) => add(out, from, long * 0.92, side, |t, _| gain * if (t * freq).fract() < high { 1.0 } else { -1.0 } * (0.45 + 0.55 * fade(t, 0.14))),
        Triangle => add(out, from, long * 0.95, side, |t, _| gain * (1.0 - 4.0 * ((t * freq).fract() - 0.5).abs())),
        Bell => add(out, from, 1.6, side, |t, _| gain * (sine(t * freq) * fade(t, 0.45) + 0.35 * sine(t * freq * 2.76) * fade(t, 0.12))),
        Piano => add(out, from, long.max(1.2) + 0.5, side, |t, _| gain * (1..5).map(|k| sine(t * freq * k as f32) / (k * k) as f32 * fade(t, 0.9 / k as f32)).sum::<f32>()),
        Pluck => add(out, from, 0.9, side, |t, _| gain * (1..7).map(|k| sine(t * freq * k as f32) / k as f32 * fade(t, 0.42 / k as f32)).sum::<f32>()),
        Marimba => add(out, from, 0.5, side, |t, _| gain * (sine(t * freq) * fade(t, 0.12) + 0.4 * sine(t * freq * 3.93) * fade(t, 0.03))),
        Flute => add(out, from, long + 0.05, side, |t, i| {
            let breath = (t / 0.06).min(1.0) * ((long + 0.05 - t) / 0.08).clamp(0.0, 1.0);
            let x = t * freq + 0.012 * freq / 5.2 * sine(t * 5.2) * (t / 0.5).min(1.0) * 0.4;
            gain * breath * (sine(x) + 0.18 * sine(x * 2.0) + 0.05 * sine(x * 3.0) + 0.02 * noise(i))
        }),
        Organ => add(out, from, long * 0.97, side, |t, _| gain * [(0.5, 0.5), (1.0, 1.0), (2.0, 0.6), (3.0, 0.3), (4.0, 0.25)].iter().map(|(k, g)| g * sine(t * freq * k)).sum::<f32>()),
        Strings => add(out, from, long + 0.4, side, |t, _| {
            let swell = (t / 0.25).min(1.0) * ((long + 0.4 - t) / 0.4).clamp(0.0, 1.0);
            let saw = |x: f32| (1..6).map(|k| sine(x * k as f32) / (k as f32).powf(1.4)).sum::<f32>();
            gain * swell * 0.5 * (saw(t * freq * 1.002) + saw(t * freq * 0.998))
        }),
    }
}

/// Un dessin d'accompagnement, répété jusqu'au bout de la mesure : quand, combien de temps, quoi.
fn pattern(s: &str, bar: u32) -> Vec<(u32, u32, &str)> {
    let (mut at, mut out) = (0, vec![]);
    for (what, long) in s.split_whitespace().cycle().map_while(token) {
        if at >= bar {
            break;
        }
        out.push((at, long, what));
        at += long;
    }
    out
}

/// L'air d'un univers, prêt à tourner en rond. Demi-seconde de calcul : jamais dans le fil de l'interface.
pub fn air(which: usize) -> Option<Sound> {
    let air = AIRS.get(which)?;
    let (step, bar) = (air.pace.0 / 1000.0, air.pace.1);
    let phrase = 4 * bar;
    let all = (step * (phrase as usize * air.form.len()) as f32 * RATE as f32) as usize;
    let mut out = vec![0.0f32; all * 2];
    let (tunes, chords): (Vec<&str>, Vec<&str>) = (air.lead.2.split('/').collect(), air.chords.split('/').collect());
    for (n, which) in air.form.iter().enumerate() {
        let start = n as u32 * phrase;
        let when = |at: u32, long: u32| ((start + at) as f32 * step, long as f32 * step);
        for (at, long, note) in melody(tunes.get(*which)?)?.0 {
            play(&mut out, air.lead.0, air.lead.1, 0.0, when(at, long), frequency(note));
        }
        for (b, name) in chords.get(*which)?.split_whitespace().enumerate() {
            let (tones, from) = (chord(name)?, b as u32 * bar);
            let tone = |what: &str| match what {
                "r" => vec![tones[0]],
                "t" => vec![tones[1]],
                "f" => vec![tones[2]],
                "o" => vec![tones[0] + 12],
                "x" => tones.to_vec(),
                _ => vec![],
            };
            for (at, long, what) in pattern(air.bass.2, bar) {
                tone(what).iter().for_each(|t| play(&mut out, air.bass.0, air.bass.1, 0.0, when(from + at, long), frequency(t + 24)));
            }
            for (i, (at, long, what)) in pattern(air.comp.3, bar).into_iter().enumerate() {
                let side = if i % 2 == 0 { -0.45 } else { 0.45 };
                tone(what).iter().for_each(|t| play(&mut out, air.comp.0, air.comp.1, side, when(from + at, long), frequency(t + 12 * air.comp.2)));
            }
            for (at, _, what) in pattern(air.drums.1, bar) {
                let (t, gain) = (when(from + at, 1).0, air.drums.0);
                match what {
                    "k" => add(&mut out, t, 0.16, 0.0, |t, _| gain * 2.6 * ((90.0 * t - 160.0 * t * t).max(0.0) * TAU).sin() * (-t / 0.05).exp()),
                    "s" => add(&mut out, t, 0.14, 0.15, |t, i| gain * (noise(i) + 0.6 * (t * 190.0 * TAU).sin()) * (-t / 0.035).exp()),
                    "h" => add(&mut out, t, 0.04, -0.2, |t, i| gain * 0.4 * (noise(i) - noise(i + 1)) * (-t / 0.01).exp()),
                    _ => {}
                }
            }
        }
    }
    // Deux tours dans la pièce : au second, l'écho de la fin est déjà là au début.
    let (dry, mut room) = (out.clone(), Reverb::default());
    room.add(&dry, &mut vec![0.0; dry.len()]);
    room.add(&dry, &mut out);
    // Les puces, adoucies : elles accompagnent un menu.
    let mut low = [0.0; 2];
    out.iter_mut().enumerate().for_each(|(i, s)| {
        low[i % 2] += (*s - low[i % 2]) * 0.5;
        *s = low[i % 2];
    });
    let peak = out.iter().fold(0.001f32, |m, s| m.max(s.abs()));
    out.iter_mut().for_each(|s| *s *= 0.7 / peak);
    Some(Sound { rate: RATE, channels: 2, samples: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_air_is_well_written() {
        for (n, air) in AIRS.iter().enumerate() {
            let phrases: Vec<&str> = air.lead.2.split('/').collect();
            assert_eq!(phrases.len(), air.chords.split('/').count(), "{n}");
            assert!(air.form.iter().all(|f| *f < phrases.len()), "{n}");
            for (i, phrase) in phrases.iter().enumerate() {
                assert_eq!(melody(phrase).unwrap().1, 4 * air.pace.1, "air {n}, phrase {i}");
            }
            for names in air.chords.split('/') {
                assert!(names.split_whitespace().count() == 4 && names.split_whitespace().all(|c| chord(c).is_some()), "{n}");
            }
            for drawing in [air.bass.2, air.comp.3, air.drums.1] {
                let long: u32 = drawing.split_whitespace().map(|t| token(t).unwrap().1).sum();
                assert_eq!(air.pace.1 % long, 0, "{n} : {drawing}");
            }
        }
        assert_eq!((melody("a4").unwrap().0[0].2, frequency(57)), (57, 440.0));
        assert_eq!((chord("F#m"), chord("Bb")), (Some([6, 9, 13]), Some([10, 14, 17])));
    }

    #[test]
    fn an_air_loops_without_a_gap() {
        let s = air(0).unwrap();
        let loud = |part: &[f32]| (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt();
        let second = s.rate as usize * 2;
        assert!((25..60).contains(&(s.samples.len() / second)));
        assert!(s.samples.chunks(second).all(|p| loud(p) > 0.02) && s.samples.iter().all(|v| v.abs() <= 0.71));
        let jump = (s.samples[0] - s.samples[s.samples.len() - 2]).abs();
        assert!(jump < 0.2, "{jump}");
        assert!(air(99).is_none());
    }

    /// `cargo test --release listen_to_the_airs -- --ignored` : les douze airs à côté des essais, à écouter.
    #[test]
    #[ignore = "écrit douze fichiers"]
    fn listen_to_the_airs() {
        for n in 0..AIRS.len() {
            let start = std::time::Instant::now();
            let s = air(n).unwrap();
            let bytes: Vec<u8> = s.samples.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect();
            println!("{n} : {} s, calculé en {} ms", bytes.len() / 4 / RATE as usize, start.elapsed().as_millis());
            std::fs::write(std::env::temp_dir().join(format!("decompii-son-air{n}.raw")), bytes).unwrap();
        }
    }
}
