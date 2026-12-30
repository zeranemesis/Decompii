//! Les mods des jeux sur cartouche. Leurs moteurs n'ont pas l'outil `mods.py` de ctrnative et dolnative : tout se fait ici, dans
//! les dossiers et sous les noms de leurs propres menus, qui voient donc les mêmes mods et les mêmes sauvegardes.
//! gb-recomp, segamark3native, mk-1601native et nes-recomp jouent un mod à la fois, posé sur une copie du jeu au lancement ; ultranative les
//! pose lui-même, d'après son `mods.txt`, et snes-recomp d'après ses réglages. La copie du joueur n'est jamais modifiée.
use crate::{
    engines::{self, Engine},
    library::{Game, write_atomic},
    mods::Mod,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const PATCHES: [&str; 3] = ["ips", "bps", "ups"];
/// Aucune cartouche n'est plus grosse.
const MOST: u64 = 128 << 20;
/// Ce que Decompii sait des mods d'un jeu, à côté d'eux : celui qui est actif, et leur page sur GameBanana.
const NOTES: &str = "decompii.json";

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Un fichier qui est un mod pour ce moteur : un correctif, ou un jeu entier qui prend la place de l'autre.
fn wanted(engine: &Engine, path: &Path) -> bool {
    let e = ext(path);
    if engine.is_snes() {
        return ["ips", "ebp", "bps", "zspr", "xdelta", "xdelta3", "vcdiff"].contains(&e.as_str());
    }
    let more: &[&str] = match engine.id {
        "ultranative" => &["xdelta", "xdelta3", "vcdiff"],
        "mk-1601native" => &["bin", "md", "gen", "smd"],
        "segamark3native" => &["sms"],
        "nes-recomp" => &["nes"],
        _ => &[],
    };
    PATCHES.contains(&e.as_str()) || more.contains(&e.as_str())
}

/// Une texture au nom « Rice », que seul ultranative remplace : « JEU#CRC#format#taille_all.png ».
fn texture(engine: &Engine, path: &Path) -> bool {
    engine.is_n64() && ext(path) == "png" && name_of(path).matches('#').count() >= 3
}

/// Le dossier des mods de ce jeu, sous le nom que lui donne son moteur ; le joueur a pu le mettre ailleurs.
pub fn dir(game: &Game) -> PathBuf {
    let (home, name) = (game.engine.home(), stem(&game.rom));
    let (settings, key, id) = match game.engine.id {
        "ultranative" => ("menu.txt", "mods", game.code.clone()),
        "mk-1601native" => ("reglages.txt", "dossier_mods", name),
        "nes-recomp" | "snes-recomp" => ("", "", name),
        _ => ("", "", format!("{name}.{}", kind(game))),
    };
    let moved = engines::pairs(&home.join(settings)).remove(key).filter(|d| !d.is_empty());
    moved.map_or_else(|| home.join("mods"), PathBuf::from).join(id)
}

/// L'extension de la cartouche, dans son archive ou non.
fn kind(game: &Game) -> String {
    ext(if game.inner.is_empty() { &game.rom } else { Path::new(&game.inner) })
}

fn notes(dir: &Path) -> Value {
    fs::read(dir.join(NOTES)).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn keep_notes(dir: &Path, notes: &Value) -> Result<(), String> {
    write_atomic(&dir.join(NOTES), notes.to_string().as_bytes()).map_err(|e| e.to_string())
}

/// Les lignes de `mods.txt` : « 1 nom » pour un mod actif, dans l'ordre où ils se posent.
fn order(dir: &Path) -> Vec<(bool, String)> {
    let text = fs::read_to_string(dir.join("mods.txt")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once(' ')).map(|(on, name)| (on == "1", name.to_string())).collect()
}

/// Ce que snes-recomp note d'un mod actif, une ligne « mod= » de ses réglages : le jeu, puis le fichier, seul ou dans le dossier de son mod.
fn mark(game: &Game, dir: &Path, file: &Path) -> String {
    let inside = file.strip_prefix(dir).unwrap_or(file).to_string_lossy().replace('\\', "/");
    format!("mod={}|{inside}", stem(&game.rom))
}

/// Ses réglages une fois ce mod activé, seul de ce jeu, ou écarté. Tout le reste est au joueur.
fn marked(settings: &str, mark: &str, on: bool) -> String {
    let game = mark.split_once('|').map_or(mark, |(game, _)| game);
    let mut lines: Vec<&str> = settings.lines().filter(|l| if on { l.split_once('|').is_none_or(|(g, _)| g != game) } else { *l != mark }).collect();
    if on {
        lines.push(mark);
    }
    lines.iter().flat_map(|l| [l, "\n"]).collect()
}

pub fn list(game: &Game) -> Vec<Mod> {
    let (dir, n64) = (dir(game), game.engine.is_n64());
    let (notes, order) = (notes(&dir), order(&dir));
    let inside = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<PathBuf>>();
    let mut paths = inside(&dir);
    let settings = if game.engine.is_snes() { fs::read_to_string(game.engine.home().join("reglages.txt")).unwrap_or_default() } else { String::new() };
    if game.engine.is_snes() {
        // Son menu range chaque mod dans un dossier.
        let more: Vec<PathBuf> = paths.iter().filter(|p| p.is_dir()).flat_map(|d| inside(d)).collect();
        paths.extend(more);
    }
    paths.retain(|p| if p.is_dir() { n64 && !name_of(p).starts_with('.') } else { wanted(game.engine, p) });
    paths.sort();
    let one = |path: PathBuf| {
        let file = name_of(&path);
        let info = &notes["mods"][&file];
        let word = |key: &str| info[key].as_str().unwrap_or_default().to_string();
        let on = if n64 { order.iter().any(|(on, name)| *on && *name == file) } else if game.engine.is_snes() { settings.lines().any(|l| l == mark(game, &dir, &path)) } else { notes["actif"].as_str() == Some(&file) };
        let effect = if path.is_dir() {
            tr!("remplace des textures")
        } else if n64 || game.engine.is_snes() || PATCHES.contains(&ext(&path).as_str()) {
            tr!("change le code du jeu")
        } else {
            tr!("prend la place du jeu")
        };
        let author = word("auteur");
        let detail = if author.is_empty() { effect.into() } else { format!("{author}  ·  {effect}") };
        let name = if path.is_dir() { file } else { stem(&path) };
        Mod { id: word("id"), name, detail, on: Some(on), bytes: 0, dir: path }
    };
    paths.into_iter().map(one).collect()
}

/// Active ou écarte un mod. Un correctif fait pour une autre version du jeu est refusé tout de suite, et non au lancement.
pub fn set_on(m: &Mod, on: bool, game: &Game) -> Result<(), String> {
    let (dir, file) = (dir(game), name_of(&m.dir));
    if on && m.dir.is_file() {
        try_on(game, &m.dir)?;
    }
    if game.engine.is_n64() {
        let mut lines = order(&dir);
        match lines.iter_mut().find(|(_, name)| *name == file) {
            Some(line) => line.0 = on,
            None => lines.push((on, file)),
        }
        let text: String = lines.iter().map(|(on, name)| format!("{} {name}\n", *on as u32)).collect();
        return write_atomic(&dir.join("mods.txt"), text.as_bytes()).map_err(|e| e.to_string());
    }
    if game.engine.is_snes() {
        let file = game.engine.home().join("reglages.txt");
        let settings = match fs::read_to_string(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            read => read.unwrap_or_default(),
        };
        return write_atomic(&file, marked(&settings, &mark(game, &dir, &m.dir), on).as_bytes()).map_err(|e| e.to_string());
    }
    let mut notes = notes(&dir);
    if on {
        notes["actif"] = file.into();
    } else if notes["actif"].as_str() == Some(&file) {
        notes["actif"] = Value::Null;
    }
    keep_notes(&dir, &notes)
}

/// Le mod, et ce que les menus des moteurs gardent de lui : `.txt`, `.jpg`, `.fiche`, `.fiches/<mod>`.
pub fn remove(m: &Mod) -> std::io::Result<()> {
    if m.dir.is_dir() { fs::remove_dir_all(&m.dir)? } else { fs::remove_file(&m.dir)? }
    let file = name_of(&m.dir);
    let _ = fs::remove_dir_all(m.dir.with_file_name(".fiches").join(&file));
    for beside in [m.dir.with_file_name(format!("{file}.fiche")), m.dir.with_extension("txt"), m.dir.with_extension("jpg")] {
        if file != name_of(&beside) {
            let _ = fs::remove_file(beside); // la plupart n'existent pas
        }
    }
    // snes-recomp : l'image et la description du mod, une fois son dernier correctif parti.
    if let Some(home) = m.dir.parent() {
        let left: Vec<PathBuf> = fs::read_dir(home).into_iter().flatten().flatten().map(|e| e.path()).collect();
        if !left.is_empty() && left.iter().all(|p| ["image", "description.txt"].contains(&name_of(p).as_str())) {
            left.iter().for_each(|p| drop(fs::remove_file(p)));
            let _ = fs::remove_dir(home);
        }
    }
    Ok(())
}

// ---- Au lancement ----

/// La cartouche elle-même, sortie de son archive, dans l'ordre d'octets qu'attendent les correctifs.
pub fn cartridge(game: &Game) -> Result<Vec<u8>, String> {
    let mut rom = vec![];
    let file = fs::File::open(&game.rom).map_err(|e| e.to_string())?;
    if game.inner.is_empty() {
        file.take(MOST).read_to_end(&mut rom).map_err(|e| e.to_string())?;
    } else {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        zip.by_name(&game.inner).map_err(|e| e.to_string())?.take(MOST).read_to_end(&mut rom).map_err(|e| e.to_string())?;
    }
    if game.engine.is_n64() {
        match rom.first() {
            Some(0x37) => rom.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)),
            Some(0x40) => rom.chunks_exact_mut(4).for_each(<[u8]>::reverse),
            _ => {}
        }
    }
    // Les anciens copieurs mettaient 512 octets devant les jeux Super Nintendo.
    if game.engine.is_snes() && rom.len() % 1024 == 512 {
        rom.drain(..512);
    }
    Ok(if game.engine.is_mega_drive() { straight(rom) } else { rom })
}

