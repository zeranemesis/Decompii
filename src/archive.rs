//! Archiver un jeu auquel on ne joue plus : gcnc (Native Neuro) en fait un `.gcnc` à côté, bien plus petit, et rend la copie à
//! l'octet près. Le travail se fait dans un second Decompii sans fenêtre : sa mémoire est rendue à la fin, et l'arrêter ne casse rien.
use crate::{App, Event, engines::Progress, library::{Config, Game}, storage};
use gcnc_core::{collection, reader::Reader};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Mutex, Weak, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

pub const ARCHIVE: &str = "--archiver";
pub const RESTORE: &str = "--restaurer";
/// Déjà compressés : il n'y a presque rien à y gagner.
pub const PACKED: [&str; 6] = ["zip", "7z", "rvz", "wia", "gcz", "ciso"];
/// Ce qui accompagne souvent un jeu dans un .zip, et peut partir avec lui.
const NOTICES: [&str; 7] = ["txt", "nfo", "diz", "url", "htm", "html", "md5"];
/// Jusqu'à cette taille, celle des cartouches, le mode le plus fort de gcnc rend encore un jeu en quelques secondes.
const SMALL: u64 = 128 << 20;

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn beside(rom: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(rom);
    name.push(end);
    name.into()
}

/// Ce que ce travail range à côté le temps de le faire : pas des jeux du joueur.
pub fn is_work(dir: &Path) -> bool {
    dir.extension().is_some_and(|e| e == "archivage")
}

/// « Jeu.iso » → « Jeu.iso.gcnc »
pub fn place(rom: &Path) -> PathBuf {
    beside(rom, ".gcnc")
}

/// Le nom du jeu une fois archivé puis rendu : le sien, ou celui de son .zip.
pub fn plain(game: &Game) -> PathBuf {
    if game.inner.is_empty() { game.rom.clone() } else { game.rom.with_extension(crate::library::extension(&game.inner)) }
}

