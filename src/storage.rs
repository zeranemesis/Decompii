//! La place que prennent les jeux : copies, compilation, disques convertis et mods ; et ce qu'on peut libérer.
use crate::library::Game;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default)]
pub struct Usage {
    copy: u64,
    /// Jeu traduit et compilé.
    build: u64,
    /// Disque extrait ou converti par dolnative.
    disc: u64,
    mods: u64,
    /// Le vide au bout de la cartouche, à en croire son en-tête ; seulement sur Android, où il se retire.
    pub empty: u64,
}

impl Usage {
    pub fn parts(&self) -> [u64; 4] {
        [self.copy, self.build, self.disc, self.mods]
    }

    pub fn total(&self) -> u64 {
        self.parts().iter().sum()
    }

    /// Ce qui se refait tout seul au prochain lancement.
    pub fn freeable(&self) -> u64 {
        self.build + self.disc
    }
}

pub struct Disk {
    pub name: String,
    pub free: u64,
    pub total: u64,
}

/// « 1,4 Go »
pub fn size(bytes: u64) -> String {
    match bytes as f64 {
        b if b >= 1e9 => tr!("{0} Go", format!("{:.1}", b / 1e9)).replace('.', tr!(",")),
        b => tr!("{0} Mo", format!("{:.0}", (b / 1e6).ceil())),
    }
}

pub fn weigh(path: &Path) -> u64 {
    add_up(path, |_, len| len)
}

/// La place vraiment prise sur le disque : moins que la taille quand Windows a compressé le fichier (voir `squeeze`).
fn held(path: &Path) -> u64 {
    add_up(path, on_disk)
}

#[cfg(windows)]
fn on_disk(path: &Path, len: u64) -> u64 {
    let name: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0]).collect();
    let mut high = 0;
    // SAFETY: chemin terminé par zéro, et un entier vivant pendant l'appel.
    let low = unsafe { windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW(name.as_ptr(), &mut high) };
    // 0xFFFF_FFFF dit une erreur, ou par hasard une vraie taille : l'autre est toujours juste.
    if low == u32::MAX { len } else { (u64::from(high) << 32 | u64::from(low)).min(len) }
}

/// Un fichier à trous, ou compressé par son disque, prend moins que sa taille.
#[cfg(not(windows))]
fn on_disk(path: &Path, len: u64) -> u64 {
    fs::metadata(path).map_or(len, |m| (std::os::unix::fs::MetadataExt::blocks(&m) * 512).min(len))
}

fn add_up(path: &Path, one: fn(&Path, u64) -> u64) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_file() {
        return one(path, meta.len());
    }
    // Un lien n'est ni suivi ni compté : il ne prend pas de place ici.
    let inside = fs::read_dir(path).ok().filter(|_| meta.is_dir());
    inside.into_iter().flatten().flatten().map(|e| add_up(&e.path(), one)).sum()
}

fn children(dir: PathBuf) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

fn builds(game: &Game, home: &Path) -> Vec<PathBuf> {
    if game.code.is_empty() {
        return vec![];
    }
    let prefix = format!("{}-", game.code);
    let of_game = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix));
    children(home.join("games")).filter(of_game).collect()
}

/// dolnative nomme ces fichiers d'après la copie, ou d'après le disque contenu dans l'archive.
pub fn discs(game: &Game, home: &Path) -> Vec<PathBuf> {
    let names = [game.rom.file_stem(), Path::new(&game.inner).file_stem()];
    let of_game = |p: &PathBuf| {
        // « Jeu.iso.part » : une conversion arrêtée en route.
        let whole = if p.extension().is_some_and(|e| e == "part") { p.with_extension("") } else { p.clone() };
        *p != game.rom && whole != game.rom && whole.file_stem().is_some() && names.contains(&whole.file_stem())
    };
    children(home.join("discs")).filter(of_game).collect()
}

/// Ce qui tient lieu de copie au joueur : elle-même, ou son archive.
fn copy(game: &Game) -> PathBuf {
    if game.packed {
        return crate::archive::place(&game.rom);
    }
    game.rom.clone()
}

pub fn measure(games: &[Game]) -> HashMap<String, Usage> {
    let sum = |paths: Vec<PathBuf>| paths.iter().map(|p| held(p)).sum();
    let one = |g: &Game| {
        if g.engine.is_steam() {
            return Usage { copy: crate::steam::weight(g), ..Usage::default() };
        }
        let home = g.engine.home();
        Usage { copy: held(&copy(g)), build: sum(builds(g, &home)), disc: sum(discs(g, &home)), mods: g.mods_dir().map_or(0, |d| held(&d)), empty: if cfg!(not(windows)) { tail(&g.rom).unwrap_or(0) } else { 0 } }
    };
    games.iter().map(|g| (g.key.clone(), one(g))).collect()
}

