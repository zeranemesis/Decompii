//! La musique jouée note à note par les jeux Nintendo (pilote JAudio) : partitions BMS, instruments IBNK, échantillons
//! WSYS. Deux générations : Luigi's Mansion, Sunshine et Wind Waker parlent la première, Double Dash et Twilight
//! Princess la seconde. Écrit d'après le comportement décrit par les décompilations zeldaret et doldecomp.
//! shortcut: ni écho ni filtres ; à ajouter si le son paraît trop sec à côté du jeu.
use crate::{
    music::{Sound, afc, be16, be32, read},
    synth::{FADE, Head, LONGEST, LOOPED, RATE, STEP, Wave, finish},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    rc::Rc,
};

type Files = [(String, u64, u64)];

/// Garde-fou contre une partition abîmée, qui tournerait sans jamais attendre ou à un tempo absurde.
const BUDGET: u32 = 10_000_000;
const PARTS: usize = 128;
const VOICES: usize = 96;
/// Moins de notes, c'est un bruitage.
const NOTES: u32 = 24;

struct Place {
    at: u64,
    len: u64,
    kind: u8,
    key: u8,
    rate: f32,
    turn: Option<(usize, usize)>,
    count: usize,
}

struct Table {
    id: u32,
    waves: HashMap<u16, Place>,
}

struct Bank {
    id: u32,
    data: Vec<u8>,
    table: usize,
}

/// Tout ce qu'il faut pour jouer les partitions d'un disque.
pub struct Set {
    second: bool,
    /// La ligne de percussions qui, dans Sunshine, ne joue que sur le dos de Yoshi.
    muted: Option<usize>,
    banks: Vec<Bank>,
    tables: Vec<Table>,
    songs: Vec<(String, Vec<u8>)>,
}

fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_bits(be32(b, at)?)).filter(|f| f.is_finite())
}

/// Une adresse dans le fichier ; zéro veut dire « rien ».
fn link(b: &[u8], at: usize) -> Option<usize> {
    be32(b, at).map(|v| v as usize).filter(|v| *v > 0)
}

fn text(b: &[u8]) -> String {
    b.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
}

/// Yaz0 : la compression habituelle de Nintendo.
fn yaz0(b: &[u8]) -> Option<Vec<u8>> {
    let size = be32(b, 4).filter(|s| *s <= 64 << 20)? as usize;
    let (mut out, mut input) = (vec![], b.get(16..)?.iter().copied());
    while out.len() < size {
        let flags = input.next()?;
        for bit in (0..8).rev() {
            if out.len() >= size {
                break;
            }
            if flags >> bit & 1 == 1 {
                out.push(input.next()?);
                continue;
            }
            let high = input.next()? as usize;
            let back = ((high & 15) << 8 | input.next()? as usize) + 1;
            let len = if high >> 4 == 0 { input.next()? as usize + 18 } else { (high >> 4) + 2 };
            let from = out.len().checked_sub(back)?;
            (from..from + len).for_each(|i| out.push(out[i]));
        }
    }
    out.truncate(size);
    Some(out)
}

/// Les fichiers d'une archive RARC, compressée ou non.
fn rarc(b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    if b.starts_with(b"Yaz0") {
        return yaz0(b).filter(|b| !b.starts_with(b"Yaz0")).and_then(|b| rarc(&b));
    }
    let body = b.starts_with(b"RARC").then(|| be32(b, 12))?? as usize + 0x20;
    let [count, entries, names] = [be32(b, 0x28)?, be32(b, 0x2C)?, be32(b, 0x34)?].map(|v| v as usize);
    let file = |e: &[u8]| {
        let name = text(b.get(0x20 + names + be16(e, 6)? as usize..)?);
        let start = body + be32(e, 8)? as usize;
        let folder = be16(e, 4)? & 0x200 != 0;
        Some((name, b.get(start..start + be32(e, 12)? as usize).filter(|_| !folder)?.to_vec()))
    };
    Some(b.get(0x20 + entries..)?.chunks_exact(20).take(count).filter_map(file).collect())
}

/// Où se trouve chaque échantillon d'une table WSYS.
fn table(b: &[u8], files: &Files) -> Option<Table> {
    let (archives, scenes) = (link(b, 0x10)?, link(b, 0x14)?);
    let mut waves = HashMap::new();
    for i in 0..be32(b, scenes + 8)?.min(1024) as usize {
        let (Some(archive), Some(scene)) = (link(b, archives + 8 + i * 4), link(b, scenes + 12 + i * 4)) else { continue };
        let (Some(ids), Some(name)) = (link(b, scene + 12), b.get(archive..archive + 0x70).map(text)) else { continue };
        let Some((_, base, size)) = files.iter().find(|(n, ..)| n.eq_ignore_ascii_case(&name)) else { continue };
        for j in 0..be32(b, ids + 4)?.min(0x10000) as usize {
            let place = || {
                let w = link(b, archive + 0x74 + j * 4)?;
                let word = |at: usize| be32(b, w + at);
                let (start, len) = (word(8)? as u64, word(12)? as u64);
                Some(Place {
                    at: base + start,
                    len: (start + len <= *size).then_some(len)?,
                    kind: *b.get(w + 1)?,
                    key: *b.get(w + 2)?,
                    rate: f32_at(b, w + 4)?,
                    turn: (word(16)? != 0).then_some((word(20)? as usize, word(24)? as usize)),
                    count: word(28)? as usize,
                })
            };
            // Un échantillon partagé est recopié à l'identique dans chaque archive : la première suffit.
            if let (Some(id), Some(place)) = (link(b, ids + 8 + j * 4).and_then(|c| be32(b, c)), place()) {
                waves.entry(id as u16).or_insert(place);
            }
        }
    }
    Some(Table { id: be32(b, 8)?, waves })
}

impl Set {
    pub fn open(f: &mut File, files: &Files) -> Option<Set> {
        let mut load = |end: &str| files.iter().find(|(n, ..)| n.to_lowercase().ends_with(end)).and_then(|(_, at, len)| read(f, *at, *len));
        // Sunshine range sa description dans l'archive de démarrage, sous le logo Nintendo.
        let hidden = load("nintendo.szs").and_then(|b| rarc(&b)?.into_iter().find(|(n, _)| n.ends_with(".aaf")));
        let muted = hidden.is_some().then_some(15);
        let head = hidden.map(|(_, b)| b).or_else(|| load("jaiinit.aaf")).or_else(|| load(".baa"))?;
        let second = head.starts_with(b"AA_<");
        let word = |at: usize| be32(&head, at);
        let part = |start: usize, len: usize| head.get(start..start.checked_add(len)?);
        let (mut banks, mut tables, mut list) = (vec![], vec![], None);
        let mut p = if second { 4 } else { 0 };
        while let Some(kind) = word(p) {
            p += 4;
            let known = [2, 3].contains(&kind) && !second;
            if second {
                let start = word(p + 4).unwrap_or(0) as usize;
                let whole = || part(start, word(start + 4)? as usize);
                p += match &kind.to_be_bytes() {
                    b"ws  " => {
                        let id = word(p)?;
                        tables.extend(whole().and_then(|b| table(b, files)).map(|t| Table { id, ..t }));
                        12
                    }
                    b"bnk " => {
                        banks.extend(whole().map(|b| (word(p).unwrap_or(0), b.to_vec())));
                        8
                    }
                    b"bst " | b"bstn" | b"bsc " => 8,
                    b"bms " => 12,
                    b"bsft" | b"bfca" => 4,
                    _ => break,
                };
            } else if known {
                while let Some(start) = link(&head, p) {
                    let b = part(start, word(p + 4)? as usize)?;
                    if kind == 2 {
                        banks.push((word(p + 8)?, b.to_vec()));
                    } else {
                        tables.extend(table(b, files));
                    }
                    p += 12;
                }
                p += 4;
            } else if kind == 0 {
                break;
            } else {
                if kind == 4 {
                    list = part(word(p)? as usize, word(p + 4)? as usize);
                }
                p += 12;
            }
        }
        let bank = |(index, data): (u32, Vec<u8>)| {
            // Le numéro de table est dans chaque échantillon ; Sunshine, lui, ne numérote pas les siennes.
            let wanted = if second { index } else { first_wave(&data).map_or(0, |w| w >> 16) };
            let mut named = (0..tables.len()).filter(|i| tables[*i].id == wanted);
            let table = named.next().filter(|_| named.next().is_none()).unwrap_or(index as usize);
            Some(Bank { id: be32(&data, 8)?, data, table })
        };
        let banks = banks.into_iter().filter_map(bank).collect();
        let songs = match list {
            Some(list) => {
                let all = load(&text(list.get(0x10..0x20)?).to_lowercase())?;
                let song = |e: &[u8]| {
                    let start = be32(e, 24)? as usize;
                    Some((text(&e[..14]), all.get(start..start.checked_add(be32(e, 28)? as usize)?)?.to_vec()))
                };
                list.get(0x20..)?.chunks_exact(32).take(be32(list, 12)? as usize).filter_map(song).collect()
            }
            None => rarc(&load("seqs.arc")?)?,
        };
        Some(Set { second, muted, banks, tables, songs })
    }

