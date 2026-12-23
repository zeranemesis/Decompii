//! La musique jouée note à note par les jeux 3DS : des partitions (CSEQ), des instruments (CBNK) et leurs échantillons
//! (CWAR), rangés dans un recueil (BCSAR). Écrit d'après le comportement décrit par la décompilation de la même
//! bibliothèque sur Wii (NW4R).
//! L'écho est une réverbération ordinaire : le jeu règle la sienne dans son code. shortcut: pas de filtre biquad (NW4C), à
//! ajouter si un morceau en dépend.
use crate::{
    music::{Sound, dsp, le32, read},
    synth::{FADE, Head, LONGEST, LOOPED, RATE, Reverb, STEP, Wave, finish},
};
use std::{collections::{HashMap, HashSet}, f64::consts::TAU, fs::File, rc::Rc};

/// Garde-fous contre un fichier abîmé.
const BUDGET: u32 = 2_000_000;
const VOICES: usize = 64;
const BIGGEST: u64 = 16 << 20;
/// Moins de notes, c'est un bruitage.
const NOTES: usize = 24;
/// Un tour plus court aussi, même répété (un moteur, une alarme).
const TURN: f64 = 8.0;
/// Le silence, en dixièmes de décibel.
const SILENCE: f64 = -904.0;

/// Ce qui reste de l'écart au plein volume après une milliseconde d'attaque, en dix-millionièmes.
#[rustfmt::skip]
const ATTACK: [u32; 128] = [
    9992175, 9984326, 9976452, 9968553, 9960629, 9952679, 9944704, 9936704, 9928677, 9920625, 9912546, 9904441, 9896309,
    9888151, 9879965, 9871752, 9863512, 9855244, 9846949, 9838625, 9830273, 9821893, 9813483, 9805045, 9796578, 9788081,
    9779555, 9770999, 9762413, 9753797, 9745150, 9736472, 9727763, 9719023, 9710251, 9701448, 9692612, 9683744, 9674844,
    9665910, 9656944, 9647944, 9638910, 9629842, 9620740, 9611604, 9602433, 9593226, 9583984, 9574706, 9565392, 9556042,
    9546655, 9537231, 9527769, 9518270, 9508732, 9499157, 9489542, 9479888, 9470195, 9460462, 9450689, 9440875, 9431020,
    9421124, 9411186, 9401206, 9391184, 9381118, 9371009, 9360856, 9350659, 9340417, 9330131, 9319798, 9309420, 9298995,
    9288523, 9278004, 9267436, 9256821, 9246156, 9235442, 9224678, 9213864, 9202998, 9192081, 9181112, 9170091, 9159016,
    9147887, 9136703, 9125465, 9114171, 9102821, 9091414, 9079949, 9068427, 9056845, 9045204, 9033502, 9021740, 9009916,
    8998029, 8986080, 8974066, 8961988, 8949844, 8900599, 8824622, 8759247, 8691861, 8636406, 8535788, 8430189, 8286135,
    8149099, 8002172, 7780663, 7554750, 7242125, 6828239, 6329169, 5592135, 4551411, 3298770, 0,
];

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

/// Une adresse est comptée depuis le début de ce qui la contient.
fn link(b: &[u8], base: usize, at: usize) -> Option<usize> {
    base.checked_add(le32(b, at.checked_add(4)?)? as usize).filter(|p| *p < b.len())
}

/// Le énième élément d'un tableau d'adresses.
fn item(b: &[u8], table: usize, i: usize) -> Option<usize> {
    (i < le32(b, table)? as usize).then(|| link(b, table, table + 4 + i * 8))?
}

/// Le corps de la énième partie d'un fichier.
fn part(b: &[u8], i: usize) -> Option<&[u8]> {
    b.get((le32(b, 0x18 + i * 12)? as usize).checked_add(8)?..)
}

/// Un recueil.
pub struct Set {
    info: Vec<u8>,
    names: Vec<u8>,
    /// Où commencent les fichiers.
    data: u64,
    /// Ceux qui ne sont rangés que dans un groupe : position, taille.
    grouped: HashMap<u32, (u64, u64)>,
}

impl Set {
    pub fn open(f: &mut File, at: u64) -> Option<Set> {
        let head = read(f, at, 0x40).filter(|h| h.starts_with(b"CSAR\xFF\xFE"))?;
        let mut body = |i: usize| read(f, at + le32(&head, 0x18 + i * 12)? as u64 + 8, (le32(&head, 0x1C + i * 12)? as u64).min(BIGGEST));
        let (names, info) = (body(0)?, body(1)?);
        let mut set = Set { info, names, data: at + le32(&head, 0x30)? as u64 + 8, grouped: HashMap::new() };
        let groups = set.section(0x2105)?;
        for i in 0..le32(&set.info, groups)?.min(4096) as usize {
            let Some((start, _)) = item(&set.info, groups, i).and_then(|g| set.place(le32(&set.info, g)?)) else { continue };
            let Some(head) = read(f, start, 0x40).filter(|h| h.starts_with(b"CGRP")) else { continue };
            let [list, size, data] = [0x18, 0x1C, 0x24].map(|p| le32(&head, p).unwrap_or(0) as u64);
            let Some(list) = read(f, start + list + 8, size.min(BIGGEST)) else { continue };
            for p in (0..le32(&list, 0).unwrap_or(0) as usize).map_while(|i| item(&list, 0, i)) {
                if let (Some(id), Some(0x1F00), Some(from), Some(len)) = (le32(&list, p), le16(&list, p + 4), le32(&list, p + 8), le32(&list, p + 12)) {
                    set.grouped.insert(id, (start + data + 8 + from as u64, len as u64));
                }
            }
        }
        Some(set)
    }

