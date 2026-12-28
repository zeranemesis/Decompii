//! La musique jouée note à note par le pilote MusyX (Mario Party 4, Mario Power Tennis), et les bruitages de Mario Party 5 :
//! des partitions en motifs, et des instruments qui sont de petits programmes. Écrit d'après le comportement décrit par la
//! décompilation AxioDL/musyx.
//! shortcut: ni écho, ni portamento, ni trémolo, ni enveloppe de hauteur, et seulement les commandes d'instrument utiles à
//! ces deux jeux ; à compléter si un autre jeu MusyX s'ajoute.
use crate::{
    music::{Sound, be16, be32, dsp, read, read_coefs},
    synth::{FADE, Head, LONGEST, LOOPED, RATE, STEP, Wave, finish},
};
use std::{collections::HashMap, f64::consts::TAU, fs::File, rc::Rc};

type Files = [(String, u64, u64)];

/// Garde-fous contre un fichier abîmé.
const EVENTS: usize = 400_000;
const BUDGET: u32 = 10_000_000;
const VOICES: usize = 96;
/// Moins de notes, c'est un bruitage.
const NOTES: usize = 24;
/// Temps de la partition par noire.
const BEAT: f64 = 384.0;
/// Les volumes d'enveloppe descendent par demi-décibels, de 193 au silence.
const FULL: f64 = 193.0;

struct Sample {
    at: u64,
    key: u8,
    rate: u32,
    kind: u8,
    len: usize,
    turn: Option<(usize, usize)>,
    coefs: [i16; 16],
}

/// Les instruments d'un groupe : programmes (0), courbes (1), claviers (2) et couches (3).
struct Kit {
    pool: HashMap<(usize, u16), Vec<u8>>,
    /// L'instrument de chaque programme MIDI, puis ceux du canal 10 (percussions).
    pages: [HashMap<u8, u16>; 2],
}

pub struct Set {
    kits: Vec<Kit>,
    /// Communs à tout le disque : les groupes se prêtent leurs échantillons.
    samples: HashMap<u16, Sample>,
    songs: Vec<(usize, Vec<u8>)>,
}

/// Le répertoire des échantillons d'un groupe, dont les données commencent à `samp`.
fn directory(sdir: &[u8], samp: u64, samples: &mut HashMap<u16, Sample>) {
    let mut p = 0;
    while let Some(id) = be16(sdir, p).filter(|id| *id != 0xFFFF) {
        let [offset, _, info, len, from, turn, extra] = std::array::from_fn(|i| be32(sdir, p + 4 + i * 4).unwrap_or(0));
        let turn = (turn > 0).then_some((from as usize, from as usize + turn as usize));
        let coefs = read_coefs(sdir, extra as usize + 8).unwrap_or_default();
        samples.insert(id, Sample { at: samp + offset as u64, key: (info >> 24) as u8, rate: info & 0xFF_FFFF, kind: (len >> 24) as u8, len: (len & 0xFF_FFFF) as usize, turn, coefs });
        p += 0x20;
    }
}

fn records(pool: &[u8]) -> Option<HashMap<(usize, u16), Vec<u8>>> {
    let mut records = HashMap::new();
    for kind in 0..4 {
        let mut p = be32(pool, kind * 4)? as usize;
        while let Some(size) = be32(pool, p).map(|s| s as usize).filter(|s| p > 0 && (8..1 << 20).contains(s)) {
            let Some(body) = pool.get(p + 8..p + size) else { break };
            records.insert((kind, be16(pool, p + 4)?), body.to_vec());
            p += size;
        }
    }
    Some(records)
}

/// Le programme, la touche et la force d'un bruitage, d'après la table des groupes de bruitages.
fn effect(proj: &[u8], id: u16) -> Option<(u16, u8, u8)> {
    let mut p = 0;
    loop {
        if be16(proj, p + 6)? == 1 {
            let table = be32(proj, p + 0x1C)? as usize;
            let rows = proj.get(table + 4..)?.chunks_exact(10).take(be16(proj, table)? as usize);
            if let Some(r) = rows.into_iter().find(|r| r[..2] == id.to_be_bytes()) {
                return Some((be16(r, 2)?, r[8], r[6]));
            }
        }
        p = be32(proj, p).map(|n| n as usize).filter(|n| *n > p)?;
    }
}