/// Des copies de Mega Drive viennent par blocs de 16 Ko, octets impairs d'abord, derrière un en-tête de 512 ; d'autres ont leurs
/// octets échangés par deux. Comme `straight` de mk-1601native.
fn straight(mut rom: Vec<u8>) -> Vec<u8> {
    let sega = |rom: &[u8], at: usize| rom.get(at..at + 4) == Some(b"SEGA");
    let marked = rom.get(8..10) == Some(&[0xAA, 0xBB]) || !sega(&rom, 0x280) && !sega(&rom, 0x300);
    if rom.len() % 0x4000 == 512 && marked && !sega(&rom, 0x100) {
        rom.drain(..512);
        for block in rom.chunks_exact_mut(0x4000) {
            let old = block.to_vec();
            for k in 0..0x2000 {
                (block[k * 2 + 1], block[k * 2]) = (old[k], old[k + 0x2000]);
            }
        }
    }
    if rom.get(0x100..0x104) == Some(b"ESAG") {
        rom.chunks_exact_mut(2).for_each(|w| w.swap(0, 1));
    }
    rom
}

/// Le jeu une fois ce mod posé. `None` : seul son moteur sait lire ce format.
fn try_on(game: &Game, file: &Path) -> Result<Option<Vec<u8>>, String> {
    let with = fs::read(file).map_err(|e| e.to_string())?;
    if game.engine.is_snes() {
        return if [&[0xD6, 0xC3, 0xC4, 0][..], b"ZSPR"].iter().any(|h| with.starts_with(h)) {
            Ok(None)
        } else if with.starts_with(b"BPS1") {
            // Fait pour le jeu seul, ou pour une copie avec l'en-tête d'un copieur, comme les essaie snes-recomp.
            let rom = cartridge(game)?;
            let [low, high] = [rom.len() >> 13, rom.len() >> 21].map(|b| b as u8);
            let front = |start: &[u8]| [start, &vec![0; 512 - start.len()], &rom].concat();
            let copied = [&[][..], &[low, high], &[low, high, 0, 0, 0, 0, 0, 0, 0xAA, 0xBB, 4]].into_iter().find_map(|start| apply(&front(start), &with).ok());
            copied.map_or_else(|| apply(&rom, &with), Ok).map(Some)
        } else {
            apply(&cartridge(game)?, &with).map(Some)
        };
    }
    let patch = [&b"PATCH"[..], b"BPS1", b"UPS1"].iter().any(|h| with.starts_with(h));
    if !patch && PATCHES.contains(&ext(file).as_str()) {
        return Err(tr!("Ce correctif est illisible").into());
    }
    if !patch && game.engine.is_n64() {
        return Ok(None);
    }
    if !patch {
        let whole = if game.engine.is_mega_drive() { straight(with) } else { with };
        // Un `.bin` peut être n'importe quoi.
        let fine = !game.engine.is_mega_drive() || whole.get(0x100..0x104) == Some(b"SEGA");
        return fine.then_some(Some(whole)).ok_or_else(|| tr!("Ce fichier n'est pas un jeu Mega Drive").into());
    }
    let mut out = apply(&cartridge(game)?, &with)?;
    // Beaucoup de jeux Mega Drive s'arrêtent sur un écran rouge quand leur somme est fausse, et bien des correctifs la laissent ainsi.
    if game.engine.is_mega_drive() && let Some(end) = out.get(0x1A4..0x1A8).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize) {
        let body = out.get(0x200..out.len().min(end.saturating_add(1))).unwrap_or(&[]);
        let sum = body.chunks_exact(2).fold(0u16, |s, w| s.wrapping_add(u16::from_be_bytes([w[0], w[1]])));
        out[0x18E..0x190].copy_from_slice(&sum.to_be_bytes());
    }
    Ok(Some(out))
}