    /// Rang, nom et durée des musiques, sans en calculer le son.
    pub fn list(&self) -> Vec<(usize, &str, u32)> {
        let mut seen = HashSet::new();
        let songs = self.songs.iter().enumerate().filter(|(_, (_, seq))| seen.insert(seq));
        let song = |(i, (name, seq)): (usize, &'_ (String, Vec<u8>))| {
            let mut player = Player::new(self, seq);
            // Certaines partitions attendent longtemps après leur dernière note.
            let secs = player.play(None)?.min(player.heard + FADE);
            (player.notes >= NOTES).then(|| (i, self.songs[i].0.rsplit_once('.').map_or(name.len(), |n| n.0.len()), secs as u32))
        };
        songs.filter_map(song).map(|(i, end, secs)| (i, &self.songs[i].0[..end], secs)).collect()
    }

    pub fn decode(&self, f: &mut File, song: usize) -> Option<Sound> {
        let mut player = Player::new(self, &self.songs.get(song)?.1);
        let mut out = vec![];
        let end = player.play(Some((f, &mut out)))?;
        finish(out, player.faded.then_some(end - FADE))
    }
}

/// Le premier échantillon cité par une banque de première génération.
fn first_wave(b: &[u8]) -> Option<u32> {
    (0..0x80).find_map(|i| be32(b, link(b, link(b, link(b, 0x24 + i * 4)? + 0x2C)? + 8)? + 4))
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Attack,
    Release,
    /// Extinction imposée : courbe, et durée en 600e de seconde.
    Direct(i16, f32),
    Hold,
    Over,
}

type Curve = Vec<[i16; 3]>;

/// Une courbe qui module le volume, la hauteur ou la place d'une note au fil du temps.
struct Osc {
    target: u8,
    rate: f32,
    attack: Curve,
    release: Curve,
    /// Même courbe avant et après : relâcher la touche ne la reprend pas au début.
    same: bool,
    scale: f32,
    base: f32,
    phase: Phase,
    index: usize,
    time: f32,
    from: f32,
    now: f32,
}

/// Chute de 1 à 0 : droite, racine, carré, et celle d'une corde qu'on étouffe.
fn fall(mode: i16, t: f32) -> f32 {
    const CELL: [f32; 17] = [1.0, 0.970489, 0.781274, 0.546281, 0.399792, 0.289315, 0.212104, 0.157476, 0.112613, 0.08179, 0.057985, 0.043642, 0.030824, 0.023713, 0.015259, 0.009156, 0.0];
    let t = t.clamp(0.0, 1.0);
    match mode {
        1 => (1.0 - t).sqrt(),
        2 => (1.0 - t).powi(2),
        3 => {
            let i = ((t * 16.0) as usize).min(15);
            CELL[i] + (CELL[i + 1] - CELL[i]) * (t * 16.0 - i as f32)
        }
        _ => 1.0 - t,
    }
}

impl Osc {
    fn new(target: u8, [rate, scale, base]: [f32; 3], attack: Curve, release: Curve, same: bool) -> Osc {
        let (phase, now) = if attack.is_empty() { (Phase::Hold, 1.0) } else { (Phase::Attack, 0.0) };
        Osc { target, rate, attack, release, same, scale, base, phase, index: 0, time: 0.0, from: 0.0, now }
    }

    fn release(&mut self, direct: u16) {
        match (self.phase, direct) {
            (Phase::Over, _) => return,
            (_, 0) if self.release.is_empty() => self.phase = Phase::Direct(0, 16.0),
            (_, 0) => {
                self.phase = Phase::Release;
                if self.same {
                    return;
                }
            }
            _ => self.phase = Phase::Direct((direct >> 14) as i16, (direct & 0x3FFF).max(1) as f32),
        }
        (self.index, self.time, self.from) = (0, 0.0, self.now);
    }

    /// Avance d'un pas ; le temps des courbes est compté en 600e de seconde.
    fn advance(&mut self, second: bool) -> f32 {
        self.time += STEP as f32 * 600.0 / RATE as f32 * self.rate;
        let glide = |from: f32, to: f32, mode: i16, t: f32| if to > from && !second { from + (to - from) * fall(mode, 1.0 - t) } else { to + (from - to) * fall(mode, t) };
        // Les courbes tournent parfois en rond : pas plus de quelques points par pas.
        for _ in 0..64 {
            let points = match self.phase {
                Phase::Attack => &self.attack,
                Phase::Release => &self.release,
                Phase::Direct(mode, len) if self.time < len => {
                    self.now = glide(self.from, 0.0, mode, self.time / len);
                    break;
                }
                Phase::Direct(..) => {
                    (self.now, self.phase) = (0.0, Phase::Over);
                    break;
                }
                Phase::Hold | Phase::Over => break,
            };
            match points.get(self.index) {
                Some([13, _, to]) => self.index = *to as u16 as usize,
                Some([14, ..]) => self.phase = Phase::Hold,
                Some(&[mode, len, to]) if mode < 13 => {
                    let (len, to) = (len.max(0) as f32, to as f32 / 32768.0);
                    if self.time < len {
                        self.now = glide(self.from, to, mode, self.time / len);
                        break;
                    }
                    self.time -= len;
                    (self.now, self.from) = (to, to);
                    self.index += 1;
                }
                _ => self.phase = Phase::Over,
            }
        }
        self.now * self.scale + self.base
    }
}

/// Les points d'une courbe, jusqu'à celui qui la termine.
fn curve(b: &[u8], start: Option<usize>) -> Curve {
    let mut out = vec![];
    while let Some(point) = start.and_then(|s| b.get(s + out.len() * 6..s + out.len() * 6 + 6)) {
        out.push([0, 2, 4].map(|i| i16::from_be_bytes([point[i], point[i + 1]])));
        if out.len() == 64 || point[1] > 10 {
            break;
        }
    }
    out
}

/// Ce qu'un instrument répond à une touche et une force.
struct Tone {
    wave: u16,
    volume: f32,
    pitch: f32,
    pan: f32,
    release: u16,
    drum: bool,
    oscs: Vec<Osc>,
}

impl Tone {
    /// L'échantillon choisi, son volume et sa hauteur.
    fn wave(&mut self, b: &[u8], at: usize) -> Option<()> {
        self.wave = be32(b, at)? as u16;
        self.scale(b, at + 4)
    }

    fn scale(&mut self, b: &[u8], at: usize) -> Option<()> {
        self.volume *= f32_at(b, at)?;
        self.pitch *= f32_at(b, at + 4)?;
        Some(())
    }

    fn twist(&mut self, target: u8, y: f32) {
        match target {
            0 => self.volume *= y,
            1 => self.pitch *= y,
            2 => self.pan += y - 0.5,
            _ => {}
        }
    }
}

fn chance(luck: &mut u32) -> u32 {
    *luck = luck.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *luck >> 8
}

impl Bank {
    fn tone(&self, program: u8, key: u8, force: u8, luck: &mut u32) -> Option<Tone> {
        let tone = Tone { wave: 0, volume: 1.0, pitch: 1.0, pan: 0.5, release: 0, drum: false, oscs: vec![] };
        let tone = if be32(&self.data, 12)? == 1 { self.recent(tone, program as usize, key, force) } else { self.ancient(tone, program as usize, key, force, luck) };
        // Sans courbe, la note sonne tant que la touche est tenue.
        tone.map(|mut t| {
            if t.oscs.is_empty() {
                t.oscs.push(Osc::new(0, [1.0, 1.0, 0.0], vec![], vec![], false));
            }
            t
        })
    }