/// Des bruitages de Mario Party 5, dans l'ordre demandé. Un seul qui manque, et le disque n'est pas celui attendu.
pub fn effects(f: &mut File, files: &Files, wanted: &[usize]) -> Option<Vec<Sound>> {
    /// Un bruitage qui tourne en rond ne finit pas seul.
    const MOST: f64 = 4.0;
    let at = files.iter().find(|(n, ..)| n.to_lowercase().ends_with(".msm"))?.1;
    let head = read(f, at, 0x60).filter(|h| h.starts_with(b"GSND"))?;
    let word = |i: usize| be32(&head, i * 4).unwrap_or(0) as u64;
    let (groups, table) = (read(f, at + word(8), word(9))?, read(f, at + word(12), word(13))?);
    let one = |n: &usize| {
        let row = table.get(n * 16..n * 16 + 16)?;
        let g = groups.chunks_exact(0x20).find(|g| g[..2] == row[..2] && g[8..12] != [0; 4])?;
        let b = read(f, at + word(14) + be32(g, 4)? as u64, be32(g, 8)? as u64)?;
        let part = |i: usize| b.get(be32(&b, i * 4)? as usize..);
        let mut samples = HashMap::new();
        directory(part(2)?, at + word(16) + be32(g, 12)? as u64, &mut samples);
        let (program, key, force) = effect(part(1)?, be16(row, 2)?)?;
        let kit = Kit { pool: records(part(0)?)?, pages: Default::default() };
        let mut player = Player::new(&kit, &samples, f);
        player.channels[0].program = Some(program);
        player.event(0, Event::Note(0, key, force));
        let mut out = vec![];
        while player.now < MOST * 1000.0 && player.budget > 0 && !player.voices.is_empty() {
            let from = out.len();
            out.resize(from + STEP * 2, 0.0);
            player.render(&mut out[from..]);
        }
        finish(out, (player.now >= MOST * 1000.0).then_some(MOST - 0.5))
    };
    wanted.iter().map(one).collect()
}

impl Kit {
    /// `group` : le groupe voulu ; sans précision, le premier qui a des instruments de musique.
    fn new(pool: &[u8], proj: &[u8], group: Option<u16>) -> Option<Kit> {
        let records = records(pool)?;
        let page = |start: u32| {
            let rows = proj.get(start as usize..).unwrap_or_default().chunks_exact(6).take_while(|r| r[4] != 0xFF).take(128);
            rows.map(|r| (r[4], u16::from_be_bytes([r[0], r[1]]))).collect::<HashMap<_, _>>()
        };
        let mut p = 0;
        loop {
            let pages = [page(be32(proj, p + 0x1C)?), page(be32(proj, p + 0x20)?)];
            let music = be16(proj, p + 6)? == 0 && !pages[0].is_empty();
            if music && group.is_none_or(|g| be16(proj, p + 4) == Some(g)) {
                return Some(Kit { pool: records, pages });
            }
            p = be32(proj, p).map(|n| n as usize).filter(|n| *n > p)?;
        }
    }