    fn section(&self, kind: u16) -> Option<usize> {
        (0..8).map(|i| i * 8).find(|p| le16(&self.info, *p) == Some(kind)).and_then(|p| link(&self.info, 0, p))
    }

    /// Position et taille d'un fichier du recueil ; `None` : il est ailleurs.
    fn place(&self, id: u32) -> Option<(u64, u64)> {
        let b = &self.info;
        let e = item(b, self.section(0x2106)?, id as usize)?;
        let inside = || {
            let p = link(b, e, e).filter(|_| le16(b, e) == Some(0x220C))?;
            Some((le32(b, p + 4)?, le32(b, p + 8)?)).filter(|(from, _)| *from != u32::MAX)
        };
        inside().map(|(from, len)| (self.data + from as u64, len as u64)).or_else(|| self.grouped.get(&id).copied())
    }

    /// Le fichier d'un instrumentarium ou d'un lot d'échantillons.
    fn home(&self, kind: u16, id: u32) -> Option<(u64, u64)> {
        let e = item(&self.info, self.section(kind)?, (id & 0xFF_FFFF) as usize)?;
        self.place(le32(&self.info, e)?)
    }

    fn name(&self, i: u32) -> Option<String> {
        let table = link(&self.names, 0, 0)?;
        let at = (i < le32(&self.names, table)?).then(|| link(&self.names, table, table + 4 + i as usize * 12))??;
        Some(self.names[at..].iter().take_while(|b| **b != 0).map(|b| *b as char).collect())
    }

    fn song(&self, f: &mut File, sound: usize) -> Option<Song> {
        let b = &self.info;
        let e = item(b, self.section(0x2100)?, sound)?;
        let s = link(b, e, e + 12).filter(|_| le16(b, e + 12) == Some(0x2203))?;
        let name = self.name(le32(b, e + 24).filter(|_| b[e + 20] & 1 != 0).unwrap_or(u32::MAX));
        let (at, len) = self.place(le32(b, e)?)?;
        let file = read(f, at, len.min(BIGGEST)).filter(|b| b.starts_with(b"CSEQ"))?;
        let list = link(b, s, s)?;
        let mut bank = |i: usize| {
            let (at, len) = self.home(0x2101, le32(b, list + 4 + i * 4)?)?;
            let file = read(f, at, len.min(BIGGEST)).filter(|b| b.starts_with(b"CBNK"))?;
            Some(Bank(part(&file, 0)?.to_vec()))
        };
        let banks = (0..le32(b, list)?.min(4) as usize).map(&mut bank).collect();
        let start = if le32(b, s + 12)? & 1 != 0 { le32(b, s + 16)? as usize } else { 0 };
        Some(Song { name, code: part(&file, 0)?.to_vec(), start, banks })
    }

    /// Rang, nom et durée des musiques.
    pub fn list(&self, f: &mut File) -> Vec<(usize, Option<String>, u32)> {
        let count = self.section(0x2100).and_then(|t| le32(&self.info, t)).unwrap_or(0).min(20_000) as usize;
        let mut known = HashSet::new();
        let song = |i: usize| {
            let song = self.song(f, i)?;
            let mut player = Player::new(&song);
            let (end, looped) = player.length();
            let noise = song.name.as_deref().unwrap_or_default().split('_').any(|w| ["SE", "SFX", "ME", "VOICE"].contains(&w.to_uppercase().as_str()));
            let music = !noise && player.notes >= NOTES && end >= TURN && player.now >= TURN * 1000.0;
            // Le même morceau porte parfois un nom par mode de jeu.
            (music && known.insert((song.code, song.start))).then(|| (i, song.name, (end + if looped { FADE } else { 0.0 }).min(LONGEST) as u32))
        };
        (0..count).filter_map(song).collect()
    }

    pub fn decode(&self, f: &mut File, sound: usize) -> Option<Sound> {
        let song = self.song(f, sound)?;
        let (end, looped) = Player::new(&song).length();
        // Même finie, une note peut traîner : une percussion qui tourne en rond ne s'éteint jamais.
        let end = (end + if looped { FADE } else { 2.0 * FADE }).min(LONGEST);
        let mut player = Player::new(&song);
        player.source = Some((self, f));
        let (mut out, mut ticks) = (vec![], 1.0);
        let ms = STEP as f64 * 1000.0 / RATE as f64;
        while player.now < end * 1000.0 && player.budget > 0 && !(player.over() && player.voices.is_empty()) {
            while ticks >= 1.0 && player.budget > 0 {
                player.tick();
                ticks -= 1.0;
            }
            let from = out.len();
            out.resize(from + STEP * 2, 0.0);
            player.render(ms, &mut out[from..]);
            ticks += player.pace() * ms;
            player.now += ms;
        }
        finish(out, (player.now >= end * 1000.0).then_some(end - FADE))
    }