    /// Les banques à adresses fixes, de Luigi's Mansion à Double Dash.
    fn ancient(&self, mut tone: Tone, program: usize, key: u8, force: u8, luck: &mut u32) -> Option<Tone> {
        let b = &self.data;
        // Une liste de zones, chacune valable jusqu'à une touche ou une force donnée.
        let zone = |at: usize, value: u8| (0..be32(b, at)?.min(128) as usize).filter_map(|i| link(b, at + 4 + i * 4)).find(|z| b.get(*z).is_some_and(|high| value <= *high));
        let mut random = |tone: &mut Tone, at: Option<usize>| {
            let spread = chance(luck) as f32 / (1 << 23) as f32 - 1.0;
            if let Some((target, base, width)) = at.and_then(|p| Some((*b.get(p)?, f32_at(b, p + 4)?, f32_at(b, p + 8)?))) {
                tone.twist(target, base + spread * width);
            }
        };
        if let Some(kit) = program.checked_sub(0xE4).filter(|k| *k < 12) {
            let kit = link(b, 0x3B4 + kit * 4)?;
            let p = link(b, kit + 0x88 + key as usize * 4)?;
            (tone.release, tone.drum) = (1000, true);
            if b.get(kit..kit + 4)? == b"PER2" {
                (tone.pan, tone.release) = (*b.get(kit + 0x288 + key as usize)? as f32 / 127.0, be16(b, kit + 0x308 + key as usize * 2)?);
            }
            tone.scale(b, p)?;
            [8, 12].iter().for_each(|i| random(&mut tone, link(b, p + i)));
            tone.wave(b, zone(p + 16, force)? + 4)?;
            return Some(tone);
        }
        let p = link(b, 0x24 + Some(program).filter(|p| *p < 0x80)? * 4)?;
        tone.scale(b, p + 8)?;
        for o in [16, 20].iter().filter_map(|i| link(b, p + i)) {
            let [attack, release] = [8, 12].map(|i| link(b, o + i));
            tone.oscs.push(Osc::new(*b.get(o)?, [f32_at(b, o + 4)?, f32_at(b, o + 16)?, f32_at(b, o + 20)?], curve(b, attack), curve(b, release), attack == release));
        }
        [24, 28].iter().for_each(|i| random(&mut tone, link(b, p + i)));
        for s in [32, 36].iter().filter_map(|i| link(b, p + i)) {
            let (&[target, source, middle], low, high) = (b.get(s..s + 3)?, f32_at(b, s + 4)?, f32_at(b, s + 8)?) else { continue };
            let (x, middle) = ([0, force, key].get(source as usize).map_or(0.0, |x| *x as f32), middle as f32);
            let y = match middle {
                0.0 | 127.0.. => low + x * (high - low) / 127.0,
                _ if x < middle => low + (1.0 - low) * x / middle,
                _ => 1.0 + (high - 1.0) * (x - middle) / (127.0 - middle),
            };
            tone.twist(target, y);
        }
        tone.wave(b, zone(zone(p + 40, key)? + 4, force)? + 4)?;
        Some(tone)
    }

    /// Les banques en chapitres de Twilight Princess.
    fn recent(&self, mut tone: Tone, program: usize, key: u8, force: u8) -> Option<Tone> {
        let b = &self.data;
        let chapter = |name: &[u8; 4]| {
            let mut p = 0x20;
            while b.get(p..p + 4)? != name {
                p = (p + be32(b, p + 4)? as usize + 11) & !3;
            }
            Some(p + 8)
        };
        let pick = |list: usize, i: usize| link(b, list + 4 + Some(i).filter(|i| *i < be32(b, list).unwrap_or(0) as usize)? * 4);
        // Les zones de force, quatre mots chacune.
        let forces = |at: usize| (0..be32(b, at)?.min(128) as usize).map(|i| at + 4 + i * 16).find(|z| b.get(*z).is_some_and(|high| force <= *high));
        let mut p = pick(chapter(b"LIST")?, program)?;
        if b.get(p..p + 4)? == b"Perc" {
            let p = pick(p + 4, key as usize)?;
            (tone.pan, tone.release, tone.drum) = (*b.get(p + 12)? as f32 / 127.0, be16(b, p + 14)?, true);
            tone.scale(b, p + 4)?;
            tone.wave(b, forces(p + 20 + be32(b, p + 16)? as usize * 4)? + 4)?;
            return Some(tone);
        }
        let (curves, oscs) = (chapter(b"ENVT")?, chapter(b"OSCT")? + 4);
        let count = be32(b, p + 4)?.min(4) as usize;
        for i in 0..count {
            let o = oscs + be32(b, p + 8 + i * 4)? as usize * 28;
            let [attack, release] = [12, 16].map(|i| be32(b, o + i).map(|v| curves + v as usize));
            tone.oscs.push(Osc::new(*b.get(o + 4)?, [f32_at(b, o + 8)?, f32_at(b, o + 20)?, f32_at(b, o + 24)?], curve(b, attack), curve(b, release), attack == release));
        }
        p += 8 + count * 4;
        p += 4 + be32(b, p)? as usize * 4;
        let (keys, mut found) = (be32(b, p)?.min(128), None);
        p += 4;
        for _ in 0..keys {
            if found.is_none() && key <= *b.get(p)? {
                found = Some(forces(p + 4)?);
            }
            p += 8 + be32(b, p + 4)?.min(128) as usize * 16;
        }
        tone.wave(b, found? + 4)?;
        tone.scale(b, p)?;
        Some(tone)
    }
}

/// Un réglage qui glisse vers sa valeur, temps après temps.
#[derive(Clone, Copy)]
struct Slide {
    now: f32,
    step: f32,
    left: u32,
}

const VOLUME: usize = 0;
const BEND: usize = 1;
const PAN: usize = 3;
/// Profondeur et vitesse du vibrato écrit dans la partition (première génération).
const DEPTH: usize = 9;
const SPEED: usize = 10;

/// Vibrato ou trémolo : profondeur, tours par pas, attente avant de commencer.
#[derive(Clone, Copy)]
struct Wobble {
    depth: f32,
    speed: f32,
    delay: u32,
}

impl Wobble {
    fn at(&self, age: u32) -> f32 {
        let turns = self.speed * age.saturating_sub(self.delay) as f32;
        if self.depth == 0.0 { 0.0 } else { (std::f32::consts::TAU * turns.fract()).sin() * self.depth }
    }
}

/// Les réglages d'une ligne, ceux de ses parents compris.
#[derive(Clone, Copy)]
struct Mix {
    volume: f32,
    bend: f32,
    pan: f32,
    /// Part de l'écart gauche-droite laissée aux enfants (seconde génération).
    width: f32,
    vibrato: Wobble,
    tremolo: Wobble,
    drawn: [f32; 2],
}

/// Une ligne de la partition : elle joue ses notes et peut en diriger seize autres.
struct Part {
    parent: Option<usize>,
    kids: [Option<usize>; 16],
    depth: u8,
    at: usize,
    back: Vec<(usize, u16)>,
    wait: u32,
    /// Attend que la note en cours se taise.
    held: bool,
    regs: [u16; 64],
    far: [u32; 4],
    /// Courrier reçu, et courrier laissé à lire.
    ports: [[u16; 16]; 2],
    slides: [Slide; 18],
    tempo: u16,
    base: u16,
    /// Tempo propre, en proportion de celui du parent, et temps accumulé.
    own: Option<f32>,
    clock: f32,
    shift: i32,
    bank: u8,
    program: u8,
    range: f32,
    width: f32,
    gate: u32,
    release: u16,
    last: u8,
    tied: bool,
    drawn: bool,
    linear: bool,
    muted: bool,
    vibrato: Wobble,
    tremolo: Wobble,
    notes: [u32; 8],
    /// Combien de fois la ligne est revenue en arrière.
    rounds: u32,
    mix: Mix,
}

impl Part {
    fn new(at: usize, parent: Option<(usize, &Part)>, second: bool) -> Part {
        let mut slides = [Slide { now: 0.0, step: 0.0, left: 0 }; 18];
        for (i, now) in [(VOLUME, 1.0), (PAN, 0.5), (SPEED, 0.5)] {
            slides[i].now = now;
        }
        let still = Wobble { depth: 0.0, speed: 1.0 / 72.0, delay: 0 };
        let up = parent.map(|(_, p)| p);
        Part {
            parent: parent.map(|(i, _)| i),
            kids: [None; 16],
            depth: up.map_or(0, |p| p.depth + 1),
            at,
            back: vec![],
            wait: 0,
            held: false,
            regs: [0; 64],
            far: [0; 4],
            ports: [[0; 16]; 2],
            slides,
            tempo: up.map_or(120, |p| p.tempo),
            base: up.map_or(48, |p| p.base),
            own: None,
            clock: 0.0,
            shift: 0,
            bank: up.map_or(0, |p| p.bank),
            program: up.map_or(0xF0, |p| p.program),
            range: up.filter(|_| !second).map_or(12.0, |p| p.range),
            width: 1.0,
            gate: 100,
            release: 0,
            last: 60,
            tied: false,
            drawn: false,
            linear: up.is_some_and(|p| p.linear),
            muted: up.is_some_and(|p| p.muted),
            vibrato: still,
            tremolo: still,
            notes: [0; 8],
            rounds: 0,
            mix: Mix { volume: 1.0, bend: 0.0, pan: 0.5, width: 1.0, vibrato: still, tremolo: still, drawn: [0.0; 2] },
        }
    }
}