    /// Les programmes à lancer pour une note : un clavier ou des couches peuvent en désigner plusieurs.
    fn starts(&self, id: u16, key: i32, volume: f64, pan: i32, depth: u8, out: &mut Vec<(u16, u8, f64, i32)>) {
        let key = key.clamp(0, 127);
        let near = |p: u8| if p & 128 == 0 { p as i32 - 64 } else { 0 };
        if depth > 3 || out.len() >= 16 {
            return;
        }
        match id >> 14 {
            0 => out.push((id, key as u8, volume, pan)),
            1 => {
                if let Some(&[a, b, shift, side]) = self.pool.get(&(2, id)).and_then(|m| m.get(key as usize * 8..key as usize * 8 + 4))
                    && [a, b] != [255; 2]
                {
                    self.starts(u16::from_be_bytes([a, b]), key + shift as i8 as i32, volume, pan + near(side), depth + 1, out);
                }
            }
            2 => {
                let layers = self.pool.get(&(3, id)).map(Vec::as_slice).unwrap_or_default();
                for l in layers.get(4..).unwrap_or_default().chunks_exact(12).take(be32(layers, 0).unwrap_or(0) as usize) {
                    if [l[0], l[1]] != [255; 2] && (l[2] as i32..=l[3] as i32).contains(&key) {
                        self.starts(u16::from_be_bytes([l[0], l[1]]), key + l[4] as i8 as i32, volume * l[5] as f64 / 127.0, pan + near(l[8]), depth + 1, out);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Event {
    /// Numéro de la note, pour savoir laquelle relâcher.
    Off(u32),
    Tempo(u32),
    Program(u8),
    Control(u8, u8),
    Bend(u16),
    Wheel(u16),
    Note(u32, u8, u8),
}

/// Une partition dépliée : ses événements (temps, canal, quoi), ses notes, et sa fin en temps et en secondes.
struct Score {
    events: Vec<(u32, u8, Event)>,
    notes: usize,
    end: u32,
    secs: f64,
    looped: bool,
}

/// Un flot de petites variations : (temps écoulé, écart). Rend la position suivante ; `None` : c'est la fin.
fn drift(b: &[u8], p: usize) -> Option<(usize, u32, i32)> {
    let long = |p: usize| b.get(p).map(|v| v & 128 != 0);
    let (next, wait) = if long(p)? { (p + 2, be16(b, p)? as u32 & 0x7FFF) } else { (p + 1, b[p] as u32) };
    if be16(b, p)? == 0x8000 {
        return None;
    }
    let size = 1 + long(next)? as usize;
    let gap = if size == 2 { (be16(b, next)? << 1) as i16 as i32 >> 1 } else { (b[next] << 1) as i8 as i32 >> 1 };
    Some((next + size, wait, gap))
}

impl Score {
    fn new(b: &[u8]) -> Option<Score> {
        let [tracks, patterns, channels, tempos, info, turn] = [0, 4, 8, 12, 16, 20].map(|p| be32(b, p).unwrap_or(0));
        let exact = |bpm: u32| if info & 0x4000_0000 != 0 { bpm } else { bpm << 10 };
        // Les partitions à sections indépendantes n'existent pas chez ces jeux.
        let bpm = exact(info & 0xFFF_FFFF);
        if info >> 31 == 1 || bpm == 0 || tracks < 0x18 {
            return None;
        }
        let mut score = Score { events: vec![(0, 0, Event::Tempo(bpm))], notes: 0, end: 0, secs: 0.0, looped: false };
        let mut turns = None;
        let mut rest = vec![];
        for track in 0..64 {
            let start = be32(b, tracks as usize + track * 4)? as usize;
            if start == 0 {
                continue;
            }
            let channel = *b.get(channels as usize + track)? & 15;
            for i in 0..4096 {
                let row = b.get(start + i * 12..start + i * 12 + 12)?;
                let (time, pattern) = (be32(row, 0)?, be16(row, 8)?);
                if pattern >= 0xFFFE {
                    score.end = score.end.max(time);
                    if pattern == 0xFFFE && time > turn {
                        // Toutes les lignes reprennent ensemble, au même endroit.
                        turns = turns.max(Some(time));
                    }
                    break;
                }
                for (value, event) in [(row[4], Event::Program(row[4])), (row[5], Event::Control(7, row[5]))] {
                    if value != 255 {
                        score.events.push((time, channel, event));
                    }
                }
                score.pattern(b, be32(b, patterns as usize + pattern as usize * 4)? as usize, time, channel, row[10] as i8, row[11] as i8);
                if score.events.len() > EVENTS {
                    return None;
                }
            }
        }
        for i in (0..4096).take_while(|_| tempos > 0) {
            let (time, bpm) = (be32(b, tempos as usize + i * 8)?, be32(b, tempos as usize + i * 8 + 4)?);
            if time == u32::MAX {
                break;
            }
            score.events.push((time, 0, Event::Tempo(exact(bpm).max(1 << 10))));
        }
        // Relâcher avant de rejouer : sinon une note répétée s'éteindrait aussitôt.
        let order = |e: &(u32, u8, Event)| (e.0, match e.2 { Event::Off(_) => 0, Event::Note(..) => 2, _ => 1 });
        score.events.sort_by_key(order);
        if let Some(stop) = turns {
            score.end = stop;
            score.events.retain(|e| e.0 < stop || matches!(e.2, Event::Off(_)));
            // La reprise retrouve le tempo qu'elle avait, même s'il a changé depuis.
            rest.extend(score.events.iter().rfind(|e| e.0 <= turn && matches!(e.2, Event::Tempo(_))).map(|e| (turn, e.1, e.2)));
            rest.extend(score.events.iter().filter(|e| e.0 >= turn).copied());
            score.looped = true;
        }
        score.secs = score.length();
        // La boucle est rejouée jusqu'à une durée agréable, puis encore le temps du fondu.
        let (mut shift, mut round) = (0, 1);
        while let Some(stop) = turns.filter(|_| round < 100 && score.secs < LONGEST && score.events.len() < EVENTS) {
            let wanted = score.secs < LOOPED;
            shift = stop.saturating_sub(turn).saturating_add(shift);
            let id = |n: u32| n + round * 0x10_0000;
            score.events.extend(rest.iter().map(|(t, c, e)| {
                let event = match *e {
                    Event::Off(n) => Event::Off(id(n)),
                    Event::Note(n, k, v) => Event::Note(id(n), k, v),
                    other => other,
                };
                (t.saturating_add(shift), *c, event)
            }));
            if !wanted {
                break;
            }
            round += 1;
            score.end = stop.saturating_add(shift);
            score.secs = score.length();
        }
        score.events.sort_by_key(order);
        Some(score)
    }

    /// Durée en secondes jusqu'à la fin de la partition, en suivant le tempo.
    fn length(&self) -> f64 {
        let (mut secs, mut from, mut pace) = (0.0, 0, 1.0);
        for (time, bpm) in self.events.iter().filter_map(|e| if let Event::Tempo(bpm) = e.2 { Some((e.0, bpm)) } else { None }).filter(|t| t.0 < self.end) {
            secs += (time.max(from) - from) as f64 / pace;
            (from, pace) = (time.max(from), bpm as f64 / 1024.0 * BEAT / 60.0);
        }
        secs + (self.end - from) as f64 / pace
    }

    /// Les notes et réglages d'un motif, posé à un moment de la partition.
    fn pattern(&mut self, b: &[u8], p: usize, time: u32, channel: u8, shift: i8, force: i8) {
        for (stream, middle) in [(4, 0x2000), (8, 0)] {
            let (mut value, mut now) = (middle, time);
            let mut p = be32(b, p + stream).map(|p| p as usize).filter(|p| *p > 0);
            while let Some((next, wait, gap)) = p.and_then(|p| drift(b, p)).filter(|_| self.events.len() < EVENTS) {
                (value, now, p) = ((value + gap) & 0x3FFF, now.saturating_add(wait), Some(next));
                self.events.push((now, channel, if stream == 4 { Event::Bend(value as u16) } else { Event::Wheel(value as u16) }));
            }
        }
        let (mut p, mut now) = (p + 12, time);
        while let Some(&[a, c, key, value]) = b.get(p..p + 4).filter(|_| self.events.len() < EVENTS) {
            now = now.saturating_add(u16::from_be_bytes([a, c]) as u32);
            p += 4;
            match (key, value) {
                (255, 255) => break,
                (0, 0) => {}
                (128.., 0) => self.events.push((now, channel, Event::Program(key & 127))),
                (128.., 128..) => self.events.push((now, channel, Event::Control(value & 127, key & 127))),
                (128.., _) => {}
                _ => {
                    let Some(len) = be16(b, p) else { break };
                    p += 2;
                    self.notes += 1;
                    let (id, key) = (self.notes as u32, (key as i32 + shift as i32).clamp(0, 127) as u8);
                    self.events.push((now, channel, Event::Note(id, key, (value as i32 + force as i32).clamp(0, 127) as u8)));
                    self.events.push((now.saturating_add(len as u32), channel, Event::Off(id)));
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Attack,
    Decay,
    Sustain,
    Release,
    Over,
}

/// Attaque, chute, tenue, relâche. Les durées sont en millisecondes.
struct Envelope {
    /// Chute et relâche en décibels réguliers (norme DLS) plutôt qu'en ligne droite.
    steep: bool,
    attack: f64,
    decay: f64,
    hold: f64,
    release: f64,
    phase: Phase,
    /// Volume pendant l'attaque ou en ligne droite, demi-décibels sinon.
    level: f64,
}

impl Envelope {
    fn new(steep: bool, attack: f64, decay: f64, hold: f64, release: f64) -> Envelope {
        Envelope { steep, attack, decay, hold, release, phase: Phase::Attack, level: 0.0 }
    }

    fn read(b: &[u8], steep: bool, key: u8, force: f64) -> Option<Envelope> {
        let half = |p: usize| Some(u16::from_le_bytes([*b.get(p)?, *b.get(p + 1)?]) as f64);
        if !steep {
            return Some(Envelope::new(false, half(0)?, half(2)?, (half(4)? / 4096.0).min(1.0), half(6)?));
        }
        let word = |p: usize| Some(i32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?));
        // Une durée en « timecents », allongée selon la force ou la touche.
        let time = |p: usize, more: usize, by: f64| {
            let more = word(more).filter(|m| *m != i32::MIN).unwrap_or(0) as f64 * by;
            Some((1000.0 * ((word(p)? as f64 + more) / (1200.0 * 65536.0)).exp2()).min(65535.0))
        };
        let hold = ((half(8)? / 32.0).floor() / 127.0).min(1.0).powi(2);
        Some(Envelope::new(true, time(0, 12, force)?, time(4, 16, key as f64 / 128.0)?, (FULL + 40.0 * hold.log10()).max(0.0).round(), half(10)?))
    }

    fn top(&self) -> f64 {
        if self.steep { FULL } else { 1.0 }
    }

    fn loose(&mut self) {
        if !matches!(self.phase, Phase::Release | Phase::Over) {
            if self.steep && self.phase == Phase::Attack {
                self.level = (FULL + 40.0 * self.level.log10()).max(0.0);
            }
            // En ligne droite, la relâche part du volume atteint.
            let from = if self.steep { FULL } else { self.level };
            self.release = from / self.release.max(1.0);
            self.phase = Phase::Release;
        }
    }

    /// Avance de `ms` et rend le volume.
    fn advance(&mut self, ms: f64) -> f64 {
        let top = self.top();
        match self.phase {
            Phase::Attack => {
                self.level += ms / self.attack.max(0.001);
                if self.level < 1.0 {
                    return self.level;
                }
                (self.phase, self.level) = (Phase::Decay, top);
            }
            Phase::Decay => {
                let fall = if self.steep { FULL } else { 1.0 - self.hold };
                self.level = (self.level - ms * fall / self.decay.max(0.001)).max(self.hold);
                if self.level <= self.hold {
                    self.phase = if self.hold > 0.0 { Phase::Sustain } else { Phase::Over };
                }
            }
            Phase::Release => {
                self.level -= ms * self.release;
                if self.level <= 0.0 {
                    (self.level, self.phase) = (0.0, Phase::Over);
                }
            }
            Phase::Sustain | Phase::Over => {}
        }
        match self.phase {
            Phase::Over => 0.0,
            _ if self.steep => 10f64.powf((self.level - FULL) / 40.0),
            _ => self.level,
        }
    }
}

#[derive(Clone)]
struct Channel {
    program: Option<u16>,
    controls: [u8; 128],
    bend: u16,
    wheel: u16,
}

struct Voice {
    note: u32,
    channel: usize,
    /// Le programme en cours et la prochaine commande ; `None` : il est terminé.
    code: Option<(u16, usize)>,
    /// Où aller quand la touche est relâchée, et quand l'échantillon est fini.
    traps: [Option<(u16, usize)>; 2],
    /// Réveil prévu, en ms ; et s'il peut être avancé par la touche ou par l'échantillon.
    wake: f64,
    early: [bool; 2],
    born: f64,
    released: bool,
    group: u8,
    key: f64,
    origin: u8,
    force: f64,
    volume: f64,
    pan: i32,
    range: [f64; 2],
    sound: Option<(Rc<Wave>, u8, u32)>,
    head: Head,
    envelope: Envelope,
    /// Vibrato : demi-tons, part ajoutée par la molette, période en ms, entièrement dosé par la molette.
    vibrato: (f64, f64, f64, bool),
}

struct Player<'a> {
    kit: &'a Kit,
    samples: &'a HashMap<u16, Sample>,
    file: &'a mut File,
    waves: HashMap<u16, Option<Rc<Wave>>>,
    channels: Vec<Channel>,
    voices: Vec<Voice>,
    now: f64,
    budget: u32,
}

impl<'a> Player<'a> {
    fn new(kit: &'a Kit, samples: &'a HashMap<u16, Sample>, file: &'a mut File) -> Player<'a> {
        let mut controls = [0; 128];
        [(7, 127), (10, 64), (11, 127)].iter().for_each(|(n, v)| controls[*n] = *v);
        let channels = vec![Channel { program: None, controls, bend: 0x2000, wheel: 0 }; 16];
        Player { kit, samples, file, waves: HashMap::new(), channels, voices: vec![], now: 0.0, budget: BUDGET }
    }

    fn event(&mut self, channel: u8, event: Event) {
        let index = channel as usize & 15;
        let c = &mut self.channels[index];
        match event {
            Event::Tempo(_) => {}
            Event::Program(p) => c.program = self.kit.pages[(index == 9) as usize].get(&p).copied().or(c.program),
            Event::Control(n, value) => c.controls[n as usize & 127] = value,
            Event::Bend(v) => c.bend = v,
            Event::Wheel(v) => c.wheel = v,
            Event::Off(id) => {
                for v in self.voices.iter_mut().filter(|v| v.note == id) {
                    v.disturb(0);
                }
            }
            Event::Note(note, key, force) => {
                let mut starts = vec![];
                if let Some(program) = c.program {
                    self.kit.starts(program, key as i32, force as f64 / 127.0, 64, 0, &mut starts);
                }
                for (id, key, volume, pan) in starts.into_iter().take(VOICES.saturating_sub(self.voices.len())) {
                    self.voices.push(Voice {
                        note,
                        channel: index,
                        code: Some((id, 0)),
                        traps: [None; 2],
                        wake: self.now,
                        early: [false; 2],
                        born: self.now,
                        released: false,
                        group: 0,
                        key: key as f64,
                        origin: key,
                        force: volume,
                        volume,
                        pan,
                        range: [2.0; 2],
                        sound: None,
                        head: Head::default(),
                        envelope: Envelope::new(false, 0.0, 0.0, 1.0, 0.0),
                        vibrato: (0.0, 0.0, 0.0, false),
                    });
                }
            }
        }
    }

    /// Fait avancer le programme d'un instrument jusqu'à sa prochaine attente.
    fn run(&mut self, i: usize) {
        while let Some((id, at)) = self.voices[i].code.filter(|_| self.voices[i].wake <= self.now && self.budget > 0) {
            self.budget -= 1;
            let line = self.kit.pool.get(&(0, id)).and_then(|m| m.get(at * 8..at * 8 + 8));
            let Some(&[a, b, c, op, d, e, g, h]) = line else {
                self.voices[i].code = None;
                break;
            };
            let target = (u16::from_be_bytes([a, b]), u16::from_be_bytes([g, h]) as usize);
            let (span, cents) = (u16::from_be_bytes([d, e]), |tone: u8, cent: u8| tone as i8 as f64 + cent as i8 as f64 / 100.0);
            let now = self.now;
            let v = &mut self.voices[i];
            v.code = Some((id, at + 1));
            match op & 127 {
                0 | 1 => v.code = None,
                // Attendre un moment, la touche ou l'échantillon.
                4 | 7 if span > 0 => {
                    let from = if h & 1 != 0 { v.born } else { now };
                    v.wake = if span == 0xFFFF { f64::INFINITY } else { from + span as f64 };
                    v.early = [c & 1 != 0, a & 1 != 0];
                    if v.early[1] && v.sound.is_none() || v.early[0] && v.released {
                        v.wake = now;
                    }
                }
                6 => v.code = Some(target),
                0x0C => {
                    let curve = self.kit.pool.get(&(1, u16::from_be_bytes([b, c])));
                    if let Some(envelope) = curve.and_then(|m| Envelope::read(m, a != 0, v.origin, v.force)) {
                        v.envelope = envelope;
                    }
                }
                0x0E => v.pan = c as i32,
                0x10 => {
                    let sample = u16::from_be_bytes([b, c]);
                    if let Some(s) = self.samples.get(&sample) {
                        let wave = self.waves.entry(sample).or_insert_with(|| load(self.file, s));
                        v.sound = wave.clone().map(|w| (w, s.key, s.rate));
                        v.head = Head::default();
                        v.head.at = if a == 0 { be32(&[d, e, g, h], 0).unwrap_or(0) as f64 } else { 0.0 };
                    }
                }
                0x11 => v.sound = None,
                0x12 => v.envelope.loose(),
                0x18 => v.key = (if a == 0 { v.key } else { v.origin as f64 } + cents(c, b)).clamp(0.0, 127.0),
                0x19 => v.key = (c & 127) as f64 + b as i8 as f64 / 100.0,
                0x1C => v.vibrato = (cents(c, b), v.vibrato.1, span as f64, a & 3 != 0),
                0x21 => v.volume = (if a == 0 { v.volume } else { v.force } * u16::from_be_bytes([b, c]) as f64 / 4096.0).min(1.0),
                0x22 => v.vibrato.1 = cents(c, b),
                0x28 if c < 2 => v.traps[c as usize] = Some(target),
                0x29 if c < 2 => v.traps[c as usize] = None,
                0x33 => v.range = [b as f64, c as f64],
                0x59 => {
                    v.group = 0;
                    for other in self.voices.iter_mut().filter(|o| c != 0 && o.group == c) {
                        // Une cymbale ouverte se tait quand on la ferme.
                        if b != 0 { other.sound = None } else { other.disturb(0) }
                    }
                    self.voices[i].group = c;
                }
                _ => {}
            }
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        let ms = STEP as f64 * 1000.0 / RATE as f64;
        for i in 0..self.voices.len() {
            self.run(i);
            let v = &mut self.voices[i];
            let c = &self.channels[v.channel];
            let Some((wave, root, rate)) = &v.sound else { continue };
            let level = v.envelope.advance(ms);
            let wheel = (c.wheel >> 7) as f64 / 128.0;
            let (range, more, period, dosed) = v.vibrato;
            let depth = (range + more * wheel) * if dosed { wheel } else { 1.0 };
            let swing = if period > 0.0 { depth * (TAU * ((self.now - v.born) / period).fract()).sin() } else { 0.0 };
            let bend = (c.bend as f64 - 8192.0) / 8192.0;
            let key = v.key + bend * v.range[(bend > 0.0) as usize] + swing - *root as f64;
            let volume = (v.volume * c.controls[7] as f64 / 127.0 * c.controls[11] as f64 / 127.0).clamp(0.0, 1.0).powi(2) * level;
            let angle = (v.pan + c.controls[10] as i32 - 64).clamp(0, 127) as f64 / 127.0 * TAU / 4.0;
            let going = v.head.mix(wave, *rate as f64 / RATE as f64 * (key / 12.0).exp2(), [(angle.cos() * volume) as f32, (angle.sin() * volume) as f32], out);
            if !going || v.envelope.phase == Phase::Over {
                v.sound = None;
                v.disturb(1);
            }
        }
        // Un programme fini laisse sonner son échantillon, mais plus rien n'arrêterait celui qui tourne en rond.
        self.voices.iter_mut().filter(|v| v.code.is_none() && v.sound.as_ref().is_some_and(|s| s.0.turn.is_some())).for_each(|v| v.envelope.loose());
        self.voices.retain(|v| v.sound.is_some() || v.code.is_some() && v.envelope.phase != Phase::Over && !(v.released && v.wake.is_infinite()));
        self.now += ms;
    }
}

impl Voice {
    /// La touche est relâchée (0) ou l'échantillon est fini (1) : le programme l'attendait peut-être.
    fn disturb(&mut self, what: usize) {
        self.released |= what == 0;
        let trap = self.traps[what].take();
        if self.code.is_some() && (trap.is_some() || self.early[what]) {
            self.code = trap.or(self.code);
            (self.wake, self.early) = (0.0, [false; 2]);
        }
    }
}

fn load(f: &mut File, s: &Sample) -> Option<Rc<Wave>> {
    let bytes = [s.len.div_ceil(14) * 8, s.len.div_ceil(14) * 8, s.len * 2, s.len];
    let data = read(f, s.at, *bytes.get(s.kind as usize)? as u64)?;
    let pcm = match s.kind {
        0 | 1 => dsp(&data, &s.coefs, s.len),
        2 => data.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]])).collect(),
        _ => data.iter().map(|b| i16::from_be_bytes([*b, 0])).collect(),
    };
    Wave::new(&pcm, s.turn).map(Rc::new)
}

impl Set {
    pub fn open(f: &mut File, files: &Files) -> Option<Set> {
        if let Some((_, at, _)) = files.iter().find(|(n, ..)| n.to_lowercase().ends_with(".msm")) {
            return Set::party(f, *at);
        }
        if read(f, 0, 3)? == b"GOM" {
            return Set::tennis(f, files);
        }
        None
    }

    /// Mario Party range tout dans un seul fichier.
    fn party(f: &mut File, at: u64) -> Option<Set> {
        let head = read(f, at, 0x60).filter(|h| h.starts_with(b"GSND"))?;
        let word = |i: usize| be32(&head, i * 4).unwrap_or(0) as u64;
        let (groups, list) = (read(f, at + word(8), word(9))?, read(f, at + word(10), word(11))?);
        let mut set = Set { kits: vec![], samples: HashMap::new(), songs: vec![] };
        let mut bodies = vec![];
        for g in groups.chunks_exact(0x20).take(256) {
            let b = read(f, at + word(14) + be32(g, 4)? as u64, be32(g, 8)? as u64)?;
            if let Some(sdir) = be32(&b, 8).and_then(|p| b.get(p as usize..)) {
                directory(sdir, at + word(16) + be32(g, 12)? as u64, &mut set.samples);
            }
            bodies.push((be16(g, 0)?, b));
        }
        let mut known: HashMap<u16, Option<usize>> = HashMap::new();
        for song in list.chunks_exact(16).filter(|s| s[..2] != [255; 2]) {
            let id = be16(song, 0)?;
            let kit = *known.entry(id).or_insert_with(|| {
                let b = &bodies.iter().find(|(g, b)| *g == id && !b.is_empty())?.1;
                let part = |i: usize| b.get(be32(b, i * 4)? as usize..);
                set.kits.push(Kit::new(part(0)?, part(1)?, Some(id))?);
                Some(set.kits.len() - 1)
            });
            let (start, size) = (be32(song, 4)? as usize, be32(song, 8)? as usize);
            let data = match usize::try_from(song[12] as i8) {
                Err(_) => read(f, at + word(18) + start as u64, size as u64),
                Ok(g) => bodies.get(g).and_then(|(_, b)| {
                    let start = be32(b, 12)? as usize + start;
                    Some(b.get(start..start.checked_add(size)?)?.to_vec())
                }),
            };
            set.songs.extend(kit.zip(data));
        }
        Some(set)
    }

    /// Mario Power Tennis efface les noms de ses fichiers : on les reconnaît à leur début, et à leur ordre.
    fn tennis(f: &mut File, files: &Files) -> Option<Set> {
        let mut heads = vec![];
        for (i, (_, at, len)) in files.iter().enumerate().filter(|(_, (n, _, len))| n.len() <= 2 && (64..1 << 20).contains(len)) {
            let head = read(f, *at, 16)?;
            let [a, b, c] = [be32(&head, 0)?, be32(&head, 4)?, be32(&head, 8)?];
            if a == 0x10 || a == 0x18 && b >= 0x118 && b < c && (c as u64) < *len {
                heads.push((i, a == 0x18));
            }
        }
        let (mut kits, mut samples) = (vec![], HashMap::new());
        for (i, _) in heads.iter().filter(|(i, song)| !song && i + 3 < files.len()) {
            let mut part = |i: usize| read(f, files[i].1, files[i].2);
            if let Some(kit) = Kit::new(&part(*i)?, &part(i + 1)?, None) {
                directory(&part(i + 2)?, files[i + 3].1, &mut samples);
                kits.push(kit);
                break;
            }
        }
        let songs = heads.iter().filter(|(_, song)| *song).filter_map(|(i, _)| Some((0, read(f, files[*i].1, files[*i].2)?)));
        Some(Set { kits, samples, songs: songs.collect() })
    }

    /// Rang et durée des musiques. Leurs noms ne sont pas sur le disque.
    pub fn list(&self) -> Vec<(usize, u32)> {
        let song = |(i, (_, data)): (usize, &(usize, Vec<u8>))| {
            // La même partition sert parfois à deux plateaux.
            let score = Score::new(data).filter(|s| s.notes >= NOTES && !self.songs[..i].iter().any(|s| s.1 == *data))?;
            Some((i, (score.secs + if score.looped { FADE } else { 0.0 }).min(LONGEST) as u32))
        };
        self.songs.iter().enumerate().filter_map(song).collect()
    }

    pub fn decode(&self, file: &mut File, song: usize) -> Option<Sound> {
        let (kit, data) = self.songs.get(song)?;
        let score = Score::new(data)?;
        let mut player = Player::new(self.kits.get(*kit)?, &self.samples, file);
        let (mut out, mut events, mut ticks, mut pace) = (vec![], score.events.iter().peekable(), 0.0, 1.0);
        let end = (score.secs + FADE).min(LONGEST);
        while player.now < end * 1000.0 && player.budget > 0 {
            while let Some((_, channel, event)) = events.next_if(|e| e.0 as f64 <= ticks) {
                if let Event::Tempo(bpm) = event {
                    pace = *bpm as f64 / 1024.0 * BEAT / 60.0;
                }
                player.event(*channel, *event);
            }
            if events.peek().is_none() && player.voices.is_empty() {
                break;
            }
            let from = out.len();
            out.resize(from + STEP * 2, 0.0);
            player.render(&mut out[from..]);
            ticks += pace * STEP as f64 / RATE as f64;
        }
        finish(out, (player.now >= end * 1000.0).then_some(end - FADE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un instrument dont la sinusoïde de 64 échantillons vaut la touche 69 (500 Hz), et une partition d'une seconde qui
    /// tourne en rond sur la touche 81, une octave au-dessus.
    fn tiny() -> (File, Set) {
        let path = std::env::temp_dir().join(format!("decompii-musyx-{}-{:?}", std::process::id(), std::thread::current().id()));
        let pcm: Vec<u8> = (0..64).flat_map(|i| (((i as f64 / 64.0 * TAU).sin() * 20000.0) as i16).to_be_bytes()).collect();
        std::fs::write(&path, pcm).unwrap();
        // Lancer l'échantillon 7, attendre que la touche remonte, relâcher, finir.
        let code = [[0, 0, 7, 0x10, 0, 0, 0, 0], [0, 0, 1, 7, 255, 255, 0, 0], [0, 0, 0, 0x12, 0, 0, 0, 0], [0; 8]].concat();
        let mut song = vec![0; 0x1C8];
        let mut put = |at: usize, bytes: &[u8]| song[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &[0, 0, 0, 0x58, 0, 0, 1, 0x58, 0, 0, 1, 0x5C, 0, 0, 0, 0, 0, 0, 0, 120]);
        put(0x5A, &[1, 0x9C]); // la ligne 0
        put(0x15A, &[1, 0xB4]); // le motif 0
        put(0x19C, &[0, 0, 0, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 255, 255, 0, 0, 255, 254, 0, 0]);
        put(0x1C0, &[0, 0, 81, 127, 2, 188, 255, 255]);
        let sample = Sample { at: 0, key: 69, rate: 32000, kind: 2, len: 64, turn: Some((0, 64)), coefs: [0; 16] };
        let kit = Kit { pool: HashMap::from([((0, 5), code)]), pages: [HashMap::from([(0, 5)]), HashMap::new()] };
        let f = File::open(&path).unwrap();
        let _ = std::fs::remove_file(path);
        (f, Set { kits: vec![kit], samples: HashMap::from([(7, sample)]), songs: vec![(0, song)] })
    }

    #[test]
    fn notes_sound_at_their_pitch() {
        let (mut f, set) = tiny();
        let score = Score::new(&set.songs[0].1).unwrap();
        assert!(score.looped && (score.secs - LOOPED).abs() < 0.01, "{}", score.secs);
        let s = set.decode(&mut f, 0).unwrap();
        for second in [0, 30] {
            let left: Vec<f32> = s.samples.iter().step_by(2).skip(second * 32000 + 3200).take(16000).copied().collect();
            let rises = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((499..=501).contains(&rises), "{rises}");
        }
        // Entre deux notes, la touche est relâchée : plus un son.
        assert!(s.samples[2 * 30_500..2 * 31_900].iter().all(|s| s.abs() < 1e-4));
    }

    /// `DECOMPII_DISQUE="copie de Mario Party 5" DECOMPII_SONS=774,775 cargo test --release real_effects -- --ignored` : chaque
    /// bruitage sort en .wav à côté des essais.
    #[test]
    #[ignore = "lit une copie de Mario Party 5"]
    fn real_effects_come_out_of_the_disc() {
        let mut f = File::open(std::env::var_os("DECOMPII_DISQUE").unwrap()).unwrap();
        let files = crate::music::gamecube_files(&mut f).unwrap();
        for id in std::env::var("DECOMPII_SONS").unwrap().split(',').map(|n| n.parse::<usize>().unwrap()) {
            let Some(s) = effects(&mut f, &files, &[id]) else { println!("{id} : rien"); continue };
            let samples: Vec<u8> = s[0].samples.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect();
            std::fs::write(std::env::temp_dir().join(format!("decompii-son-{id}.raw")), &samples).unwrap();
            println!("{id} : {:.2} s", samples.len() as f64 / 4.0 / RATE as f64);
        }
    }

    #[test]
    fn damaged_songs_are_refused() {
        let mut luck = 7u32;
        let mut chance = |n: usize| {
            luck = luck.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (luck >> 8) as usize % n
        };
        for round in 0..60 {
            let (mut f, mut set) = tiny();
            for _ in 0..=round % 8 {
                let code = set.kits[0].pool.get_mut(&(0, 5)).unwrap();
                let at = chance(code.len());
                code[at] = chance(256) as u8;
                let at = [chance(0x20), 0x19C + chance(0x2C)][round % 2];
                set.songs[0].1[at] = chance(256) as u8;
            }
            set.list();
            if round % 20 == 0 {
                set.decode(&mut f, 0); // ne doit ni paniquer ni boucler
            }
            let noise: Vec<u8> = (0..300).map(|_| chance(256) as u8).collect();
            Kit::new(&noise, &noise, None);
            directory(&noise, 0, &mut HashMap::new());
        }
    }
}
