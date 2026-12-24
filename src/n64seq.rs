//! La musique des jeux Nintendo 64 faits avec les outils de la console (libultra) : des partitions (« S1 »), des instruments (« B1 »)
//! et leurs échantillons, posés n'importe où dans la cartouche, qui n'a pas de table des fichiers. On les y cherche, une fois par jeu.
//! shortcut: Mario 64, Zelda, Banjo et bien d'autres ont un format à eux, différent d'un studio à l'autre ; ajouter le leur un par un.
use crate::{
    music::{Sound, be16, be32},
    synth::{FADE, Head, LONGEST, LOOPED, RATE, Reverb, STEP, Wave, finish},
};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::HashMap, io::Read, rc::Rc};

/// Moins de notes, c'est un bruitage.
const NOTES: usize = 24;
const VOICES: usize = 48;
/// Garde-fou contre une partition abîmée.
const BUDGET: usize = 400_000;
/// La durée d'un bloc de `STEP` échantillons, en microsecondes.
const BLOCK: f64 = STEP as f64 * 1e6 / RATE as f64;

/// Où est un morceau dans la cartouche remise dans l'ordre `.z64`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Place {
    song: (usize, usize),
    /// Le fichier des instruments, la banque dedans, et les échantillons.
    ctl: usize,
    bank: usize,
    tbl: usize,
    pub secs: u32,
}

/// Dans l'ordre d'octets de la console, quel que soit celui du fichier.
pub fn straighten(rom: &mut [u8]) {
    match rom.first() {
        Some(0x37) => rom.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)),
        Some(0x40) => rom.chunks_exact_mut(4).for_each(<[u8]>::reverse),
        _ => {}
    }
}

// ---- Les instruments ----

struct Patch {
    volume: u8,
    pan: u8,
    /// Écart de hauteur au bout de la molette, en centièmes de demi-ton.
    bend: f64,
    sounds: Vec<Tone>,
}

/// Un échantillon et les touches qui le jouent.
struct Tone {
    /// Attaque, chute et relâchement en microsecondes ; niveaux après les deux premières.
    times: [f64; 3],
    levels: [f64; 2],
    velocities: (u8, u8),
    keys: (u8, u8),
    base: f64,
    pan: u8,
    volume: u8,
    /// Position de sa description.
    wave: usize,
}

struct Bank {
    rate: f64,
    patches: Vec<Option<Patch>>,
    drums: Option<Patch>,
}

fn patch(rom: &[u8], ctl: usize, at: usize) -> Option<Patch> {
    let i = ctl.checked_add(at)?;
    let count = be16(rom, i + 14)? as usize;
    let tone = |k: usize| {
        let s = ctl + be32(rom, i + 16 + k * 4)? as usize;
        let (env, map) = (ctl + be32(rom, s)? as usize, ctl + be32(rom, s + 4)? as usize);
        let m: &[u8; 6] = rom.get(map..map + 6)?.try_into().ok()?;
        let time = |at: usize| Some(be32(rom, at)? as i32).map(|t| if t < 0 { f64::INFINITY } else { t as f64 });
        Some(Tone {
            times: [time(env)?, time(env + 4)?, time(env + 8)?],
            levels: [*rom.get(env + 12)? as f64 / 127.0, *rom.get(env + 13)? as f64 / 127.0],
            velocities: (m[0], m[1]),
            keys: (m[2], m[3]),
            base: m[4] as f64 - (m[5] as i8) as f64 / 100.0,
            pan: *rom.get(s + 12)?,
            volume: *rom.get(s + 13)?,
            wave: ctl + be32(rom, s + 8)? as usize,
        })
    };
    let sounds = if count <= 256 { (0..count).map(tone).collect::<Option<Vec<_>>>()? } else { return None };
    Some(Patch { volume: *rom.get(i)?, pan: *rom.get(i + 1)?, bend: be16(rom, i + 12)? as i16 as f64, sounds })
}