/// Le fichier à ouvrir : la copie du joueur, ou celle qui porte son mod actif, refaite à chaque fois. Elle a le nom que le moteur
/// donne à ce mélange, « Jeu + Mod » : la partie est la même, lancée d'ici ou de son menu.
pub fn to_play(game: &Game, data: &Path) -> Result<PathBuf, String> {
    if game.engine.is_snes() {
        return Ok(game.rom.clone()); // il pose ses mods lui-même
    }
    let ready = data.join("cartouches").join(game.engine.id);
    let _ = fs::remove_dir_all(&ready); // celle de la partie d'avant
    let mods = dir(game);
    let Some(file) = notes(&mods)["actif"].as_str().map(|f| mods.join(name_of(Path::new(f)))).filter(|f| f.is_file()) else { return Ok(game.rom.clone()) };
    let played = try_on(game, &file).map_err(|e| format!("{} : {e}", stem(&file)))?.unwrap_or_default();
    let to = ready.join(format!("{} + {}.{}", stem(&game.rom), stem(&file), if game.engine.is_mega_drive() { "md".into() } else { kind(game) }));
    fs::create_dir_all(&ready).and_then(|()| fs::write(&to, played)).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Pour ultranative : le dossier d'un jeu N64 avec ses correctifs actifs, et leur liste. Un jeu modifié a ses propres sauvegardes,
/// dans « code-… » ; son menu reconnaît ce dossier aux fichiers dont il vient, notés dans `rom.txt`.
pub fn n64_place(game: &Game, jobs: &Path) -> (String, String) {
    let mods = dir(game);
    let patches: Vec<PathBuf> = order(&mods).into_iter().filter(|(on, _)| *on).map(|(_, name)| mods.join(name)).filter(|p| p.is_file() && wanted(game.engine, p)).collect();
    if patches.is_empty() {
        return (game.code.clone(), String::new());
    }
    // `mods::fichiers` d'ultranative : noms, tailles et dates, avec les sommes de l'en-tête.
    let mark = |p: &Path| {
        let m = fs::metadata(p).ok();
        let date = m.as_ref().and_then(|m| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}/{}/{date}", name_of(p), m.map_or(0, |m| m.len()))
    };
    let mut head = [0; 0x18];
    let _ = fs::File::open(&game.rom).and_then(|mut f| f.read_exact(&mut head));
    let sums: String = head[0x10..].iter().map(|b| format!("{b:02x}")).collect();
    let marks = [mark(&game.rom), sums].into_iter().chain(patches.iter().map(|p| mark(p))).collect::<Vec<_>>().join("/");
    let known = fs::read_dir(jobs).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| name_of(p).starts_with(&format!("{}-", game.code)));
    let mine = known.into_iter().find(|p| engines::pairs(&p.join("rom.txt")).get("fichiers").is_some_and(|f| f.split('|').any(|f| f == marks)));
    let place = mine.map_or_else(|| format!("{}-{:016x}", game.code, fnv(marks.as_bytes())), |p| name_of(&p));
    (place, patches.iter().map(|p| name_of(p)).collect::<Vec<_>>().join("|"))
}