    /// Une voie par oreille, et la fréquence.
    fn wave(&self, f: &mut File, (archive, index): (u32, u32)) -> Option<(Vec<Rc<Wave>>, u32)> {
        let (at, _) = self.home(0x2103, archive)?;
        let head = read(f, at, 0x40).filter(|h| h.starts_with(b"CWAR"))?;
        let entry = read(f, at + le32(&head, 0x18)? as u64 + 12 + index as u64 * 12, 12)?;
        let b = read(f, at + le32(&head, 0x24)? as u64 + 8 + le32(&entry, 4)? as u64, (le32(&entry, 8)? as u64).min(BIGGEST))?;
        let (pcm, rate, turn) = cwav(&b)?;
        let ears: Vec<_> = pcm.iter().filter_map(|p| Wave::new(p, turn).map(Rc::new)).collect();
        (!ears.is_empty()).then_some((ears, rate))
    }
}

/// Un son CWAV : ses deux premières voies, sa fréquence, et sa boucle.
pub fn cwav(b: &[u8]) -> Option<(Vec<Vec<i16>>, u32, Option<(usize, usize)>)> {
    let (info, data) = (part(b, 0).filter(|_| b.starts_with(b"CWAV"))?, part(b, 1)?);
    let [rate, from, end] = [4, 8, 12].map(|p| le32(info, p).unwrap_or(0));
    let turn = (*info.get(1)? != 0).then_some((from as usize, end as usize));
    let ear = |i: usize| {
        let channel = item(info, 20, i)?;
        let body = data.get(le32(info, channel + 4)? as usize..)?;
        let count = (end as usize).min(body.len() * 2);
        Some(match info[0] {
            0 => body.iter().take(count).map(|b| i16::from_be_bytes([*b, 0])).collect(),
            1 => body.chunks_exact(2).take(count).map(|c| i16::from_le_bytes([c[0], c[1]])).collect(),
            2 => {
                let table = link(info, channel, channel + 8)?;
                let mut coefs = [0; 16];
                for (i, c) in coefs.iter_mut().enumerate() {
                    *c = le16(info, table + i * 2)? as i16;
                }
                dsp(body, &coefs, count)
            }
            _ => return None,
        })
    };
    let ears: Vec<Vec<i16>> = (0..le32(info, 20)?.min(2) as usize).filter_map(ear).collect();
    (!ears.is_empty() && rate > 0).then_some((ears, rate, turn))
}

struct Song {
    /// Certains jeux les ont effacés.
    name: Option<String>,
    code: Vec<u8>,
    start: usize,
    banks: Vec<Option<Bank>>,
}

struct Bank(Vec<u8>);

/// Ce qu'un instrument joue pour cette touche, à cette force.
struct Region {
    wave: (u32, u32),
    root: u8,
    volume: f64,
    pan: f64,
    tune: f64,
    /// La touche relâchée ne l'arrête pas (percussions).
    stays: bool,
    group: u8,
    /// Attaque, chute, tenue, maintien, relâche.
    envelope: [u8; 5],
}

impl Bank {
    fn region(&self, program: usize, key: u8, force: u8) -> Option<Region> {
        let b = &self.0;
        // Pour toutes les valeurs, par tranches, ou une par une.
        let pick = |base: usize, value: u8| {
            let t = link(b, base, base)?;
            match le16(b, base)? {
                0x6000 => link(b, t, t),
                0x6001 => {
                    let count = le32(b, t)?.min(128) as usize;
                    let i = b.get(t + 4..t + 4 + count)?.iter().position(|top| value <= *top)?;
                    link(b, t, t + 4 + count.next_multiple_of(4) + i * 8)
                }
                0x6002 => {
                    let i = value.checked_sub(b[t]).filter(|_| b.get(t + 1).is_some_and(|top| value <= *top))?;
                    link(b, t, t + 4 + i as usize * 8)
                }
                _ => None,
            }
        };
        let r = pick(pick(item(b, link(b, 0, 8)?, program)?, key)?, force)?;
        let wave = link(b, 0, 0)? + 4 + (le32(b, r)? as usize).min(b.len()) * 8;
        let flags = le32(b, r + 4)?;
        let option = |bit: u32| (flags >> bit & 1 != 0).then(|| le32(b, r + 8 + (flags & ((1 << bit) - 1)).count_ones() as usize * 4))?;
        let envelope = option(9).and_then(|p| {
            let p = r.checked_add(p as usize)?;
            b.get(link(b, p, p)?..)?.get(..5)?.try_into().ok()
        });
        let [stays, group, ..] = option(4).unwrap_or(0).to_le_bytes();
        Some(Region {
            wave: (le32(b, wave)?, le32(b, wave + 4)?),
            root: option(0).unwrap_or(60) as u8,
            volume: option(1).unwrap_or(127) as u8 as f64 / 127.0,
            pan: (option(2).unwrap_or(64) as u8 as f64 - 64.0) / 63.0,
            tune: option(3).map_or(1.0, |v| f32::from_bits(v) as f64),
            stays: stays != 0,
            group,
            envelope: envelope.unwrap_or([127, 127, 127, 0, 127]),
        })
    }
}

#[derive(PartialEq)]
enum Phase {
    Attack,
    Hold,
    Decay,
    Release,
}

struct Envelope {
    /// Attaque, chute, tenue, maintien, relâche.
    curve: [u8; 5],
    phase: Phase,
    /// En dixièmes de décibel.
    level: f64,
    held: f64,
}