/// Sans la compression de Windows, le jeu compilé reste tel quel.
#[cfg(target_os = "linux")]
pub fn squeeze_build(_: &Game) {}

#[cfg(target_os = "linux")]
pub fn give_back_memory() {
    // SAFETY: rend au système ce que l'allocateur garde libre ; aucune donnée n'est touchée.
    unsafe { libc::malloc_trim(0) };
}

/// Fait compresser le jeu compilé par Windows : chacun lit toujours les mêmes octets, bien moins de place est prise.
#[cfg(windows)]
pub fn squeeze_build(game: &Game) {
    builds(game, &game.engine.home()).iter().for_each(|d| compact(d));
}

/// La même chose pour tout ce que garde ce jeu. Sa copie reste identique à l'octet près. Rend la place gagnée.
#[cfg(windows)]
pub fn squeeze(game: &Game) -> io::Result<u64> {
    let home = game.engine.home();
    // Ces formats sont déjà compressés.
    let packed = |p: &Path| p.extension().is_some_and(|e| ["zip", "7z", "rvz", "wia", "gcz"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let all = builds(game, &home).into_iter().chain(discs(game, &home)).chain([game.rom.clone()]).filter(|p| !packed(p) && p.exists());
    let won = all.map(|p| {
        let before = held(&p);
        compact(&p);
        before.saturating_sub(held(&p))
    }).sum();
    // `compact` rend 0 même quand il n'a rien pu faire : c'est le disque qu'il faut regarder.
    if won == 0 && let Some(disk) = not_ntfs(&game.rom) {
        return Err(io::Error::other(tr!("{0} n'est pas en NTFS, Windows ne peut rien y compresser", disk)));
    }
    Ok(won)
}

/// Le disque de ce fichier, s'il n'est pas en NTFS.
#[cfg(windows)]
fn not_ntfs(path: &Path) -> Option<String> {
    use std::ptr::null_mut as null;
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let path: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let (mut root, mut kind) = ([0u16; 261], [0u16; 32]);
    // SAFETY: textes terminés par zéro, tampons à nous avec leur vraie taille.
    let ok = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), 261) != 0 && GetVolumeInformationW(root.as_ptr(), null(), 0, null(), null(), null(), kind.as_mut_ptr(), 32) != 0 };
    let read = |b: &[u16]| String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or_default());
    (ok && read(&kind) != "NTFS").then(|| read(&root))
}

/// `compact` est dans tous les Windows depuis la version 10. Un disque qui n'est pas en NTFS refuse, et rien ne change.
#[cfg(windows)]
fn compact(path: &Path) {
    let mut cmd = crate::engines::quiet("compact");
    // Sans fenêtre et en basse priorité.
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000 | 0x4000);
    cmd.args(["/c", "/exe:xpress16k", "/i", "/q"]);
    if path.is_dir() {
        let mut all = std::ffi::OsString::from("/s:");
        all.push(path);
        cmd.arg(all);
    } else {
        cmd.arg(path);
    }
    let _ = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}

/// Android n'a pas cette compression : seul le vide au bout des cartouches 3DS est retiré.
#[cfg(not(windows))]
pub fn squeeze(game: &Game) -> io::Result<u64> {
    trim(&game.rom)
}

/// Combien d'octets suivent la dernière partition d'une cartouche 3DS, d'après son en-tête.
fn tail(rom: &Path) -> Option<u64> {
    let mut head = [0; 0x200];
    let mut file = fs::File::open(rom).ok()?;
    io::Read::read_exact(&mut file, &mut head).ok()?;
    let word = |at: usize| u64::from(u32::from_le_bytes(head[at..at + 4].try_into().unwrap()));
    let end = (0..8).map(|i| (word(0x120 + i * 8) + word(0x124 + i * 8)) * 0x200).max()?;
    (&head[0x100..0x104] == b"NCSD" && end >= 0x4000).then(|| file.metadata().ok()?.len().checked_sub(end)).flatten()
}