struct Voice {
    id: u32,
    /// La ligne qui la tient ; si elle s'en va, la note finit avec ses derniers réglages.
    part: Option<usize>,
    wave: Rc<Wave>,
    head: Head,
    speed: f32,
    key: f32,
    /// Touche de l'échantillon ; `None` : une percussion, toujours à la même hauteur.
    root: Option<f32>,
    /// Touche d'arrivée et pas restants.
    sweep: (f32, u32),
    loudness: f32,
    force: f32,
    pan: f32,
    release: u16,
    drawn: bool,
    oscs: Vec<Osc>,
    /// Pas restants avant de relâcher la touche ; 0 : ce n'est pas prévu.
    timer: u32,
    age: u32,
    mix: Mix,
}

impl Voice {
    fn release(&mut self, direct: u16) {
        self.timer = 0;
        for (i, osc) in self.oscs.iter_mut().enumerate() {
            osc.release(if i > 0 { 0 } else if direct > 0 { direct } else { self.release });
        }
    }
}

/// Une note demandée par la partition.
struct Note {
    slot: usize,
    key: u8,
    force: u8,
    /// En pas ; 0 : jusqu'à nouvel ordre.
    len: u32,
    /// Part de la note précédente et glisse, en tant de pas.
    sweep: Option<u32>,
    /// La suivante prolongera celle-ci.
    tie: bool,
}

struct Player<'a> {
    set: &'a Set,
    seq: &'a [u8],
    parts: Vec<Option<Part>>,
    voices: Vec<Voice>,
    waves: HashMap<(usize, u16), Option<Rc<Wave>>>,
    serial: u32,
    luck: u32,
    budget: u32,
    notes: u32,
    now: f64,
    /// Quand la dernière note a commencé.
    heard: f64,
    faded: bool,
}

type Disc<'f, 'g> = Option<&'f mut &'g mut File>;