fn banks(rom: &[u8], ctl: usize) -> Option<Vec<Bank>> {
    let count = be16(rom, ctl + 2)? as usize;
    let one = |k: usize| {
        let b = ctl + be32(rom, ctl + 4 + k * 4)? as usize;
        let (n, rate, drums) = (be16(rom, b)? as usize, be32(rom, b + 4)?, be32(rom, b + 8)? as usize);
        if !(1..1024).contains(&n) || !(4000..=48_000).contains(&rate) {
            return None;
        }
        // Un emplacement vide, ou d'un autre format : ses notes se taisent.
        let patches = (0..n).map(|i| patch(rom, ctl, be32(rom, b + 12 + i * 4).filter(|a| *a > 0)? as usize)).collect();
        Some(Bank { rate: rate as f64, patches, drums: (drums > 0).then(|| patch(rom, ctl, drums)).flatten() })
    };
    (0..count).map(one).collect()
}

/// L'échantillon décrit en `at` : sa position, sa taille, s'il est compressé, sa boucle et ses coefficients.
fn sample(rom: &[u8], at: usize) -> Option<(usize, usize, bool, usize, usize)> {
    Some((be32(rom, at)? as usize, be32(rom, at + 4)? as usize, *rom.get(at + 8)? == 0, be32(rom, at + 12)? as usize, be32(rom, at + 16)? as usize))
}

/// Le début des échantillons n'est écrit que dans le programme du jeu. Mais chaque bloc compressé commence par un octet qui ne
/// peut prendre que certaines valeurs : une seule place les rend tous justes à la fois.
fn find_samples(rom: &[u8], ctl: usize, banks: &[Bank]) -> Option<usize> {
    let tones = banks.iter().flat_map(|b| b.patches.iter().flatten().chain(&b.drums)).flat_map(|p| &p.sounds);
    let mut waves: Vec<(usize, usize, usize)> = tones.filter_map(|t| sample(rom, t.wave)).filter_map(|(at, len, packed, _, book)| Some((at, len, be32(rom, ctl + book + 4).filter(|_| packed)? as usize))).collect();
    waves.sort_unstable();
    waves.dedup();
    let frames = |(at, len, kinds): &(usize, usize, usize)| { let (at, kinds, n) = (*at, *kinds, len / 9); (0..n.min(12)).map(move |k| (at + k * (n / 12).max(1) * 9, kinds)) };
    let mut checks: Vec<(usize, usize)> = waves.iter().step_by((waves.len() / 40).max(1)).flat_map(frames).collect();
    // Les plus exigeants d'abord ; deux cents suffisent à écarter le hasard.
    checks.sort_by_key(|c| (c.1, c.0 * 7 % 1009));
    checks.truncate(240);
    let last = waves.iter().map(|w| w.0 + w.1).max()?;
    if checks.len() < 40 || last > rom.len() {
        return None;
    }
    let fits = |t: usize| checks.iter().all(|(at, kinds)| { let h = rom[t + at] as usize; h & 15 < *kinds && h >> 4 <= 12 });
    // Une plage de zéros passe aussi : de vrais échantillons sont variés.
    let varied = |t: usize| checks.iter().filter(|(at, _)| rom[t + at] > 15).count() * 3 > checks.len();
    (0..=rom.len() - last).step_by(4).find(|&t| fits(t) && varied(t))
}

fn wave(rom: &[u8], ctl: usize, tbl: usize, at: usize) -> Option<Wave> {
    let (from, len, packed, turn, book) = sample(rom, at)?;
    let data = rom.get(tbl + from..(tbl + from).checked_add(len)?)?;
    let turn = (turn > 0).then(|| Some((be32(rom, ctl + turn)? as usize, be32(rom, ctl + turn + 4)? as usize, be32(rom, ctl + turn + 8)?))).flatten();
    let turn = turn.filter(|t| t.2 != 0).map(|t| (t.0, t.1));
    if !packed {
        return Wave::new(&data.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>(), turn);
    }
    let (order, kinds) = (be32(rom, ctl + book)? as usize, be32(rom, ctl + book + 4)? as usize);
    if !(1..=2).contains(&order) || !(1..=16).contains(&kinds) {
        return None;
    }
    let coefs: Vec<i64> = (0..order * kinds * 8).map(|i| Some(be16(rom, ctl + book + 8 + i * 2)? as i16 as i64)).collect::<Option<_>>()?;
    Wave::new(&unpack(data, order, &coefs), turn)
}