/// Coupe ce vide, après l'avoir relu en entier : au moindre octet qui n'est pas du remplissage, rien n'est touché.
#[cfg_attr(windows, allow(dead_code))]
fn trim(rom: &Path) -> io::Result<u64> {
    let Some(empty @ 1..) = tail(rom) else { return Ok(0) };
    let mut file = fs::File::options().read(true).write(true).open(rom)?;
    let (len, mut chunk) = (file.metadata()?.len(), vec![0; 1 << 20]);
    io::Seek::seek(&mut file, io::SeekFrom::Start(len - empty))?;
    loop {
        match io::Read::read(&mut file, &mut chunk)? {
            0 => break,
            n if chunk[..n].iter().any(|b| *b != 0xFF) => return Ok(0),
            _ => {}
        }
    }
    file.set_len(len - empty)?;
    Ok(empty)
}

/// Supprime ce que le moteur refait seul. La copie du joueur, ses sauvegardes et ses mods ne sont pas touchés.
pub fn free(game: &Game) -> io::Result<()> {
    free_in(game, &game.engine.home())
}

fn free_in(game: &Game, home: &Path) -> io::Result<()> {
    if !copy(game).is_file() {
        return Err(io::Error::other(tr!("ta copie du jeu est introuvable")));
    }
    // D'abord les restes d'une suppression coupée : ils bloqueraient le renommage.
    let (left, whole): (Vec<_>, Vec<_>) = builds(game, home).into_iter().partition(|d| d.extension().is_some_and(|e| e == "supprime"));
    left.iter().try_for_each(fs::remove_dir_all)?;
    for dir in whole {
        // Renommer échoue si le jeu tourne : on ne le supprime jamais à moitié.
        let doomed = dir.with_file_name(format!("{}.supprime", dir.file_name().unwrap_or_default().to_string_lossy()));
        fs::rename(&dir, &doomed)?;
        fs::remove_dir_all(doomed)?;
    }
    discs(game, home).iter().try_for_each(fs::remove_file)
}

/// Sur Android, la mémoire où sont les jeux ; elle n'a pas de nom.
#[cfg(target_os = "android")]
pub fn disks<'a>(mut dirs: impl Iterator<Item = &'a Path>) -> Vec<Disk> {
    let found = dirs.next().and_then(crate::android::space);
    found.map(|(free, total)| Disk { name: String::new(), free, total }).into_iter().collect()
}

/// Les disques qui portent ces dossiers, sans doublon.
#[cfg(windows)]
pub fn disks<'a>(dirs: impl Iterator<Item = &'a Path>) -> Vec<Disk> {
    let root = |d: &Path| match d.components().next() {
        Some(std::path::Component::Prefix(p)) => Some(p.as_os_str().to_string_lossy().to_uppercase()),
        _ => None,
    };
    let roots: std::collections::BTreeSet<String> = dirs.filter_map(root).collect();
    roots.into_iter().filter_map(|name| space(Path::new(&format!("{name}\\"))).map(|(free, total)| Disk { name, free, total })).collect()
}

#[cfg(windows)]
pub fn space(dir: &Path) -> Option<(u64, u64)> {
    let path: Vec<u16> = dir.join("").to_string_lossy().encode_utf16().chain([0]).collect();
    let (mut free, mut total) = (0, 0);
    // SAFETY: chemin terminé par zéro, et deux entiers vivants pendant l'appel.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0 && total > 0).then_some((free, total))
}

/// Les disques qui portent ces dossiers, sans doublon : chacun a pour nom le dossier où il est monté.
#[cfg(target_os = "linux")]
pub fn disks<'a>(dirs: impl Iterator<Item = &'a Path>) -> Vec<Disk> {
    use std::os::unix::fs::MetadataExt;
    let mount = |d: &Path| {
        // Un dossier pas encore créé ira sur le disque de son parent.
        let d = d.ancestors().find_map(|a| a.canonicalize().ok())?;
        let on = |p: &Path| fs::metadata(p).ok().map(|m| m.dev());
        let own = on(&d)?;
        d.ancestors().take_while(|a| on(a) == Some(own)).last().map(Path::to_path_buf)
    };
    let roots: std::collections::BTreeSet<PathBuf> = dirs.filter_map(mount).collect();
    roots.into_iter().filter_map(|r| space(&r).map(|(free, total)| Disk { name: r.display().to_string(), free, total })).collect()
}

#[cfg(target_os = "linux")]
pub fn space(dir: &Path) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: chemin terminé par zéro, et une structure à nous que l'appel ne fait que remplir.
    let (ok, s) = unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut s), s)
    };
    (ok == 0 && s.f_blocks > 0).then_some((s.f_bavail * s.f_frsize, s.f_blocks * s.f_frsize))
}