impl<'a> Player<'a> {
    fn new(set: &'a Set, seq: &'a [u8]) -> Player<'a> {
        Player { set, seq, parts: vec![Some(Part::new(0, None, set.second))], voices: vec![], waves: HashMap::new(), serial: 0, luck: 1, budget: BUDGET, notes: 0, now: 0.0, heard: 0.0, faded: false }
    }

    /// Joue jusqu'au bout, ou jusqu'à ce que chaque ligne soit revenue en arrière, plus un fondu. Rend la durée.
    fn play(&mut self, mut sound: Option<(&mut File, &mut Vec<f32>)>) -> Option<f64> {
        let step = STEP as f64 / RATE as f64;
        let (mut clock, mut end, mut rounds, mut alive) = (1.0, LONGEST, 1, true);
        loop {
            while alive && clock >= 1.0 && self.budget > 0 {
                clock -= 1.0;
                alive = self.tick(0, &mut sound.as_mut().map(|s| &mut s.0));
                if !alive {
                    self.close(0);
                    end = end.min(self.now + FADE);
                } else if end == LONGEST && self.parts.iter().flatten().all(|p| p.rounds >= rounds || p.wait > 30_000) {
                    // Une boucle courte est rejouée ; si plus rien n'avance, inutile d'attendre.
                    if self.now >= LOOPED || self.parts.iter().flatten().all(|p| p.wait > 30_000) {
                        end = end.min(self.now + FADE);
                    }
                    rounds += 1;
                }
            }
            if self.budget == 0 || self.now >= end || !alive && self.voices.is_empty() {
                self.faded = self.now >= end;
                return Some(self.now);
            }
            let pace = self.pace();
            match &mut sound {
                Some((_, out)) => {
                    let from = out.len();
                    out.resize(from + STEP * 2, 0.0);
                    self.blend(0, None);
                    self.render(&mut out[from..]);
                    clock += pace * step;
                    self.now += step;
                }
                // Sans le son, on saute d'un temps de la partition au suivant.
                None => {
                    clock += 1.0;
                    self.now += 1.0 / pace;
                }
            }
        }
    }

    /// Temps de la partition par seconde.
    fn pace(&self) -> f64 {
        self.parts[0].as_ref().map_or(1.0, |r| r.tempo as f64 * r.base as f64 / 60.0).max(1.0)
    }

    fn part(&mut self, i: usize) -> &mut Part {
        self.parts[i].as_mut().expect("une ligne vivante")
    }

    fn close(&mut self, i: usize) {
        let Some(part) = self.parts[i].take() else { return };
        part.kids.iter().flatten().for_each(|k| self.close(*k));
        for voice in self.voices.iter_mut().filter(|v| v.part == Some(i)) {
            voice.part = None;
            voice.release(0);
        }
        // La première reste en place : elle porte le tempo.
        if i == 0 {
            self.parts[0] = Some(Part { kids: [None; 16], ..part });
        }
    }

    fn dismiss(&mut self, i: usize, slot: u32) {
        if let Some(kid) = self.part(i).kids[slot as usize & 15].take() {
            self.close(kid);
        }
    }

    fn open(&mut self, i: usize, slot: u32, at: u32) {
        self.dismiss(i, slot);
        let free = self.parts.iter().position(Option::is_none).unwrap_or(self.parts.len());
        if free >= PARTS || self.part(i).depth >= 8 {
            return;
        }
        let mut part = Part::new(at as usize, self.parts[i].as_ref().map(|p| (i, p)), self.set.second);
        part.muted |= i == 0 && self.set.muted == Some(slot as usize);
        if free == self.parts.len() {
            self.parts.push(None);
        }
        self.parts[free] = Some(part);
        self.part(i).kids[slot as usize & 15] = Some(free);
    }

    /// Un temps de la partition pour une ligne et celles qu'elle dirige. Faux : elle est finie.
    fn tick(&mut self, i: usize, f: &mut Disc) -> bool {
        self.budget = self.budget.saturating_sub(1);
        let part = self.part(i);
        let playing = part.notes[0];
        if let Some(own) = part.own {
            part.clock += own;
            if part.clock < 1.0 {
                return true;
            }
            part.clock -= 1.0;
        }
        part.wait = part.wait.saturating_sub(1);
        self.part(i).held &= self.voices.iter().any(|v| v.id == playing && v.part == Some(i));
        while !self.part(i).held && self.part(i).wait == 0 {
            self.budget = self.budget.saturating_sub(1);
            let going = if self.set.second { self.second(i, f) } else { self.first(i, f) };
            if self.budget == 0 || going != Some(true) {
                return false;
            }
        }
        for slide in self.part(i).slides.iter_mut().filter(|s| s.left > 0) {
            slide.now += slide.step;
            slide.left -= 1;
        }
        for slot in 0..16 {
            if let Some(kid) = self.part(i).kids[slot]
                && !self.tick(kid, f)
                // Un enfant qui s'est remplacé lui-même a déjà laissé sa place.
                && self.part(i).kids[slot] == Some(kid)
            {
                self.dismiss(i, slot as u32);
            }
        }
        true
    }

    fn number(&mut self, i: usize, bytes: usize) -> Option<u32> {
        let part = self.parts[i].as_mut()?;
        part.at += bytes;
        Some(self.seq.get(part.at - bytes..part.at)?.iter().fold(0, |n, b| n << 8 | *b as u32))
    }

    fn byte(&mut self, i: usize) -> Option<u32> {
        self.number(i, 1)
    }

    /// Sept bits par octet, comme en MIDI.
    fn midi(&mut self, i: usize) -> Option<u32> {
        let mut n = 0;
        loop {
            let b = self.byte(i)?;
            n = (n << 7 | b & 127) & 0xFFF_FFFF;
            if b < 128 {
                return Some(n);
            }
        }
    }

    /// Une valeur rangée dans un tableau de la partition.
    fn peek(&self, list: u32, index: u32, size: usize, bytes: usize) -> Option<u32> {
        let at = list as usize + (index as usize).checked_mul(size)?;
        Some(self.seq.get(at..at.checked_add(bytes)?)?.iter().fold(0, |n, b| n << 8 | *b as u32))
    }

    fn jump(&mut self, i: usize, to: u32) {
        let part = self.part(i);
        part.rounds += (to as usize <= part.at && part.back.is_empty()) as u32;
        part.at = to as usize;
    }

    /// Note l'endroit où revenir : après un appel, ou au début d'une répétition.
    fn mark(&mut self, i: usize, count: u16) {
        let part = self.part(i);
        if part.back.len() < 16 {
            part.back.push((part.at, count));
        }
    }

    fn call(&mut self, i: usize, to: u32) {
        self.mark(i, 0);
        self.part(i).at = to as usize;
    }

    fn back(&mut self, i: usize) {
        let part = self.part(i);
        if let Some((at, _)) = part.back.pop() {
            part.at = at;
        }
    }

    fn repeat(&mut self, i: usize) {
        let part = self.part(i);
        if let Some((at, left)) = part.back.last_mut() {
            *left = left.saturating_sub(1);
            if *left > 0 {
                part.at = *at;
            } else {
                part.back.pop();
            }
        }
    }

    fn test(&mut self, i: usize, condition: u32) -> bool {
        let flag = self.part(i).regs[3];
        match condition & 15 {
            0 => true,
            1 => flag == 0,
            2 => flag != 0,
            3 => flag == 1,
            4 => flag >= 0x8000,
            5 => flag < 0x8000,
            _ => false,
        }
    }

    fn slide(&mut self, i: usize, which: u32, value: i16, ticks: u32) {
        let value = value as f32 / 32767.0;
        if let Some(slide) = self.part(i).slides.get_mut(which as usize) {
            *slide = if ticks == 0 { Slide { now: value, step: 0.0, left: 0 } } else { Slide { now: slide.now, step: (value - slide.now) / ticks as f32, left: ticks } };
        }
    }

    /// Un octet signé étendu à seize bits, pour que 127 vaille le maximum.
    fn wide(byte: u32) -> i16 {
        (byte << 8 | if byte & 128 == 0 { byte << 1 } else { 0 }) as i16
    }

    /// La touche, transposée par la ligne et ses parents.
    fn key(&self, i: usize, key: u32) -> u8 {
        let (mut key, mut up) = (key as i32, self.parts[i].as_ref());
        while let Some(part) = up {
            key += part.shift;
            up = part.parent.and_then(|p| self.parts[p].as_ref());
        }
        key.clamp(0, 127) as u8
    }

    /// Durée d'une note en pas, `gate` étant le pourcentage tenu.
    fn steps(&self, ticks: u32, gate: u32) -> u32 {
        let steps = ticks as f64 * gate as f64 / 100.0 / self.pace() * (RATE as usize / STEP) as f64;
        (steps as u32).max((ticks > 0 && gate > 0) as u32)
    }

    fn note(&mut self, i: usize, note: Note, f: &mut Disc) {
        let part = self.part(i);
        if part.muted {
            return;
        }
        let (tied, last, old) = (part.tied && note.slot == 0, part.last, part.notes[note.slot]);
        let start = if note.sweep.is_some() { last } else { note.key };
        if f.is_none() {
            // Seules comptent les notes qu'un instrument du disque sait jouer.
            if self.sample(i, start, note.force).is_some() {
                (self.notes, self.heard) = (self.notes + 1, self.now);
            }
            return;
        }
        let force = (note.force as f32 / 127.0).powi(2);
        let held = self.voices.iter().position(|v| tied && v.id == old && v.part == Some(i));
        let voice = held.or_else(|| {
            self.stop(i, note.slot, 0);
            self.start(i, start, note.force, f)
        });
        if let Some(voice) = voice.map(|v| &mut self.voices[v]) {
            (voice.key, voice.timer, voice.force) = (start as f32, note.len, force);
            voice.sweep = (note.key as f32, note.sweep.unwrap_or(0));
            let id = voice.id;
            self.part(i).notes[note.slot] = id;
        }
        if note.slot == 0 {
            (self.part(i).tied, self.part(i).last) = (note.tie, note.key);
        }
    }

    /// Ce que l'instrument de la ligne répond, et l'échantillon à lire.
    fn sample(&mut self, i: usize, key: u8, force: u8) -> Option<(Tone, usize, &'a Place)> {
        let (set, part) = (self.set, self.parts[i].as_ref()?);
        let bank = set.banks.iter().find(|b| b.id == part.bank as u32)?;
        let tone = bank.tone(part.program, key, force, &mut self.luck)?;
        let place = set.tables.get(bank.table)?.waves.get(&tone.wave)?;
        Some((tone, bank.table, place))
    }

    /// Fait sonner l'instrument de la ligne ; rend le rang de la nouvelle voix.
    fn start(&mut self, i: usize, key: u8, force: u8, f: &mut Disc) -> Option<usize> {
        let (mut tone, table, place) = self.sample(i, key, force)?;
        let part = self.parts[i].as_ref()?;
        let wave = self.waves.entry((table, tone.wave)).or_insert_with(|| f.as_mut().and_then(|f| load(f, place))).clone()?;
        if self.voices.len() >= VOICES {
            return None;
        }
        // Le vibrato écrit dans la partition remplace la seconde courbe de l'instrument.
        if part.drawn {
            let curve = vec![[0, 0, 0], [0, 12, 0x7FFF], [0, 12, 0], [0, 12, -0x4000], [0, 12, 0], [13, 0, 1]];
            tone.oscs.truncate(1);
            tone.oscs.push(Osc::new(1, [0.5, 0.0, 1.0], curve.clone(), curve, true));
        }
        self.serial += 1;
        self.voices.push(Voice {
            id: self.serial,
            part: Some(i),
            wave,
            head: Head::default(),
            speed: tone.pitch * place.rate / RATE as f32,
            key: key as f32,
            root: (!tone.drum).then_some(place.key as f32),
            sweep: (key as f32, 0),
            loudness: tone.volume,
            force: 0.0,
            pan: tone.pan,
            release: if part.release > 0 { part.release } else { tone.release },
            drawn: part.drawn,
            oscs: tone.oscs,
            timer: 0,
            age: 0,
            mix: part.mix,
        });
        Some(self.voices.len() - 1)
    }

    fn stop(&mut self, i: usize, slot: usize, direct: u16) {
        let id = std::mem::take(&mut self.part(i).notes[slot]);
        if let Some(voice) = self.voices.iter_mut().find(|v| v.id == id && v.part == Some(i)) {
            voice.release(direct);
        }
    }

    /// Réglages de chaque ligne, cumulés avec ceux de son parent.
    fn blend(&mut self, i: usize, up: Option<Mix>) {
        let second = self.set.second;
        let part = self.part(i);
        let [volume, bend, pan, depth, speed] = [VOLUME, BEND, PAN, DEPTH, SPEED].map(|s| part.slides[s].now);
        let up = up.unwrap_or(Mix { volume: 1.0, bend: 0.0, pan: 0.5, width: 1.0, ..part.mix });
        part.mix = Mix {
            volume: up.volume * if part.linear { volume } else { volume * volume },
            bend: up.bend + bend * 4.0 * part.range,
            pan: pan + if second { up.pan - 0.5 + (pan - 0.5) * (part.width * up.width - 1.0) } else { 0.0 },
            width: up.width * part.width,
            vibrato: part.vibrato,
            tremolo: part.tremolo,
            drawn: [depth, speed],
        };
        let (mix, kids) = (part.mix, part.kids);
        kids.iter().flatten().for_each(|k| self.blend(*k, Some(mix)));
    }

    fn render(&mut self, out: &mut [f32]) {
        let (parts, second) = (&self.parts, self.set.second);
        self.voices.retain_mut(|v| {
            if let Some(part) = v.part.and_then(|p| parts[p].as_ref()) {
                v.mix = part.mix;
            }
            if v.timer == 1 {
                v.release(0);
            }
            v.timer = v.timer.saturating_sub(1);
            if v.drawn && let Some(osc) = v.oscs.get_mut(1) {
                [osc.scale, osc.rate] = v.mix.drawn;
            }
            let (mut volume, mut pitch, mut pan) = (v.loudness * v.force * v.mix.volume, v.speed, v.pan + v.mix.pan - 0.5);
            for osc in &mut v.oscs {
                let value = osc.advance(second);
                match osc.target {
                    0 => volume *= value,
                    1 => pitch *= value,
                    2 => pan += value - 0.5,
                    _ => {}
                }
            }
            if v.oscs[0].phase == Phase::Over {
                return false;
            }
            v.key += (v.sweep.0 - v.key) / v.sweep.1.max(1) as f32;
            v.sweep.1 = v.sweep.1.saturating_sub(1);
            let bend = v.root.map_or(0.0, |root| v.key - root) + v.mix.bend + v.mix.vibrato.at(v.age);
            let volume = (volume * (1.0 + v.mix.tremolo.at(v.age))).clamp(0.0, 1.0);
            let angle = pan.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
            v.age += 1;
            v.head.mix(&v.wave, (pitch * (bend / 12.0).exp2()) as f64, [angle.cos() * volume, angle.sin() * volume], out)
        });
    }

    /// Les arguments d'une commande : deux bits chacun disent s'il tient sur un, deux ou trois octets, ou dans un registre.
    fn arguments(&mut self, i: usize, count: usize, sizes: u32) -> Option<[u32; 5]> {
        let mut out = [0; 5];
        for (k, a) in out.iter_mut().enumerate().take(count) {
            *a = match sizes >> (k * 2) & 3 {
                3 => self.named(i)?,
                size => self.number(i, size as usize + 1)?,
            };
        }
        Some(out)
    }

    /// La valeur du registre nommé par l'octet suivant.
    fn named(&mut self, i: usize) -> Option<u32> {
        let n = self.byte(i)?;
        if self.set.second { self.second_reg(i, n) } else { self.first_reg(i, n) }
    }

    /// Dépose une valeur chez soi, chez le parent ou chez un enfant.
    fn post(&mut self, target: Option<usize>, own: bool, port: u32, value: u32) {
        if let Some(part) = target.and_then(|t| self.parts[t].as_mut()) {
            part.ports[own as usize][port as usize & 15] = value as u16;
        }
    }

    fn kid(&mut self, i: usize, port: u32) -> Option<usize> {
        self.part(i).kids[port as usize >> 4 & 15]
    }

    fn kids(part: &Part) -> u32 {
        (0..16).filter(|k| part.kids[*k].is_some()).map(|k| 1 << k).sum()
    }

    // ---- Première génération ----

    fn first_reg(&self, i: usize, n: u32) -> Option<u32> {
        let part = self.parts[i].as_ref()?;
        let reg = |n: usize| part.regs[n] as u32;
        Some(match n {
            0x20 => part.bank as u32,
            0x21 => part.program as u32,
            0x22 => reg(0) << 8 | reg(1),
            0x23 => reg(4) << 16 | reg(5),
            0x28..=0x2B => part.far[n as usize - 0x28],
            0x2C => Self::kids(part),
            0x30 => part.back.last().map_or(0, |b| b.1 as u32),
            0..0x40 => reg(n as usize),
            _ => *part.ports[0].get(n as usize - 0x40)? as u32,
        })
    }

    fn set_first_reg(&mut self, i: usize, n: u32, value: u32) {
        let part = self.part(i);
        let word = value as u16;
        // Les trois premiers registres n'ont qu'un octet, lu comme un nombre signé par les tests.
        part.regs[3] = if n <= 2 { word as i8 as u16 } else { word };
        match n {
            0..=2 => part.regs[n as usize] = word & 255,
            3 => {}
            6 => [part.bank, part.program] = word.to_be_bytes(),
            7 => part.range = word as f32,
            0x20 => part.bank = word as u8,
            0x21 => part.program = word as u8,
            0x22 => [part.regs[0], part.regs[1]] = [word >> 8, word & 255],
            0x28..=0x2B => part.far[n as usize - 0x28] = value,
            4..0x40 => part.regs[n as usize] = word,
            _ => {}
        }
        if matches!(n, 6 | 0x20 | 0x21) {
            part.drawn = false;
        }
    }

    /// Une commande de la première génération. Faux : la ligne est finie ; `None` : elle sort de la partition.
    fn first(&mut self, i: usize, f: &mut Disc) -> Option<bool> {
        let op = self.byte(i)?;
        match op {
            0..0x80 => {
                let mode = self.byte(i)?;
                let key = if mode & 128 != 0 { self.first_reg(i, op)? } else { op };
                let key = self.key(i, key);
                let force = self.small(i)?.min(127) as u8;
                let bytes = mode as usize >> 3 & 3;
                let mut slot = mode as usize & 7;
                if slot > 0 {
                    if bytes > 0 {
                        slot = self.first_reg(i, slot as u32 - 1)? as usize & 7;
                    }
                    self.note(i, Note { slot, key, force, len: 0, sweep: None, tie: false }, f);
                    return Some(true);
                }
                let gate = self.small(i)?;
                let ticks = if bytes == 1 { self.small(i)? } else { self.number(i, bytes)? };
                let (len, tie) = (self.steps(ticks, gate), mode & 0x20 != 0);
                self.note(i, Note { slot, key, force, len: if tie { 0 } else { len }, sweep: (mode & 0x40 != 0).then_some(len), tie }, f);
                (self.part(i).wait, self.part(i).held) = (ticks, ticks == 0);
            }
            0x80 | 0x88 => self.part(i).wait = self.number(i, 1 + (op == 0x88) as usize)?,
            0x81..=0x8F | 0xF9 => {
                let mut op = op;
                if op == 0xF9 {
                    let n = self.byte(i)?;
                    op = self.first_reg(i, n & 7)? & 7 | n >> 4 & 8;
                }
                let direct = if op & 8 != 0 { self.byte(i)? as u16 } else { 0 };
                self.stop(i, op as usize & 7, if direct > 100 { (direct - 98) * 20 } else { direct });
            }
            0x90..=0x9F => {
                let which = self.byte(i)?;
                let value = match op >> 2 & 3 {
                    0 => self.named(i)? as i16,
                    1 => self.byte(i)? as i16,
                    2 => Self::wide(self.byte(i)?),
                    _ => self.number(i, 2)? as i16,
                };
                let ticks = match op & 3 {
                    0 => 0,
                    1 => self.named(i)?,
                    bytes => self.number(i, bytes as usize - 1)?,
                };
                self.slide(i, which, value, ticks);
            }
            0xA0..=0xAF => self.first_sum(i, op & 15)?,
            0xB0..=0xBF => {
                // La commande qui suit prend certains de ses arguments dans des registres.
                let wanted = if op & 8 != 0 { self.named(i)? } else { self.byte(i)? };
                let flags = if op & 15 == 8 { 0 } else { self.byte(i)? };
                let forced = (0..=op & 7).filter(|k| flags << k & 128 != 0).map(|k| 3 << (k * 2)).sum();
                return self.first_command(i, wanted, forced);
            }
            _ => return self.first_command(i, op, 0),
        }
        Some(true)
    }

    /// Un octet, ou au-delà de 127 le registre qu'il désigne.
    fn small(&mut self, i: usize) -> Option<u32> {
        let b = self.byte(i)?;
        if b & 128 != 0 { self.first_reg(i, b & 127) } else { Some(b) }
    }

    fn first_command(&mut self, i: usize, op: u32, forced: u32) -> Option<bool> {
        if op == 0xC4 || op == 0xC8 {
            // La destination d'un saut est écrite, dans un registre, ou dans un tableau.
            let flags = self.byte(i)?;
            let to = if flags & 128 == 0 {
                self.number(i, 3)?
            } else {
                let index = self.named(i)?;
                if flags & 64 == 0 {
                    index
                } else {
                    let list = if flags & 32 != 0 { self.named(i)? } else { self.number(i, 3)? };
                    self.peek(list, index & 0xFFFF, 3, 3)?
                }
            };
            if self.test(i, flags) {
                if op == 0xC4 { self.call(i, to) } else { self.jump(i, to) }
            }
            return Some(true);
        }
        let (count, sizes) = match op {
            0xC1 | 0xC2 | 0xD7 | 0xDF => (2, 8),
            0xC3 | 0xC7 | 0xEA | 0xED | 0xEE => (1, 2),
            0xC9 | 0xDC | 0xE6 | 0xE7 | 0xFA | 0xFD | 0xFE => (1, 1),
            0xCC | 0xD1 | 0xD2 => (2, 12),
            0xCF => (1, 3),
            0xC6 | 0xCD | 0xCE | 0xD4..=0xD6 | 0xD9..=0xDB | 0xDE | 0xE0 | 0xE5 | 0xF0 | 0xF1 | 0xF3 | 0xF4 => (1, 0),
            0xCB => (2, 0),
            0xD8 => (5, 0x155),
            0xDD | 0xE4 => (2, 4),
            0xEB => (5, 0),
            0xEC => (4, 0x55),
            0xEF => (3, 0),
            0xF2 => (3, 0x28),
            _ => (0, 0),
        };
        let a = self.arguments(i, count, sizes | forced)?;
        match op {
            0xC1 => self.open(i, a[0], a[1]),
            0xC2 => {
                let up = self.part(i).parent?;
                let me = self.kid(up, a[0] << 4) == Some(i);
                self.open(up, a[0], a[1]);
                // Se remplacer soi-même, c'est finir.
                return Some(!me);
            }
            0xC6 if self.test(i, a[0]) => self.back(i),
            0xC9 => self.mark(i, a[0] as u16),
            0xCA => self.repeat(i),
            0xCB => {
                let value = self.part(i).ports[0][a[0] as usize & 15];
                self.set_first_reg(i, a[1], value as u32);
            }
            0xCC => self.post(Some(i), true, a[0], a[1]),
            0xD1 => {
                let up = self.part(i).parent;
                self.post(up, false, a[0], a[1]);
            }
            0xD2 => {
                let kid = self.kid(i, a[0]);
                self.post(kid, false, a[0], a[1]);
            }
            0xCD | 0xCE => self.part(i).regs[3] = 0,
            0xCF | 0xEA => self.part(i).wait = a[0],
            0xD4 => self.part(i).last = a[0] as u8 & 127,
            0xD9 => self.part(i).shift = a[0] as u8 as i8 as i32,
            0xDA => self.dismiss(i, a[0]),
            0xE5 => self.part(i).vibrato.depth = Self::wide(a[0]) as f32 / 8191.75,
            0xE6 => self.part(i).vibrato.depth = a[0] as f32 / 8191.75,
            0xF4 => self.part(i).vibrato.speed = Self::wide(a[0]) as u16 as f32 / 32767.0 / 36.0,
            // Le jeu répond « rien à signaler ».
            0xE7 => self.part(i).regs[3] = 0xFFFF,
            0xF0 if a[0] >> 4 == 1 => self.part(i).drawn = a[0] & 15 == 1,
            0xF3 => self.part(i).linear = a[0] != 0,
            0xFD => {
                let up = self.part(i).parent.and_then(|p| self.parts[p].as_ref()).map(|p| p.tempo);
                let part = self.part(i);
                part.tempo = a[0] as u16;
                part.own = up.map(|up| a[0] as f32 / up.max(1) as f32).filter(|own| *own < 1.0);
            }
            0xFE => self.part(i).base = a[0] as u16,
            0xFB => while self.byte(i)? != 0 {},
            0xFF => return Some(false),
            _ => {}
        }
        Some(true)
    }

    /// Calcul sur les registres.
    fn first_sum(&mut self, i: usize, op: u32) -> Option<()> {
        // D'où vient la valeur (registre, octet, octet étendu, deux octets), et quoi en faire.
        let (source, what) = match op {
            9 => self.byte(i).map(|b| (b >> 2 & 3, b & 0xF0))?,
            10 => self.byte(i).map(|b| (b >> 2 & 3, 0x100 + (b >> 4)))?,
            11 => (0, 11),
            _ => (op >> 2 & 3, op & 3),
        };
        let target = self.byte(i)?;
        let list = if what >= 0x100 { self.named(i)? } else { 0 };
        let value = match source {
            0 => self.named(i)? as i16,
            // Dans une somme ou un décalage, un octet peut être négatif.
            1 if matches!(what, 1 | 0x10 | 0x20) => self.byte(i)? as i8 as i16,
            1 => self.byte(i)? as i16,
            2 if op == 9 => -1,
            2 => Self::wide(self.byte(i)?),
            _ => self.number(i, 2)? as i16,
        };
        let old = self.first_reg(i, target)? as i16;
        let shift = (value.unsigned_abs() as u32).min(15);
        let new = match what {
            1 => old.wrapping_add(value),
            2 => {
                let wide = old as i32 * value as i32;
                self.set_first_reg(i, 4, wide as u32 >> 16);
                self.set_first_reg(i, 5, wide as u32 & 0xFFFF);
                return Some(());
            }
            3 => {
                self.part(i).regs[3] = old.wrapping_sub(value) as u16;
                return Some(());
            }
            11 => old.wrapping_sub(value),
            0x10 if value < 0 => (old as u16 >> shift) as i16,
            0x20 if value < 0 => old >> shift,
            0x10 | 0x20 => old << shift,
            0x30 => old & value,
            0x40 => old | value,
            0x50 => old ^ value,
            0x60 => old.wrapping_neg(),
            0x90 => (chance(&mut self.luck) % (value as u16).max(1) as u32) as i16,
            0x100.. => {
                let (size, bytes) = *[(1, 1), (2, 2), (3, 3), (4, 4), (1, 4)].get(what as usize - 0x100)?;
                let found = self.peek(list, value as u16 as u32, size, bytes)?;
                self.set_first_reg(i, target, found);
                return Some(());
            }
            _ => value,
        };
        self.set_first_reg(i, target, new as u16 as u32);
        Some(())
    }

    // ---- Seconde génération ----

    fn second_reg(&self, i: usize, n: u32) -> Option<u32> {
        let part = self.parts[i].as_ref()?;
        let reg = |n: usize| part.regs[n] as u32;
        Some(match n {
            0..=13 => reg(n as usize),
            0x20 => reg(0) << 8 | reg(1),
            0x21 => reg(4) << 16 | reg(5),
            0x22 => reg(4) >> 8,
            0x23 => reg(4) & 255,
            0x24 => reg(5) >> 8,
            0x25 => reg(5) & 255,
            0x26..=0x29 => reg(n as usize * 2 - 70) << 16 | reg(n as usize * 2 - 69),
            0x40..=0x4F => part.ports[0][n as usize - 0x40] as u32,
            0x60 => Self::kids(part),
            0x61 => part.back.last().map_or(0, |b| b.1 as u32),
            0x62 => part.base as u32,
            0x63 => part.shift as u32,
            0x64 => part.range as u32,
            0x65 => part.gate,
            0x67 => part.bank as u32,
            0x68 => part.program as u32,
            _ => 0,
        })
    }

    fn set_second_reg(&mut self, i: usize, n: u32, value: u32) {
        let part = self.part(i);
        let [high, low] = [(value >> 16) as u16, value as u16];
        let (regs, share) = (&mut part.regs, low as f32);
        regs[3] = low;
        match n {
            0..=2 => regs[n as usize] = low & 255,
            3..=13 => regs[n as usize] = low,
            0x20 => [regs[0], regs[1]] = [low >> 8, low & 255],
            0x21 => [regs[4], regs[5]] = [high, low],
            0x22 | 0x24 => regs[n as usize / 2 - 13] = regs[n as usize / 2 - 13] & 255 | low << 8,
            0x23 | 0x25 => regs[n as usize / 2 - 13] = regs[n as usize / 2 - 13] & 0xFF00 | low & 255,
            0x26..=0x29 => [regs[n as usize * 2 - 70], regs[n as usize * 2 - 69]] = [high, low],
            0x40..=0x4F => part.ports[0][n as usize - 0x40] = low,
            0x62 => part.base = low,
            0x63 => part.shift = value as i8 as i32,
            0x64 => part.range = share,
            0x65 => part.gate = low as u32,
            0x67 => part.bank = low as u8,
            0x68 => part.program = low as u8,
            0x69 => part.width = share / 32767.0,
            0x6D => part.release = low,
            0x6E => part.vibrato.depth = share / 127.0,
            0x6F => part.vibrato.depth = share / 1016.0,
            0x70 => part.tremolo.depth = share / 256.0,
            0x71 => part.vibrato.speed = share / 64.0 / 72.0,
            0x72 => part.tremolo.speed = share / 64.0 / 72.0,
            0x73 => part.vibrato.delay = low as u32,
            0x74 => part.tremolo.delay = low as u32,
            _ => {}
        }
    }

    fn second(&mut self, i: usize, f: &mut Disc) -> Option<bool> {
        let mut op = self.byte(i)?;
        let mut forced = 0;
        match op {
            0..0x80 => {
                let (mode, force) = (self.byte(i)?, self.byte(i)?);
                let ticks = if mode & 7 == 0 { self.midi(i)? } else { 0 };
                self.second_note(i, op, force, ticks, mode, f);
                return Some(true);
            }
            0x80..=0x8F => {
                self.stop(i, op as usize & 7, 0);
                return Some(true);
            }
            0x90..=0x9F => {
                let flags = self.byte(i)?;
                forced = (0..=op & 7).filter(|k| flags << k & 128 != 0).map(|k| 3 << (k * 2)).sum();
                op = self.byte(i)?;
            }
            _ => {}
        }
        let (count, sizes) = match op {
            0xB1 => (3, 0),
            0xB3 => (4, 0x40),
            0xB8 | 0xD0 | 0xD6 | 0xD7 | 0xDB => (2, 0),
            0xB9 | 0xD8 | 0xE7 | 0xEA | 0xF8 => (2, 4),
            0xBA | 0xDA => (3, 0x10),
            0xBB => (3, 0x14),
            0xC1 | 0xC4 | 0xC8 | 0xE8 => (2, 8),
            0xC3 | 0xC7 | 0xED | 0xF3 => (1, 2),
            0xC9 | 0xCA => (2, 11),
            0xCB | 0xE0 | 0xE1 | 0xF4 | 0xF5 | 0xF9 => (1, 1),
            0xD1 | 0xD4 | 0xD5 => (2, 12),
            0xD9 => (3, 0x30),
            0xDC => (4, 0xE0),
            0xE9 => (5, 0x155),
            0xEC => (4, 0x55),
            0xB0 | 0xB2 | 0xB4 | 0xC2 | 0xC6 | 0xD2 | 0xD3 | 0xE2 | 0xE3 | 0xEB | 0xF1 => (1, 0),
            _ => (0, 0),
        };
        let a = self.arguments(i, count, sizes | forced)?;
        match op {
            0xB1 => self.second_note(i, a[1], a[2], 0, a[0] & 7 | (a[0] & 7 == 0) as u32, f),
            0xB2 => self.stop(i, a[0] as usize & 7, 0),
            0xB3 => self.second_note(i, a[1], a[2], a[3], a[0] & !7, f),
            0xB4 => self.part(i).last = self.key(i, a[0]),
            0xB8 | 0xBA => self.slide(i, a[0], Self::wide(a[1] & 255), a[2]),
            0xB9 | 0xBB => self.slide(i, a[0], a[1] as i16, a[2]),
            0xC1 => self.open(i, a[0], a[1]),
            0xC2 => self.dismiss(i, a[0]),
            0xC3 => self.call(i, a[0]),
            0xC4 if self.test(i, a[0]) => self.call(i, a[1]),
            0xC5 => self.back(i),
            0xC6 if self.test(i, a[0]) => self.back(i),
            0xC7 => self.jump(i, a[0]),
            0xC8 if self.test(i, a[0]) => self.jump(i, a[1]),
            0xC9 | 0xCA => {
                let to = self.peek(a[1], a[0], 3, 3)?;
                if op == 0xC9 { self.jump(i, to) } else { self.call(i, to) }
            }
            0xCB => self.mark(i, a[0] as u16),
            0xCC => self.repeat(i),
            0xD0 => {
                let value = self.part(i).ports[0][a[0] as usize & 15];
                self.set_second_reg(i, a[1], value as u32);
            }
            0xD1 => self.post(Some(i), true, a[0], a[1]),
            0xD4 => {
                let up = self.part(i).parent;
                self.post(up, false, a[0], a[1]);
            }
            0xD5 => {
                let kid = self.kid(i, a[0]);
                self.post(kid, false, a[0], a[1]);
            }
            0xD2 | 0xD3 => self.part(i).regs[3] = 0,
            0xD6 | 0xD7 => {
                let from = if op == 0xD6 { self.part(i).parent } else { self.kid(i, a[0]) };
                let value = from.and_then(|t| self.parts[t].as_ref()).map_or(0, |p| p.ports[1][a[0] as usize & 15]);
                self.set_second_reg(i, a[1], value as u32);
            }
            0xD8 => self.set_second_reg(i, a[0], a[1]),
            0xD9 | 0xDA => {
                let (old, value) = (self.second_reg(i, a[1])?, a[2]);
                let (target, new) = match a[0] {
                    0 => (a[1], value),
                    1 => (a[1], old.wrapping_add(value)),
                    2 => (a[1], old.wrapping_sub(value)),
                    3 => (3, old.wrapping_sub(value)),
                    4 => (0x21, old.wrapping_mul(value)),
                    5 => (a[1], old & value),
                    6 => (a[1], old | value),
                    7 => (a[1], old ^ value),
                    8 => (a[1], chance(&mut self.luck) % value.max(1)),
                    9 => (a[1], old.checked_shl(value).unwrap_or(0)),
                    10 => (a[1], old.checked_shr(value).unwrap_or(0)),
                    _ => return Some(true),
                };
                self.set_second_reg(i, target, new);
            }
            0xDB if a[0] == 11 => {
                let value = self.second_reg(i, a[1])?.wrapping_neg();
                self.set_second_reg(i, a[1], value);
            }
            0xDC => {
                let (size, bytes) = *[(1, 1), (2, 2), (3, 3), (4, 4), (1, 4)].get((a[0] as usize).checked_sub(12)?)?;
                let value = self.peek(a[2], a[3], size, bytes)?;
                self.set_second_reg(i, a[1], value);
            }
            0xE0 => self.part(0).tempo = a[0] as u16,
            0xE1 => [self.part(i).bank, self.part(i).program] = (a[0] as u16).to_be_bytes(),
            0xE2 => self.part(i).bank = a[0] as u8,
            0xE3 => self.part(i).program = a[0] as u8,
            0xF0 => self.part(i).wait = self.midi(i)?,
            0xF1 => self.part(i).wait = a[0],
            0xF9 => self.part(i).regs[3] = 0xFFFF,
            0xFD => while self.byte(i)? != 0 {},
            0xFF => return Some(false),
            _ => {}
        }
        Some(true)
    }

    /// Sans numéro, la note porte sa durée ; numérotée, elle attend qu'on la relâche.
    fn second_note(&mut self, i: usize, key: u32, force: u32, ticks: u32, mode: u32, f: &mut Disc) {
        let (key, force, slot) = (self.key(i, key), force.min(127) as u8, mode as usize & 7);
        if slot > 0 {
            return self.note(i, Note { slot, key, force, len: 0, sweep: None, tie: false }, f);
        }
        let (gate, tie) = (self.part(i).gate, mode & 0x40 != 0);
        let len = self.steps(ticks, gate);
        self.note(i, Note { slot, key, force, len: if tie { 0 } else { len }, sweep: (mode & 0x80 != 0).then_some(len), tie }, f);
        (self.part(i).wait, self.part(i).held) = (ticks, ticks == 0);
    }
}