/// L'ADPCM de la console : neuf octets pour seize échantillons, prédits d'après les deux derniers de chaque moitié.
fn unpack(data: &[u8], order: usize, coefs: &[i64]) -> Vec<i16> {
    let mut out: Vec<i16> = Vec::with_capacity(data.len() / 9 * 16);
    let mut past = [0i64; 2];
    for block in data.chunks_exact(9) {
        let (scale, kind) = (block[0] >> 4, block[0] as usize & 15);
        let Some(c) = coefs.get(kind * order * 8..(kind + 1) * order * 8) else { break };
        for half in block[1..].chunks_exact(4) {
            let errors: Vec<i64> = half.iter().flat_map(|b| [(*b as i8 >> 4) as i64, ((*b << 4) as i8 >> 4) as i64]).map(|e| e << scale).collect();
            let mut new = [0i64; 8];
            for i in 0..8 {
                let mut sum = errors[i] << 11;
                for o in 0..order {
                    sum += c[o * 8 + i] * past[2 - order + o];
                }
                for k in 0..i {
                    sum += c[(order - 1) * 8 + i - 1 - k] * errors[k];
                }
                new[i] = (sum >> 11).clamp(-32768, 32767);
            }
            out.extend(new.map(|v| v as i16));
            past = [new[6], new[7]];
        }
    }
    out
}

// ---- Les partitions ----

enum Event {
    On { ch: usize, key: u8, vel: u8, len: Option<u32> },
    Off { ch: usize, key: u8 },
    Program(usize, u8),
    Control(usize, u8, u8),
    Bend(usize, i32),
    Tempo(u32),
    Nothing,
}

/// Une piste compressée : une par voie, avec des renvois vers ce qui a déjà été lu.
struct Line {
    at: usize,
    /// Ce qui reste d'un renvoi : position et longueur.
    back: (usize, usize),
    status: u8,
    /// Le moment du prochain événement ; `None` : la piste est finie.
    due: Option<u64>,
    /// Combien de tours il reste à chaque boucle, par sa position.
    turns: HashMap<usize, u8>,
}

struct Song<'a> {
    data: Cow<'a, [u8]>,
    midi: bool,
    division: f64,
    lines: Vec<Line>,
    /// Quand chaque boucle sans fin a été prise, au plus deux fois : l'écart est la durée du tour.
    loops: HashMap<usize, Vec<u64>>,
}

impl Line {
    fn byte(&mut self, d: &[u8], midi: bool) -> Option<u8> {
        if self.back.1 > 0 {
            self.back = (self.back.0 + 1, self.back.1 - 1);
            return d.get(self.back.0 - 1).copied();
        }
        let b = *d.get(self.at)?;
        self.at += 1;
        if midi || b != 0xFE {
            return Some(b);
        }
        let next = *d.get(self.at)?;
        self.at += 1;
        if next == 0xFE {
            return Some(b);
        }
        let (low, len) = (*d.get(self.at)? as usize, *d.get(self.at + 1)? as usize);
        self.at += 2;
        self.back = (self.at.checked_sub(((next as usize) << 8 | low) + 4)?, len);
        (len > 0).then(|| self.byte(d, midi))?
    }

    fn number(&mut self, d: &[u8], midi: bool) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..4 {
            let b = self.byte(d, midi)?;
            v = v << 7 | (b & 127) as u32;
            if b & 128 == 0 {
                return Some(v);
            }
        }
        None
    }
}