/// Un nom de dossier qui ne change pas d'une version de Decompii à l'autre, ce que Rust ne promet pas du sien.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

// ---- Les correctifs, comme dans gb-recomp ----

fn crc(data: &[u8]) -> u32 {
    let mut sum = flate2::Crc::new();
    sum.update(data);
    sum.sum()
}

fn apply(rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || tr!("Ce correctif est illisible").to_string();
    if let Some(p) = patch.strip_prefix(b"PATCH") {
        return ips(rom, p).ok_or_else(bad);
    }
    if patch.len() < 16 {
        return Err(bad());
    }
    // À la fin : les sommes du jeu avant, du jeu après, et du correctif lui-même.
    let end = patch.len() - 12;
    let sum = |k: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| patch[end + k * 4 + i]));
    if sum(2) != crc(&patch[..end + 8]) {
        return Err(bad());
    }
    if sum(0) != crc(rom) {
        return Err(tr!("Ce correctif est fait pour une autre version du jeu").into());
    }
    let p = &patch[4..end];
    if patch.starts_with(b"BPS1") { bps(rom, p) } else { ups(rom, p) }.filter(|out| crc(out) == sum(1)).ok_or_else(bad)
}

/// Des places et ce qui y va ; aucune somme ne dit si c'est le bon jeu.
fn ips(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let mut out = rom.to_vec();
    let mut take = |n: usize| {
        let (a, b) = p.split_at_checked(n)?;
        p = b;
        Some(a)
    };
    let big = |b: &[u8]| b.iter().fold(0, |v, &b| v << 8 | b as usize);
    loop {
        let at = take(3)?;
        if at == b"EOF" {
            // Le jeu est parfois coupé là.
            if let Some(n) = take(3) {
                out.truncate(big(n));
            }
            return Some(out);
        }
        let (at, n) = (big(at), big(take(2)?));
        let (n, data) = if n == 0 { (big(take(2)?), take(1)?) } else { (n, take(n)?) };
        if out.len() < at + n {
            out.resize(at + n, 0);
        }
        out[at..at + n].iter_mut().zip(data.iter().cycle()).for_each(|(o, v)| *o = *v);
    }
}

/// Un nombre de BPS et d'UPS.
fn number(p: &mut &[u8]) -> Option<u64> {
    let (mut v, mut unit) = (0u64, 1u64);
    loop {
        let (&b, rest) = p.split_first()?;
        *p = rest;
        v = v.checked_add((b as u64 & 127).checked_mul(unit)?)?;
        if b & 128 != 0 {
            return Some(v);
        }
        unit = unit.checked_mul(128)?;
        v = v.checked_add(unit)?;
    }
}

fn bps(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let p = &mut p;
    let (from, to, note) = (number(p)?, number(p)?, number(p)?);
    if from != rom.len() as u64 || to > MOST {
        return None;
    }
    *p = p.get(note as usize..)?;
    let mut out: Vec<u8> = Vec::with_capacity(to as usize);
    // Où se sont arrêtées les dernières copies, depuis le jeu et depuis le résultat.
    let mut at = [0i64; 2];
    while !p.is_empty() {
        let v = number(p)?;
        let n = (v >> 2) as usize + 1;
        if n as u64 > to - out.len() as u64 {
            return None;
        }
        match v & 3 {
            0 => out.extend(rom.get(out.len()..out.len() + n)?),
            1 => {
                out.extend(p.get(..n)?);
                *p = &p[n..];
            }
            k => {
                let (d, a) = (number(p)?, &mut at[k as usize - 2]);
                *a = a.checked_add(if d & 1 != 0 { -((d >> 1) as i64) } else { (d >> 1) as i64 })?;
                let start = usize::try_from(*a).ok()?;
                let range = start..start.checked_add(n)?;
                if k == 2 {
                    out.extend(rom.get(range)?);
                } else {
                    // Il peut relire ce qu'il vient d'écrire.
                    for i in range {
                        out.push(*out.get(i)?);
                    }
                }
                *a += n as i64;
            }
        }
    }
    (out.len() as u64 == to).then_some(out)
}

fn ups(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let p = &mut p;
    let (from, to) = (number(p)?, number(p)?);
    if from != rom.len() as u64 || to > MOST {
        return None;
    }
    let mut out = rom.to_vec();
    out.resize(to as usize, 0);
    let mut at = 0usize;
    while !p.is_empty() {
        at = at.checked_add(number(p)? as usize)?;
        loop {
            let (&x, rest) = p.split_first()?;
            *p = rest;
            if let Some(o) = out.get_mut(at) {
                *o ^= x;
            }
            at += 1;
            if x == 0 {
                break;
            }
        }
    }
    Some(out)
}

// ---- GameBanana ----

fn site() -> String {
    // Les essais installent un mod à eux, depuis un serveur à eux.
    #[cfg(test)]
    if let Ok(own) = std::env::var("DECOMPII_SITE") {
        return own;
    }
    "https://gamebanana.com".into()
}

