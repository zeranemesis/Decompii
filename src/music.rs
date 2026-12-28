//! Le juke-box : trouve les musiques dans les copies du joueur et les décode. Rien n'est extrait sur le disque.
//! Celles que la console joue note à note passent par `jaudio`, `musyx` et `cseq`.
use crate::{cseq, jaudio, library::{self, Game}, musyx, n64seq, storage};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// En dessous, c'est un bruitage ou une réplique.
const SHORTEST: u32 = 25;
/// Au-dessus, le fichier ment sur sa taille : on ne réserve pas la mémoire qu'il demande.
const LONGEST: u32 = 20 * 60;
const BIGGEST: u64 = 96 << 20;
/// Taille des blocs, une oreille après l'autre, chez Viewtiful Joe.
const SBB: u64 = 0x2000;

#[derive(Clone)]
pub struct Track {
    pub name: String,
    pub secs: u32,
    file: PathBuf,
    /// Où sont les données : une partie, ou une par oreille.
    parts: Vec<(u64, u64)>,
    format: Format,
}

#[derive(Clone)]
enum Format {
    Bcstm,
    Ast,
    Afc,
    Adx,
    Hps,
    Dsp,
    /// Metroid Prime 2.
    Rs03,
    /// Paper Mario.
    Stm,
    /// Metroid : Samus Returns.
    Cwav,
    /// Mario & Luigi : Dream Team.
    RedSpark,
    /// Hyrule Warriors Legends.
    WiiBgm,
    /// Mario Sports Superstars.
    Idsp,
    /// Inazuma Eleven 3, venu de la DS.
    Sadl,
    /// AAC brut, en trames ADTS (Kirby Battle Royale).
    Aac,
    /// Un morceau d'un recueil (Mario Party, Viewtiful Joe) : sa description est ailleurs.
    Bare { rate: u32, samples: usize, coefs: Vec<[i16; 16]> },
    /// Une partition, par son rang.
    Jaudio(usize),
    Musyx(usize),
    Cseq(usize),
    N64(n64seq::Place),
}