impl<'a> Song<'a> {
    fn open(data: Cow<'a, [u8]>) -> Option<Song<'a>> {
        let midi = data.starts_with(b"MThd");
        let mut starts = vec![];
        let division;
        if midi {
            division = be16(&data, 12)? as f64;
            let mut at = 14;
            while data.get(at..at + 4) == Some(b"MTrk") {
                starts.push(at + 8);
                at += 8 + be32(&data, at + 4)? as usize;
            }
        } else {
            division = be32(&data, 64)? as f64;
            for i in 0..16 {
                let at = be32(&data, i * 4)? as usize;
                if at != 0 && (at < 68 || at >= data.len()) {
                    return None;
                }
                starts.extend((at != 0).then_some(at));
            }
        }
        if starts.is_empty() || !(1.0..=960.0).contains(&division) {
            return None;
        }
        let mut song = Song { data, midi, division, lines: vec![], loops: HashMap::new() };
        for at in starts {
            let mut line = Line { at, back: (0, 0), status: 0, due: None, turns: HashMap::new() };
            line.due = Some(line.number(&song.data, midi)? as u64);
            song.lines.push(line);
        }
        Some(song)
    }

    /// Le prochain événement avant le moment `until`, et le sien.
    fn next(&mut self, until: u64) -> Option<(u64, Event)> {
        let (i, now) = self.lines.iter().enumerate().filter_map(|(i, l)| Some((i, l.due?))).min_by_key(|(_, due)| *due)?;
        if now > until {
            return None;
        }
        let event = self.read(i, now);
        let (line, d) = (&mut self.lines[i], &self.data);
        line.due = event.is_some().then(|| line.number(d, self.midi)).flatten().map(|wait| now + wait as u64);
        Some((now, event.unwrap_or(Event::Nothing)))
    }

    /// `None` : fin de la piste, ou données abîmées.
    fn read(&mut self, i: usize, now: u64) -> Option<Event> {
        let (line, d, midi) = (&mut self.lines[i], &self.data[..], self.midi);
        let mut b = line.byte(d, midi)?;
        if b == 0xFF {
            let kind = line.byte(d, midi)?;
            let len = if midi { line.number(d, midi)? } else { 0 };
            return match kind {
                0x51 => Some(Event::Tempo((line.byte(d, midi)? as u32) << 16 | (line.byte(d, midi)? as u32) << 8 | line.byte(d, midi)? as u32)),
                0x2F => None,
                0x2E if !midi => {
                    line.byte(d, midi)?;
                    line.byte(d, midi)?;
                    Some(Event::Nothing)
                }
                0x2D if !midi => {
                    let at = line.at;
                    let (total, back) = (*d.get(at)?, be32(d, at + 2)? as usize);
                    line.at += 6;
                    line.back.1 = 0;
                    let left = line.turns.entry(at).or_insert(total);
                    if *left == 0 {
                        *left = total;
                    } else {
                        if *left != 0xFF {
                            *left -= 1;
                        } else {
                            let seen = self.loops.entry(at).or_default();
                            if seen.len() < 2 {
                                seen.push(now);
                            }
                        }
                        line.at = line.at.checked_sub(back)?;
                    }
                    Some(Event::Nothing)
                }
                _ => {
                    line.at += len as usize;
                    midi.then_some(Event::Nothing)
                }
            };
        }
        if midi && (b == 0xF0 || b == 0xF7) {
            let len = line.number(d, midi)?;
            line.at += len as usize;
            return Some(Event::Nothing);
        }
        if b & 0x80 != 0 {
            line.status = b;
            b = line.byte(d, midi)?;
        }
        let ch = line.status as usize & 15;
        let kind = line.status >> 4;
        if kind == 0xC || kind == 0xD {
            return Some(if kind == 0xC { Event::Program(ch, b) } else { Event::Nothing });
        }
        let c = line.byte(d, midi)?;
        Some(match kind {
            8 => Event::Off { ch, key: b },
            9 if midi && c == 0 => Event::Off { ch, key: b },
            9 => Event::On { ch, key: b, vel: c, len: if midi { None } else { Some(line.number(d, midi)?) } },
            0xB => Event::Control(ch, b, c),
            0xE => Event::Bend(ch, ((c as i32) << 7 | b as i32) - 8192),
            0xA => Event::Nothing,
            _ => return None,
        })
    }
}

/// Ce qu'une première lecture, muette, apprend d'une partition.
struct Survey {
    notes: usize,
    /// Quand commence le fondu, et la durée en tout.
    fade: Option<f64>,
    secs: f64,
    /// Les notes de chaque instrument ; la voie 10 est la batterie.
    used: HashMap<Option<u8>, usize>,
}

fn survey(data: &[u8]) -> Option<Survey> {
    let mut song = Song::open(Cow::Borrowed(data))?;
    let (mut tempo, mut at, mut secs, mut last) = (500_000.0, 0u64, 0.0, 0.0f64);
    let mut programs = [0u8; 16];
    let (mut notes, mut used) = (0, HashMap::new());
    // Les moments en secondes : le tempo change en route.
    let mut clock: Vec<(u64, f64, f64)> = vec![(0, 0.0, tempo)];
    for _ in 0..BUDGET {
        let Some((now, event)) = song.next(u64::MAX) else { break };
        secs += (now - at) as f64 * tempo / song.division / 1e6;
        at = now;
        if secs > LONGEST {
            break;
        }
        match event {
            Event::On { ch, len, .. } => {
                notes += 1;
                *used.entry((ch != 9).then_some(programs[ch])).or_insert(0) += 1;
                last = last.max(secs + len.unwrap_or(0) as f64 * tempo / song.division / 1e6);
            }
            Event::Off { .. } => last = last.max(secs),
            Event::Program(ch, p) => programs[ch] = p,
            Event::Tempo(t) => {
                tempo = t.max(1) as f64;
                clock.push((now, secs, tempo));
            }
            _ => {}
        }
    }
    let time = |tick: u64| clock.iter().rev().find(|c| c.0 <= tick).map_or(0.0, |c| c.1 + (tick - c.0) as f64 * c.2 / song.division / 1e6);
    // La plus longue des boucles : les autres pistes tournent dedans.
    let turn = song.loops.values().filter(|l| l.len() == 2).map(|l| (time(l[0]), time(l[1]) - time(l[0]))).max_by(|a, b| a.1.total_cmp(&b.1));
    let fade = match turn {
        Some((end, turn)) if turn > 1.0 => Some((end + turn * ((LOOPED - end) / turn).ceil().max(0.0)).min(LONGEST - FADE)),
        _ if last > LONGEST - FADE || !song.loops.is_empty() => Some(LONGEST - FADE),
        _ => None,
    };
    Some(Survey { notes, secs: fade.map_or(last, |f| f + FADE), fade, used })
}

// ---- Chercher ----

/// Les tables de partitions : « S1 » de libultra, et celle, compressée, de GoldenEye et Perfect Dark.
fn songs(rom: &[u8]) -> Vec<Vec<(usize, usize)>> {
    let mut found = vec![];
    for at in (0..rom.len().saturating_sub(16)).step_by(2) {
        let standard = rom[at] == b'S' && rom[at + 1] == b'1';
        let n = be16(rom, at + if standard { 2 } else { 0 }).unwrap_or(0) as usize;
        if !(1..600).contains(&n) || !standard && (n < 8 || rom[at + 2] != 0 || rom[at + 3] != 0 || rom[at + 4] != 0) {
            continue;
        }
        let entry = |k: usize| {
            let (from, len) = (be32(rom, at + 4 + k * 8)? as usize, be32(rom, at + 8 + k * 8)? as usize);
            let len = if standard { len } else { len & 0xFFFF };
            let from = at.checked_add(from).filter(|f| len == 0 || *f >= at + 4 + n * 8 && f + len <= rom.len() + 16 && len < 1 << 20)?;
            (standard || len == 0 || matches!(rom.get(from..from + 2)?, [0x11, 0x72 | 0x73])).then_some((from, len.min(rom.len().saturating_sub(from))))
        };
        if let Some(all) = (0..n).map(entry).collect::<Option<Vec<_>>>() {
            found.push(all.into_iter().filter(|e| e.1 > 0).collect());
        }
    }
    found
}

/// Une partition, décompressée si le jeu la compresse.
fn score(rom: &[u8], (at, len): (usize, usize)) -> Option<Cow<'_, [u8]>> {
    let data = rom.get(at..at + len)?;
    let skip = match data.get(..2)? {
        [0x11, 0x72] => 2,
        [0x11, 0x73] => 5,
        _ => return Some(Cow::Borrowed(data)),
    };
    let mut out = vec![];
    // La taille notée est arrondie : ce qui suit la fin ne compte pas.
    let _ = flate2::read::DeflateDecoder::new(data.get(skip..)?).take(1 << 20).read_to_end(&mut out);
    Some(Cow::Owned(out))
}