fn load(f: &mut File, place: &Place) -> Option<Rc<Wave>> {
    let data = read(f, place.at, place.len)?;
    let mut pcm: Vec<i16> = match place.kind {
        0 => afc(data.chunks_exact(9)),
        1 => afc(data.chunks_exact(5)),
        2 => data.iter().map(|b| i16::from_be_bytes([*b, 0])).collect(),
        _ => data.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]])).collect(),
    };
    if place.count > 0 {
        pcm.truncate(place.count);
    }
    Wave::new(&pcm, place.turn).map(Rc::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un disque d'un seul instrument : une sinusoïde de 64 échantillons, qui vaut la touche 69 (500 Hz) à 32 kHz.
    fn tiny(second: bool, seq: &[u8]) -> (File, Set) {
        let path = std::env::temp_dir().join(format!("decompii-jaudio-{}-{second}-{:?}", std::process::id(), std::thread::current().id()));
        let pcm: Vec<u8> = (0..64).flat_map(|i| (((i as f64 / 64.0 * std::f64::consts::TAU).sin() * 20000.0) as i16).to_be_bytes()).collect();
        std::fs::write(&path, pcm).unwrap();
        let mut data = vec![0; 0x500];
        let mut put = |at: usize, words: &[u32]| words.iter().enumerate().for_each(|(i, w)| data[at + i * 4..at + i * 4 + 4].copy_from_slice(&w.to_be_bytes()));
        let one = 1f32.to_bits();
        put(0x24, &[0x400]); // l'instrument 0…
        put(0x408, &[one, one]);
        put(0x428, &[1, 0x440]); // … sa zone de touches…
        put(0x440, &[127 << 24, 1, 0x450]);
        put(0x450, &[127 << 24, 7, one, one]); // … et son échantillon, le numéro 7
        let place = Place { at: 0, len: 128, kind: 3, key: 69, rate: 32000.0, turn: Some((0, 64)), count: 64 };
        let tables = vec![Table { id: 0, waves: HashMap::from([(7, place)]) }];
        let set = Set { second, muted: None, banks: vec![Bank { id: 0, data, table: 0 }], tables, songs: vec![("test.bms".into(), seq.to_vec())] };
        let f = File::open(&path).unwrap();
        let _ = std::fs::remove_file(path);
        (f, set)
    }

    #[test]
    fn notes_sound_at_their_pitch() {
        // Une ligne qui boucle sur la touche 81 (une octave au-dessus), tenue une seconde (96 temps), dans chaque dialecte.
        let first = [0xC1, 0, 0, 0, 9, 0x88, 0xFF, 0xFF, 0xFF, 0xA4, 0x20, 0, 0xA4, 0x21, 0, 81, 8, 127, 100, 96, 0xC8, 0, 0, 0, 15];
        let second = [0xC1, 0, 0, 0, 9, 0xF0, 0x83, 0xFF, 0x7F, 0xE2, 0, 0xE3, 0, 81, 0, 127, 96, 0xC7, 0, 0, 13];
        for (dialect, seq) in [(false, &first[..]), (true, &second[..])] {
            let (mut f, set) = tiny(dialect, seq);
            let listed = set.list();
            assert_eq!((listed[0].1, listed[0].2 as f64), ("test", LOOPED + FADE), "{dialect}");
            let s = set.decode(&mut f, 0).unwrap();
            let left: Vec<f32> = s.samples.iter().step_by(2).skip(1000).take(RATE as usize / 2).copied().collect();
            let rises = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((499..=501).contains(&rises), "{dialect} : {rises}");
        }
    }

    #[test]
    fn damaged_songs_are_refused() {
        let mut luck = 7;
        for round in 0..40 {
            let seq: Vec<u8> = (0..300).map(|_| chance(&mut luck) as u8).collect();
            let (mut f, mut set) = tiny(round % 2 == 0, &seq);
            for _ in 0..round % 40 {
                let at = chance(&mut luck) as usize % set.banks[0].data.len();
                set.banks[0].data[at] = chance(&mut luck) as u8;
            }
            set.list();
            if round % 20 < 2 {
                set.decode(&mut f, 0); // ne doit ni paniquer ni boucler
            }
            assert!(rarc(&seq).is_none() && table(&seq, &[]).is_none_or(|t| t.waves.is_empty()));
        }
        assert_eq!(yaz0(b"Yaz0\0\0\0\x05\0\0\0\0\0\0\0\0\x80a\x20\0").unwrap(), b"aaaaa");
        assert!(yaz0(b"Yaz0\0\0\0\x05\0\0\0\0\0\0\0\0\x00\x20\0").is_none());
    }
}
