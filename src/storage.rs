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
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    // Un lien n'est ni suivi ni compté : il ne prend pas de place ici.
    let inside = fs::read_dir(path).ok().filter(|_| meta.is_dir());
    inside.into_iter().flatten().flatten().map(|e| weigh(&e.path())).sum()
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

pub fn measure(games: &[Game]) -> HashMap<String, Usage> {
    let sum = |paths: Vec<PathBuf>| paths.iter().map(|p| weigh(p)).sum();
    let one = |g: &Game| {
        if g.engine.is_steam() {
            return Usage { copy: crate::steam::weight(g), ..Usage::default() };
        }
        let home = g.engine.home();
        Usage { copy: weigh(&g.rom), build: sum(builds(g, &home)), disc: sum(discs(g, &home)), mods: g.mods_dir().map_or(0, |d| weigh(&d)) }
    };
    games.iter().map(|g| (g.key.clone(), one(g))).collect()
}

/// Supprime ce que le moteur refait seul. La copie du joueur, ses sauvegardes et ses mods ne sont pas touchés.
pub fn free(game: &Game) -> io::Result<()> {
    free_in(game, &game.engine.home())
}

fn free_in(game: &Game, home: &Path) -> io::Result<()> {
    if !game.rom.is_file() {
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
#[cfg(not(target_os = "android"))]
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

// shortcut: pas de jauge sous Linux ni macOS ; l'ajouter quand les moteurs y tourneront.
#[cfg(not(any(windows, target_os = "android")))]
pub fn space(_: &Path) -> Option<(u64, u64)> {
    None
}

#[cfg(target_os = "android")]
pub use crate::android::space;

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
    fn sizes_read_well() {
        assert_eq!([size(1_459_978_240), size(12_000_000), size(3), size(0)], ["1,5 Go", "12 Mo", "1 Mo", "0 Mo"]);
    }
}