pub struct Sound {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

pub fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
pub fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
pub fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

pub fn read(f: &mut File, at: u64, len: u64) -> Option<Vec<u8>> {
    if len > BIGGEST {
        return None;
    }
    let mut out = vec![];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.take(len).read_to_end(&mut out).ok()?;
    Some(out)
}

/// Les fichiers d'un disque GameCube : nom, position, taille.
pub fn gamecube_files(f: &mut File) -> Option<Vec<(String, u64, u64)>> {
    let head = read(f, 0, 0x440)?;
    if head.get(0x1C..0x20)? != [0xC2, 0x33, 0x9F, 0x3D] {
        return None;
    }
    let table = read(f, be32(&head, 0x424)? as u64, be32(&head, 0x428)? as u64)?;
    let count = be32(&table, 8)? as usize;
    let names = table.get(count.checked_mul(12)?..)?;
    let file = |entry: &[u8]| {
        let word = be32(entry, 0)?;
        let name = names.get((word & 0xFF_FFFF) as usize..)?.split(|&b| b == 0).next()?;
        (word >> 24 == 0).then(|| Some((name.iter().map(|&b| b as char).collect(), be32(entry, 4)? as u64, be32(entry, 8)? as u64)))?
    };
    Some(table[..count * 12].chunks_exact(12).skip(1).filter_map(file).collect())
}

/// Les fichiers d'une ROM 3DS déchiffrée (RomFS).
fn ctr_files(f: &mut File) -> Option<Vec<(String, u64, u64)>> {
    let mut base = 0;
    let mut head = read(f, 0, 0x200)?;
    if head.get(0x100..0x104)? == b"NCSD" {
        base = le32(&head, 0x120)? as u64 * 0x200;
        head = read(f, base, 0x200)?;
    }
    let romfs = base + le32(&head, 0x1B0)? as u64 * 0x200;
    if read(f, romfs, 4)? != b"IVFC" {
        return None;
    }
    let top = romfs + 0x1000;
    let info = read(f, top, 0x28)?;
    let table = read(f, top + le32(&info, 0x1C)? as u64, le32(&info, 0x20)? as u64)?;
    let data = top + le32(&info, 0x24)? as u64;
    let (mut at, mut out) = (0, vec![]);
    while let Some(len) = le32(&table, at + 0x1C).map(|l| l as usize) {
        let name: Vec<u16> = table.get(at + 0x20..(at + 0x20).checked_add(len)?)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push((String::from_utf16_lossy(&name), data + le32(&table, at + 8)? as u64, le32(&table, at + 16)? as u64));
        at += 0x20 + len.next_multiple_of(4);
    }
    Some(out)
}

/// La copie elle-même, ou le disque que dolnative en a tiré : un RVZ ou un zip ne se lit pas au hasard.
fn readable(game: &Game) -> Option<PathBuf> {
    let plain = |p: &Path| p.extension().is_some_and(|e| ["iso", "gcm", "3ds", "cci"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    [game.rom.clone()].into_iter().chain(storage::discs(game, &game.engine.home())).find(|p| plain(p))
}

/// Les musiques d'un jeu. `None` : sa copie est compressée et n'a pas encore été convertie par un premier lancement.
pub fn tracks(game: &Game) -> Option<Vec<Track>> {
    if game.engine.is_n64() {
        let track = |(i, p): (usize, n64seq::Place)| Track { name: tr!("Morceau {0}", i + 1), secs: p.secs, file: game.rom.clone(), parts: vec![], format: Format::N64(p) };
        return Some(cartridge_songs(game).into_iter().enumerate().map(track).collect());
    }
    if game.engine.by_name() {
        return Some(vec![]); // chaque jeu a son propre programme de son : rien de commun à lire
    }
    let path = readable(game).filter(|p| p.is_file())?;
    let mut f = File::open(&path).ok()?;
    let files = if game.engine.id == "ctrnative" { ctr_files(&mut f) } else { gamecube_files(&mut f) }.unwrap_or_default();
    let mut out = vec![];
    for (name, at, len) in &files {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        match ext.to_lowercase().as_str() {
            "afs" => out.extend(afs(&mut f, &path, stem, *at)),
            "pdt" => out.extend(pdt(&mut f, &path, *at).unwrap_or_default()),
            // Les autres recueils de Viewtiful Joe sont les dialogues des scènes, dans chaque langue.
            "bkr" if stem.to_lowercase().starts_with("stage") => {
                let sound = files.iter().find(|(n, ..)| n.to_lowercase() == format!("{}.sbb", stem.to_lowercase()));
                for t in sound.and_then(|s| bkr(&mut f, &path, stem, (*at, *len), (s.1, s.2))).unwrap_or_default() {
                    // Viewtiful Joe recopie ses morceaux communs dans chaque niveau.
                    let same = |o: &Track| matches!((&o.format, &t.format), (Format::Bare { coefs: a, .. }, Format::Bare { coefs: b, .. }) if a == b) && o.secs == t.secs;
                    if !out.iter().any(same) {
                        out.push(t);
                    }
                }
            }
            "r" => {}
            "nus3bank" | "dat" if *len > 1 << 20 => out.extend(nus3bank(&mut f, &path, *at).unwrap_or_default()),
            "g1l" => out.extend(g1l(&mut f, &path, *at, *len).unwrap_or_default()),
            "arc" if stem.ends_with("SoundData") => out.extend(red_spark(&mut f, &path, *at, *len).unwrap_or_default()),
            "bcsar" => {
                let songs = cseq::Set::open(&mut f, *at).map(|set| set.list(&mut f)).unwrap_or_default();
                for (i, name, secs) in songs.into_iter().filter(|s| s.2 >= SHORTEST) {
                    let name = match &name {
                        Some(name) => pretty(name.split_once("BGM_").map_or(name.trim_start_matches("SEQ_"), |n| n.1)),
                        None => tr!("Morceau {0}", i + 1),
                    };
                    // Un recueil par langue, avec les mêmes musiques.
                    if !out.iter().any(|t: &Track| t.name == name && t.secs == secs) {
                        out.push(Track { name, secs, file: path.clone(), parts: vec![(*at, *len)], format: Format::Cseq(i) });
                    }
                }
            }
            ext => {
                // Une oreille par fichier : « barin1.l » et « barin1.r », « songL.dsp » et « songR.dsp ».
                let other = match ext {
                    "l" => Some(format!("{stem}.r")),
                    "dsp" if stem.ends_with(['L', 'l']) => Some(format!("{}{}.dsp", &stem[..stem.len() - 1], if stem.ends_with('L') { 'R' } else { 'r' })),
                    _ => None,
                };
                let pair = |other: &str| files.iter().find(|(n, _, l)| n.eq_ignore_ascii_case(other) && l == len);
                let right = other.and_then(|o| pair(&o));
                let lone_right = ext == "dsp" && stem.ends_with(['R', 'r']) && {
                    let left = &stem[..stem.len() - 1];
                    pair(&format!("{left}l.dsp")).is_some()
                };
                if !lone_right {
                    let name = if right.is_some() && ext == "dsp" { &stem[..stem.len() - 1] } else { stem };
                    let parts = [(*at, *len)].into_iter().chain(right.map(|r| (r.1, r.2))).collect();
                    // Inazuma Eleven 3 recopie ses musiques dans le dossier de chaque langue.
                    out.extend(track(&mut f, &path, name, ext, parts).filter(|t| !out.iter().any(|o| o.name == t.name && o.secs == t.secs)));
                }
            }
        }
    }
    if let Some(set) = jaudio::Set::open(&mut f, &files) {
        out.extend(set.list().into_iter().filter(|s| s.2 >= SHORTEST).map(|(i, name, secs)| Track { name: pretty(name), secs, file: path.clone(), parts: vec![], format: Format::Jaudio(i) }));
    }
    if let Some(set) = musyx::Set::open(&mut f, &files) {
        out.extend(set.list().into_iter().filter(|s| s.1 >= SHORTEST).map(|(i, secs)| Track { name: tr!("Morceau {0}", i + 1), secs, file: path.clone(), parts: vec![], format: Format::Musyx(i) }));
    }
    Some(out)
}

/// Des bruitages de Mario Party 5, pris dans la copie du joueur.
pub fn effects(game: &Game, wanted: &[usize]) -> Option<Vec<Sound>> {
    let mut f = File::open(readable(game)?).ok()?;
    let files = gamecube_files(&mut f)?;
    musyx::effects(&mut f, &files, wanted)
}

/// Il faut lire toute la cartouche pour y trouver ses morceaux : une seule fois, tant qu'elle ne change pas.
fn cartridge_songs(game: &Game) -> Vec<n64seq::Place> {
    /// À augmenter quand `n64seq` apprend à en trouver d'autres.
    const VERSION: u32 = 1;
    let known = library::data_dir().join("musiques").join(format!("{}.json", game.code));
    let date = std::fs::metadata(&game.rom).and_then(|m| Ok((m.len(), m.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()))).unwrap_or_default();
    let mark = (VERSION, date);
    if let Some((seen, songs)) = std::fs::read(&known).ok().and_then(|b| serde_json::from_slice::<((u32, (u64, u64)), _)>(&b).ok())
        && seen == mark
    {
        return songs;
    }
    let Some(rom) = cartridge(&game.rom) else { return vec![] };
    let songs = n64seq::search(&rom, SHORTEST);
    // Sans cette note, la recherche recommencera : rien n'est perdu.
    let _ = std::fs::create_dir_all(known.parent().unwrap_or(&known)).and_then(|()| library::write_atomic(&known, &serde_json::to_vec(&(mark, &songs))?));
    songs
}

fn cartridge(path: &Path) -> Option<Vec<u8>> {
    let mut rom = read(&mut File::open(path).ok()?, 0, BIGGEST)?;
    n64seq::straighten(&mut rom);
    Some(rom)
}

fn track(f: &mut File, path: &Path, stem: &str, ext: &str, parts: Vec<(u64, u64)>) -> Option<Track> {
    let format = match ext {
        "bcstm" => Format::Bcstm,
        "ast" => Format::Ast,
        "afc" => Format::Afc,
        "adx" => Format::Adx,
        "hps" => Format::Hps,
        "stm" => Format::Stm,
        "bcwav" => Format::Cwav,
        "sad" => Format::Sadl,
        "aac" => Format::Aac,
        "dsp" | "l" => Format::Dsp,
        _ => return None,
    };
    // Une trame AAC ne dit pas combien il y en a : on les compte toutes.
    let whole = matches!(format, Format::Aac) && parts[0].1 <= 32 << 20;
    let head = read(f, parts[0].0, if whole { parts[0].1 } else { parts[0].1.min(0x200) })?;
    let format = if head.starts_with(b"RS\0\x03") { Format::Rs03 } else { format };
    let (rate, samples) = length(&format, &head, parts[0].1)?;
    let secs = samples.checked_div(rate)?;
    let fair = (6000..=50_000).contains(&rate) && (SHORTEST..=LONGEST).contains(&secs);
    fair.then(|| Track { name: pretty(stem), secs, file: path.into(), parts, format })
}

/// « STRM_BN_HONEY_STAGE_F » → « Bn Honey Stage F »
fn pretty(stem: &str) -> String {
    let stem = stem.strip_prefix("STRM_").unwrap_or(stem);
    let stem = stem.split(".x.").next().unwrap_or(stem); // « BATTLE2_0.x.32.c4 »
    let stem = stem.trim_end_matches(".dspadpcm").trim_start_matches("song_");
    let word = |w: &str| w[..1].to_uppercase() + &w[1..].to_lowercase();
    // « KoopaCastle2 » : chaque majuscule après une minuscule commence un mot.
    let stem: String = stem.chars().zip(std::iter::once(' ').chain(stem.chars())).flat_map(|(c, before)| [(before.is_lowercase() && c.is_uppercase()).then_some(' '), Some(c)]).flatten().collect();
    let words: Vec<String> = stem.split(['_', '-', ' ']).filter(|w| !w.is_empty() && !["master", "i32"].contains(&w.to_lowercase().as_str())).map(|w| if w.is_ascii() { word(w) } else { w.into() }).collect();
    words.join(" ")
}

/// Fréquence et nombre d'échantillons, d'après l'en-tête.
fn length(format: &Format, head: &[u8], len: u64) -> Option<(u32, u32)> {
    let magic = |m: &[u8]| head.starts_with(m).then_some(());
    match format {
        Format::N64(_) => None,
        Format::Bcstm => {
            magic(b"CSTM\xFF\xFE")?;
            let info = le32(head, 0x18)? as usize + 8;
            let stream = info + le32(head, info + 4)? as usize;
            Some((le32(head, stream + 4)?, le32(head, stream + 12)?))
        }
        Format::Ast => magic(b"STRM").and(Some((be32(head, 0x10)?, be32(head, 0x14)?))),
        Format::Afc => Some((be16(head, 8)? as u32, be32(head, 4)?)).filter(|(_, n)| *n as u64 / 16 * 18 <= len),
        // Version 3 ou 4, quatre bits, et pas chiffré.
        Format::Adx => (magic(b"\x80\x00").is_some() && head.get(4..7)? == [3, 18, 4] && head.get(0x13)? & 8 == 0).then_some((be32(head, 8)?, be32(head, 12)?)),
        Format::Hps => magic(b" HALPST\0").and(Some((be32(head, 8)?, nibbles(be32(head, 0x18)?)))),
        Format::Dsp => (be16(head, 0xE)? == 0 && be32(head, 0)? as u64 <= len / 8 * 14 && head.get(0x3F) == head.get(0x60)).then_some((be32(head, 8)?, be32(head, 0)?)),
        Format::Rs03 => Some((be32(head, 12)?, be32(head, 8)?)),
        Format::Stm => magic(&[2, 0]).and(Some((be32(head, 0x48)?, be32(head, 0x40)?))),
        Format::Sadl => {
            magic(b"sadl")?;
            let (channels, codec) = (*head.get(0x32)? as u64, *head.get(0x33)?);
            let rate = if codec & 6 == 4 { 32_728 } else { 16_364 };
            (codec & 0xF0 == 0xB0 && channels > 0).then(|| (rate, (len.saturating_sub(0x100) / channels / 16 * 30) as u32))
        }
        Format::Aac => adts(head),
        Format::Idsp => magic(b"IDSP").and(Some((be32(head, 0x0C)?, be32(head, 0x10)?))),
        Format::WiiBgm => magic(b"WiiBGM\0\0").and(Some((be32(head, 0x24)?, be32(head, 0x10)?))),
        Format::RedSpark => magic(b"RedSpark").and(Some((le32(head, 0x3C)?, le32(head, 0x40)?))),
        Format::Cwav => {
            magic(b"CWAV\xFF\xFE")?;
            let info = le32(head, 0x18)? as usize + 8;
            Some((le32(head, info + 4)?, le32(head, info + 12)?))
        }
        Format::Bare { rate, samples, .. } => Some((*rate, *samples as u32)),
        Format::Jaudio(_) | Format::Musyx(_) | Format::Cseq(_) => None,
    }
}

/// Fréquence et durée d'un flux ADTS : 1024 échantillons par trame, chaque en-tête donne la taille de sa trame.
fn adts(data: &[u8]) -> Option<(u32, u32)> {
    const RATES: [u32; 12] = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000];
    let rate = *RATES.get((*data.get(2)? >> 2 & 15) as usize)?;
    let (mut at, mut frames) = (0, 0u32);
    while let Some(h) = data.get(at..at + 7).filter(|h| h[0] == 0xFF && h[1] & 0xF6 == 0xF0) {
        let size = ((h[3] as usize & 3) << 11) | (h[4] as usize) << 3 | (h[5] as usize) >> 5;
        if size < 7 {
            break;
        }
        frames += (h[6] & 3) as u32 + 1;
        at += size;
    }
    (frames > 0).then_some((rate, frames * 1024))
}

/// Les trames sans leur somme de contrôle (Pokémon X et Y en ont), que symphonia refuse.
fn without_crc(data: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::with_capacity(data.len()), 0);
    while let Some(h) = data.get(at..at + 7).filter(|h| h[0] == 0xFF && h[1] & 0xF6 == 0xF0) {
        let size = ((h[3] as usize & 3) << 11) | (h[4] as usize) << 3 | (h[5] as usize) >> 5;
        let crc = h[1] & 1 == 0;
        let Some(frame) = data.get(at..at + size).filter(|_| size >= if crc { 9 } else { 7 }) else { break };
        if crc {
            let short = size - 2;
            out.extend_from_slice(&[h[0], h[1] | 1, h[2], h[3] & !3 | (short >> 11) as u8, (short >> 3) as u8, (h[5] & 0x1F) | (short << 5) as u8, h[6]]);
            out.extend_from_slice(&frame[9..]);
        } else {
            out.extend_from_slice(frame);
        }
        at += size;
    }
    out
}

/// L'AAC, décodé par symphonia (celui que rodio sait lire).
fn aac(data: &[u8], samples: usize) -> Option<Sound> {
    let data = without_crc(data);
    let decoder = rodio::Decoder::builder().with_data(std::io::Cursor::new(data.clone())).with_hint("aac").with_byte_len(data.len() as u64).build().ok()?;
    use rodio::Source;
    let (rate, channels) = (decoder.sample_rate().get(), decoder.channels().get());
    let out: Vec<f32> = decoder.take(samples * channels as usize).collect();
    (!out.is_empty()).then_some(Sound { rate, channels, samples: out })
}

/// L'ADPCM de Procyon Studio, sur DS : trente échantillons par trame de seize octets, l'en-tête au bout.
/// Le gain exact n'est pas connu : calculé en flottant, le morceau est ramené à un niveau normal.
fn procyon(data: &[u8], samples: usize) -> Vec<i16> {
    const COEFS: [(f32, f32); 5] = [(0.0, 0.0), (60.0, 0.0), (115.0, -52.0), (98.0, -55.0), (122.0, -60.0)];
    let (mut out, mut h1, mut h2) = (Vec::with_capacity(samples), 0f32, 0f32);
    for frame in data.chunks_exact(16) {
        let head = frame[15] ^ 0x80;
        let (c1, c2) = COEFS.get((head >> 4) as usize).copied().unwrap_or_default();
        let gain = 2f32.powi((head & 15) as i32 - 12);
        for i in 0..30 {
            let nibble = (frame[i / 2] >> (i % 2 * 4) << 4) as i8 >> 4;
            let s = (h1 * c1 + h2 * c2) / 64.0 + nibble as f32 * gain;
            (h2, h1) = (h1, s);
            out.push(s);
        }
    }
    out.truncate(samples);
    let peak = out.iter().fold(1e-6f32, |m, s| m.max(s.abs()));
    out.iter().map(|s| (s / peak * 29_000.0) as i16).collect()
}

/// Une adresse DSP, en quartets, compte deux quartets d'en-tête pour quatorze échantillons.
fn nibbles(n: u32) -> u32 {
    n / 16 * 14 + (n % 16).saturating_sub(2)
}

fn afs(f: &mut File, path: &Path, stem: &str, at: u64) -> Vec<Track> {
    let mut found = || {
        let head = read(f, at, 8)?;
        let count = le32(&head, 4).filter(|&n| n < 20_000 && head.starts_with(b"AFS\0"))? as u64;
        let table = read(f, at + 8, count * 8)?;
        let entries = table.chunks_exact(8).enumerate().filter_map(|(i, e)| Some((i, le32(e, 0)? as u64, le32(e, 4)? as u64)));
        Some(entries.filter_map(|(i, start, len)| track(f, path, &format!("{stem} {}", i + 1), "adx", vec![(at + start, len)])).collect())
    };
    found().unwrap_or_default()
}

fn pdt(f: &mut File, path: &Path, at: u64) -> Option<Vec<Track>> {
    let head = read(f, at, 0x20)?;
    let [list, coefs, streams, data] = [0x10, 0x14, 0x18, 0x1C].map(|p| be32(&head, p).unwrap_or(0) as u64);
    let top = read(f, at, data)?;
    let coefs = |index: u16| read_coefs(&top, coefs as usize + index as usize * 0x20);
    let mut out = vec![];
    for i in 0..be16(&head, 2)? as usize {
        let Some(s) = be32(&top, list as usize + i * 4).map(|s| s as usize).filter(|&s| s as u64 >= streams) else { continue };
        let (Some(rate), Some(size), Some(left), Some(right)) = (be32(&top, s + 4), be32(&top, s + 8), be32(&top, s + 16), be32(&top, s + 24)) else { continue };
        let both = [(left, s + 20), (right, s + 28)].into_iter().filter(|(start, _)| *start as u64 >= data);
        let Some(table) = both.clone().map(|(_, c)| coefs(be16(&top, c)?)).collect::<Option<Vec<_>>>() else { continue };
        let secs = nibbles(size).checked_div(rate).unwrap_or(0);
        if !table.is_empty() && (SHORTEST..=LONGEST).contains(&secs) {
            let parts = both.map(|(start, _)| (at + start as u64, size as u64 / 2)).collect();
            let format = Format::Bare { rate, samples: nibbles(size) as usize, coefs: table };
            out.push(Track { name: tr!("Musique {0}", i + 1), secs, file: path.into(), parts, format });
        }
    }
    Some(out)
}

/// La banque de Bandai Namco : la table des sons, avec leur nom, puis les sons bout à bout.
fn nus3bank(f: &mut File, path: &Path, at: u64) -> Option<Vec<Track>> {
    read(f, at, 0x10).filter(|h| h.starts_with(b"NUS3") && &h[8..16] == b"BANKTOC ")?;
    let count = le32(&read(f, at + 0x14, 4)?, 0)?.min(64) as u64;
    let toc = read(f, at + 0x18, count * 8)?;
    let (mut tone, mut pack, mut place) = (None, None, at + 0x18 + count * 8);
    for e in toc.chunks_exact(8) {
        match &e[..4] {
            b"TONE" => tone = Some((place + 8, le32(e, 4)? as u64)),
            b"PACK" => pack = Some(place + 8),
            _ => {}
        }
        place += 8 + le32(e, 4)? as u64;
    }
    let ((tone, size), pack) = (tone?, pack?);
    let table = read(f, tone, size.min(1 << 20))?;
    let mut out = vec![];
    for i in 0..le32(&table, 0)? as usize {
        let (Some(e), Some(len)) = (le32(&table, 4 + i * 8).map(|e| e as usize), le32(&table, 8 + i * 8)) else { break };
        let Some(entry) = table.get(e..e + len as usize).filter(|e| e.len() > 0x40) else { continue };
        let named = 0xD + entry[0xC] as usize;
        let name = String::from_utf8_lossy(entry.get(0xD..named)?).trim_end_matches('\0').to_string();
        let place = named.next_multiple_of(4);
        let (Some(start), Some(bytes)) = (le32(entry, place + 8), le32(entry, place + 12)) else { continue };
        let start = pack + start as u64;
        let Some(head) = read(f, start, 0x20).filter(|h| h.starts_with(b"IDSP")) else { continue };
        let (Some(rate), Some(samples)) = (be32(&head, 0x0C), be32(&head, 0x10)) else { continue };
        let secs = samples.checked_div(rate).unwrap_or(0);
        if (6000..=50_000).contains(&rate) && (SHORTEST..=LONGEST).contains(&secs) {
            out.push(Track { name: pretty(&name), secs, file: path.into(), parts: vec![(start, bytes as u64)], format: Format::Idsp });
        }
    }
    Some(out)
}

/// Le recueil de Koei Tecmo : des musiques WiiBGM et des répliques.
fn g1l(f: &mut File, path: &Path, at: u64, len: u64) -> Option<Vec<Track>> {
    let head = read(f, at, 0x18).filter(|h| h.starts_with(b"_L1G"))?;
    let count = le32(&head, 0x14)?.min(10_000) as u64;
    let table = read(f, at + 0x18, count * 4)?;
    let starts: Vec<u64> = table.chunks_exact(4).filter_map(|c| le32(c, 0)).map(u64::from).chain([len]).collect();
    let mut out = vec![];
    for pair in starts.windows(2) {
        let (start, size) = (at + pair[0], pair[1].saturating_sub(pair[0]));
        let Some(head) = read(f, start, size.min(0x40)).filter(|h| h.starts_with(b"WiiBGM")) else { continue };
        let (Some(rate), Some(samples)) = (be32(&head, 0x24), be32(&head, 0x10)) else { continue };
        let secs = samples.checked_div(rate).unwrap_or(0);
        if (6000..=50_000).contains(&rate) && (SHORTEST..=LONGEST).contains(&secs) {
            out.push(Track { name: tr!("Morceau {0}", out.len() + 1), secs, file: path.into(), parts: vec![(start, size)], format: Format::WiiBgm });
        }
    }
    Some(out)
}

/// Mario & Luigi : Dream Team range tous ses sons dans un seul fichier, par tables : la cinquième tient les musiques.
fn red_spark(f: &mut File, path: &Path, at: u64, len: u64) -> Option<Vec<Track>> {
    let mut table = 0;
    let mut out = vec![];
    while table + 0x10 < len {
        let head = read(f, at + table, 0x10)?;
        let (kind, count, size) = (le32(&head, 0)?, le32(&head, 4)?.min(10_000) as u64, le32(&head, 8)? as u64);
        if kind == 5 {
            let entries = read(f, at + table + 0x10, count * 16)?;
            for e in entries.chunks_exact(16) {
                let (start, bytes) = (at + table + le32(e, 8)? as u64, le32(e, 4)? as u64);
                let head = read(f, start, 0x200)?;
                let samples = le32(&head, 0x40).filter(|_| head.starts_with(b"RedSpark"));
                let (Some(samples), Some(rate)) = (samples, le32(&head, 0x3C)) else { continue };
                let secs = samples.checked_div(rate).unwrap_or(0);
                if (6000..=50_000).contains(&rate) && (SHORTEST..=LONGEST).contains(&secs) {
                    out.push(Track { name: tr!("Morceau {0}", out.len() + 1), secs, file: path.into(), parts: vec![(start, bytes)], format: Format::RedSpark });
                }
            }
        }
        table = table.checked_add(size.max(0x10))?;
    }
    Some(out)
}

/// Viewtiful Joe : les descriptions d'un côté, les sons bout à bout de l'autre.
fn bkr(f: &mut File, path: &Path, stem: &str, (at, len): (u64, u64), (data, size): (u64, u64)) -> Option<Vec<Track>> {
    let top = read(f, at, len.min(1 << 20))?;
    let entry = |i: usize| {
        let e = (be32(&top, 0x10 + i * 4)? as usize).checked_add(0x10)?;
        let (samples, rate, start) = (be32(&top, e + 4)?, be32(&top, e + 12)?, be32(&top, e + 28)? as u64);
        // Les seize coefficients d'une oreille : les huit premiers facteurs, puis les huit seconds.
        let coefs: Vec<[i16; 16]> = (0..2).map(|ear| read_coefs(&top, e + 0x20 + ear * 0x20).map(|c| std::array::from_fn(|i| c[i / 2 + i % 2 * 8]))).collect::<Option<_>>()?;
        let bytes = (samples as u64).div_ceil(14) * 8;
        let parts = vec![(data + start, (bytes.div_ceil(SBB) * SBB * 2).min(size.checked_sub(start)?))];
        let secs = samples.checked_div(rate)?;
        let fair = (6000..=50_000).contains(&rate) && (SHORTEST..=LONGEST).contains(&secs);
        fair.then(|| Track { name: pretty(&format!("{stem} {}", i + 1)), secs, file: path.into(), parts, format: Format::Bare { rate, samples: samples as usize, coefs } })
    };
    Some((0..be32(&top, 0)?.min(1000) as usize).filter_map(entry).collect())
}

fn read_coefs_le(b: &[u8], at: usize) -> Option<[i16; 16]> {
    let mut out = [0; 16];
    for (i, c) in out.iter_mut().enumerate() {
        *c = i16::from_le_bytes([*b.get(at + i * 2)?, *b.get(at + i * 2 + 1)?]);
    }
    Some(out)
}

pub fn read_coefs(b: &[u8], at: usize) -> Option<[i16; 16]> {
    let mut out = [0; 16];
    for (i, c) in out.iter_mut().enumerate() {
        *c = be16(b, at + i * 2)? as i16;
    }
    Some(out)
}

fn signed(nibble: u8) -> i32 {
    ((nibble as i32) << 28) >> 28
}

/// Un filtre à deux souvenirs : chaque échantillon corrige la prédiction faite depuis les deux précédents.
fn push(out: &mut Vec<i16>, past: &mut [i32; 2], value: i64) {
    let value = value.clamp(-32768, 32767) as i32;
    *past = [value, past[0]];
    out.push(value as i16);
}

/// ADPCM « DSP » de Nintendo : huit octets pour quatorze échantillons.
pub fn dsp(data: &[u8], coefs: &[i16; 16], samples: usize) -> Vec<i16> {
    let (mut out, mut past) = (Vec::with_capacity(samples.min(data.len() * 2)), [0; 2]);
    for frame in data.chunks(8) {
        let (scale, pair) = (1i64 << (frame[0] & 15), (frame[0] >> 4 & 7) as usize * 2);
        let (a, b) = (coefs[pair] as i64, coefs[pair + 1] as i64);
        for byte in &frame[1..] {
            for nibble in [byte >> 4, byte & 15] {
                let guess = a * past[0] as i64 + b * past[1] as i64;
                push(&mut out, &mut past, (((signed(nibble) as i64 * scale) << 11) + 1024 + guess) >> 11);
            }
        }
        if out.len() >= samples {
            break;
        }
    }
    out.truncate(samples);
    out
}

const AFC: [(i64, i64); 16] = [
    (0, 0), (2048, 0), (0, 2048), (1024, 1024), (4096, -2048), (3584, -1536), (3072, -1024), (4608, -2560),
    (4200, -2248), (4800, -2300), (5120, -3072), (2048, -2048), (1024, -1024), (-1024, 1024), (-1024, 0), (-2048, 0),
];

/// ADPCM « AFC » de Nintendo : neuf octets pour seize échantillons, ou cinq en qualité réduite.
pub fn afc<'a>(frames: impl Iterator<Item = &'a [u8]>) -> Vec<i16> {
    let (mut out, mut past) = (vec![], [0; 2]);
    for frame in frames {
        let (scale, (a, b)) = (1i64 << (frame[0] >> 4), AFC[(frame[0] & 15) as usize]);
        let codes = frame[1..].iter().flat_map(|b| if frame.len() == 5 { [b >> 4 & 12, b >> 2 & 12, b & 12, b << 2 & 12] } else { [b >> 4, b & 15, 16, 16] });
        for nibble in codes.filter(|n| *n < 16) {
            let guess = a * past[0] as i64 + b * past[1] as i64;
            push(&mut out, &mut past, (((signed(nibble) as i64 * scale) << 11) + guess) >> 11);
        }
    }
    out
}