pub fn can(game: &Game) -> bool {
    !game.packed && !game.encrypted && !game.engine.is_steam() && plain(game).extension().is_some_and(|e| !PACKED.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Un jeu archivé, lu au hasard comme sa copie : assez vite pour son titre et son icône, pas pour y jouer.
pub struct Peek {
    inside: Reader,
    at: u64,
}

pub fn peek(archive: &Path) -> Option<Peek> {
    Some(Peek { inside: Reader::open(File::open(archive).ok()?, 0).ok()?, at: 0 })
}

impl Read for Peek {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.inside.read_at(self.at, out).map_err(|e| io::Error::other(e.to_string()))?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Peek {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.inside.size().checked_add_signed(n),
        };
        self.at = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// Dit au premier Decompii où en est l'étape : « @a 42 ».
struct Tell {
    step: char,
    done: u64,
    all: u64,
    said: u64,
}

impl Tell {
    fn new(step: char, all: u64) -> Tell {
        println!("@{step}");
        Tell { step, done: 0, all: all.max(1), said: 0 }
    }

    fn add(&mut self, n: usize) {
        self.done += n as u64;
        let now = self.done * 100 / self.all;
        if now > self.said {
            self.said = now;
            println!("@{} {now}", self.step);
        }
    }
}

/// Reçoit le jeu sorti de l'archive, et refuse au premier octet qui n'est pas celui de la copie.
struct Same<'a> {
    copy: &'a mut dyn Read,
    chunk: Vec<u8>,
    tell: Tell,
}

impl Write for Same<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.chunk.resize(data.len(), 0);
        self.copy.read_exact(&mut self.chunk)?;
        if self.chunk != data {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.tell.add(data.len());
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Écrit le jeu, et retient l'empreinte de ce qui a été demandé.
struct Written {
    file: File,
    hash: Sha256,
    tell: Tell,
}

impl Write for Written {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.file.write(data)?;
        self.hash.update(&data[..n]);
        self.tell.add(n);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Tout ce que l'archive contient est-il exactement `copy`, long de `len`, ni plus ni moins ?
fn same(archive: &Path, copy: &mut dyn Read, len: u64, threads: usize) -> Done<()> {
    let mut out = Same { copy, chunk: vec![], tell: Tell::new('v', len) };
    collection::restore(&mut File::open(archive)?, &mut out, None, None, threads).map_err(|_| "!abimee")?;
    // Lire jusqu'au bout fait aussi contrôler la somme du .zip.
    if out.tell.done == len && out.copy.read(&mut [0])? == 0 { Ok(()) } else { Err("!abimee".into()) }
}

fn room(dir: &Path, need: u64) -> Done<()> {
    match storage::space(dir) {
        Some((free, _)) if free < need => Err(format!("!place {need}").into()),
        _ => Ok(()),
    }
}

/// Ce qu'on demande à gcnc. « library » rend un disque six fois plus vite que « ncm », mais ne gagne presque rien sur une
/// cartouche N64 ; il garde le jeu entier en mémoire (jusqu'à 1,5 Gio) et ses tables. Sans cette place, « compact » se
/// contente de 100 Mo, pour un gain environ moitié moindre.
fn order(rom: &Path, made: &Path, threads: usize, len: u64, free: u64) -> Done<[String; 5]> {
    let (rom, made, threads) = (rom.to_str().ok_or("chemin illisible")?, made.to_str().ok_or("chemin illisible")?, threads.to_string());
    let args = match len {
        ..=SMALL => ["", "ncm", made, &threads, rom],
        _ if free < len.min(1536 << 20) / 2 * 3 + (512 << 20) => ["", "compact", rom, made, &threads],
        _ => ["", "library", made, &threads, rom],
    };
    Ok(args.map(String::from))
}

/// Le jeu d'un .zip, par son rang. Un .zip qui contient autre chose qu'une notice reste : rien ne s'y perdrait en silence.
fn only_game(copy: &File) -> Done<usize> {
    let mut zip = zip::ZipArchive::new(copy)?;
    let mut games = vec![];
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i)?;
        let ext = crate::library::extension(&String::from_utf8_lossy(file.name_raw()));
        if !file.is_dir() && !NOTICES.contains(&&*ext) {
            games.push((i, ext));
        }
    }
    match &games[..] {
        [(i, ext)] if crate::engines::ENGINES.iter().any(|e| e.exts.contains(&&**ext)) && !PACKED.contains(&&**ext) => Ok(*i),
        _ => Err("!melange".into()),
    }
}

/// Le jeu, lu depuis son début : la copie elle-même, ou ce que contient son .zip, dont la somme est contrôlée à la fin.
fn original<T>(mut copy: &File, zipped: Option<usize>, read: impl FnOnce(&mut dyn Read) -> Done<T>) -> Done<T> {
    copy.rewind()?;
    match zipped {
        None => read(&mut copy),
        Some(i) => read(&mut zip::ZipArchive::new(copy)?.by_index(i)?),
    }
}

/// La copie ne disparaît qu'une fois l'archive écrite, relue en entier et comparée. D'un .zip, c'est le jeu qui est archivé :
/// il garde le nom du .zip, donc ses sauvegardes, et revient décompressé.
fn pack(rom: &Path, threads: usize) -> Done<()> {
    let work = beside(rom, ".archivage");
    let mut open = File::options();
    // Sous Windows, les autres peuvent la lire ; personne ne l'écrit ni ne la supprime pendant ce temps.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 1);
    let copy = open.read(true).open(rom)?;
    let held = copy.metadata()?.len();
    let zipped = if rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) { Some(only_game(&copy)?) } else { None };
    let (plain, len) = match zipped {
        None => (rom.to_path_buf(), held),
        Some(i) => {
            let mut zip = zip::ZipArchive::new(&copy)?;
            let file = zip.by_index_raw(i)?;
            (rom.with_extension(crate::library::extension(&String::from_utf8_lossy(file.name_raw()))), file.size())
        }
    };
    if zipped.is_some() && plain.exists() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    let to = place(&plain);
    if work.is_dir() {
        fs::remove_dir_all(&work)?; // un archivage coupé
    }
    if to.exists() {
        original(&copy, zipped, |r| same(&to, r, len, threads))?; // coupé juste avant la fin
    } else {
        room(rom.parent().unwrap_or(rom), if zipped.is_some() { len * 2 } else { len })?;
        fs::create_dir(&work)?;
        let done = (|| -> Done<()> {
            println!("@a");
            let source = match zipped {
                None => rom.to_path_buf(),
                Some(_) => {
                    let out = work.join(plain.file_name().ok_or("chemin illisible")?);
                    original(&copy, zipped, |r| Ok(io::copy(r, &mut File::create(&out)?)?))?;
                    out
                }
            };
            let made = work.join("jeu");
            let free = crate::library::memory().map_or(u64::MAX, |(_, free)| free);
            collection::run(&order(&source, &made, threads, len, free)?)?;
            original(&copy, zipped, |r| same(&made, r, len, threads))?;
            let file = File::options().write(true).open(&made)?;
            if file.metadata()?.len() > held / 20 * 19 {
                return Err("!inutile".into());
            }
            // Rendue avec sa date : les moteurs ne croiront pas à un autre fichier.
            file.set_modified(copy.metadata()?.modified()?)?;
            file.sync_all()?;
            drop(file);
            fs::rename(made, &to)?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(&work);
        done?;
    }
    drop(copy);
    fs::remove_file(rom).inspect_err(|_| drop(fs::remove_file(&to)))?;
    Ok(())
}

/// L'inverse ; l'archive ne disparaît qu'une fois la copie écrite et relue.
fn unpack(rom: &Path, threads: usize) -> Done<()> {
    let (from, part) = (place(rom), beside(rom, ".restauration"));
    if rom.exists() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    let mut archive = File::open(&from)?;
    let games = Reader::inspect_file(&mut archive).map_err(|_| "!abimee")?;
    let [(_, len)] = games[..] else { return Err("!abimee".into()) };
    room(rom.parent().unwrap_or(rom), len)?;
    let done = (|| -> Done<()> {
        let file = File::options().read(true).write(true).create(true).truncate(true).open(&part)?;
        let mut out = Written { file, hash: Sha256::new(), tell: Tell::new('r', len) };
        // Chaque bloc porte son empreinte : un bloc abîmé arrête tout ici.
        collection::restore(&mut archive, &mut out, None, None, threads).map_err(|e| if e.is::<io::Error>() { e } else { "!abimee".into() })?;
        let (mut file, asked) = (out.file, out.hash.finalize());
        file.set_modified(archive.metadata()?.modified()?)?;
        file.sync_all()?;
        file.rewind()?;
        let (mut hash, mut chunk) = (Sha256::new(), vec![0; 1 << 20]);
        while let n @ 1.. = file.read(&mut chunk)? {
            hash.update(&chunk[..n]);
        }
        if hash.finalize() != asked {
            return Err("!abimee".into());
        }
        drop(file);
        fs::rename(&part, rom)?;
        Ok(())
    })();
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done?;
    drop(archive);
    // La copie est là : une archive qui ne s'efface pas ne gêne personne.
    let _ = fs::remove_file(from);
    Ok(())
}

/// Le second Decompii. `None` : ce lancement est ordinaire.
pub fn work(args: &[String]) -> Option<()> {
    let [_, what, rom] = args else { return None };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let done = match what.as_str() {
        // Archiver peut attendre : un cœur reste libre.
        ARCHIVE => {
            // SAFETY: change seulement la priorité de ce processus, qui ne fait que cela. Sous Windows, `run` s'en charge.
            #[cfg(not(windows))]
            unsafe {
                libc::setpriority(libc::PRIO_PROCESS, 0, 10);
            }
            pack(Path::new(rom), (cores - 1).clamp(1, 32))
        }
        RESTORE => unpack(Path::new(rom), cores.min(32)),
        _ => return None,
    };
    println!("@{}", done.map_or_else(|e| format!("!{}", e.to_string().trim_start_matches('!')), |()| "fini".into()));
    Some(())
}

/// Une panne telle que le joueur la lira.
fn reason(e: &str) -> String {
    match e.split_once(' ').unwrap_or((e, "")) {
        ("abimee", _) => tr!("l'archive ne correspond pas à la copie : rien n'a été supprimé").into(),
        ("melange", _) => tr!("ce .zip contient autre chose qu'un seul jeu, il reste tel quel").into(),
        ("inutile", _) => tr!("ce jeu ne se compresse pas plus, il reste tel quel").into(),
        ("place", n) => tr!("il faut {0} de libre sur ce disque", storage::size(n.parse().unwrap_or(0))),
        _ => e.into(),
    }
}

/// Lance ce travail et le suit. `None` : le joueur n'en veut plus (`wanted` lâché), et tout est comme avant.
pub fn run(what: &str, rom: &Path, wanted: &Weak<()>, tell: impl Fn(Progress)) -> Option<Result<(), String>> {
    #[cfg(not(target_os = "android"))]
    let mut cmd = std::process::Command::new(crate::updating::me().ok()?);
    // Un processus d'Android ne se relance pas : un petit programme de l'APK ouvre la bibliothèque et y entre par `decompii_travail`.
    #[cfg(target_os = "android")]
    let mut cmd = {
        let libs = PathBuf::from(crate::android::call("bibliotheques", &[])?);
        let mut cmd = std::process::Command::new(libs.join("libarchiver.so"));
        cmd.arg(libs.join("libdecompii.so"));
        cmd
    };
    // Sans fenêtre, et en basse priorité : l'interface passe avant. Seul sur le PC, ce travail va aussi vite.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000 | 0x4000);
    let child = cmd.arg(what).arg(rom).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return Some(Err(e.to_string())),
    };
    let (out, child, over) = (child.stdout.take()?, Mutex::new(child), AtomicBool::new(false));
    let mut end = None;
    std::thread::scope(|s| {
        s.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                if wanted.upgrade().is_none() {
                    let _ = child.lock().unwrap().kill();
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            // gcnc écrit aussi ses propres lignes.
            let Some(said) = line.strip_prefix('@') else { continue };
            let (step, share) = said.split_once(' ').map_or((said, None), |(s, n)| (s, n.parse::<f32>().ok()));
            let label = match step {
                "a" => tr!("Archivage"),
                "v" => tr!("Vérification"),
                "r" => tr!("Restauration"),
                "fini" => {
                    end = Some(Ok(()));
                    continue;
                }
                _ => {
                    end = said.strip_prefix('!').map(|e| Err(reason(e)));
                    continue;
                }
            };
            tell(Progress { label: label.into(), share: share.map(|n| n / 100.0), ..Progress::default() });
        }
        over.store(true, Ordering::Relaxed);
    });
    let _ = child.into_inner().unwrap().wait();
    if wanted.upgrade().is_none() && end.is_none() {
        // Arrêté net : seulement ce que ce travail avait commencé.
        let _ = (fs::remove_dir_all(beside(rom, ".archivage")), fs::remove_file(beside(rom, ".restauration")));
        return None;
    }
    Some(end.unwrap_or_else(|| Err(tr!("arrêté avant la fin").into())))
}

/// D'un jeu délaissé au suivant : le PC souffle, et un jeu à peine fini n'est pas suivi d'un archivage.
pub const PAUSE: Duration = Duration::from_secs(60);
/// Un mois sans y jouer, en secondes.
const IDLE: i64 = 30 * 24 * 3600;

/// Quand ce fichier est arrivé sur ce disque.
#[cfg(unix)]
fn arrived(path: &Path) -> Option<i64> {
    // Android ne dit pas toujours la date de création ; celle-ci change à l'écriture ou au déplacement, et ne se choisit pas.
    fs::metadata(path).ok().map(|m| std::os::unix::fs::MetadataExt::ctime(&m))
}

#[cfg(windows)]
fn arrived(path: &Path) -> Option<i64> {
    Some(fs::metadata(path).ok()?.created().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// Le plus gros des jeux délaissés. L'arrivée de sa copie sur ce disque compte comme une partie : un jeu tout juste ajouté
/// ou restauré reste entier. Sans cette date, on n'y touche pas.
fn next(cfg: &Config, games: &[Game], busy: &VecDeque<String>, now: i64) -> Option<Game> {
    let idle = |g: &&Game| {
        let played = cfg.stats.get(&g.key).map_or(0, |s| s.last);
        if now - played.max(arrived(&g.rom)?) <= IDLE {
            return None;
        }
        let len = fs::metadata(&g.rom).ok()?.len();
        // Un .zip s'ouvre à côté le temps de l'archiver.
        let need = if g.inner.is_empty() { len } else { zip::ZipArchive::new(File::open(&g.rom).ok()?).ok()?.by_name(&g.inner).ok()?.size() * 2 };
        storage::space(g.rom.parent()?).is_none_or(|(free, _)| free > need).then_some(len)
    };
    let left = games.iter().filter(|g| can(g) && !cfg.kept_whole.contains(&g.key) && !busy.contains(&g.key));
    left.filter_map(|g| Some((idle(&g)?, g))).max_by_key(|(len, _)| *len).map(|(_, g)| g.clone())
}

/// Seule, dolnative refait un disque .gcz ou un .iso sorti d'un .zip ; pour les autres, il lui faut Dolphin ou 7-Zip.
fn remade(game: &Game, dolphin: bool, seven: bool) -> bool {
    let is = |p: &Path, all: &[&str]| p.extension().is_some_and(|e| all.iter().any(|x| e.eq_ignore_ascii_case(x)));
    // Ce que contient un .7z n'est pas toujours connu.
    let tool = [&game.rom, Path::new(&game.inner)].iter().any(|p| is(p, &["rvz", "wia", "7z"]));
    is(&game.rom, &["gcz", "zip", "rvz", "wia", "7z"]) && game.rom.is_file() && (dolphin || !tool) && (seven || !is(&game.rom, &["7z"]))
}

/// Les disques convertis des jeux délaissés : un doublon de la copie, que dolnative refait au lancement suivant.
/// Jamais un fichier qui est lui-même la copie d'un jeu.
fn spare_discs(cfg: &Config, games: &[Game], home: &Path, (dolphin, seven): (bool, bool), now: i64) -> Vec<PathBuf> {
    let ours = games.iter().filter(|g| !g.engine.is_steam() && remade(g, dolphin, seven));
    let idle = |g: &Game, file: &Path| arrived(file).is_some_and(|at| now - at.max(cfg.stats.get(&g.key).map_or(0, |s| s.last)) > IDLE);
    ours.filter(|g| idle(g, &g.rom)).flat_map(|g| storage::discs(g, home).into_iter().filter(|p| idle(g, p)).collect::<Vec<_>>()).filter(|p| ours_to_drop(p, games)).collect()
}

/// Un fichier, et la copie d'aucun jeu.
fn ours_to_drop(disc: &Path, games: &[Game]) -> bool {
    disc.is_file() && disc.canonicalize().is_ok_and(|d| games.iter().all(|g| g.rom.canonicalize().ok().as_ref() != Some(&d)))
}

/// Un jeu qui vient d'être archivé n'a plus l'usage de son disque converti.
pub fn drop_discs(game: &Game, games: &[Game]) {
    for disc in storage::discs(game, &game.engine.home()).iter().filter(|d| ours_to_drop(d, games)) {
        let _ = fs::remove_file(disc);
    }
}

/// Dolphin et 7-Zip, là où dolnative les cherche ; ailleurs, les disques restent.
fn tools(engine: &crate::engines::Engine) -> (bool, bool) {
    let programs = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let chosen = engine.settings().get("dolphintool").and_then(|v| v.as_str().map(PathBuf::from)).or_else(|| std::env::var_os("DOLPHINTOOL").map(PathBuf::from));
    let found = || fs::read_dir(&programs).into_iter().flatten().flatten().any(|d| d.file_name().to_string_lossy().starts_with("Dolphin") && d.path().join("DolphinTool.exe").is_file());
    (chosen.filter(|p| !p.as_os_str().is_empty()).map_or_else(found, |p| p.is_file()), programs.join("7-Zip/7z.exe").is_file())
}

/// Vrai si de la place a été rendue.
fn drop_spare_discs(cfg: &Config, games: &[Game], now: i64) -> bool {
    let Some(engine) = crate::engines::ENGINES.iter().find(|e| e.id == "dolnative") else { return false };
    // Un disque ouvert ailleurs reste : au prochain passage.
    spare_discs(cfg, games, &engine.home(), tools(engine), now).iter().filter(|d| fs::remove_file(d).is_ok()).count() > 0
}

impl App {
    fn can_archive_idle(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        let building = self.prep.current().is_some();
        #[cfg(target_os = "android")]
        let building = false;
        self.cfg.auto_archive == Some(true) && !building && self.running.is_none() && self.boarding.is_none() && self.packing.is_none() && self.squeezing.is_none() && !self.busy() && self.installs.is_empty() && !self.quit
    }

    /// À chaque image : au plus un jeu délaissé par minute, et seulement si le joueur a dit oui.
    pub fn keep_archiving(&mut self) {
        if self.running.is_some() || self.packing.is_some() {
            self.next_pack = Instant::now() + PAUSE;
        }
        if Instant::now() < self.next_pack || !self.can_archive_idle() {
            return;
        }
        self.next_pack = Instant::now() + PAUSE;
        if crate::battery::device().is_some_and(|c| !c.charging) {
            return;
        }
        // Un jeu qui attend d'être compilé a besoin de sa copie.
        #[cfg(target_os = "android")]
        let busy = VecDeque::new();
        #[cfg(not(target_os = "android"))]
        let busy = if self.cfg.prepare { self.prep.queue.clone() } else { VecDeque::new() };
        let (cfg, games) = (self.cfg.clone(), self.games.clone());
        let work = move || {
            let now = chrono::Local::now().timestamp();
            Event::ToPack(drop_spare_discs(&cfg, &games, now), next(&cfg, &games, &busy, now))
        };
        self.background(async move { tokio::task::spawn_blocking(work).await.ok() });
    }

    /// Le temps de le trouver, le joueur a pu lancer un jeu, ou changer d'avis.
    pub fn archive_idle(&mut self, game: &Game) {
        if self.can_archive_idle() {
            self.pack(game, true);
        }
    }

    /// Celui-ci ne s'archive plus que si le joueur le demande.
    pub fn keep_whole(&mut self, key: &str) {
        self.cfg.kept_whole.insert(key.into());
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dans la bibliothèque, un jeu archivé reste le même jeu, et sa copie passe avant son archive.
    #[test]
    fn an_archived_game_stays_in_the_library() {
        let dir = std::env::temp_dir().join(format!("decompii-rayon-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut n64 = vec![0; 0x20000];
        n64[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        n64[0x3B..0x3F].copy_from_slice(b"NSME");
        let mut md = vec![0; 0x20000];
        md[0x100..0x104].copy_from_slice(b"SEGA");
        let mut gc = vec![0; 0x20000];
        gc[..6].copy_from_slice(b"GFTE01");
        gc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        for (name, data) in [("Mario.z64", &n64), ("Sonic (Europe).md", &md), ("Golf.iso", &gc), ("Tetris (World).gb", &md)] {
            fs::write(dir.join(name), data).unwrap();
        }
        let look = || crate::library::scan(std::slice::from_ref(&dir)).into_iter().filter(|g| !g.engine.is_steam()).collect::<Vec<_>>();
        let before = look();
        assert!(before.len() == 4 && before.iter().all(can));
        before.iter().for_each(|g| pack(&g.rom, 2).unwrap());
        let after = look();
        let said = |all: &[Game]| all.iter().map(|g| (g.key.clone(), g.title.clone(), g.rom.clone(), g.code.clone(), g.cover.clone())).collect::<Vec<_>>();
        assert_eq!(said(&after), said(&before));
        assert!(after.iter().all(|g| g.packed && !can(g)));
        fs::copy(place(&after[0].rom), &after[0].rom).unwrap(); // une « copie » illisible, mais là : l'archive se tait
        assert!(look().iter().all(|g| g.rom != after[0].rom || !g.packed));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Seuls partent d'office les jeux laissés un mois ; ni ceux qu'on vient d'ajouter, ni ceux que le joueur garde entiers.
    #[test]
    fn only_neglected_games_leave_by_themselves() {
        let dir = std::env::temp_dir().join(format!("decompii-delaisses-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let game = |name: &str, len: usize| {
            fs::write(dir.join(name), vec![0; len]).unwrap();
            let engine = crate::engines::ENGINES.iter().find(|e| e.is_n64()).unwrap();
            Game { key: name.into(), title: name.into(), engine, rom: dir.join(name), inner: String::new(), code: String::new(), cover: String::new(), english: String::new(), encrypted: false, packed: false }
        };
        let games = [game("petit.z64", 10), game("gros.z64", 30), game("moyen.z64", 20), game("serré.zip", 90)];
        let (mut cfg, now, none) = (Config::default(), chrono::Local::now().timestamp(), VecDeque::new());
        let pick = |cfg: &Config, busy: &VecDeque<String>, at| next(cfg, &games, busy, at).map(|g| g.key);
        assert_eq!(pick(&cfg, &none, now), None); // tout juste copiés
        let later = now + IDLE + 60;
        assert_eq!(pick(&cfg, &none, later).as_deref(), Some("gros.z64"));
        cfg.stats.insert("gros.z64".into(), crate::library::Stat { last: later - 3600, ..Default::default() });
        assert_eq!(pick(&cfg, &none, later).as_deref(), Some("moyen.z64"));
        assert_eq!(pick(&cfg, &["moyen.z64".to_string()].into(), later).as_deref(), Some("petit.z64"));
        cfg.kept_whole.extend(["moyen.z64".into(), "petit.z64".into()]);
        assert_eq!(pick(&cfg, &none, later), None);
        fs::remove_dir_all(dir).unwrap();
    }

    fn zipped(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    /// D'un .zip, le jeu est archivé et le .zip s'en va ; le jeu reste le même pour la bibliothèque, et revient à l'octet près.
    #[test]
    fn a_zip_gives_way_to_its_game() {
        let dir = std::env::temp_dir().join(format!("decompii-zip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let game: Vec<u8> = (0..300_000u32).flat_map(|i| ((i / 7).wrapping_mul(2_654_435_761) >> 12).to_le_bytes()).collect();
        let mut disc = game.clone();
        disc[..6].copy_from_slice(b"GFTE01");
        disc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        zipped(&dir.join("Tetris (World).zip"), &[("autre nom.gb", &game), ("lisez-moi.txt", b"bonjour")]);
        zipped(&dir.join("Golf.v1.zip"), &[("Golf.ISO", &disc)]);
        let look = || crate::library::scan(std::slice::from_ref(&dir)).into_iter().filter(|g| !g.engine.is_steam()).collect::<Vec<_>>();
        let before = look();
        assert!(before.len() == 2 && before.iter().all(can));
        before.iter().for_each(|g| pack(&g.rom, 2).unwrap());
        assert!(before.iter().all(|g| !g.rom.exists() && place(&plain(g)).is_file()));
        let after = look();
        let said = |all: &[Game]| all.iter().map(|g| (g.key.clone(), g.cover.clone(), g.code.clone(), plain(g))).collect::<Vec<_>>();
        assert_eq!(said(&after), said(&before));
        after.iter().for_each(|g| unpack(&g.rom, 2).unwrap());
        assert!(fs::read(dir.join("Tetris (World).gb")).unwrap() == game && fs::read(dir.join("Golf.v1.iso")).unwrap() == disc);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Plusieurs jeux, un fichier inconnu, un jeu déjà là, un .zip abîmé : rien ne bouge.
    #[test]
    fn a_zip_with_more_than_a_game_stays() {
        let dir = std::env::temp_dir().join(format!("decompii-zip-reste-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let game = [7u8; 200_000];
        zipped(&dir.join("deux.zip"), &[("a.gb", &game), ("b.gb", &game)]);
        zipped(&dir.join("sauvegarde.zip"), &[("a.gb", &game), ("a.sav", b"x")]);
        zipped(&dir.join("doublon.zip"), &[("a.gb", &game)]);
        fs::write(dir.join("doublon.gb"), "x").unwrap();
        let mut zip = zip::ZipWriter::new(File::create(dir.join("abime.zip")).unwrap());
        zip.start_file("a.gb", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
        zip.write_all(&game).unwrap();
        zip.finish().unwrap();
        let mut bytes = fs::read(dir.join("abime.zip")).unwrap();
        bytes[1000] ^= 1;
        fs::write(dir.join("abime.zip"), bytes).unwrap();
        let list = || fs::read_dir(&dir).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name(), e.metadata().unwrap().len())).collect::<std::collections::BTreeMap<_, _>>();
        let before = list();
        for name in ["deux", "sauvegarde", "doublon", "abime"] {
            assert!(pack(&dir.join(format!("{name}.zip")), 2).is_err(), "{name}");
        }
        assert_eq!(list(), before);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Le disque converti d'un jeu délaissé part ; ni celui d'un jeu récent, ni celui qu'on ne saurait refaire, ni une copie.
    #[test]
    fn only_spare_discs_go() {
        let dir = std::env::temp_dir().join(format!("decompii-doublons-{}", std::process::id()));
        fs::create_dir_all(dir.join("discs")).unwrap();
        let put = |name: &str| {
            fs::write(dir.join(name), "x").unwrap();
            dir.join(name)
        };
        let engine = crate::engines::ENGINES.iter().find(|e| e.id == "dolnative").unwrap();
        let game = |name: &str, inner: &str| Game { key: name.into(), title: name.into(), engine, rom: put(name), inner: inner.into(), code: String::new(), cover: String::new(), english: String::new(), encrypted: false, packed: false };
        let games = [game("a.rvz", ""), game("b.zip", "b.iso"), game("c.gcz", ""), game("d.iso", ""), game("e.zip", "e.rvz"), game("f.7z", ""), game("g.gcz", ""), game("discs/g.iso", "")];
        for name in ["a.iso", "b.iso", "c.iso", "d.iso", "e.iso", "f.iso", "inconnu.iso"] {
            put(&format!("discs/{name}"));
        }
        let (mut cfg, now) = (Config::default(), chrono::Local::now().timestamp());
        let gone = |cfg: &Config, tools, at| {
            let mut all: Vec<_> = spare_discs(cfg, &games, &dir, tools, at).iter().map(|p| p.file_stem().unwrap().to_string_lossy().into_owned()).collect();
            all.sort();
            all.concat()
        };
        let later = now + IDLE + 60;
        assert_eq!(gone(&cfg, (true, true), now), "");
        assert_eq!(gone(&cfg, (true, true), later), "abcef");
        assert_eq!(gone(&cfg, (false, true), later), "bc");
        assert_eq!(gone(&cfg, (true, false), later), "abce");
        cfg.stats.insert("b.zip".into(), crate::library::Stat { last: later - 3600, ..Default::default() });
        assert_eq!(gone(&cfg, (false, false), later), "c");
        fs::remove_dir_all(dir).unwrap();
    }

    /// Un PC de 4 Go n'archive pas un disque entier en mémoire ; un de 16 Go, si. Chaque façon rend le jeu.
    #[test]
    fn every_way_gives_the_game_back() {
        let dir = std::env::temp_dir().join(format!("decompii-facons-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("jeu.iso");
        fs::write(&rom, (0..2_000_000u32).map(|i| (i / 900) as u8).collect::<Vec<_>>()).unwrap();
        for (len, free, way) in [(64 << 20, 0, "ncm"), (1_459_978_240, 2 << 30, "compact"), (1_459_978_240, 8 << 30, "library"), (4 << 30, 4 << 30, "library")] {
            let made = dir.join(format!("{way}{len}"));
            let args = order(&rom, &made, 2, len, free).unwrap();
            assert_eq!(args[1], way);
            collection::run(&args).unwrap();
            same(&made, &mut File::open(&rom).unwrap(), 2_000_000, 2).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    /// Une copie devient une archive, se lit dedans, revient identique ; une archive abîmée ne fait rien perdre.
    #[test]
    fn a_game_comes_back_the_same() {
        let dir = std::env::temp_dir().join(format!("decompii-archive-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("Jeu d'été.iso");
        let bytes: Vec<u8> = (0..3_000_001u32).map(|i| if i % 9 < 5 { 0 } else { (i / 700) as u8 }).collect();
        fs::write(&rom, &bytes).unwrap();
        let date = fs::metadata(&rom).unwrap().modified().unwrap();

        pack(&rom, 2).unwrap();
        assert!(!rom.exists() && !beside(&rom, ".archivage").exists());
        assert!(fs::metadata(place(&rom)).unwrap().len() < bytes.len() as u64 / 2);
        let mut inside = peek(&place(&rom)).unwrap();
        let mut some = [0; 5000];
        inside.seek(SeekFrom::Start(1_234_567)).unwrap();
        inside.read_exact(&mut some).unwrap();
        assert_eq!(some, bytes[1_234_567..1_239_567]);
        drop(inside);

        // Abîmée : elle reste là, et aucune copie à moitié écrite.
        let good = fs::read(place(&rom)).unwrap();
        let mut bad = good.clone();
        bad[good.len() / 3] ^= 1;
        fs::write(place(&rom), &bad).unwrap();
        assert!(unpack(&rom, 2).is_err());
        assert!(place(&rom).exists() && !rom.exists() && !beside(&rom, ".restauration").exists());

        let file = File::options().write(true).truncate(true).open(place(&rom)).unwrap();
        (&file).write_all(&good).unwrap();
        file.set_modified(date).unwrap();
        drop(file);
        unpack(&rom, 2).unwrap();
        assert!(fs::read(&rom).unwrap() == bytes && !place(&rom).exists());
        assert_eq!(fs::metadata(&rom).unwrap().modified().unwrap(), date);

        // Une autre archive au même nom : la copie n'est pas supprimée pour elle.
        fs::write(place(&rom), &good).unwrap();
        fs::write(&rom, &bytes[1..]).unwrap();
        assert!(pack(&rom, 2).is_err() && rom.exists() && place(&rom).exists());
        // Rien à gagner : rien ne change.
        fs::remove_file(place(&rom)).unwrap();
        let mut luck = 7u64;
        let noise: Vec<u8> = (0..1_000_000).map(|_| { luck ^= luck << 13; luck ^= luck >> 7; luck ^= luck << 17; luck as u8 }).collect();
        fs::write(&rom, &noise).unwrap();
        assert_eq!(pack(&rom, 2).unwrap_err().to_string(), "!inutile");
        assert!(rom.exists() && !place(&rom).exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