async fn ask(http: &reqwest::Client, path: &str) -> Result<Value, String> {
    let gone = || tr!("GameBanana ne répond pas").to_string();
    let resp = http.get(format!("{}/apiv11/{path}", site())).send().await.and_then(|r| r.error_for_status()).map_err(|_| gone())?;
    let body = crate::engines::body(resp, crate::engines::ANSWER).await.ok_or_else(gone)?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

/// « Legend of Zelda, The - The Minish Cap » et « The Legend of Zelda: The Minish Cap » sont le même jeu.
fn words(title: &str) -> BTreeSet<String> {
    let end = title.find(['(', '[']).filter(|&i| i > 0).unwrap_or(title.len());
    let title = title[..end].to_lowercase().replace('é', "e").replace('\'', "");
    title.split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "the" | "and" | "version")).map(|w| if w == "six" { "6" } else { w }.to_string()).collect()
}

/// À quel point cette page du site est celle du jeu : 0, elle nomme sa console ; 1, elle n'en nomme aucune. « Pokémon Red and
/// Blue » vaut pour deux jeux.
fn about(page: &str, game: &Game) -> Option<usize> {
    let mine = words(&game.english);
    let same = |page: &BTreeSet<String>| {
        page.symmetric_difference(&mine).all(|w| game.engine.is_n64() && ["64", "n64", "nintendo", "007"].contains(&w.as_str()))
    };
    let halves = page.split_once(" and ").or(page.split_once(" & ")).is_some_and(|(a, b)| {
        let (first, second) = (words(a), words(b));
        // « Pokémon Red » d'un côté ; « Pokémon » et « Blue » de l'autre.
        let shared: BTreeSet<String> = words(a.rsplit_once(' ').map_or("", |(start, _)| start)).union(&second).cloned().collect();
        same(&first) || same(&shared)
    });
    if !same(&words(page)) && !halves {
        return None;
    }
    let names: &[&str] = match game.engine.id {
        "segamark3native" => &["Master System", "SMS"],
        // Le site distingue l'original de ses reprises par son année.
        "mk-1601native" => &["Genesis", "Mega Drive", "(1988", "(1989", "(199"],
        "gb-recomp" => &["Game Boy", "GB"],
        "nes-recomp" => &["(NES", "Famicom", "(198", "(199"],
        "snes-recomp" => &["SNES", "Super Nintendo", "Super Famicom", "(199"],
        _ => &["64"],
    };
    match page.find('(') {
        Some(i) => names.iter().any(|n| page[i..].contains(n)).then_some(0),
        None => Some(1),
    }
}

/// Une page de GameBanana, les plus téléchargés d'abord, et s'il en reste après elle.
pub async fn online(http: &reqwest::Client, game: &Game, page: u32) -> Result<(Vec<Mod>, bool), String> {
    let query = words(&game.english).into_iter().collect::<Vec<_>>().join("%20");
    // Des lettres accentuées ou japonaises : reqwest les code lui-même dans l'adresse.
    let found = ask(http, &format!("Util/Search/Results?_sModelName=Game&_sOrder=best_match&_sSearchString={query}&_nPage=1&_nPerpage=50")).await?;
    let records = |v: &Value| v["_aRecords"].as_array().cloned().unwrap_or_default();
    let pages = records(&found).into_iter().filter_map(|g| Some((about(g["_sName"].as_str()?, game)?, g["_idRow"].as_u64()?)));
    let Some((_, id)) = pages.min() else { return Err(tr!("GameBanana n'a pas de page pour ce jeu").into()) };
    let found = ask(http, &format!("Mod/Index?_nPage={page}&_nPerpage=30&_aFilters%5BGeneric_Game%5D={id}&_sSort=Generic_MostDownloaded")).await?;
    let word = |v: &Value| crate::friends::plain(v.as_str().unwrap_or_default(), 100);
    let one = |m: Value| {
        let (author, category, likes) = (word(&m["_aSubmitter"]["_sName"]), word(&m["_aRootCategory"]["_sName"]), m["_nLikeCount"].as_u64().unwrap_or(0));
        let detail = tr!("{0}  ·  {1}  ·  {2} j'aime", author, category, likes);
        Some(Mod { id: m["_idRow"].as_u64()?.to_string(), name: word(&m["_sName"]), detail, on: None, bytes: 0, dir: PathBuf::new() })
    };
    let more = found["_aMetadata"]["_nRecordCount"].as_u64().is_some_and(|n| n > page as u64 * 30);
    Ok((records(&found).into_iter().filter(|m| m["_bHasFiles"] != false).filter_map(one).collect(), more))
}

/// Ce que Windows refuse dans un nom de fichier n'y entre pas, ni rien qui mène ailleurs.
fn safe(name: &str) -> String {
    let kept: String = name.chars().filter(|c| c.is_alphanumeric() || " -_()'.".contains(*c)).take(60).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([' ', '.']).into()
}