/// Les morceaux d'une cartouche. Quelques dixièmes de seconde, plus sa lecture : le résultat se garde.
pub fn search(rom: &[u8], shortest: u32) -> Vec<Place> {
    let songs: Vec<_> = songs(rom).into_iter().flatten().filter_map(|at| {
        let s = survey(&score(rom, at)?)?;
        (s.notes >= NOTES && s.secs >= shortest as f64).then_some((at, s))
    }).collect();
    if songs.is_empty() {
        return vec![];
    }
    let mut sets = vec![];
    for at in (0..rom.len().saturating_sub(16)).step_by(2).filter(|&i| rom[i] == b'B' && rom[i + 1] == b'1') {
        if (1..128).contains(&be16(rom, at + 2).unwrap_or(0))
            && let Some(b) = banks(rom, at)
            && let Some(tbl) = find_samples(rom, at, &b)
        {
            sets.extend(b.into_iter().enumerate().map(|(i, b)| (at, i, tbl, b)));
        }
    }
    let one = |(song, s): ((usize, usize), Survey)| {
        // Le jeu sait quelle banque va avec sa musique ; ici, c'est celle qui a de quoi jouer le plus de notes.
        let plays = |b: &Bank| s.used.iter().filter(|(p, _)| p.map_or(&b.drums, |p| b.patches.get(p as usize).unwrap_or(&None)).as_ref().is_some_and(|p| !p.sounds.is_empty())).map(|(_, n)| n).sum::<usize>();
        let (count, set) = sets.iter().map(|set| (plays(&set.3), set)).max_by_key(|(n, set)| (*n, std::cmp::Reverse(set.3.patches.len())))?;
        (count * 2 > s.notes).then_some(Place { song, ctl: set.0, bank: set.1, tbl: set.2, secs: s.secs.round() as u32 })
    };
    songs.into_iter().filter_map(one).collect()
}