#[cfg(target_os = "android")]
pub use crate::android::space;

/// La mémoire vive que Decompii occupe à l'instant.
#[cfg(windows)]
pub fn own_memory() -> u64 {
    use windows_sys::Win32::System::{ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS}, Threading::GetCurrentProcess};
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: `m` est à nous, et sa taille est dite.
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size) } == 0 { 0 } else { m.WorkingSetSize as u64 }
}

#[cfg(windows)]
pub fn give_back_memory() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: deux fois le plus grand nombre : Windows retire du processus toutes les pages qui ne servent pas à l'instant.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(not(windows))]
pub fn own_memory() -> u64 {
    let text = fs::read_to_string("/proc/self/status").unwrap_or_default();
    text.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) << 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frees_only_what_can_be_rebuilt() {
        let base = std::env::temp_dir().join(format!("decompii-place-{}", std::process::id()));
        let put = |path: &str, len: usize| {
            let path = base.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![0; len]).unwrap();
            path
        };
        let rom = put("copies/Zelda.zip", 10);
        let game = Game {
            key: "gc:GZLP01:0".into(),
            title: "Zelda".into(),
            engine: &crate::engines::ENGINES[1],
            rom: rom.clone(),
            inner: "Zelda (Europe).rvz".into(),
            code: "GZLP01".into(),
            cover: String::new(),
            english: String::new(),
            encrypted: false,
            packed: false,
        };
        let gone = [put("games/GZLP01-abc/gen/a.c", 5), put("discs/Zelda (Europe).iso", 7), put("discs/Zelda (Europe).rvz", 3), put("discs/Zelda (Europe).iso.part", 2), put("games/GZLP01-abc.supprime/gen/a.c", 0)];
        let kept = [rom.clone(), put("games/GZLE01-abc/a.c", 5), put("discs/Zelda (USA).iso", 7), put("mods/GZLP01/1/a", 2)];
        assert_eq!(builds(&game, &base).iter().map(|p| weigh(p)).sum::<u64>(), 5);
        assert_eq!(discs(&game, &base).len(), 3);
        free_in(&game, &base).unwrap();
        assert!(gone.iter().all(|p| !p.exists()) && kept.iter().all(|p| p.exists()));

        // La copie est elle-même dans discs/ : jamais supprimée. Sans copie : rien n'est supprimé.
        let only = put("discs/Seul.iso", 7);
        free_in(&Game { rom: only.clone(), inner: String::new(), ..game.clone() }, &base).unwrap();
        assert!(only.exists());
        let again = put("games/GZLP01-abc/a", 1);
        assert!(free_in(&Game { rom: base.join("absent.iso"), ..game }, &base).is_err() && again.exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_true_padding_is_cut() {
        let path = std::env::temp_dir().join(format!("decompii-vide-{}.3ds", std::process::id()));
        let mut rom = vec![7u8; 0x4000];
        rom[0x100..0x104].copy_from_slice(b"NCSD");
        rom[0x120..0x160].fill(0);
        rom[0x120..0x128].copy_from_slice(&[0x10, 0, 0, 0, 0x10, 0, 0, 0]); // 0x2000 + 0x2000
        let try_with = |tail: &[u8]| {
            fs::write(&path, [&rom[..], tail].concat()).unwrap();
            (trim(&path).unwrap(), fs::read(&path).unwrap())
        };
        assert_eq!(try_with(&[0xFF; 3000]), (3000, rom.clone()));
        assert_eq!(try_with(&[]), (0, rom.clone()));
        let mut odd = [0xFF; 3000];
        odd[2999] = 0;
        assert_eq!(try_with(&odd), (0, [&rom[..], &odd].concat()));
        fs::write(&path, &rom[..0x3000]).unwrap(); // une copie coupée
        assert_eq!(trim(&path).unwrap(), 0);
        fs::remove_file(path).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn squeezed_files_stay_the_same() {
        let dir = std::env::temp_dir().join(format!("decompii-serre-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (file, bytes) = (dir.join("jeu.bin"), vec![0xFF; 4 << 20]);
        fs::write(&file, &bytes).unwrap();
        compact(&dir);
        // Un disque qui n'est pas en NTFS garde la taille d'avant.
        assert!(held(&dir) <= weigh(&dir) && fs::read(&file).unwrap() == bytes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!([size(1_459_978_240), size(12_000_000), size(3), size(0)], ["1,5 Go", "12 Mo", "1 Mo", "0 Mo"]);
    }
}