/// Chute ou relâche, en dixièmes de décibel par milliseconde.
fn fall(speed: u8) -> f64 {
    match speed {
        127.. => 65535.0,
        126 => 24.0,
        50.. => 12.0 / (126 - speed) as f64,
        _ => (speed * 2 + 1) as f64 / 640.0,
    }
}

impl Envelope {
    /// Avance de `ms` et rend le volume ; `None` : la note est éteinte.
    fn advance(&mut self, ms: f64) -> Option<f64> {
        let [attack, decay, sustain, hold, release] = self.curve;
        match self.phase {
            Phase::Attack => {
                self.level *= (ATTACK[attack as usize & 127] as f64 / 1e7).powf(ms);
                if self.level > -1.0 / 32.0 {
                    (self.level, self.phase) = (0.0, Phase::Hold);
                }
            }
            Phase::Hold => {
                self.held += ms;
                if self.held >= (hold as f64 + 1.0).powi(2) / 4.0 {
                    self.phase = Phase::Decay;
                }
            }
            Phase::Decay => {
                let floor = (400.0 * (sustain as f64 / 127.0).log10()).max(-723.0);
                self.level = (self.level - fall(decay) * ms).max(floor);
            }
            Phase::Release => self.level -= fall(release) * ms,
        }
        (self.phase != Phase::Release || self.level > SILENCE).then(|| 10f64.powf(self.level.max(SILENCE) / 200.0))
    }
}

/// Une commande qui glisse vers sa valeur : numéro, but, pas, battements restants.
struct Slide(usize, f64, f64, i32);

struct Track {
    at: usize,
    open: bool,
    wait: i32,
    /// Attend que la note s'éteigne.
    tail: bool,
    program: usize,
    /// La dernière valeur de chaque commande.
    set: [f64; 256],
    slides: Vec<Slide>,
    /// La touche d'où part le portamento.
    porta: f64,
    vars: [i16; 16],
    yes: bool,
    /// Retour, et tours restants.
    stack: Vec<(usize, u8)>,
    /// Quand chaque commande a été lue la première fois ; la boucle : début, fin.
    seen: HashMap<usize, f64>,
    turn: Option<(f64, f64)>,
}

impl Track {
    fn new(at: usize, open: bool) -> Track {
        let mut set = [0.0; 256];
        for (command, value) in [(0xB1, 255.0), (0xC0, 64.0), (0xC1, 127.0), (0xC5, 2.0), (0xC7, 1.0), (0xCB, 16.0), (0xCD, 1.0), (0xD5, 127.0), (0xD8, 64.0), (0xDB, 127.0), (0xDC, 64.0)] {
            set[command] = value;
        }
        set[0xD0..0xD4].fill(255.0);
        Track { at, open, wait: 0, tail: false, program: 0, set, slides: vec![], porta: 60.0, vars: [-1; 16], yes: true, stack: vec![], seen: HashMap::new(), turn: None }
    }
}

struct Voice {
    track: usize,
    key: f64,
    force: f64,
    /// Battements avant de relâcher la touche ; négatif : jamais.
    left: i32,
    region: Region,
    ears: Vec<(Rc<Wave>, Head)>,
    rate: f64,
    envelope: Envelope,
    /// Écart de hauteur au départ, durée et temps passé ; en battements si `beats`, sinon en ms.
    sweep: (f64, f64, f64),
    beats: bool,
    /// Âge en ms, pour le vibrato.
    age: f64,
    /// Ce que le filtre passe-bas a laissé, par oreille.
    low: [f32; 2],
}

/// Comment lire la valeur d'une commande.
#[derive(Clone, Copy)]
enum Arg {
    Byte,
    Word,
    Long,
    Random,
    Variable,
}

struct Player<'a> {
    song: &'a Song,
    /// `None` : on ne mesure que la durée.
    source: Option<(&'a Set, &'a mut File)>,
    waves: HashMap<(u32, u32), Option<(Vec<Rc<Wave>>, u32)>>,
    tracks: Vec<Track>,
    voices: Vec<Voice>,
    tempo: f64,
    base: f64,
    volume: f64,
    vars: [i16; 32],
    luck: u32,
    /// Temps écoulé, en ms.
    now: f64,
    /// Nombre de notes, début et fin de la dernière.
    notes: usize,
    began: f64,
    last: f64,
    budget: u32,
    room: Reverb,
    /// Une note, puis ce qui part vers l'effet, avant d'être mêlés.
    note: Vec<f32>,
    send: Vec<f32>,
}