/// Un dossier de travail à côté des mods, effacé quoi qu'il arrive.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Télécharge un mod et garde ce qui va au jeu : son correctif, le jeu entier, ou ses textures. Il est actif aussitôt.
pub async fn install(http: &reqwest::Client, game: &Game, id: &str) -> Result<(), String> {
    let info = ask(http, &format!("Mod/{}?_csvProperties=_sName,_aSubmitter,_aFiles", id.parse::<u64>().map_err(|e| e.to_string())?)).await?;
    let mut why = tr!("Rien dans ce mod ne va à ce moteur : ni correctif, ni jeu, ni textures").to_string();
    for file in info["_aFiles"].as_array().into_iter().flatten().filter(|f| crate::mods::fine(f)) {
        let (Some(name), Some(number), Some(size)) = (file["_sFile"].as_str(), file["_idRow"].as_u64(), file["_nFilesize"].as_u64()) else { continue };
        let packed = ["zip", "7z", "rar"].contains(&ext(Path::new(name)).as_str());
        if packed {
            // Le site dit ce que contient une archive : inutile de télécharger ce qui ne servira pas.
            let useful = |l: &str| wanted(game.engine, Path::new(l.trim())) || texture(game.engine, Path::new(l.trim()));
            let inside = http.get(format!("{}/apiv11/File/{number}/RawFileList", site())).send().await.ok();
            let inside = match inside { Some(r) => crate::engines::body(r, crate::engines::ANSWER).await.unwrap_or_default(), None => vec![] };
            let inside = String::from_utf8_lossy(&inside);
            if !inside.lines().any(useful) {
                continue;
            }
        } else if !wanted(game.engine, Path::new(name)) {
            continue;
        }
        let dir = dir(game);
        let work = Work(dir.join(format!(".decompii-{}", std::process::id())));
        let archive = work.0.join(format!("recu.{}", ext(Path::new(name))));
        fs::create_dir_all(&work.0).map_err(|e| e.to_string())?;
        download(http, number, size, &archive).await?;
        let files = if packed { unpack(&archive, &work.0.join("contenu"))? } else { vec![archive] };
        match settle(game, &dir, &files, name, &info, id) {
            Ok(()) => return Ok(()),
            Err(e) => why = e, // un autre fichier du mod est peut-être pour cette version du jeu
        }
    }
    Err(why)
}

async fn download(http: &reqwest::Client, number: u64, size: u64, to: &Path) -> Result<(), String> {
    let text = |e: reqwest::Error| tr!("Téléchargement interrompu : {0}", e.without_url());
    let mut resp = http.get(format!("{}/dl/{number}", site())).send().await.and_then(|r| r.error_for_status()).map_err(text)?;
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut got = 0;
    while let Some(chunk) = resp.chunk().await.map_err(text)? {
        got += chunk.len() as u64;
        if got > size {
            return Err(tr!("Paquet plus gros qu'annoncé, installation refusée").into());
        }
        file.write_all(&chunk).map_err(|e| e.to_string())?;
    }
    if got < size {
        return Err(tr!("Téléchargement interrompu : {0}", crate::storage::size(got)));
    }
    Ok(())
}