/// ADX de CRI : dix-huit octets pour trente-deux échantillons, filtre calculé depuis une fréquence de coupure.
fn adx<'a>(frames: impl Iterator<Item = &'a [u8]>, rate: u32, cutoff: u16) -> Vec<i16> {
    let z = (2.0 * std::f64::consts::PI * cutoff as f64 / rate as f64).cos();
    let (a, b) = (std::f64::consts::SQRT_2 - z, std::f64::consts::SQRT_2 - 1.0);
    let c = (a - ((a + b) * (a - b)).sqrt()) / b;
    let (a, b) = ((c * 8192.0).floor() as i64, (c * c * -4096.0).floor() as i64);
    let (mut out, mut past) = (vec![], [0; 2]);
    for frame in frames {
        let scale = (u16::from_be_bytes([frame[0], frame[1]]) & 0x1FFF) as i64 + 1;
        for nibble in frame[2..].iter().flat_map(|b| [b >> 4, b & 15]) {
            let guess = (a * past[0] as i64 + b * past[1] as i64) >> 12;
            push(&mut out, &mut past, signed(nibble) as i64 * scale + guess);
        }
    }
    out
}

/// Sépare les oreilles rangées par blocs alternés. Le dernier bloc est plus court, partagé à parts égales ou non.
fn split(data: &[u8], channels: usize, block: usize, fair_end: bool) -> Vec<Vec<u8>> {
    let mut out = vec![vec![]; channels];
    for group in data.chunks(block * channels) {
        let size = if fair_end && group.len() < block * channels { group.len() / channels } else { block };
        for (ear, part) in out.iter_mut().zip(group.chunks(size.max(1))) {
            ear.extend_from_slice(part);
        }
    }
    out
}