impl<'a> Player<'a> {
    fn new(song: &'a Song) -> Player<'a> {
        let tracks = (0..16).map(|i| Track::new(song.start, i == 0)).collect();
        Player { song, source: None, waves: HashMap::new(), tracks, voices: vec![], tempo: 120.0, base: 48.0, volume: 127.0, vars: [-1; 32], luck: 0x1234_5678, now: 0.0, notes: 0, began: 0.0, last: 0.0, budget: BUDGET, room: Reverb::default(), note: vec![], send: vec![] }
    }

    /// Battements par milliseconde.
    fn pace(&self) -> f64 {
        self.tempo.max(0.0) * self.base / 60_000.0
    }

    fn over(&self) -> bool {
        self.tracks.iter().all(|t| !t.open)
    }

    /// Joue le premier tour en silence ; rend la durée, et si le morceau tourne en rond.
    fn length(&mut self) -> (f64, bool) {
        while self.budget > 0 && self.now < LONGEST * 1000.0 && self.pace() > 0.0 {
            self.tick();
            if self.tracks.iter().all(|t| !t.open || t.turn.is_some()) {
                break;
            }
            self.now += 1.0 / self.pace();
        }
        // Une boucle sans note n'est qu'une attente après la fin.
        let turns = || self.tracks.iter().filter_map(|t| t.turn).filter(|t| self.began >= t.0);
        let Some(mut end) = turns().map(|t| t.1).reduce(f64::max) else { return (self.last / 1000.0, false) };
        let tour = turns().map(|t| t.1 - t.0).fold(1.0, f64::max);
        while end < LOOPED * 1000.0 {
            end += tour;
        }
        (end / 1000.0, true)
    }

    fn tick(&mut self) {
        for i in 0..self.tracks.len() {
            // Une piste finie laisse ses dernières notes s'éteindre à leur heure.
            let held = self.tracks[i].open && self.tracks[i].set[0xDF] >= 64.0;
            for v in self.voices.iter_mut().filter(|v| v.track == i) {
                v.left -= (v.left > 0) as i32;
                v.sweep.2 += v.beats as i32 as f64;
                if v.left == 0 && !held && !v.region.stays {
                    v.envelope.phase = Phase::Release;
                }
            }
            let t = &mut self.tracks[i];
            for s in &mut t.slides {
                s.3 -= 1;
                t.set[s.0] = if s.3 <= 0 { s.1 } else { t.set[s.0] + s.2 };
            }
            t.slides.retain(|s| s.3 > 0);
            if !t.open || t.tail && self.voices.iter().any(|v| v.track == i) {
                continue;
            }
            t.tail = false;
            t.wait -= (t.wait > 0) as i32;
            while self.tracks[i].open && self.tracks[i].wait == 0 && !self.tracks[i].tail {
                if self.budget == 0 || self.step(i).is_none() {
                    self.tracks[i].open = false;
                }
            }
        }
    }

    fn byte(&mut self, i: usize) -> Option<u8> {
        let t = &mut self.tracks[i];
        t.at += 1;
        self.song.code.get(t.at - 1).copied()
    }

    fn big(&mut self, i: usize, bytes: usize) -> Option<usize> {
        (0..bytes).try_fold(0, |v, _| Some(v << 8 | self.byte(i)? as usize))
    }

    fn random(&mut self, low: i32, high: i32) -> i32 {
        self.luck = self.luck.wrapping_mul(0x19_660D).wrapping_add(0x3C6E_F35F);
        low + (((self.luck >> 16) as i64 * (high as i64 - low as i64 + 1)) >> 16) as i32
    }

    /// Trois jeux de seize variables : du morceau, du jeu et de la piste.
    fn var(&mut self, i: usize, n: usize) -> Option<&mut i16> {
        if n < 32 { self.vars.get_mut(n) } else { self.tracks[i].vars.get_mut(n - 32) }
    }

    fn arg(&mut self, i: usize, kind: Arg) -> Option<i32> {
        Some(match kind {
            Arg::Byte => self.byte(i)? as i32,
            Arg::Word => self.big(i, 2)? as i16 as i32,
            Arg::Long => {
                let mut v = 0i32;
                loop {
                    let b = self.byte(i)? as i32;
                    v = v << 7 | b & 127;
                    if b < 128 {
                        break v;
                    }
                }
            }
            Arg::Random => {
                let (low, high) = (self.big(i, 2)? as i16, self.big(i, 2)? as i16);
                self.random(low as i32, high as i32)
            }
            Arg::Variable => {
                let n = self.byte(i)? as usize;
                *self.var(i, n)? as i32
            }
        })
    }

    /// Lit une commande ; `None` : la piste est finie.
    fn step(&mut self, i: usize) -> Option<()> {
        self.budget -= 1;
        let (from, now) = (self.tracks[i].at, self.now);
        if self.source.is_none() {
            self.tracks[i].seen.entry(from).or_insert(now);
        }
        let (mut command, mut go, mut value, mut time) = (self.byte(i)?, true, None, None);
        loop {
            match command {
                0xA0 => value = Some(Arg::Random),
                0xA1 => value = Some(Arg::Variable),
                0xA2 => go = self.tracks[i].yes,
                0xA3 => time = Some(Arg::Word),
                0xA4 => time = Some(Arg::Random),
                0xA5 => time = Some(Arg::Variable),
                _ => break,
            }
            command = self.byte(i)?;
        }
        match command {
            0..0x80 => {
                let force = self.byte(i)?;
                let length = self.arg(i, value.unwrap_or(Arg::Long))?.max(0);
                if go {
                    self.note(i, command, force, length);
                    let t = &mut self.tracks[i];
                    if t.set[0xC7] != 0.0 {
                        (t.wait, t.tail) = (length, length == 0);
                    }
                }
            }
            0x80 | 0x81 => {
                let v = self.arg(i, value.unwrap_or(Arg::Long))?.max(0);
                let t = &mut self.tracks[i];
                match command {
                    0x80 if go => t.wait = v,
                    0x81 if go => t.program = v as usize,
                    _ => {}
                }
            }
            0x88 => {
                let (track, at) = (self.byte(i)? as usize, self.big(i, 3)?);
                if go && track != i && track < self.tracks.len() {
                    self.tracks[track] = Track::new(at, true);
                }
            }
            0x89 => {
                let at = self.big(i, 3)?;
                if go {
                    self.turned(i, at);
                    self.tracks[i].at = at;
                }
            }
            0x8A => {
                let at = self.big(i, 3)?;
                let t = &mut self.tracks[i];
                if go && t.stack.len() < 10 {
                    t.stack.push((t.at, 1));
                    t.at = at;
                }
            }
            0xB0..0xF0 => {
                let v = self.arg(i, value.unwrap_or(if command < 0xE0 { Arg::Byte } else { Arg::Word }))?;
                let time = time.map_or(Some(0), |t| self.arg(i, t))?;
                if go {
                    // Transposition et hauteur descendent aussi.
                    let v = match command {
                        0xC3 | 0xC4 => v as i8 as f64,
                        0xE0.. => v as i16 as f64,
                        _ => v as u8 as f64,
                    };
                    self.set(i, command, v, time);
                }
            }
            0xF0 => {
                let more = self.byte(i)?;
                let n = if (0x80..0xA0).contains(&more) { Some(self.byte(i)? as usize) } else { None };
                let v = self.arg(i, value.unwrap_or(if (0xA0..0xE0).contains(&more) { Arg::Byte } else { Arg::Word }))?;
                if let Some(n) = n.filter(|_| go) {
                    self.compute(i, more, n, v as i16);
                }
            }
            0xFB if go => self.tracks[i].set[0xD0..0xD4].fill(255.0),
            0xFC if go => {
                let t = &mut self.tracks[i];
                if let Some((at, left)) = t.stack.pop().filter(|s| s.1 != 1) {
                    t.stack.push((at, left.saturating_sub(1)));
                    t.at = at;
                    if left == 0 {
                        self.turned(i, at);
                    }
                }
            }
            0xFD if go => {
                let t = &mut self.tracks[i];
                t.at = t.stack.pop().map_or(t.at, |s| s.0);
            }
            0xFE => _ = self.big(i, 2)?,
            0xFF if go => return None,
            _ => {}
        }
        Some(())
    }

    /// La piste retourne à `at` : si elle en vient, elle tourne en rond.
    fn turned(&mut self, i: usize, at: usize) {
        let (t, now) = (&mut self.tracks[i], self.now);
        if let Some(from) = t.seen.get(&at).filter(|from| **from < now) {
            t.turn.get_or_insert((*from, now));
        }
    }

    fn set(&mut self, i: usize, command: u8, v: f64, time: i32) {
        let t = &mut self.tracks[i];
        match command {
            0xB0 => self.base = v,
            0xC2 => self.volume = v,
            0xE1 => self.tempo = v,
            0xD4 => {
                if t.stack.len() < 10 {
                    t.stack.push((t.at, v as u8));
                }
            }
            _ => {
                let n = command as usize;
                t.slides.retain(|s| s.0 != n);
                if time > 0 {
                    t.slides.push(Slide(n, v, (v - t.set[n]) / time as f64, time));
                } else {
                    t.set[n] = v;
                }
                if command == 0xC9 {
                    (t.porta, t.set[0xCE]) = (v + t.set[0xC3], 1.0);
                }
                // Une liaison, ou le silence, lâche les notes en cours.
                if command == 0xC8 || command == 0xDD && (1.0..3.0).contains(&v) {
                    self.voices.iter_mut().filter(|o| o.track == i).for_each(|o| o.envelope.phase = Phase::Release);
                }
            }
        }
    }

    fn compute(&mut self, i: usize, what: u8, n: usize, v: i16) {
        let dice = if what == 0x86 { self.random(0, v.unsigned_abs() as i32) as i16 } else { 0 };
        let Some(var) = self.var(i, n) else { return };
        let (old, shift) = (*var, v.unsigned_abs().min(15) as u32);
        *var = match what {
            0x80 => v,
            0x81 => old.wrapping_add(v),
            0x82 => old.wrapping_sub(v),
            0x83 => old.wrapping_mul(v),
            0x84 if v != 0 => old.wrapping_div(v),
            0x85 if v >= 0 => old << shift,
            0x85 => old >> shift,
            0x86 => dice.wrapping_mul(v.signum()),
            0x87 => old & v,
            0x88 => old | v,
            0x89 => old ^ v,
            0x8A => !v,
            0x8B if v != 0 => old.wrapping_rem(v),
            _ => old,
        };
        self.tracks[i].yes = match what {
            0x90 => old == v,
            0x91 => old >= v,
            0x92 => old > v,
            0x93 => old <= v,
            0x94 => old < v,
            0x95 => old != v,
            _ => return,
        };
    }

    fn note(&mut self, i: usize, key: u8, force: u8, length: i32) {
        let t = &mut self.tracks[i];
        let key = (key as f64 + t.set[0xC3]).clamp(0.0, 127.0);
        if t.set[0xDD] != 0.0 {
            return;
        }
        let strength = (force as f64 / 127.0).powi(2);
        let tied = t.set[0xC8] != 0.0;
        if tied && let Some(v) = self.voices.iter_mut().rev().find(|v| v.track == i && v.envelope.phase != Phase::Release) {
            (v.key, v.force) = (key, strength);
            t.porta = key;
            return;
        }
        let bank = self.song.banks.get(t.set[0xB6] as usize).and_then(Option::as_ref);
        let Some(mut region) = bank.and_then(|b| b.region(t.program, key as u8, force)) else { return };
        (self.notes, self.began) = (self.notes + 1, self.now);
        self.last = self.last.max(self.now + length as f64 * 60_000.0 / (self.tempo * self.base).max(1.0));
        for (part, command) in [0xD0, 0xD1, 0xD2, 0xB1, 0xD3].into_iter().enumerate() {
            if t.set[command] < 255.0 {
                region.envelope[part] = t.set[command] as u8;
            }
        }
        let sweep = t.set[0xE3] / 32.0 + if t.set[0xCE] != 0.0 { t.porta - key } else { 0.0 };
        t.porta = key;
        // Le glissement dure la note, ou un temps réglé, plus long pour un grand écart.
        let beats = t.set[0xCF] == 0.0;
        let span = if beats { length as f64 } else { t.set[0xCF].powi(2) * sweep.abs() / 32.0 * 5.0 };
        let Some((set, file)) = &mut self.source else { return };
        let wave = self.waves.entry(region.wave).or_insert_with(|| set.wave(file, region.wave));
        let Some((ears, rate)) = wave.as_ref().filter(|_| self.voices.len() < VOICES) else { return };
        // Une cymbale ouverte se tait quand on la ferme.
        self.voices.iter_mut().filter(|o| region.group != 0 && o.track == i && o.region.group == region.group).for_each(|o| o.envelope.phase = Phase::Release);
        self.voices.push(Voice {
            track: i,
            key,
            force: strength,
            left: if tied || length == 0 { -1 } else { length },
            ears: ears.iter().map(|w| (w.clone(), Head::default())).collect(),
            rate: *rate as f64 / RATE as f64 * region.tune,
            envelope: Envelope { curve: region.envelope, phase: Phase::Attack, level: SILENCE, held: 0.0 },
            region,
            sweep: (sweep, span, 0.0),
            beats,
            age: 0.0,
            low: [0.0; 2],
        });
    }

    fn render(&mut self, ms: f64, out: &mut [f32]) {
        let (tracks, main) = (&self.tracks, (self.volume / 127.0).powi(2));
        let (note, send) = (&mut self.note, &mut self.send);
        send.clear();
        send.resize(out.len(), 0.0);
        self.voices.retain_mut(|v| {
            let set = &tracks[v.track].set;
            let Some(mut level) = v.envelope.advance(ms) else { return false };
            let late = (v.age - set[0xE0] * 5.0).max(0.0) / 1000.0;
            let swing = (TAU * late * set[0xCB] * 100.0 / 256.0).sin() * set[0xCA] / 128.0 * set[0xCD];
            let mut pan = v.region.pan + (set[0xC0] + set[0xDC] - 128.0) / 63.0;
            let mut key = v.key - v.region.root as f64 + set[0xC4] / 128.0 * set[0xC5];
            if v.sweep.2 < v.sweep.1 {
                key += v.sweep.0 * (1.0 - v.sweep.2 / v.sweep.1);
            }
            match set[0xCC] as u8 {
                0 => key += swing,
                1 => level *= 10f64.powf(swing * 6.0 / 20.0),
                _ => pan += swing,
            }
            level *= v.force * v.region.volume * (set[0xC1] / 127.0 * set[0xD5] / 127.0).powi(2) * main;
            let pan = (pan.clamp(-1.0, 1.0) + 1.0) / 2.0;
            let goal = [((1.0 - pan).sqrt() * level) as f32, (pan.sqrt() * level) as f32];
            let step = v.rate * (key / 12.0).exp2();
            v.age += ms;
            v.sweep.2 += if v.beats { 0.0 } else { ms };
            let both = v.ears.len() > 1;
            note.clear();
            note.resize(out.len(), 0.0);
            let going = v.ears.iter_mut().enumerate().fold(false, |going, (ear, (wave, head))| {
                let goal = [0, 1].map(|e| if both && e != ear { 0.0 } else { goal[e] });
                head.mix(wave, step, goal, note) || going
            });
            // Passe-bas : 64 laisse tout passer, chaque cran plus bas ferme d'un huitième d'octave.
            let cutoff = 16_000.0 * ((set[0xD8] - 64.0) / 8.0).min(0.0).exp2();
            let keep = if cutoff < 15_000.0 { (-TAU * cutoff / RATE as f64).exp() as f32 } else { 0.0 };
            let (dry, wet) = ((set[0xDB] / 127.0) as f32, (set[0xD9] / 127.0) as f32);
            for (i, (o, s)) in out.iter_mut().zip(send.iter_mut()).enumerate() {
                let low = &mut v.low[i % 2];
                *low = note[i] + (*low - note[i]) * keep;
                *o += *low * dry;
                *s += *low * wet;
            }
            going
        });
        self.room.add(&self.send, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[u32]) -> Vec<u8> {
        all.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// Des adresses, comptées depuis `head`, puis ce qu'elles montrent.
    fn refs(head: &[u32], all: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let (mut out, mut tail) = (words(head), vec![]);
        for (kind, body) in all {
            out.extend(words(&[*kind, (head.len() * 4 + all.len() * 8 + tail.len()) as u32]));
            tail.extend(body);
            tail.resize(tail.len().next_multiple_of(4), 0);
        }
        [out, tail].concat()
    }

    fn file(magic: &[u8], parts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = [magic, b"\xFF\xFE"].concat();
        out.resize(0x40, 0);
        for (i, p) in parts.iter().enumerate() {
            let place = words(&[out.len() as u32, p.len() as u32 + 8]);
            out[0x18 + i * 12..0x20 + i * 12].copy_from_slice(&place);
            out.extend([&[0; 8], &p[..]].concat());
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }

    /// Une sinusoïde de 64 échantillons vaut la touche 69 (500 Hz) ; la partition joue 24 fois la touche 81, une octave
    /// au-dessus, une demi-seconde sur deux, et recommence.
    fn tiny() -> Vec<u8> {
        let song = file(b"CSEQ", &[vec![0xD4, 24, 81, 127, 48, 0x80, 48, 0xFC, 0x89, 0, 0, 0]]);
        let region = words(&[0, 3, 69, 127]);
        let instrument = [0x5902, 0x6000, 0x5901, 0x6000].into_iter().fold(region, |b, kind| refs(&[], &[(kind, b)]));
        let bank = file(b"CBNK", &[refs(&[], &[(0x100, words(&[1, 0x0500_0000, 0])), (0x101, refs(&[1], &[(0x5900, instrument)]))])]);
        let pcm = (0..64).flat_map(|i| (((i as f64 / 64.0 * TAU).sin() * 20000.0) as i16).to_le_bytes()).collect();
        let wave = file(b"CWAV", &[words(&[0x101, 32000, 0, 64, 0, 1, 0x7100, 12, 0x1F00, 0]), pcm]);
        let waves = file(b"CWAR", &[words(&[1, 0x1F00, 0, wave.len() as u32]), wave]);
        let mut at = 0;
        let mut entry = |len: usize| {
            at += len as u32;
            (0x220A, words(&[0x220C, 8, 0x1F00, at - len as u32, len as u32]))
        };
        let files = vec![entry(song.len()), entry(bank.len()), entry(waves.len())];
        let sound = words(&[0, 0, 127, 0x2203, 28, 1, 0, 0x100, 20, 1, 1, 0, 1, 0x0300_0000]);
        let info = refs(&[], &[
            (0x2100, refs(&[1], &[(0x2200, sound)])),
            (0x2101, refs(&[1], &[(0x2206, words(&[1]))])),
            (0x2103, refs(&[1], &[(0x2207, words(&[2]))])),
            (0x2105, words(&[0])),
            (0x2106, refs(&[3], &files)),
            (0, vec![]),
            (0, vec![]),
            (0, vec![0; 4]),
        ]);
        let names = [words(&[0x2400, 16, 0x2401, 0, 1, 0x1F01, 16, 6]), b"BGM_A\0".to_vec()].concat();
        file(b"CSAR", &[names, info, [song, bank, waves].concat()])
    }

    fn open(bytes: &[u8]) -> File {
        let path = std::env::temp_dir().join(format!("decompii-cseq-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::write(&path, bytes).unwrap();
        let file = File::open(&path).unwrap();
        // Le système garde le contenu tant que le fichier est ouvert.
        std::fs::remove_file(path).unwrap();
        file
    }

    #[test]
    fn notes_sound_at_their_pitch() {
        let mut f = open(&tiny());
        let set = Set::open(&mut f, 0).unwrap();
        assert_eq!(set.list(&mut f), [(0, Some("BGM_A".to_string()), 78)]); // trois tours de 24 s et le fondu
        let s = set.decode(&mut f, 0).unwrap();
        for second in [0, 30] {
            let left: Vec<f32> = s.samples.iter().step_by(2).skip(second * 32000 + 1600).take(12800).copied().collect();
            let rises = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((399..=401).contains(&rises), "{rises}");
        }
        // Entre deux notes, la touche est relâchée : plus un son.
        assert!(s.samples[2 * 18_000..2 * 31_000].iter().all(|s| s.abs() < 1e-4));
    }

    #[test]
    fn envelopes_follow_their_curve() {
        let mut e = Envelope { curve: [127, 0, 0, 3, 126], phase: Phase::Attack, level: SILENCE, held: 0.0 };
        assert_eq!(e.advance(2.5), Some(1.0)); // attaque immédiate
        (0..2).for_each(|_| assert_eq!(e.advance(2.5), Some(1.0))); // maintien de 4 ms
        assert!(e.advance(2.5).unwrap() < 1.0);
        e.phase = Phase::Release; // 2,4 dB par milliseconde : silence en 38 ms
        assert_eq!((0..100).take_while(|_| e.advance(1.0).is_some()).count(), 37);
    }

    #[test]
    fn damaged_files_are_refused() {
        let whole = tiny();
        let mut luck = 7u32;
        let mut chance = |n: usize| {
            luck = luck.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (luck >> 8) as usize % n
        };
        for round in 0..400 {
            let mut bytes = whole.clone();
            for _ in 0..=round % 6 {
                let at = chance(bytes.len());
                bytes[at] = [0, 0xFF, chance(256) as u8][round % 3];
            }
            bytes.truncate(if round % 10 == 0 { chance(whole.len()) } else { whole.len() });
            let mut f = open(&bytes);
            if let Some(set) = Set::open(&mut f, 0) {
                set.list(&mut f);
                if round % 20 == 0 {
                    set.decode(&mut f, 0); // ne doit ni paniquer ni boucler
                }
            }
        }
    }
}