/// Ouvre une archive avec le `tar` de Windows, qui lit aussi `.7z` et `.rar` et ne laisse rien sortir du dossier.
fn unpack(archive: &Path, dir: &Path) -> Result<Vec<PathBuf>, String> {
    let bad = || tr!("Archive illisible : {0}", name_of(archive));
    let own = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32/tar.exe")).filter(|t| t.is_file());
    let tar = || engines::quiet(own.clone().unwrap_or_else(|| "tar".into()));
    let list = tar().arg("-tvf").arg(archive).output().map_err(|e| e.to_string())?;
    // Droits, liens, propriétaire, groupe, taille : une petite archive peut en cacher une énorme.
    let total: u64 = String::from_utf8_lossy(&list.stdout).lines().filter_map(|l| l.split_whitespace().nth(4)?.parse::<u64>().ok()).sum();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if crate::storage::space(dir).is_some_and(|(free, _)| free < total + (1 << 30)) {
        return Err(tr!("Pas assez de place : il faut environ {0}, il reste {1}.", crate::storage::size(total + (1 << 30)), crate::storage::size(crate::storage::space(dir).map_or(0, |s| s.0))));
    }
    if !list.status.success() || !tar().arg("-xf").arg(archive).arg("-C").arg(dir).status().is_ok_and(|s| s.success()) {
        return Err(bad());
    }
    let (mut files, mut dirs) = (vec![], vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for entry in fs::read_dir(d).into_iter().flatten().flatten() {
            // `file_type` ne suit pas les liens : aucun n'est lu.
            match entry.file_type() {
                Ok(t) if t.is_dir() => dirs.push(entry.path()),
                Ok(t) if t.is_file() => files.push(entry.path()),
                _ => {}
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Range ce qui sert, sous le nom du mod. Souvent un correctif par version du jeu : seuls ceux qui vont à celle-ci sont gardés.
fn settle(game: &Game, dir: &Path, files: &[PathBuf], file: &str, info: &Value, id: &str) -> Result<(), String> {
    let title = safe(info["_sName"].as_str().unwrap_or("mod"));
    let title = if title.is_empty() { format!("mod {id}") } else { title };
    let mut kept: Vec<PathBuf> = vec![];
    let mut why = tr!("Rien dans ce mod ne va à ce moteur : ni correctif, ni jeu, ni textures").to_string();
    for path in files.iter().filter(|p| wanted(game.engine, p)) {
        if let Err(e) = try_on(game, path) {
            why = e;
            continue;
        }
        let own = if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("recu.")) { stem(Path::new(file)) } else { stem(path) };
        let own = safe(&own);
        let to = dir.join(if own == title || own.is_empty() { format!("{title}.{}", ext(path)) } else { format!("{title} - {own}.{}", ext(path)) });
        fs::rename(path, &to).map_err(|e| e.to_string())?;
        kept.push(to);
    }
    let textures: Vec<&PathBuf> = files.iter().filter(|p| texture(game.engine, p)).collect();
    if kept.is_empty() && !textures.is_empty() {
        let to = dir.join(&title);
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        for path in textures {
            // Le même nom dans deux sous-dossiers : le premier est gardé.
            let to = to.join(name_of(path));
            if !to.exists() {
                fs::rename(path, to).map_err(|e| e.to_string())?;
            }
        }
        kept.push(to);
    }
    let Some(first) = kept.first() else { return Err(why) };
    let mut notes = notes(dir);
    for path in &kept {
        notes["mods"][name_of(path)] = json!({"id": id, "auteur": crate::friends::plain(info["_aSubmitter"]["_sName"].as_str().unwrap_or_default(), 100)});
    }
    keep_notes(dir, &notes)?;
    let m = Mod { id: id.into(), name: String::new(), detail: String::new(), on: Some(false), bytes: 0, dir: first.clone() };
    set_on(&m, true, game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::ENGINES;

    fn game(engine: &str, rom: &Path, title: &str) -> Game {
        let engine = ENGINES.iter().find(|e| e.id == engine).unwrap();
        Game { key: "k".into(), title: title.into(), engine, rom: rom.into(), inner: String::new(), code: "nsme00".into(), cover: String::new(), english: title.into(), encrypted: false, packed: false }
    }

    fn sealed(mut p: Vec<u8>, rom: &[u8], out: &[u8]) -> Vec<u8> {
        p.extend(crc(rom).to_le_bytes());
        p.extend(crc(out).to_le_bytes());
        p.extend(crc(&p).to_le_bytes());
        p
    }

    #[test]
    fn patches() {
        // Deux octets, une répétition qui dépasse la fin, puis une coupe.
        let p = b"PATCH\0\0\x01\0\x02XY\0\0\x05\0\0\0\x04ZEOF";
        assert_eq!(apply(b"abcdef", p).as_deref(), Ok(&b"aXYdeZZZZ"[..]));
        assert_eq!(apply(b"abcdef", &[&p[..], b"\0\0\x03"].concat()).as_deref(), Ok(&b"aXY"[..]));
        assert!(apply(b"abcdef", &p[..p.len() - 1]).is_err() && apply(b"abcdef", b"<html>").is_err());
        // « ab » du jeu, « X » neuf, « ef » du jeu, puis « ef » encore et encore.
        let out = b"abXefefef";
        let p = sealed([b"BPS1", &[0x86, 0x89, 0x80, 0x84, 0x81, b'X', 0x86, 0x88, 0x8F, 0x86][..]].concat(), b"abcdef", out);
        assert_eq!(apply(b"abcdef", &p).as_deref(), Ok(&out[..]));
        assert!(apply(b"abcdeg", &p).unwrap_err().contains("autre version"));
        for k in 0..p.len() {
            let mut bad = p.clone();
            bad[k] ^= 1;
            assert!(apply(b"abcdef", &bad).is_err() && apply(b"abcdef", &p[..k]).is_err());
        }
        // N'importe quoi sous une somme juste : refusé, sans planter.
        for a in 0..=255 {
            for b in 0..=255 {
                let _ = apply(b"abcdef", &sealed(vec![b'B', b'P', b'S', b'1', 0x86, 0x89, 0x80, a, b, 0xFF], b"abcdef", out));
                let _ = apply(b"abcdef", &sealed(vec![b'U', b'P', b'S', b'1', 0x86, 0x88, a, b, 0], b"abcdef", out));
            }
        }
        let p = sealed([b"UPS1", &[0x86, 0x88, 0x81, b'b' ^ b'B', 0, 0x83, b'!', 0][..]].concat(), b"abcdef", b"aBcdef!\0");
        assert_eq!(apply(b"abcdef", &p).as_deref(), Ok(&b"aBcdef!\0"[..]));
    }

    #[test]
    fn super_nintendo_mods() {
        let dir = std::env::temp_dir().join(format!("decompii-snes-{}", std::process::id()));
        fs::create_dir_all(dir.join("Beau")).unwrap();
        let rom: Vec<u8> = (0..0x8000).map(|i| ((i * 7) >> 3) as u8).collect();
        let copied = [&[4, 0][..], &[0; 510], &rom].concat();
        fs::write(dir.join("Jeu (Europe).smc"), &copied).unwrap();
        let game = game("snes-recomp", &dir.join("Jeu (Europe).smc"), "Jeu");
        assert_eq!(cartridge(&game).unwrap(), rom);
        // Un correctif BPS fait pour la copie et son en-tête : tout lire de la source.
        let number = |mut v: usize| {
            let mut out = vec![];
            loop {
                let low = v as u8 & 127;
                v >>= 7;
                if v == 0 {
                    out.push(low | 128);
                    return out;
                }
                out.push(low);
                v -= 1;
            }
        };
        let body = [b"BPS1".to_vec(), number(copied.len()), number(copied.len()), number(0), number((copied.len() - 1) << 2)].concat();
        fs::write(dir.join("a.bps"), sealed(body.clone(), &copied, &copied)).unwrap();
        assert_eq!(try_on(&game, &dir.join("a.bps")), Ok(Some(copied.clone())));
        fs::write(dir.join("b.bps"), sealed(body, b"autre", &copied)).unwrap();
        assert!(try_on(&game, &dir.join("b.bps")).unwrap_err().contains("autre version"));
        fs::write(dir.join("c.zspr"), b"ZSPR").unwrap();
        fs::write(dir.join("d.ips"), b"<html>").unwrap();
        assert!(try_on(&game, &dir.join("c.zspr")) == Ok(None) && try_on(&game, &dir.join("d.ips")).is_err());

        // Ses réglages : un mod à la fois pour ce jeu, sans toucher aux autres lignes.
        let mine = mark(&game, &dir, &dir.join("Beau").join("a.ips"));
        assert_eq!(mine, "mod=Jeu (Europe)|Beau/a.ips");
        let before = "jeton=x|y\nmod=Jeu (Europe)|vieux.ips\nmod=Jeu|autre.ips\ncode=1|Jeu (Europe)|7E0DBE05\n";
        let after = marked(before, &mine, true);
        assert_eq!(after, format!("jeton=x|y\nmod=Jeu|autre.ips\ncode=1|Jeu (Europe)|7E0DBE05\n{mine}\n"));
        assert_eq!(marked(&after, &mine, false), after.replace(&format!("{mine}\n"), ""));

        // Le dossier d'un mod part avec son dernier correctif, pas avant.
        for name in ["a.ips", "b.ips", "image", "description.txt"] {
            fs::write(dir.join("Beau").join(name), "").unwrap();
        }
        let gone = |name: &str| remove(&Mod { id: String::new(), name: String::new(), detail: String::new(), on: None, bytes: 0, dir: dir.join("Beau").join(name) }).unwrap();
        gone("a.ips");
        assert!(dir.join("Beau/image").exists());
        gone("b.ips");
        assert!(!dir.join("Beau").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pages_of_the_site() {
        let is = |engine: &str, page: &str, title: &str| about(page, &game(engine, Path::new("x"), title));
        assert_eq!(is("gb-recomp", "Pokémon Red and Blue", "Pokemon - Red Version"), Some(1));
        assert_eq!(is("gb-recomp", "Pokémon Red and Blue", "Pokemon - Blue Version"), Some(1));
        assert_eq!(is("gb-recomp", "Pokemon FireRed and LeafGreen", "Pokemon - Red Version"), None);
        assert_eq!(is("gb-recomp", "The Legend of Zelda: The Minish Cap", "Legend of Zelda, The - The Minish Cap"), Some(1));
        assert_eq!(is("segamark3native", "Sonic the Hedgehog (Master System)", "Sonic The Hedgehog"), Some(0));
        assert_eq!(is("mk-1601native", "Sonic the Hedgehog (Master System)", "Sonic The Hedgehog"), None);
        assert_eq!(is("mk-1601native", "Sonic The Hedgehog (1991)", "Sonic The Hedgehog"), Some(0));
        assert_eq!(is("mk-1601native", "Sonic the Hedgehog (2006)", "Sonic The Hedgehog"), None);
        assert_eq!(is("nes-recomp", "Metroid (NES)", "Metroid"), Some(0));
        assert_eq!(is("nes-recomp", "Metroid (Game Boy)", "Metroid"), None);
        assert_eq!(is("nes-recomp", "Metroid (SNES)", "Metroid"), None);
        assert_eq!(is("snes-recomp", "Contra III (SNES)", "Contra III"), Some(0));
        assert_eq!(is("snes-recomp", "Contra III (NES)", "Contra III"), None);
        assert_eq!(is("ultranative", "GoldenEye 007", "GoldenEye"), Some(1));
        assert_eq!(is("ultranative", "Super Mario 64 DS", "Super Mario 64"), None);
        assert_eq!(safe("../..\\C:\\Windows?*"), "CWindows");
    }

    #[test]
    fn a_megadrive_copy_in_halves_is_put_straight() {
        let mut whole = vec![0u8; 0x4000];
        whole[0x100..0x104].copy_from_slice(b"SEGA");
        let mut halves = vec![0u8; 512];
        halves.extend(whole.iter().skip(1).step_by(2));
        halves.extend(whole.iter().step_by(2));
        assert_eq!(straight(halves), whole);
        let mut swapped = whole.clone();
        swapped.chunks_exact_mut(2).for_each(|w| w.swap(0, 1));
        assert_eq!(straight(swapped), whole);
    }

    /// Installe un vrai mod de chaque console : `DECOMPII_MODS="moteur|copie|titre|numéro;…" cargo test --release real_mods -- --ignored`,
    /// avec APPDATA et LOCALAPPDATA dans un dossier d'essai.
    #[test]
    #[ignore = "télécharge depuis GameBanana"]
    fn real_mods() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let http = reqwest::Client::builder().user_agent("Decompii").build().unwrap();
        for line in std::env::var("DECOMPII_MODS").unwrap().split(';') {
            let f: Vec<&str> = line.split('|').collect();
            let game = game(f[0], Path::new(f[1]), f[2]);
            match rt.block_on(online(&http, &game, 1)) {
                Ok((mods, more)) => println!("{} : {} mods, suite {more} ; {:?}", f[2], mods.len(), mods.iter().take(6).map(|m| (&m.id, &m.name, &m.detail)).collect::<Vec<_>>()),
                Err(e) => println!("{} : {e}", f[2]),
            }
            if let Some(id) = f.get(3).filter(|i| !i.is_empty()) {
                println!("  installe {id} : {:?}", rt.block_on(install(&http, &game, id)));
                println!("  {:?}", list(&game).iter().map(|m| (&m.name, &m.id, m.on, &m.detail)).collect::<Vec<_>>());
                println!("  joué : {:?}", if game.engine.is_n64() { Ok(n64_place(&game, Path::new("absent")).0.into()) } else { to_play(&game, &std::env::temp_dir().join("decompii-real-mods")) });
            }
        }
    }
}