// ---- Jouer ----

#[derive(Clone, Copy)]
struct Channel {
    program: u8,
    volume: f64,
    pan: f64,
    echo: f64,
    bend: f64,
    range: f64,
    held: bool,
}

struct Voice<'b> {
    tone: &'b Tone,
    wave: Rc<Wave>,
    head: Head,
    ch: usize,
    key: u8,
    velocity: f64,
    /// Fin de la note, dans le temps de la partition.
    end: Option<u64>,
    /// Lâchée sous la pédale.
    waiting: bool,
    age: f64,
    /// Depuis quand elle est lâchée, et son niveau à ce moment.
    release: Option<(f64, f64)>,
}

impl Voice<'_> {
    fn level(&self) -> f64 {
        let ([attack, decay, release], [top, low]) = (self.tone.times, self.tone.levels);
        if let Some((since, from)) = self.release {
            return from * (1.0 - (self.age - since) / release.max(1.0)).max(0.0);
        }
        if self.age < attack {
            return top * self.age / attack;
        }
        if decay.is_infinite() { top } else { top + (low - top) * ((self.age - attack) / decay.max(1.0)).min(1.0) }
    }

    fn let_go(&mut self, held: bool) {
        self.end = None;
        self.waiting = held;
        if !held && self.release.is_none() {
            self.release = Some((self.age, self.level()));
        }
    }

    fn over(&self) -> bool {
        match self.release {
            Some((since, _)) => self.age - since >= self.tone.times[2],
            None => self.tone.levels[1] == 0.0 && self.age > self.tone.times[0] + self.tone.times[1],
        }
    }
}