pub fn decode(track: &Track) -> Option<Sound> {
    if let Format::N64(place) = &track.format {
        return n64seq::play(&cartridge(&track.file)?, place);
    }
    let mut f = File::open(&track.file).ok()?;
    if let Format::Jaudio(song) = track.format {
        let files = gamecube_files(&mut f)?;
        return jaudio::Set::open(&mut f, &files)?.decode(&mut f, song);
    }
    if let Format::Musyx(song) = track.format {
        let files = gamecube_files(&mut f)?;
        return musyx::Set::open(&mut f, &files)?.decode(&mut f, song);
    }
    if let Format::Cseq(song) = track.format {
        return cseq::Set::open(&mut f, track.parts[0].0)?.decode(&mut f, song);
    }
    let parts: Vec<Vec<u8>> = track.parts.iter().map(|&(at, len)| read(&mut f, at, len)).collect::<Option<_>>()?;
    decode_parts(&track.format, &parts)
}

fn decode_parts(format: &Format, parts: &[Vec<u8>]) -> Option<Sound> {
    let data = parts.first()?;
    let (rate, samples) = length(format, data, data.len() as u64)?;
    let samples = (samples as usize).min(rate as usize * LONGEST as usize);
    if let Format::Aac = format {
        return aac(data, samples);
    }
    // Au-delà de deux voies, ce sont des variantes jouées selon l'action : on garde la première paire.
    let mut ears: Vec<Vec<i16>> = match format {
        Format::N64(_) => return None, // voir `decode`
        Format::Bcstm => {
            let info = le32(data, 0x18)? as usize + 8;
            let body = le32(data, 0x30)? as usize + 8;
            let stream = info + le32(data, info + 4)? as usize;
            let [blocks, block, last] = [0x10, 0x14, 0x24].map(|p| le32(data, stream + p).unwrap_or(0) as usize);
            let (codec, channels) = (*data.get(stream)?, *data.get(stream + 2)? as usize);
            if codec != 2 || channels == 0 || block == 0 || blocks == 0 {
                return None;
            }
            let start = body + le32(data, stream + 0x34)? as usize;
            let size = ((blocks - 1).checked_mul(block)?.checked_add(last)?).checked_mul(channels)?;
            let table = info + le32(data, info + 20)? as usize;
            let coefs = |ear: usize| {
                let channel = table + le32(data, table + 8 + ear * 8)? as usize;
                let at = channel + le32(data, channel + 4)? as usize;
                Some(std::array::from_fn(|i| data.get(at + i * 2..at + i * 2 + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))))
            };
            let body = data.get(start..data.len().min(start.checked_add(size)?))?;
            let split = split(body, channels, block, true);
            split.iter().take(2).enumerate().map(|(i, d)| Some(dsp(d, &coefs(i)?, samples))).collect::<Option<_>>()?
        }
        Format::Ast => {
            let (codec, channels) = (be16(data, 8)?, be16(data, 12)? as usize);
            let mut ears = vec![vec![]; channels.clamp(1, 8)];
            let mut at = 0x40;
            while data.get(at..at + 4) == Some(b"BLCK") {
                let size = be32(data, at + 4)? as usize;
                at += 0x20;
                for ear in &mut ears {
                    ear.extend_from_slice(data.get(at..data.len().min(at.checked_add(size)?))?);
                    at = (at + size).min(data.len());
                }
            }
            let sound = |d: &Vec<u8>| match codec {
                1 => d.chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]])).collect(),
                _ => afc(d.chunks_exact(9)),
            };
            ears.iter().take(2).map(sound).collect()
        }
        Format::Afc => (0..2).map(|ear| afc(data.get(0x20..).unwrap_or_default().chunks_exact(9).skip(ear).step_by(2))).collect(),
        Format::Adx => {
            let channels = *data.get(7)? as usize;
            let body = data.get(be16(data, 2)? as usize + 4..)?;
            let cutoff = be16(data, 0x10)?;
            (0..channels.min(2)).map(|ear| adx(body.chunks_exact(18).skip(ear).step_by(channels), rate, cutoff)).collect()
        }
        Format::Hps => {
            let channels = be32(data, 12)?.clamp(1, 2) as usize;
            let mut ears = vec![vec![]; channels];
            let mut at = 0x80;
            loop {
                let (size, next) = (be32(data, at)? as usize, be32(data, at + 8)? as usize);
                let body = data.get(at + 0x20..data.len().min((at + 0x20).checked_add(size)?))?;
                // Chaque bloc est complété à 32 octets ; la dernière adresse dit où il finit vraiment.
                let used = (be32(data, at + 4)? as usize / 16 + 1) * 8;
                for (ear, part) in ears.iter_mut().zip(body.chunks((size / channels).max(1))) {
                    ear.extend_from_slice(&part[..part.len().min(used)]);
                }
                if next <= at || next >= data.len() {
                    break;
                }
                at = next;
            }
            ears.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs(data, 0x20 + i * 0x38)?, samples))).collect::<Option<_>>()?
        }
        Format::Dsp => parts.iter().map(|d| Some(dsp(d.get(0x60..)?, &read_coefs(d, 0x1C)?, samples))).collect::<Option<_>>()?,
        Format::Rs03 => {
            let split = split(data.get(0x60..)?, be32(data, 4)?.clamp(1, 2) as usize, 0x8F00, true);
            split.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs(data, 0x20 + i * 0x20)?, samples))).collect::<Option<_>>()?
        }
        Format::Stm => {
            let split = split(data.get(0x100..)?, be32(data, 4)?.clamp(1, 2) as usize, 0x8000, false);
            split.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs(data, 0x5C + i * 0x60)?, samples))).collect::<Option<_>>()?
        }
        Format::Cwav => cseq::cwav(data)?.0,
        Format::Sadl => {
            let channels = (*data.get(0x32)?).clamp(1, 2) as usize;
            split(data.get(0x100..)?, channels, 16, true).iter().map(|d| procyon(d, samples)).collect()
        }
        Format::Idsp => {
            let channels = be32(data, 8)?.clamp(1, 2) as usize;
            let [block, first, size, start] = [0x1C, 0x20, 0x24, 0x28].map(|p| be32(data, p).unwrap_or(0) as usize);
            let split = split(data.get(start..)?, channels, block.max(8), true);
            split.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs(data, first + i * size + 0x1C)?, samples))).collect::<Option<_>>()?
        }
        Format::WiiBgm => {
            let body = data.get(be32(data, 8)? as usize..)?;
            let ears = be32(data, 0x20)?.clamp(1, 2) as usize;
            // À deux : chaque bloc de seize octets donne l'en-tête de trame de chaque oreille, puis un octet de l'une et de l'autre.
            let frames: Vec<Vec<u8>> = (0..ears)
                .map(|ear| if ears == 1 { body.to_vec() } else { body.chunks_exact(16).flat_map(|b| std::iter::once(b[ear]).chain(b[2 + ear..].iter().step_by(2).copied())).collect() })
                .collect();
            frames.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs(data, 0x5C + i * 0x60)?, samples))).collect::<Option<_>>()?
        }
        Format::RedSpark => {
            let channels = (*data.get(0x4E)?).clamp(1, 2) as usize;
            let table = 0x64 + *data.get(0x4F)? as usize * 8;
            let body = data.get(le32(data, 0x18)? as usize..)?;
            // Les oreilles alternent à chaque trame.
            let split = split(body, channels, 8, true);
            split.iter().enumerate().map(|(i, d)| Some(dsp(d, &read_coefs_le(data, table + i * 0x2A)?, samples))).collect::<Option<_>>()?
        }
        Format::Bare { coefs, .. } if parts.len() < coefs.len() => split(data, coefs.len(), SBB as usize, false).iter().zip(coefs).map(|(d, c)| dsp(d, c, samples)).collect(),
        Format::Bare { coefs, .. } => parts.iter().zip(coefs).map(|(d, c)| dsp(d, c, samples)).collect(),
        Format::Jaudio(_) | Format::Musyx(_) | Format::Cseq(_) | Format::Aac => return None,
    };
    let shortest = ears.iter().map(Vec::len).min().filter(|n| *n > 0)?.min(samples);
    ears.iter_mut().for_each(|e| e.truncate(shortest));
    let channels = ears.len();
    let mut out = vec![0.0; shortest * channels];
    for (ear, sound) in ears.iter().enumerate() {
        sound.iter().enumerate().for_each(|(i, s)| out[i * channels + ear] = *s as f32 / 32768.0);
    }
    Some(Sound { rate, channels: channels as u16, samples: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adpcm_decoders() {
        // Échelle 1, sans prédiction : les quartets ressortent tels quels.
        assert_eq!(dsp(&[0x00, 0x12, 0xF0, 0, 0, 0, 0, 0], &[0; 16], 4), [1, 2, -1, 0]);
        // Prédiction = échantillon précédent (2048/2048) : la somme court.
        let mut coefs = [0; 16];
        coefs[2] = 2048;
        assert_eq!(dsp(&[0x11, 0x11, 0x11, 0, 0, 0, 0, 0], &coefs, 5), [2, 4, 6, 8, 8]);
        assert_eq!(afc([&[0x11u8, 0x11, 0, 0, 0, 0, 0, 0, 0][..]].into_iter())[..3], [2, 4, 4]);
        assert_eq!(split(b"aabbaabbab", 2, 2, true), [b"aaaaa".to_vec(), b"bbbbb".to_vec()]);
        assert_eq!((nibbles(16), nibbles(18), nibbles(20)), (14, 14, 16));
    }

    #[test]
    fn viewtiful_joe_keeps_descriptions_apart() {
        // Un morceau de deux blocs : les trames de chaque oreille valent 1 puis 2, sans prédiction.
        let mut top = vec![0; 0x200];
        let mut put = |at: usize, v: u32| top[at..at + 4].copy_from_slice(&v.to_be_bytes());
        let samples = 32_000 * 30;
        for (at, v) in [(0, 1), (0x10, 0x30), (0x44, samples), (0x4C, 32_000), (0x5C, 0x40)] {
            put(at, v);
        }
        let path = std::env::temp_dir().join(format!("decompii-bkr-{}", std::process::id()));
        let block = |v: u8| [0, v, v, v, v, v, v, v].repeat(SBB as usize / 8);
        top.resize(0x240, 0);
        (0..34).for_each(|_| top.extend([block(0x11), block(0x22)].concat()));
        std::fs::write(&path, &top).unwrap();
        let mut f = File::open(&path).unwrap();
        let found = bkr(&mut f, &path, "stage00", (0, 0x200), (0x200, top.len() as u64 - 0x200)).unwrap();
        assert_eq!((found.len(), found[0].secs, found[0].name.as_str()), (1, 30, "Stage00 1"));
        let s = decode(&found[0]).unwrap();
        assert!(s.channels == 2 && s.samples.chunks(2).all(|p| p[1] == 2.0 * p[0] && p[0] > 0.0));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn damaged_files_are_refused() {
        let formats = [Format::Bcstm, Format::Ast, Format::Afc, Format::Adx, Format::Hps, Format::Dsp, Format::Rs03, Format::Stm, Format::Cwav, Format::RedSpark, Format::WiiBgm, Format::Idsp, Format::Sadl, Format::Aac];
        let heads: [&[u8]; 12] = [b"\xFF\xF1\x54\x80", b"sadl", b"IDSP", b"WiiBGM\0\0", b"RedSpark", b"CSTM\xFF\xFE", b"STRM", b"\x80\x00", b" HALPST\0", b"RS\0\x03", &[2, 0], b"CWAV\xFF\xFE"];
        for format in &formats {
            for head in heads {
                for fill in [0x00, 0x03, 0x7F, 0xFF] {
                    let mut data = head.to_vec();
                    data.resize(0x400, fill);
                    for len in [data.len(), 0x90, 0x20, 3] {
                        let _ = decode_parts(format, &[data[..len].to_vec()]); // ne doit ni paniquer ni boucler
                    }
                }
            }
        }
    }

    /// Sur de vrais disques : `DECOMPII_JEUX=<dossier> cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_discs() {
        let dir = PathBuf::from(std::env::var("DECOMPII_JEUX").unwrap());
        let only = std::env::var("DECOMPII_SEUL").unwrap_or_default();
        for game in crate::library::scan(&[dir]).into_iter().filter(|g| g.title.contains(&only)) {
            let Some(tracks) = tracks(&game) else {
                println!("{} : copie compressée", game.title);
                continue;
            };
            let mut bad = 0;
            // DECOMPII_VITE : compter seulement.
            for t in tracks.iter().filter(|_| std::env::var("DECOMPII_VITE").is_err()) {
                // Un mauvais décodage donne du bruit : d'un échantillon à l'autre, tout change.
                let Some(s) = decode(t) else {
                    bad += 1;
                    println!("   illisible : {}", t.name);
                    continue;
                };
                let step = s.channels as usize;
                let energy: f64 = s.samples.iter().map(|v| (*v as f64).powi(2)).sum();
                let jumps: f64 = s.samples.iter().zip(&s.samples[step..]).map(|(a, b)| (*a as f64 - *b as f64).powi(2)).sum();
                let clipped = s.samples.iter().filter(|v| v.abs() > 0.999).count() as f64 / s.samples.len() as f64;
                if jumps > energy * 0.7 || clipped > 0.02 {
                    bad += 1;
                    println!("   suspect : {} ({:.2}, {clipped:.3})", t.name, jumps / energy);
                }
            }
            println!("{} : {} musiques, {bad} à revoir ; {:?}", game.title, tracks.len(), tracks.iter().take(if std::env::var("DECOMPII_TOUS").is_ok() { usize::MAX } else { 4 }).map(|t| (&t.name, t.secs)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn adts_frames_lose_their_crc() {
        // Deux trames de 11 octets avec somme de contrôle, puis une de 8 sans.
        let crc = |b: u8| vec![0xFF, 0xF0, 0x4C, 0x80, 0x01, 0x7F, 0xFC, 0xAA, 0xBB, b, b];
        let mut data = [crc(1), crc(2)].concat();
        data.extend_from_slice(&[0xFF, 0xF1, 0x4C, 0x80, 0x01, 0x1F, 0xFC, 3]);
        let out = without_crc(&data);
        assert_eq!(out.len(), 9 + 9 + 8);
        assert_eq!(&out[..9], [0xFF, 0xF1, 0x4C, 0x80, 0x01, 0x3F, 0xFC, 1, 1]);
        assert_eq!(adts(&out).map(|a| a.1), Some(3 * 1024));
    }

    #[test]
    fn procyon_predicts_from_the_last_two() {
        // Coefficients 1 (60/64), échelle 2⁰ : 1, puis 1 + 60/64, etc. ; le reste est ramené au même niveau.
        let mut frame = [0u8; 16];
        frame[0] = 0x01;
        frame[15] = 0x80 ^ 0x1C;
        let out = procyon(&frame, 3);
        assert_eq!(out.len(), 3);
        assert!(out[0] > 0 && out[1] < out[0] && out[2] < out[1]); // 1, 0,94, 0,88 : la voix s'éteint doucement
    }

    #[test]
    fn names_read_well() {
        assert_eq!(pretty("STRM_BN_HONEY_STAGE_F"), "Bn Honey Stage F");
        assert_eq!(pretty("BATTLE2_0.x.32.c4"), "Battle2 0");
        assert_eq!(pretty("song_KoopaCastle2.dspadpcm"), "Koopa Castle2");
        assert_eq!(pretty("01_Title_master_i32.dspadpcm"), "01 Title");
    }
}