pub fn play(rom: &[u8], place: &Place) -> Option<Sound> {
    let data = score(rom, place.song)?;
    let fade = survey(&data)?.fade;
    let set = banks(rom, place.ctl)?;
    let bank = set.get(place.bank)?;
    let mut song = Song::open(data)?;
    let mut waves: HashMap<usize, Option<Rc<Wave>>> = HashMap::new();
    let mut voices: Vec<Voice> = vec![];
    let mut channels = [Channel { program: 0, volume: 1.0, pan: 64.0, echo: 0.0, bend: 0.0, range: 200.0, held: false }; 16];
    let set_program = |c: &mut Channel, ch: usize, program: u8| {
        c.program = program;
        if let Some(p) = if ch == 9 { &bank.drums } else { bank.patches.get(program as usize).unwrap_or(&None) } {
            (c.volume, c.pan, c.range) = (p.volume as f64 / 127.0, p.pan as f64, p.bend);
        }
    };
    channels.iter_mut().enumerate().for_each(|(ch, c)| set_program(c, ch, 0));
    let (mut tempo, mut tick, mut left) = (500_000.0, 0.0, BUDGET);
    let (mut out, mut room) = (vec![], Reverb::default());
    let blocks = (fade.map_or(LONGEST, |f| f + FADE) * 1e6 / BLOCK) as usize;
    for _ in 0..blocks {
        tick += BLOCK * song.division / tempo;
        while let Some((now, event)) = song.next(tick as u64) {
            left = left.checked_sub(1)?;
            match event {
                Event::On { ch, key, vel, len } => {
                    let patch = if ch == 9 { &bank.drums } else { bank.patches.get(channels[ch].program as usize).unwrap_or(&None) };
                    let fits = |t: &&Tone| (t.keys.0..=t.keys.1).contains(&key) && (t.velocities.0..=t.velocities.1).contains(&vel);
                    let Some(tone) = patch.as_ref().and_then(|p| p.sounds.iter().find(fits)) else { continue };
                    let Some(wave) = waves.entry(tone.wave).or_insert_with(|| wave(rom, place.ctl, place.tbl, tone.wave).map(Rc::new)).clone() else { continue };
                    if voices.len() >= VOICES {
                        voices.remove(0);
                    }
                    let end = len.map(|l| now + l as u64);
                    voices.push(Voice { tone, wave, head: Head::default(), ch, key, velocity: vel as f64 / 127.0, end, waiting: false, age: 0.0, release: None });
                }
                Event::Off { ch, key } => {
                    let held = channels[ch].held;
                    voices.iter_mut().filter(|v| v.ch == ch && v.key == key && v.release.is_none()).for_each(|v| v.let_go(held));
                }
                Event::Program(ch, p) => set_program(&mut channels[ch], ch, p),
                Event::Control(ch, 7, v) => channels[ch].volume = v as f64 / 127.0,
                Event::Control(ch, 10, v) => channels[ch].pan = v as f64,
                Event::Control(ch, 91, v) => channels[ch].echo = v as f64 / 127.0,
                Event::Control(ch, 64, v) => {
                    channels[ch].held = v > 63;
                    voices.iter_mut().filter(|x| v <= 63 && x.ch == ch && x.waiting).for_each(|x| x.let_go(false));
                }
                Event::Bend(ch, v) => channels[ch].bend = v as f64 / 8192.0,
                Event::Tempo(t) => tempo = t.max(1) as f64,
                Event::Control(..) | Event::Nothing => {}
            }
        }
        let (mut dry, mut send) = ([0.0f32; STEP * 2], [0.0f32; STEP * 2]);
        voices.retain_mut(|v| {
            if v.end.is_some_and(|e| e as f64 <= tick) {
                v.let_go(channels[v.ch].held);
            }
            let c = channels[v.ch];
            v.age += BLOCK;
            // La console multiplie les volumes, puis met le tout au carré.
            let gain = (v.level() * v.velocity * c.volume * v.tone.volume as f64 / 127.0).powi(2);
            let pan = (c.pan - 64.0 + v.tone.pan as f64).clamp(0.0, 127.0) / 127.0 * std::f64::consts::FRAC_PI_2;
            let cents = (v.key as f64 - v.tone.base) * 100.0 + c.bend * c.range;
            let step = 2f64.powf(cents / 1200.0) * bank.rate / RATE as f64;
            let mut own = [0.0f32; STEP * 2];
            let alive = v.head.mix(&v.wave, step, [(gain * pan.cos()) as f32, (gain * pan.sin()) as f32], &mut own);
            for (i, s) in own.iter().enumerate() {
                dry[i] += s;
                send[i] += s * c.echo as f32;
            }
            alive && !v.over()
        });
        room.add(&send, &mut dry);
        out.extend(dry);
        if voices.is_empty() && song.lines.iter().all(|l| l.due.is_none()) {
            break;
        }
    }
    finish(out, fade)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une partition compressée d'une piste : tempo, instrument, puis une note en boucle.
    fn tune(count: u8) -> Vec<u8> {
        let mut d = vec![0; 68];
        d[3] = 68;
        d[67] = 48; // quarante-huit temps par noire
        d.extend([0, 0xFF, 0x51, 0x07, 0xA1, 0x20]); // une demi-seconde par noire
        d.extend([0, 0xC0, 1]);
        d.extend([0, 0xFF, 0x2E, 0, count]);
        let start = d.len();
        d.extend([0, 0x90, 60, 100, 48]); // une noire
        d.extend([48, 60, 100, 48]); // la même, sans redire son code
        d.extend([48, 0xFE, 0, 4, 3]); // un renvoi : « 60 100 48 » encore une fois
        d.extend([48, 0xFF, 0x2D, count, count]);
        let end = d.len() + 4;
        d.extend(((end - start) as u32).to_be_bytes());
        d.extend([0, 0xFF, 0x2F]);
        d
    }

    #[test]
    fn a_compressed_score_is_read_with_its_loops() {
        let s = survey(&tune(1)).unwrap();
        assert_eq!((s.notes, s.used[&Some(1)], s.fade.is_none()), (6, 6, true));
        assert!((s.secs - 3.0).abs() < 1e-9, "{}", s.secs);
        let s = survey(&tune(0xFF)).unwrap();
        assert!(s.notes > 100 && s.fade == Some(60.0), "{:?}", s.fade); // des tours d'une seconde et demie, jusqu'à une minute
        for cut in 0..tune(1).len() {
            let _ = survey(&tune(1)[..cut]);
        }
    }

    #[test]
    fn adpcm_predicts_from_the_last_two() {
        // Un seul coefficient : chaque échantillon vaut le précédent, plus l'écart.
        let mut coefs = vec![0i64; 16];
        coefs[8..].fill(2048);
        let out = unpack(&[0x10, 0x10, 0, 0, 0, 0, 0, 0, 0], 2, &coefs);
        assert_eq!(out, [2; 16]);
    }

    /// `DECOMPII_N64=dossier cargo test --release real_cartridges -- --ignored --nocapture` ; `DECOMPII_WAV` : où écrire un morceau par jeu.
    #[test]
    #[ignore = "lit les cartouches du joueur"]
    fn real_cartridges() {
        let part: Vec<usize> = std::env::var("DECOMPII_PART").unwrap_or("0/1".into()).split('/').map(|n| n.parse().unwrap()).collect();
        let mut all: Vec<_> = std::fs::read_dir(std::env::var("DECOMPII_N64").unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| ["z64", "n64", "v64"].iter().any(|x| e == *x))).collect();
        all.sort();
        for path in all.iter().skip(part[0]).step_by(part[1]) {
            let mut rom = std::fs::read(path).unwrap();
            straighten(&mut rom);
            let since = std::time::Instant::now();
            let found = search(&rom, 25);
            let name = path.file_stem().unwrap().to_string_lossy();
            println!("{:>3} morceaux, {:>5} ms : {name}  {:?}", found.len(), since.elapsed().as_millis(), found.iter().take(8).map(|p| p.secs).collect::<Vec<_>>());
            if let (Ok(dir), Some(place)) = (std::env::var("DECOMPII_WAV"), found.get(found.len() / 2)) {
                let Some(sound) = play(&rom, place) else { println!("    ne se joue pas"); continue };
                let bytes: Vec<u8> = sound.samples.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
                let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
                wav.extend(sound.rate.to_le_bytes());
                wav.extend((sound.rate * 4).to_le_bytes());
                wav.extend(b"\x04\0\x10\0data");
                wav.extend((bytes.len() as u32).to_le_bytes());
                wav.extend(bytes);
                std::fs::write(std::path::Path::new(&dir).join(format!("{name}.wav")), wav).unwrap();
            }
        }
    }
}
