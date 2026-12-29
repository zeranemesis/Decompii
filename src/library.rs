//! Configuration et bibliothèque : les copies de jeux du joueur, lues pour savoir quel moteur les fait tourner.
use crate::{
    engines::{ENGINES, Engine, Installed},
    style::Style,
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[derive(Clone)]
pub struct Game {
    /// Identité du jeu, indépendante du fichier : temps de jeu et favoris survivent à un déplacement.
    pub key: String,
    pub title: String,
    pub engine: &'static Engine,
    /// La copie du joueur, ou le dossier d'un jeu Steam.
    pub rom: PathBuf,
    /// Nom du disque dans l'archive, s'il y en a une.
    pub inner: String,
    /// Title ID (3DS) ou identifiant du disque (GameCube) ; vide si l'archive ne se lit pas d'ici.
    pub code: String,
    /// Code de la jaquette sur GameTDB ; pour Steam, son fichier ou son adresse.
    pub cover: String,
    /// Nom sous lequel GameBanana connaît le jeu.
    pub english: String,
    pub encrypted: bool,
    /// Archivé : `rom` n'est plus là, son archive attend à côté (voir `archive`).
    pub packed: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
pub struct Stat {
    pub last: i64,
    pub secs: u64,
    /// Succès RetroAchievements débloqués, sur combien.
    #[serde(default)]
    pub done: u32,
    #[serde(default)]
    pub total: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
pub enum Sort {
    #[default]
    Title,
    Recent,
    Time,
    Size,
    /// L'ordre choisi par le joueur, `Style::order`.
    Mine,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Title => tr!("Tri : titre"),
            Sort::Recent => tr!("Tri : derniers joués"),
            Sort::Time => tr!("Tri : temps de jeu"),
            Sort::Size => tr!("Tri : place prise"),
            Sort::Mine => tr!("Tri : mon rangement"),
        }
    }

    pub fn next(self) -> Sort {
        match self {
            Sort::Title => Sort::Recent,
            Sort::Recent => Sort::Time,
            Sort::Time => Sort::Size,
            Sort::Size => Sort::Mine,
            Sort::Mine => Sort::Title,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub dark: bool,
    pub style: Style,
    pub online: bool,
    pub relays: bool,
    /// Jeu en cours, temps de jeu et succès visibles par les amis acceptés.
    pub share: bool,
    /// Ses amis peuvent visiter son accueil (voir `visite.rs`).
    pub door: bool,
    pub fetch_covers: bool,
    /// L'accueil du premier démarrage est passé.
    pub welcomed: bool,
    /// L'installation sur le PC a été proposée : installée, ou refusée.
    #[serde(default)]
    pub install_asked: bool,
    /// La dernière version lancée : une autre montre ses nouveautés.
    #[serde(default)]
    pub seen_version: String,
    /// Plein écran et carrousel, pour la télé ; gardé d'un démarrage à l'autre.
    pub big_picture: bool,
    /// Lancé avec Windows, Decompii s'ouvre en plein écran au lieu d'attendre près de l'horloge : un PC console.
    #[serde(default)]
    pub console: bool,
    pub sort: Sort,
    /// Volume du juke-box, en pour cent.
    pub volume: u8,
    /// Les musiques qui tournent dans les menus.
    /// shortcut: un morceau est retenu par son rang dans le jeu ; retenir son nom si l'ordre des listes change un jour.
    pub menu_songs: Vec<(String, usize)>,
    /// Le morceau choisi pour l'allumage de chaque console ; son extrait est gardé à part (voir `sounds::excerpt`).
    pub boot_songs: BTreeMap<String, (String, usize)>,
    /// Dossier par défaut choisi par le joueur, sinon celui de `games_dir`.
    pub games_home: Option<PathBuf>,
    pub game_dirs: Vec<PathBuf>,
    pub engines: BTreeMap<String, Installed>,
    /// Version du moteur qui a compilé chaque jeu, pour le recompiler après une mise à jour.
    pub built: BTreeMap<String, String>,
    /// Installer les nouvelles versions sans demander : Decompii et ses moteurs.
    pub auto_update: bool,
    /// Compiler les jeux d'avance (voir `prep.rs`).
    pub prepare: bool,
    /// Le mode léger, choisi par le joueur ; sinon, selon le PC (voir `modest`).
    pub light: Option<bool>,
    /// Version du moteur avec laquelle ce jeu a été compilé d'avance, ou a échoué ; vide : plus jamais d'office.
    pub prepared: BTreeMap<String, String>,
    /// Combien de secondes une compilation prend d'habitude ici, par moteur.
    #[serde(default)]
    pub build_secs: BTreeMap<String, f32>,
    pub favourites: BTreeSet<String>,
    pub stats: BTreeMap<String, Stat>,
    #[serde(default)]
    pub pass: crate::pass::Pass,
    #[serde(default)]
    pub retro: crate::profile::Retro,
    pub iidb: crate::iidb::Account,
    /// Android : la question du menu de la console a eu sa réponse.
    pub menu_asked: bool,
    /// Archiver d'office les jeux délaissés ; `None` : la question n'a pas eu sa réponse (voir `archive.rs`).
    pub auto_archive: Option<bool>,
    /// Ceux-là, jamais d'office : ils ne se compressent pas, ou le joueur a annulé.
    pub kept_whole: BTreeSet<String>,
    /// Le bouton de manette choisi pour chaque action (voir `pad::ACTIONS`).
    pub pad: BTreeMap<String, String>,
    /// Les accueils du joueur et celui du moment (voir `perso.rs`) ; vide : un seul.
    pub homes: Vec<crate::perso::HomeRef>,
    pub home: u32,
    /// La jaquette choisie à la place de l'habituelle, par jeu : une adresse, ou un fichier.
    pub boxes: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            name: tr!("Joueur").into(),
            dark: true,
            style: Style::default(),
            // En ligne dès l'installation ; seuls les amis acceptés voient quelque chose, et « Passer hors ligne » coupe tout.
            online: true,
            relays: true,
            share: true,
            door: false,
            fetch_covers: true,
            welcomed: false,
            install_asked: false,
            seen_version: String::new(),
            big_picture: false,
            console: false,
            sort: Sort::Title,
            volume: 100,
            menu_songs: vec![],
            boot_songs: BTreeMap::new(),
            games_home: None,
            game_dirs: vec![],
            engines: BTreeMap::new(),
            built: BTreeMap::new(),
            auto_update: true,
            prepare: true,
            light: None,
            prepared: BTreeMap::new(),
            build_secs: BTreeMap::new(),
            favourites: BTreeSet::new(),
            stats: BTreeMap::new(),
            pass: Default::default(),
            retro: Default::default(),
            iidb: Default::default(),
            menu_asked: false,
            auto_archive: None,
            kept_whole: BTreeSet::new(),
            pad: BTreeMap::new(),
            homes: vec![],
            home: 0,
            boxes: BTreeMap::new(),
        }
    }
}

/// Un petit PC : quatre cœurs logiques au plus, ou 8 Go de mémoire au plus.
pub fn modest() -> bool {
    static MODEST: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::thread::available_parallelism().is_ok_and(|n| n.get() <= 4) || memory().is_some_and(|(all, _)| all < 9 << 30));
    *MODEST
}

/// Toute la mémoire, et celle que Windows peut encore donner : libre, mais aussi pas déjà promise à d'autres programmes.
#[cfg(windows)]
pub fn memory() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `s` est à nous, et annonce sa taille.
    (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some((s.ullTotalPhys, s.ullAvailPhys.min(s.ullAvailPageFile)))
}

#[cfg(not(windows))]
pub fn memory() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let line = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok()).map(|k| k << 10);
    Some((line("MemTotal:")?, line("MemAvailable:")?))
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    return crate::android::data_dir();
    #[cfg(not(target_os = "android"))]
    var("DECOMPII_DATA")
        .or_else(|| var("LOCALAPPDATA").map(|p| p.join("Decompii")))
        .or_else(|| var("HOME").map(|p| p.join(".local/share/decompii")))
        .unwrap_or_else(|| "decompii-data".into())
}

/// Écrit à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    // Clé, messages, jeton : à ce compte seul.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    // Sans quoi une coupure de courant peut garder le nouveau nom, mais pas le contenu.
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

/// `None` : jamais enregistré. Un fichier tenu par un antivirus ou une sauvegarde n'est pas un fichier absent : le croire
/// l'écraserait à l'enregistrement suivant.
pub fn read_saved(path: &Path) -> Result<Option<Vec<u8>>, String> {
    for wait in [100, 400, 1500, 0] {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if wait == 0 => return Err(tr!("{0} est illisible pour l'instant ({1}). Réessaie dans un moment : rien n'a été perdu.", path.display(), e)),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(wait)),
        }
    }
    unreachable!("le dernier essai rend toujours une réponse")
}

impl Config {
    pub fn load(dir: &Path) -> Result<Config, String> {
        let path = dir.join("config.json");
        let Some(bytes) = read_saved(&path)? else {
            // Premier démarrage : les dossiers déjà choisis dans les menus de ctrnative et dolnative.
            let game_dirs = ENGINES.iter().flat_map(Engine::known_dirs).collect();
            return Ok(Config { game_dirs, ..Config::default() });
        };
        Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            // Illisible : on la garde de côté au lieu de l'écraser à la prochaine sauvegarde.
            let _ = fs::rename(&path, dir.join("config.illisible.json"));
            Config::default()
        }))
    }

    /// Le dossier de jeux par défaut : toujours lu, à côté des moteurs sauf si le joueur l'a mis ailleurs.
    pub fn games_dir(&self, data: &Path) -> PathBuf {
        // Sur Android, les jeux sont là où le moteur les prépare.
        let usual = if cfg!(target_os = "android") { ENGINES[0].home() } else { data.join("jeux") };
        self.games_home.clone().unwrap_or(usual)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        write_atomic(&dir.join("config.json"), &serde_json::to_vec_pretty(self)?)
    }
}

/// Sans casse ni accents : « pokemon » trouve « Pokémon ».
pub fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    text.to_lowercase().chars().map(plain).collect()
}

impl Game {
    /// Le nom court de sa console ; gb-recomp en sert trois.
    pub fn short(&self) -> &'static str {
        match self.key.split(':').next() {
            Some("gbc") => "GBC",
            Some("gba") => "GBA",
            _ => self.engine.short,
        }
    }

    /// Chaque mot cherché se trouve dans le titre, français ou anglais.
    pub fn matches(&self, search: &str) -> bool {
        let names = fold(&format!("{} {}", self.title, self.english));
        fold(search).split_whitespace().all(|word| names.contains(word))
    }

    /// Le dossier des mods de ce jeu, tel que son moteur le lit.
    pub fn mods_dir(&self) -> Option<PathBuf> {
        if self.engine.is_program() {
            return Some(crate::cartridge::dir(self));
        }
        let root = var("CTRN_MODS_DIR").filter(|_| self.engine.id == "ctrnative");
        (!self.code.is_empty()).then(|| root.unwrap_or_else(|| self.engine.home().join("mods")).join(&self.code))
    }
}

/// « Luigis-Mansion-Europe-En-Fr » et « Zelda, The (USA) [!] » sans ce qui suit le titre.
fn clean_title(stem: &str) -> String {
    let cut = stem.find(['(', '[']).filter(|&i| i > 0).unwrap_or(stem.len());
    stem[..cut].replace('_', " ").trim().to_string()
}

/// Un fichier nommé comme dans les bases de sauvegarde, « Titre, The (Europe) », dit mieux le titre que bien des disques
/// (« battleGC »). Sinon, rien.
fn title_from_name(file: &Path) -> Option<String> {
    let stem = file.file_stem()?.to_string_lossy();
    let title = clean_title(stem.split_once(" (").map(|(title, _)| title)?);
    let (head, tail) = title.split_once(" - ").map_or((title.as_str(), String::new()), |(h, t)| (h, format!(" - {t}")));
    Some(head.strip_suffix(", The").map_or(head.into(), |h| format!("The {h}")) + &tail)
}

/// Les disques nomment souvent leur jeu tout en majuscules.
fn soften(title: &str) -> String {
    if title.chars().any(char::is_lowercase) {
        return title.into();
    }
    let word = |w: &str| {
        let mut c = w.chars();
        c.next().map_or(String::new(), |first| format!("{first}{}", c.as_str().to_lowercase()))
    };
    title.split_whitespace().map(word).collect::<Vec<_>>().join(" ")
}

fn le32(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as u64
}

fn read_at<const N: usize>(f: &mut (impl Read + Seek), at: u64) -> Option<[u8; N]> {
    let mut out = [0; N];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut out).ok()?;
    Some(out)
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units).replace('\n', " ").trim().to_string()
}

/// La copie d'un jeu, ou son archive si elle l'a remplacée.
pub fn open_copy(rom: &Path) -> Option<Box<dyn ReadSeek>> {
    if !rom.exists() {
        return Some(Box::new(crate::archive::peek(&crate::archive::place(rom))?));
    }
    Some(Box::new(File::open(rom).ok()?))
}

pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// La grande icône d'une ROM 3DS (48 × 48, celle du menu de la console), si elle est lisible en clair.
pub fn icon_3ds(rom: &Path) -> Option<[u8; 48 * 48 * 4]> {
    let f = &mut open_copy(rom)?;
    let mut head: [u8; 0x200] = read_at(f, 0)?;
    let mut base = 0;
    if &head[0x100..0x104] == b"NCSD" {
        base = le32(&head, 0x120) * 0x200;
        head = read_at(f, base)?;
    }
    if &head[0x100..0x104] != b"NCCH" {
        return None;
    }
    let exefs = base + le32(&head, 0x1A0) * 0x200;
    let table: [u8; 0xA0] = read_at(f, exefs)?;
    let at = table.chunks_exact(16).find(|e| &e[..8] == b"icon\0\0\0\0").map(|e| exefs + 0x200 + le32(e, 8))?;
    let smdh: [u8; 0x36C0] = read_at(f, at)?;
    (&smdh[..4] == b"SMDH").then(|| untile_565(&smdh[0x24C0..]))
}

/// L'image rangée à côté du jeu par le joueur ou par un autre lanceur (Recalbox, Batocera…). Vrai : une vraie jaquette, et non une capture.
pub fn local_art(rom: &Path) -> Option<(PathBuf, bool)> {
    let (dir, stem) = (rom.parent()?, rom.file_stem()?.to_string_lossy());
    let dirs = [dir.to_path_buf(), dir.join("images"), dir.join("downloaded_images"), dir.join("media/images")];
    ["", "-image"].iter().find_map(|kind| {
        let files = dirs.iter().flat_map(|d| ["png", "jpg", "jpeg"].map(|e| d.join(format!("{stem}{kind}.{e}"))));
        files.into_iter().find(|f| f.is_file()).map(|f| (f, kind.is_empty()))
    })
}

/// L'icône d'un jeu pour la grille : celle de la 3DS, ou la bannière d'un disque GameCube.
/// Steam ne garde de grande icône que pour les jeux qui ont un raccourci : les siens gardent leur jaquette.
/// Pour un disque GameCube, aussi les textes de sa bannière : nom, éditeur, description.
pub fn icon(game: &Game) -> (Option<image::RgbaImage>, Option<[String; 3]>) {
    use image::imageops::{FilterType, resize};
    // Agrandie une fois en bicubique, l'icône reste nette au grand zoom.
    if game.key.starts_with("3ds:") {
        let px = icon_3ds(&game.rom);
        return (px.and_then(|px| image::RgbaImage::from_raw(48, 48, px.to_vec())).map(|i| resize(&i, 192, 192, FilterType::CatmullRom)), None);
    }
    match gc_banner(game) {
        Some(b) => (image::RgbaImage::from_raw(96, 32, b.pixels).map(|i| resize(&i, 288, 96, FilterType::CatmullRom)), Some([b.name, b.maker, b.description])),
        None => (None, None),
    }
}

/// La bannière d'un disque GameCube (`opening.bnr`) : son image de 96 × 32, et ses textes dans la langue la plus proche.
pub struct GcBanner {
    pub pixels: Vec<u8>,
    pub name: String,
    pub maker: String,
    pub description: String,
}

/// Lit `len` octets du disque à `at`, quel que soit son conteneur.
type Disc = Box<dyn FnMut(u64, usize) -> Option<Vec<u8>>>;

/// Un disque GameCube ouvert : image brute (`.iso`, `.gcm`), ou compressée (`.ciso`, `.gcz`, `.rvz` en zstd ou sans compression).
/// Un bout de fichier ; la mémoire suit ce qui est vraiment lu, car un disque abîmé peut annoncer n'importe quelle taille.
fn read_part<F: Read + Seek>(f: &mut F, at: u64, len: usize) -> Option<Vec<u8>> {
    let mut out = vec![];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.take(len as u64).read_to_end(&mut out).ok()?;
    (out.len() == len).then_some(out)
}

/// Le plus grand bloc qu'un disque compressé puisse demander.
const BLOCK: u64 = 1 << 27;

pub fn open_disc(path: &Path) -> Option<Disc> {
    if !path.exists() {
        let mut f = open_copy(path)?;
        return Some(Box::new(move |pos, len| read_part(&mut f, pos, len)));
    }
    let mut f = File::open(path).ok()?;
    let magic: [u8; 4] = read_at(&mut f, 0)?;
    let at = read_part::<File>;
    match &magic {
        b"CISO" => {
            let head = at(&mut f, 0, 0x8000)?;
            let block = Some(le32(&head, 4)).filter(|b| (1..=BLOCK).contains(b))?;
            // Les blocs présents sont rangés à la suite : le rang d'un bloc compte ceux d'avant.
            let mut rank = vec![None; 0x8000 - 8];
            let mut n = 0;
            for (k, &present) in head[8..].iter().enumerate() {
                if present == 1 {
                    rank[k] = Some(n);
                    n += 1;
                }
            }
            Some(Box::new(move |pos, len| {
                blocks(pos, len, block, &mut |k| match rank.get(k as usize)? {
                    Some(r) => at(&mut f, 0x8000 + r * block, block as usize),
                    None => Some(vec![0; block as usize]),
                })
            }))
        }
        [0x01, 0xC0, 0x0B, 0xB1] => {
            let head = at(&mut f, 0, 32)?;
            let le64 = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
            let (packed, block, count) = (le64(&head, 8), le32(&head, 24), le32(&head, 28) as usize);
            if count > 1 << 24 || !(1..=BLOCK).contains(&block) {
                return None;
            }
            let table = at(&mut f, 32, count * 8)?;
            let start = 32 + count as u64 * 12;
            let pointer = move |k: usize| table.get(k * 8..k * 8 + 8).map(|b| le64(b, 0));
            Some(Box::new(move |pos, len| {
                blocks(pos, len, block, &mut |k| {
                    let k = k as usize;
                    let here = pointer(k)?;
                    let off = here & !(1 << 63);
                    let end = if k + 1 < count { pointer(k + 1)? & !(1 << 63) } else { packed };
                    let raw = at(&mut f, start + off, end.checked_sub(off)? as usize)?;
                    if here >> 63 == 1 {
                        return Some(raw);
                    }
                    let mut out = Vec::with_capacity(block as usize);
                    flate2::read::ZlibDecoder::new(&raw[..]).read_to_end(&mut out).ok()?;
                    Some(out)
                })
            }))
        }
        b"RVZ\x01" => rvz(f),
        _ => Some(Box::new(move |pos, len| at(&mut f, pos, len))),
    }
}

/// Une lecture qui traverse des blocs de taille fixe, chacun rendu entier par `get`.
fn blocks(pos: u64, len: usize, block: u64, get: &mut dyn FnMut(u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    let mut at = pos;
    while out.len() < len {
        let data = get(at / block)?;
        let skip = (at % block) as usize;
        let take = (len - out.len()).min(data.len().checked_sub(skip).filter(|&n| n > 0)?);
        out.extend_from_slice(&data[skip..skip + take]);
        at += take as u64;
    }
    Some(out)
}

fn zstd(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![];
    ruzstd::decoding::StreamingDecoder::new(data).ok()?.read_to_end(&mut out).ok()?;
    Some(out)
}

/// RVZ, le format de Dolphin : des groupes de `chunk` octets, compressés en zstd (ou pas), où les données de remplissage
/// ne sont qu'une graine. Seules les données d'un disque GameCube (sans partition) sont lues.
fn rvz(mut f: File) -> Option<Disc> {
    let be32 = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as u64;
    let be64 = |b: &[u8], i: usize| u64::from_be_bytes(b[i..i + 8].try_into().unwrap());
    let mut read = move |at: u64, len: usize| read_part(&mut f, at, len);
    let h1 = read(0, 0x48)?;
    let h2 = read(0x48, (be32(&h1, 0xC) as usize).clamp(0xDC, 0x1000))?;
    let (kind, method, chunk) = (be32(&h2, 0), be32(&h2, 4), be32(&h2, 12));
    if kind != 1 || !matches!(method, 0 | 5) || !(1..=BLOCK).contains(&chunk) {
        return None;
    }
    let unpack = move |data: Vec<u8>, compressed: bool| if compressed && method == 5 { zstd(&data) } else { Some(data) };
    let dhead = h2[16..16 + 0x80].to_vec();
    let raw_entries = unpack(read(be64(&h2, 0xB8), be32(&h2, 0xC0) as usize)?, true)?;
    let groups = unpack(read(be64(&h2, 0xC8), be32(&h2, 0xD0) as usize)?, true)?;
    // Début aligné sur 0x8000, nombre de groupes, premier groupe.
    let entries: Vec<(u64, u64, usize, usize)> = raw_entries
        .chunks_exact(24)
        .map(|e| {
            let (offset, size) = (be64(e, 0), be64(e, 8));
            let skipped = offset % 0x8000;
            (offset - skipped, size + skipped, be32(e, 16) as usize, be32(e, 20) as usize)
        })
        .collect();
    let mut group = move |g: usize| -> Option<Vec<u8>> {
        let e = groups.get(g * 12..g * 12 + 12)?;
        let (offset, size, packed) = (be32(e, 0) * 4, be32(e, 4), be32(e, 8));
        let real = (size & 0x7FFF_FFFF) as usize;
        if real == 0 {
            return Some(vec![0; chunk as usize]);
        }
        let data = unpack(read(offset, real)?, size >> 31 == 1)?;
        if packed == 0 {
            return Some(data);
        }
        // Des morceaux : une taille (le bit haut marque du remplissage, décrit par une graine de 68 octets), puis les données.
        let mut out = Vec::with_capacity(chunk as usize);
        let mut k = 0;
        while k + 4 <= data.len() {
            let n = be32(&data, k);
            k += 4;
            let len = (n & 0x7FFF_FFFF) as usize;
            if n >> 31 == 1 {
                // shortcut: le remplissage devient des zéros ; il ne contient jamais de fichier du disque.
                if (out.len() + len) as u64 > chunk {
                    return None;
                }
                out.resize(out.len() + len, 0);
                k += 68;
            } else {
                out.extend_from_slice(data.get(k..k + len)?);
                k += len;
            }
        }
        Some(out)
    };
    Some(Box::new(move |pos, len| {
        let mut out = Vec::with_capacity(len);
        let mut at = pos;
        while out.len() < len {
            if at < 0x80 {
                let take = (len - out.len()).min(0x80 - at as usize);
                out.extend_from_slice(&dhead[at as usize..at as usize + take]);
                at += take as u64;
                continue;
            }
            let &(start, size, first, count) = entries.iter().find(|e| at >= e.0 && at < e.0 + e.1)?;
            let k = ((at - start) / chunk) as usize;
            if k >= count {
                return None;
            }
            let data = group(first + k)?;
            let skip = ((at - start) % chunk) as usize;
            let end = (size - k as u64 * chunk).min(chunk) as usize;
            let take = (len - out.len()).min(end.min(data.len()).checked_sub(skip).filter(|&n| n > 0)?);
            out.extend_from_slice(&data[skip..skip + take]);
            at += take as u64;
        }
        Some(out)
    }))
}

/// `opening.bnr` à la racine du disque : 96 × 32 en RGB5A3, puis les textes (un jeu, ou six langues pour BNR2).
fn banner_gc(read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>) -> Option<GcBanner> {
    let be = |b: &[u8], at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as u64;
    // Dans l'ordre du disque : une archive zip se lit sans retour en arrière.
    let japanese = read(0, 4)?.get(3) == Some(&b'J');
    let head = read(0x420, 0x10)?;
    let (at, size) = (be(&head, 4), be(&head, 8));
    if !(12..=4 << 20).contains(&size) {
        return None;
    }
    let fst = read(at, size as usize)?;
    let count = be(&fst, 8) as usize;
    let names = count.checked_mul(12).filter(|&n| n <= fst.len())?;
    // Les fichiers de la racine seulement : un dossier saute tout ce qu'il contient.
    let mut i = 1;
    let entry = loop {
        if i >= count {
            return None;
        }
        let e = &fst[i * 12..i * 12 + 12];
        let name_at = names + (be(e, 0) & 0xFF_FFFF) as usize;
        let name = fst.get(name_at..)?.split(|&b| b == 0).next()?;
        if e[0] != 0 {
            i = (be(e, 8) as usize).max(i + 1);
            continue;
        }
        if name.eq_ignore_ascii_case(b"opening.bnr") {
            break e;
        }
        i += 1;
    };
    let length = (be(entry, 8) as usize).clamp(0x1820, 0x1820 + 6 * 0x140);
    let data = read(be(entry, 4), length)?;
    if &data[..3] != b"BNR" {
        return None;
    }
    let mut pixels = vec![0; 96 * 32 * 4];
    let mut k = 0x20;
    for ty in (0..32).step_by(4) {
        for tx in (0..96).step_by(4) {
            for y in ty..ty + 4 {
                for x in tx..tx + 4 {
                    let v = u16::from_be_bytes([data[k], data[k + 1]]) as u32;
                    k += 2;
                    let px = if v & 0x8000 != 0 {
                        [(v >> 10 & 31) * 255 / 31, (v >> 5 & 31) * 255 / 31, (v & 31) * 255 / 31, 255]
                    } else {
                        [(v >> 8 & 15) * 17, (v >> 4 & 15) * 17, (v & 15) * 17, (v >> 12 & 7) * 255 / 7]
                    };
                    let o = (y * 96 + x) * 4;
                    pixels[o..o + 4].copy_from_slice(&px.map(|c| c as u8));
                }
            }
        }
    }
    // BNR2 : anglais, allemand, français, espagnol, italien, néerlandais.
    let langs = (data.len() - 0x1820) / 0x140;
    let wanted = ["en", "de", "fr", "es", "it", "nl"].iter().position(|l| crate::langue::code().starts_with(l)).unwrap_or(0);
    let meta = &data[0x1820 + if wanted < langs { wanted } else { 0 } * 0x140..][..0x140];
    // Latin-1 hors du Japon ; le Shift-JIS n'est pas lu, ces disques gardent leur titre.
    let text = |a: usize, n: usize| if japanese { String::new() } else { meta[a..a + n].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") };
    Some(GcBanner { pixels, name: text(0x40, 0x40), maker: text(0x80, 0x40), description: text(0xC0, 0x80) })
}

/// Un disque brut dans une archive zip : décompressé dans l'ordre jusqu'à sa bannière, ce qui prend quelques secondes.
/// À lire hors de l'interface, une fois ; le résultat se garde (voir `App::emblem`).
pub fn gc_banner_zip(game: &Game) -> Option<GcBanner> {
    let inner = game.inner.to_lowercase();
    if !game.key.starts_with("gc:") || !(inner.ends_with(".iso") || inner.ends_with(".gcm")) {
        return None;
    }
    let mut zip = zip::ZipArchive::new(File::open(&game.rom).ok()?).ok()?;
    let mut entry = zip.by_name(&game.inner).ok()?;
    let mut pos = 0u64;
    banner_gc(&mut |at, len| {
        let skip = at.checked_sub(pos)?;
        io::copy(&mut (&mut entry).take(skip), &mut io::sink()).ok()?;
        let mut out = vec![0; len];
        entry.read_exact(&mut out).ok()?;
        pos = at + len as u64;
        Some(out)
    })
}

/// La bannière d'un disque GameCube, lue dans son fichier quel que soit le conteneur (pas dans une archive).
pub fn gc_banner(game: &Game) -> Option<GcBanner> {
    if !game.inner.is_empty() || !game.key.starts_with("gc:") {
        return None;
    }
    banner_gc(&mut open_disc(&game.rom)?)
}

/// RGB565 en tuiles de 8 × 8, dans l'ordre de Morton, comme le GPU de la 3DS.
fn untile_565(data: &[u8]) -> [u8; 48 * 48 * 4] {
    let mut out = [255; 48 * 48 * 4];
    let mut i = 0;
    for ty in (0..48).step_by(8) {
        for tx in (0..48).step_by(8) {
            for k in 0..64usize {
                let x = tx + ((k & 1) | ((k >> 1) & 2) | ((k >> 2) & 4));
                let y = ty + (((k >> 1) & 1) | ((k >> 2) & 2) | ((k >> 3) & 4));
                let v = u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]) as u32;
                i += 1;
                let o = (y * 48 + x) * 4;
                out[o] = ((v >> 11) * 255 / 31) as u8;
                out[o + 1] = (((v >> 5) & 63) * 255 / 63) as u8;
                out[o + 2] = ((v & 31) * 255 / 31) as u8;
            }
        }
    }
    out
}

/// Une ROM 3DS (NCSD, ou NCCH seul) : identifiant, code produit, et titres de son icône (SMDH).
fn read_3ds(engine: &'static Engine, rom: &Path, f: &mut (impl Read + Seek)) -> Option<Game> {
    let mut head: [u8; 0x200] = read_at(f, 0)?;
    let mut base = 0;
    if &head[0x100..0x104] == b"NCSD" {
        base = le32(&head, 0x120) * 0x200;
        head = read_at(f, base)?;
    }
    if &head[0x100..0x104] != b"NCCH" {
        return None;
    }
    let code = format!("{:08X}{:08X}", le32(&head, 0x10C), le32(&head, 0x108));
    let product: String = head[0x150..0x160].iter().take_while(|b| b.is_ascii_graphic()).map(|&b| b as char).collect();
    let exefs = base + le32(&head, 0x1A0) * 0x200;
    let table: [u8; 0xA0] = read_at(f, exefs)?;
    let icon = table.chunks_exact(16).find(|e| &e[..8] == b"icon\0\0\0\0").map(|e| exefs + 0x200 + le32(e, 8));
    let smdh = icon.and_then(|at| read_at::<0x2008>(f, at)).filter(|s| &s[..4] == b"SMDH");
    // Le titre dans la langue de l'appareil, sinon en anglais. Titre court (0x80 octets) puis titre long (0x100).
    let name = |lang: usize, at: usize, len: usize| smdh.as_ref().map(|s| utf16(&s[8 + lang * 0x200 + at..][..len])).filter(|t| !t.is_empty());
    let stem = clean_title(&rom.file_stem()?.to_string_lossy());
    Some(Game {
        key: format!("3ds:{code}"),
        title: name(crate::langue::title_rank(), 0, 0x80).or_else(|| name(1, 0, 0x80)).map_or(stem.clone(), |t| soften(&t)),
        english: name(1, 0x80, 0x100).or_else(|| name(1, 0, 0x80)).unwrap_or(stem),
        cover: product.rsplit('-').next().filter(|c| c.len() == 4).unwrap_or_default().into(),
        engine,
        rom: rom.into(),
        inner: String::new(),
        code,
        // Chiffrée, sa table de fichiers est illisible ; certains outils déchiffrent sans lever le drapeau.
        encrypted: head[0x18F] & 4 == 0 && &table[..5] != b".code",
        packed: false,
    })
}

/// Le nom de la boîte d'une cartouche Nintendo 64 ; à défaut, celui du même jeu dans une autre région.
fn n64_box(code: &str) -> Option<&'static str> {
    let all = || include_str!("../assets/n64.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(' '));
    all().find(|(c, _)| *c == code).or_else(|| all().find(|(c, _)| code.is_ascii() && c[..3] == code[..3])).map(|(_, name)| name)
}

/// Une cartouche Nintendo 64, dans les trois ordres d'octets : `.z64`, `.v64` (par deux) et `.n64` (par quatre).
fn read_n64(engine: &'static Engine, rom: &Path, f: &mut impl Read) -> Option<Game> {
    let mut head = [0; 0x40];
    f.read_exact(&mut head).ok()?;
    match head[..4] {
        [0x80, 0x37, 0x12, 0x40] => {}
        [0x37, 0x80, 0x40, 0x12] => head.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)),
        [0x40, 0x12, 0x37, 0x80] => head.chunks_exact_mut(4).for_each(|c| c.reverse()),
        _ => return None,
    }
    let cart: String = head[0x3B..0x3F].iter().map(|&b| if b.is_ascii_alphanumeric() { b as char } else { '_' }).collect();
    // Le nom qu'ultranative donne au dossier du jeu : sauvegardes et réglages sont partagés avec son menu.
    let code = format!("{cart}{:02X}", head[0x3F]).to_lowercase();
    let cover = n64_box(&cart).unwrap_or_default();
    let stem = rom.file_stem()?.to_string_lossy();
    // « sm64.z64 » ne dit pas le titre ; un nom en plusieurs mots, si, même celui d'une version modifiée.
    let named = if cover.is_empty() || stem.contains([' ', '_']) { &*stem } else { cover };
    let title = title_from_name(Path::new(&format!("{named} ().z64")))?;
    Some(Game {
        key: format!("n64:{code}"),
        english: if cover.is_empty() { title.clone() } else { clean_title(cover) },
        title,
        cover: cover.into(),
        engine,
        rom: rom.into(),
        inner: String::new(),
        code,
        encrypted: false,
        packed: false,
    })
}

/// Ce qui reste d'un titre pour le comparer : ni ponctuation, ni majuscules, ni « The ».
fn bare(title: &str) -> String {
    let title = title.strip_prefix("The ").unwrap_or(title).replace(", The", "");
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Les boîtes de libretro, par extension de cartouche (« md » pour toutes celles d'une Mega Drive, « sfc » d'une Super Nintendo) : le nom de leur collection, et leur liste.
const SHELVES: [(&str, &str, &str); 7] = [
    ("md", "Sega_-_Mega_Drive_-_Genesis", include_str!("../assets/md.txt")),
    ("sms", "Sega_-_Master_System_-_Mark_III", include_str!("../assets/sms.txt")),
    ("gb", "Nintendo_-_Game_Boy", include_str!("../assets/gb.txt")),
    ("gbc", "Nintendo_-_Game_Boy_Color", include_str!("../assets/gbc.txt")),
    ("gba", "Nintendo_-_Game_Boy_Advance", include_str!("../assets/gba.txt")),
    ("nes", "Nintendo_-_Nintendo_Entertainment_System", include_str!("../assets/nes.txt")),
    ("sfc", "Nintendo_-_Super_Nintendo_Entertainment_System", include_str!("../assets/snes.txt")),
];

/// Les mots d'un titre qui le distinguent, et ses numéros à part : « Rockman 3 » n'est pas « Rockman 4 ».
fn words(title: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let title = title.to_lowercase().replace('\'', "");
    let all = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !["", "the", "a", "an", "of", "and"].contains(w)).map(String::from);
    all.partition(|w| !w.bytes().all(|b| b.is_ascii_digit()) && !["ii", "iii", "iv", "v", "vi", "x"].contains(&w.as_str()))
}

/// Le même jeu vendu sous un autre titre, que rien dans son nom ne rapproche à coup sûr : son nom de fichier, et celui de sa boîte.
const ALIASES: [(&str, &str); 20] = [
    ("Asterix & Obelix vs Caesar", "Asterix _ Obelix Contre Cesar"),
    ("Asterix - Search for Dogmatix", "Asterix - Sur la Trace D'Idefix"),
    ("Barbie - Shelly Club", "Shelly Club"),
    ("Bugs Bunny & Lola Bunny - Operation Carrots", "Bugs Bunny _ Lola Bunny - Operation Carrot Patch"),
    ("Burger Burger Pocket", "Burger Burger Pocket - Hamburger Simulation"),
    ("Catz - Your Virtual Petz Palz", "Catz"),
    ("Daikatana", "John Romero's Daikatana"),
    ("Dogz - Your Virtual Petz Palz", "Dogz"),
    ("Elmo's 123s", "Sesame Street - Elmo's 123s"),
    ("Elmo's ABCs", "Sesame Street - Elmo's ABCs"),
    ("Golf Ou", "Golf Ou - The King of Golf"),
    ("Moorhen 3 - The Chicken Chase!", "Moorhuhn 3 - ...Es Gibt Huhn!"),
    ("Muppets, The", "Jim Henson's Muppets"),
    ("N.Y. Race", "NYR - New York Race"),
    ("Rayman 2 - The Great Escape", "Rayman 2 Forever"),
    ("Roadsters Trophy", "Roadsters"),
    ("Roi Lion, Le - Les Adventures de Simba", "Roi Lion, Le - La Formidable Aventure de Simba"),
    ("Titus the Fox to Marrakech and Back", "Titus the Fox"),
    ("Total Soccer 2000", "David O'Leary's Total Soccer 2000"),
    ("Tyco RC - Racin' Ratz", "Racin' Ratz"),
];

struct Shelf {
    /// Par titre nu.
    names: HashMap<String, Vec<&'static str>>,
    words: Vec<((BTreeSet<String>, BTreeSet<String>), &'static str)>,
}

/// La boîte d'un jeu, « collection/nom », d'après le nom de son fichier : ces cartouches ne disent pas leur vrai titre.
/// « collection/~nom » : aucune boîte connue, mais son écran-titre.
fn box_of(ext: &str, name: &str) -> Option<String> {
    static BOXES: LazyLock<Vec<Shelf>> = LazyLock::new(|| {
        let sorted = |list: &'static str| {
            let mut all = Shelf { names: HashMap::new(), words: vec![] };
            for name in list.lines().filter(|l| !l.starts_with('#')) {
                let title = name.split(" (").next().unwrap_or(name);
                if !name.starts_with('~') {
                    all.words.push((words(title), name));
                }
                // « Hang On _ Safari Hunt » : deux jeux, ou un jeu et son autre nom ; « _ » remplace aussi « & ».
                for title in [title].into_iter().chain(title.split(" _ ").filter(|t| *t != title)) {
                    all.names.entry(bare(title)).or_default().push(name);
                }
            }
            all
        };
        SHELVES.iter().map(|(_, _, list)| sorted(list)).collect()
    });
    let place = |ext: &str| SHELVES.iter().position(|(e, ..)| *e == ext);
    // Bien des cartouches vont dans les deux Game Boy : chaque collection n'en range qu'une fois.
    let shelves: Vec<usize> = [Some(ext), match ext { "gb" => Some("gbc"), "gbc" => Some("gb"), _ => None }].into_iter().flatten().filter_map(place).collect();
    let tags = |n: &str| n.split_once(" (").map_or(HashSet::new(), |(_, t)| t.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(str::to_lowercase).collect());
    let (title, mine) = (name.split(['(', '[']).next()?.trim(), tags(name));
    let title = ALIASES.iter().find(|(a, _)| ext == "gbc" && *a == title).map_or(title, |(_, b)| b);
    // La même région d'abord, puis le nom le plus simple.
    let best = |same: &mut dyn Iterator<Item = &'static str>| same.max_by_key(|n| (tags(n).intersection(&mine).count(), Reverse(n.len())));
    let exact = |shelf: usize, boxed: bool| {
        let same = [title].into_iter().chain(title.split(" ~ ")).filter_map(|t| BOXES[shelf].names.get(&bare(t))).flatten().copied();
        best(&mut same.filter(|n| n.starts_with('~') != boxed))
    };
    // Un nom d'éditeur ou un article en plus : « Saban's Power Rangers », « Quest RPG ».
    let region = &mine;
    let near = |shelf: usize| {
        let (mine, numbers) = words(title);
        let close = |((theirs, n), _): &&((BTreeSet<String>, BTreeSet<String>), &'static str)| {
            let (same, all) = (mine.intersection(theirs).count(), mine.union(theirs).count());
            *n == numbers && same >= 2 && (same * 4 >= all * 3 || same >= 3 && same == mine.len().min(theirs.len()))
        };
        BOXES[shelf].words.iter().filter(close).max_by_key(|((theirs, _), name)| (Reverse(mine.union(theirs).count()), tags(name).intersection(region).count())).map(|(_, n)| *n)
    };
    let find = |look: &dyn Fn(usize) -> Option<&'static str>| shelves.iter().find_map(|&s| Some((s, look(s)?)));
    let (shelf, name) = find(&|s| exact(s, true)).or_else(|| find(&near)).or_else(|| find(&|s| exact(s, false)))?;
    Some(format!("{}/{name}", SHELVES[shelf].1))
}

/// Une cartouche Mega Drive ? `.md` est aussi un texte, `.bin` n'importe quoi. Ni Mega-CD ni 32X : son moteur ne les a pas.
fn mega_drive(ext: &str, file: &mut impl Read) -> bool {
    let mut head = [0; 0x110];
    if file.read_exact(&mut head).is_err() || [0, 16].iter().any(|&k| head[k..].starts_with(b"SEGADISCSYSTEM") || head[k..].starts_with(b"SEGABOOTDISC")) {
        return false;
    }
    match ext {
        "md" => head.contains(&0),
        "bin" => !head[0x100..].starts_with(b"SEGA 32X") && [&b"SEGA"[..], b" SEGA", b"ESAG"].iter().any(|s| head[0x100..].starts_with(s)),
        _ => true,
    }
}

pub fn extension(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `game` : le fichier de la cartouche, dans le .zip ou non. Pas d'en-tête sûr : le nom posé sur le disque est l'identité du jeu,
/// comme pour ces moteurs et leurs sauvegardes.
fn read_by_name(rom: &Path, game: &str, inner: &str) -> Option<Game> {
    let mut ext = extension(game);
    let engine = ENGINES.iter().find(|e| e.by_name() && e.exts.contains(&ext.as_str()))?;
    if engine.is_mega_drive() {
        ext = "md".into();
    } else if engine.is_snes() {
        ext = "sfc".into();
    }
    let name = rom.file_stem()?.to_string_lossy();
    let title = title_from_name(Path::new(&format!("{name} ().{ext}")))?;
    let cover = box_of(&ext, &name).unwrap_or_default();
    Some(Game {
        key: format!("{ext}:{}", name.to_lowercase()),
        english: title.clone(),
        title,
        cover,
        engine,
        rom: rom.into(),
        inner: inner.into(),
        code: String::new(),
        encrypted: false,
        packed: false,
    })
}

/// L'en-tête d'un disque GameCube, aussi dans un RVZ/WIA (qui en garde une copie en clair).
fn read_gc(engine: &'static Engine, rom: &Path, inner: &str, f: &mut impl Read) -> Option<Game> {
    let mut raw = [0; 0xD8];
    f.read_exact(&mut raw).ok()?;
    let disc = if matches!(&raw[..3], b"RVZ" | b"WIA") { &raw[0x58..] } else { &raw[..] };
    if disc[0x1C..0x20] != [0xC2, 0x33, 0x9F, 0x3D] || !disc[..6].iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }
    let code: String = disc[..6].iter().map(|&b| b as char).collect();
    let name: String = disc[0x20..0x80].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
    let number = disc[6];
    let second = if number > 0 { tr!(" (disque {0})", number + 1) } else { String::new() };
    Some(Game {
        key: format!("gc:{code}:{number}"),
        title: title_from_name(Path::new(inner)).or_else(|| title_from_name(rom)).unwrap_or_else(|| soften(name.trim())) + &second,
        english: name.trim().into(),
        cover: code.clone(),
        engine,
        rom: rom.into(),
        inner: inner.into(),
        code,
        encrypted: false,
        packed: false,
    })
}

/// Les disques `.gcz` et `.ciso` étaient nommés par leur chemin avant d'être lus : leur temps de jeu, leur place et leurs
/// favoris suivent leur nouveau nom. Vrai si quelque chose a changé.
pub fn follow_keys(cfg: &mut Config, games: &[Game]) -> bool {
    let Ok(mut text) = serde_json::to_string(&*cfg) else { return false };
    let mut moved = false;
    let compressed = |g: &&Game| matches!(g.rom.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("gcz" | "ciso"));
    for g in games.iter().filter(compressed).filter(|g| !g.code.is_empty()) {
        // Le nom seul, ou derrière « jeu: » dans la grille : jusqu'au guillemet qui le ferme.
        let quoted = |k: String| serde_json::to_string(&k).map(|q| q[1..].to_string()).unwrap_or_default();
        let (old, new) = (quoted(format!("gc:{}", g.rom.display())), quoted(g.key.clone()));
        if text.contains(&old) {
            text = text.replace(&old, &new);
            moved = true;
        }
    }
    if !moved {
        return false;
    }
    match serde_json::from_str(&text) {
        Ok(moved) => {
            *cfg = moved;
            true
        }
        Err(_) => false,
    }
}

pub fn identify(path: &Path) -> Option<Game> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    if ext == "gcnc" {
        // Sa copie est encore là : c'est elle qui compte.
        let rom = path.with_extension("");
        let ext = extension(rom.to_str()?);
        let engine = ENGINES.iter().find(|e| e.exts.contains(&&*ext)).filter(|_| !crate::archive::PACKED.contains(&&*ext) && !rom.exists())?;
        let f = &mut crate::archive::peek(path)?;
        let game = match engine.id {
            "ctrnative" => read_3ds(engine, &rom, f),
            "dolnative" => read_gc(engine, &rom, "", f),
            _ if engine.is_n64() => read_n64(engine, &rom, f),
            _ => (!engine.is_mega_drive() || mega_drive(&ext, f)).then(|| read_by_name(&rom, rom.to_str()?, ""))?,
        };
        return game.map(|g| Game { packed: true, ..g });
    }
    let engine = ENGINES.iter().find(|e| e.exts.contains(&ext.as_str()))?;
    let mut file = File::open(path).ok()?;
    if engine.by_name() {
        return (!engine.is_mega_drive() || mega_drive(&ext, &mut file)).then(|| read_by_name(path, path.to_str()?, ""))?;
    }
    match ext.as_str() {
        "3ds" | "cci" => read_3ds(engine, path, &mut file),
        "z64" | "n64" | "v64" => read_n64(engine, path, &mut file),
        "zip" => {
            let mut zip = zip::ZipArchive::new(file).ok()?;
            let disc = |n: &str| [".iso", ".gcm", ".rvz", ".wia", ".gcz", ".ciso"].iter().any(|e| n.to_lowercase().ends_with(e));
            let Some(name) = zip.file_names().flatten().find(|n| disc(n)).map(|n| n.to_string()) else {
                // shortcut: un jeu par zip, celui que le moteur ouvre tout droit ; lire les collections en un seul zip si quelqu'un en a.
                let engine = |n: &str| ENGINES.iter().find(|e| e.by_name() && e.exts.contains(&extension(n).as_str()));
                let mut games: Vec<_> = zip.file_names().flatten().filter(|n| engine(n).is_some()).map(|n| n.to_string()).collect();
                games.retain(|n| !engine(n).is_some_and(Engine::is_mega_drive) || zip.by_name(n).is_ok_and(|mut f| mega_drive(&extension(n), &mut f)));
                return (games.len() == 1).then(|| read_by_name(path, &games[0], &games[0]))?;
            };
            read_gc(engine, path, &name, &mut zip.by_name(&name).ok()?)
        }
        "iso" | "gcm" | "rvz" | "wia" => read_gc(engine, path, "", &mut file),
        "gcz" | "ciso" if let Some(head) = open_disc(path).and_then(|mut d| d(0, 0xD8)) => read_gc(engine, path, "", &mut &head[..]),
        // shortcut: .7z sans jaquette ni identité ; le décoder ici si quelqu'un en a beaucoup.
        _ => {
            let title = clean_title(&path.file_stem()?.to_string_lossy());
            Some(Game {
                key: format!("gc:{}", path.display()),
                english: title.clone(),
                title,
                engine,
                rom: path.into(),
                inner: String::new(),
                code: String::new(),
                cover: String::new(),
                encrypted: false,
                packed: false,
            })
        }
    }
}

/// Un fichier abîmé qui ferait échouer la lecture ne doit pas emporter toute la bibliothèque.
pub fn recognise(path: &Path) -> Option<Game> {
    std::panic::catch_unwind(|| identify(path)).ok().flatten()
}

fn walk(dir: &Path, depth: u8, out: &mut Vec<Game>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        // file_type() ne suit pas les liens : pas de boucle possible.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && depth > 0 && !crate::archive::is_work(&entry.path()) {
            walk(&entry.path(), depth - 1, out);
        } else if kind.is_file() {
            out.extend(recognise(&entry.path()));
        }
    }
}

/// Les jeux des dossiers choisis, triés par titre ; un jeu présent deux fois n'apparaît qu'une fois.
/// Un jeu tel que gardé entre deux démarrages : le moteur par son nom.
#[derive(Serialize, Deserialize)]
struct Kept {
    key: String,
    title: String,
    engine: String,
    rom: PathBuf,
    inner: String,
    code: String,
    cover: String,
    english: String,
    encrypted: bool,
    #[serde(default)]
    packed: bool,
}

fn list_file(dir: &Path) -> PathBuf {
    dir.join("liste.json")
}

/// La dernière liste trouvée, gardée pour la montrer dès le démarrage, avant que le disque soit relu.
pub fn keep_list(dir: &Path, games: &[Game]) {
    let kept: Vec<Kept> = games.iter().map(|g| Kept { key: g.key.clone(), title: g.title.clone(), engine: g.engine.id.into(), rom: g.rom.clone(), inner: g.inner.clone(), code: g.code.clone(), cover: g.cover.clone(), english: g.english.clone(), encrypted: g.encrypted, packed: g.packed }).collect();
    // Un cache : en cas d'échec, la liste sera seulement relue au prochain démarrage.
    if let Ok(json) = serde_json::to_vec(&kept) {
        let _ = write_atomic(&list_file(dir), &json);
    }
}

/// Seulement les jeux dont la copie est encore là ; un moteur inconnu (version plus récente) fait ignorer le jeu.
pub fn kept_list(dir: &Path) -> Vec<Game> {
    let kept: Vec<Kept> = fs::read(list_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let engine = |id: &str| ENGINES.iter().chain([&crate::engines::STEAM]).find(|e| e.id == id);
    kept.into_iter()
        .filter_map(|k| Some(Game { engine: engine(&k.engine)?, key: k.key, title: k.title, rom: k.rom, inner: k.inner, code: k.code, cover: k.cover, english: k.english, encrypted: k.encrypted, packed: k.packed }))
        .filter(|g| g.packed || g.rom.exists())
        .collect()
}

/// Le moteur d'Android a un dossier par jeu, au milieu de bien d'autres fichiers.
const DEPTH: u8 = if cfg!(target_os = "android") { 1 } else { 3 };

/// Les fichiers de jeux de ces dossiers, sans les ouvrir : leur taille et leur date disent s'ils ont changé.
pub type Seen = BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)>;

pub fn glance(dirs: &[PathBuf]) -> Seen {
    fn look(dir: &Path, depth: u8, out: &mut Seen) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() && depth > 0 && !crate::archive::is_work(&path) {
                look(&path, depth - 1, out);
            } else if kind.is_file() && (extension(&path.to_string_lossy()) == "gcnc" || ENGINES.iter().any(|e| e.exts.contains(&extension(&path.to_string_lossy()).as_str()))) && let Ok(m) = entry.metadata() {
                out.insert(path, (m.len(), m.modified().ok()));
            }
        }
    }
    let mut out = Seen::new();
    dirs.iter().for_each(|d| look(d, DEPTH, &mut out));
    out
}

/// Plus personne n'écrit dans ce fichier : une copie en cours donnerait un jeu tronqué.
pub fn settled(file: &Path) -> bool {
    let mut open = fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 1); // les autres peuvent lire, pas écrire
    open.open(file).is_ok()
}

pub fn scan(dirs: &[PathBuf]) -> Vec<Game> {
    let mut games = vec![];
    dirs.iter().for_each(|d| walk(d, DEPTH, &mut games));
    games.extend(crate::steam::games());
    let mut seen = HashSet::new();
    games.retain(|g| seen.insert(g.key.clone()));
    games.sort_by_cached_key(|g| (g.title.to_lowercase(), g.key.clone()));
    games
}

#[cfg(test)]
mod tests {
    /// Des disques abîmés, aux tailles absurdes : illisibles, mais jamais un arrêt.
    #[test]
    fn broken_discs_are_only_unreadable() {
        let path = std::env::temp_dir().join(format!("decompii-abime-{}.bin", std::process::id()));
        let mut luck = 7u32;
        let mut draw = || {
            luck ^= luck << 13;
            luck ^= luck >> 17;
            luck ^= luck << 5;
            luck
        };
        for magic in [&b"CISO"[..], &[1, 0xC0, 0x0B, 0xB1], b"RVZ\x01", b"GALE"] {
            for round in 0..150 {
                let mut disc: Vec<u8> = (0..0x9000).map(|_| if draw() % 4 == 0 { draw() as u8 } else { 0 }).collect();
                disc[..4].copy_from_slice(magic);
                if round % 2 == 0 {
                    disc[8..0x100].fill(0xFF); // des tailles énormes
                    disc[24..32].copy_from_slice(&[0, 0, 0, 1, 4, 0, 0, 0]);
                }
                fs::write(&path, &disc).unwrap();
                if let Some(mut read) = open_disc(&path) {
                    let _ = (read(0, 0xD8), banner_gc(&mut *read));
                }
            }
        }
        fs::remove_file(path).unwrap();
    }

    /// Les jeux sans jaquette d'une vraie collection : `DECOMPII_JEUX="dossier;dossier" cargo test --release without_a_box -- --ignored --nocapture`.
    #[test]
    #[ignore = "a besoin de vrais jeux"]
    fn without_a_box() {
        for dir in std::env::var("DECOMPII_JEUX").unwrap().split(';') {
            let mut games = vec![];
            walk(Path::new(dir), 3, &mut games);
            let bare: Vec<&Game> = games.iter().filter(|g| g.cover.is_empty()).collect();
            println!("== {dir} : {} jeux, {} sans jaquette", games.len(), bare.len());
            bare.iter().for_each(|g| println!("{}\t{}\t{}", g.engine.short, g.code, g.rom.file_name().unwrap_or_default().to_string_lossy()));
        }
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn cartridges_are_known_by_their_name() {
        let named = |ext: &str, name: &str| super::box_of(ext, name).map(|b| b.split_once('/').unwrap().1.to_string());
        assert_eq!(named("sms", "Fire & Forget II (Europe)").as_deref(), Some("Fire _ Forget II (Europe)"));
        assert_eq!(named("sms", "Safari Hunt ~ Hang On (USA)"), named("sms", "Hang On & Safari Hunt (USA)"));
        assert_eq!(named("sms", "Sonic The Hedgehog 2 (Europe) (Rev 1)").as_deref(), Some("Sonic The Hedgehog 2 (Europe, Brazil) (En) (Rev 1)"));
        assert_eq!(super::box_of("gb", "Tetris (World) (Rev 1)").as_deref(), Some("Nintendo_-_Game_Boy/Tetris (World) (Rev 1)"));
        assert!(super::box_of("gba", "Metroid Fusion (Europe) (En,Fr,De,Es,It)").unwrap().starts_with("Nintendo_-_Game_Boy_Advance/Metroid Fusion (Europe)"));
        assert_eq!(named("gbc", "Mon jeu maison"), None);
        // Un nom un peu différent, mais jamais un autre numéro.
        assert_eq!(named("gbc", "Power Rangers - Time Force (USA, Europe)").as_deref(), Some("Saban's Power Rangers - Time Force (USA, Europe)"));
        assert!(named("gba", "Mega Man Battle Network 3 - Blue (Europe)").unwrap().contains("3 - Blue"));
        assert!(named("gbc", "Resident Evil 9 (Europe)").is_none());
        super::ALIASES.iter().for_each(|(name, _)| assert!(named("gbc", name).is_some(), "{name}"));

        let dir = std::env::temp_dir().join(format!("decompii-cartouches-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pack = |name: &str, inside: &[&str]| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.join(name)).unwrap());
            inside.iter().for_each(|n| zip.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap());
            zip.finish().unwrap();
        };
        pack("Ninja, The (USA, Europe).zip", &["lisez-moi.txt", "a.SMS"]);
        pack("collection.zip", &["a.sms", "b.gba"]);
        pack("Metroid Fusion (Europe).zip", &["m.GBA"]);
        std::fs::write(dir.join("ninja, the (USA, Europe).sms"), [0; 16]).unwrap();
        std::fs::write(dir.join("Legend of Zelda, The (Europe).nes"), b"NES\x1a").unwrap();
        std::fs::write(dir.join("Super Mario World (Europe).smc"), [0; 16]).unwrap();
        // Une cartouche Mega Drive se reconnaît à son en-tête, au milieu d'autres `.md` et `.bin`.
        let mut rom = vec![0u8; 0x200];
        rom[0x100..0x10F].copy_from_slice(b"SEGA MEGA DRIVE");
        std::fs::write(dir.join("Sonic The Hedgehog (USA, Europe).bin"), &rom).unwrap();
        std::fs::write(dir.join("LISEZ.md"), "Un texte. ".repeat(60)).unwrap();
        std::fs::write(dir.join("piste.bin"), [0; 0x200]).unwrap();
        rom[..14].copy_from_slice(b"SEGADISCSYSTEM");
        std::fs::write(dir.join("mega cd.bin"), &rom).unwrap();
        pack("Tetris (World).zip", &["LISEZ.md", "t.gb"]);
        let mut games = vec![];
        super::walk(&dir, 0, &mut games);
        std::fs::remove_dir_all(dir).unwrap();
        // Le zip d'un seul jeu, et le même jeu posé seul : une identité ; une collection est laissée de côté.
        let mut keys: Vec<_> = games.iter().map(|g| (g.key.as_str(), g.engine.id)).collect();
        keys.sort();
        let ninja = ("sms:ninja, the (usa, europe)", "segamark3native");
        assert_eq!(keys, [("gb:tetris (world)", "gb-recomp"), ("gba:metroid fusion (europe)", "gb-recomp"), ("md:sonic the hedgehog (usa, europe)", "mk-1601native"), ("nes:legend of zelda, the (europe)", "nes-recomp"), ("sfc:super mario world (europe)", "snes-recomp"), ninja, ninja]);
        assert!(games.iter().any(|g| g.cover.starts_with("Nintendo_-_Super_Nintendo_Entertainment_System/Super Mario World (Europe)")));
        assert!(games.iter().any(|g| g.title == "The Legend of Zelda" && g.cover == "Nintendo_-_Nintendo_Entertainment_System/Legend of Zelda, The (Europe)"));
        assert!(games.iter().any(|g| g.cover == "Sega_-_Mega_Drive_-_Genesis/Sonic The Hedgehog (USA, Europe)"));
        assert!(games.iter().any(|g| g.title == "The Ninja" && g.cover.starts_with("Sega_-_Master_System_-_Mark_III/Ninja, The (")));
    }

    #[test]
    fn n64_cartridge_is_the_same_in_every_byte_order() {
        let mut head = [0u8; 0x40];
        head[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        head[0x3B..0x40].copy_from_slice(b"NZSP\x01");
        let read = |name: &str, bytes: &[u8]| super::read_n64(&crate::engines::ENGINES[0], std::path::Path::new(name), &mut &bytes[..]);
        let mut twos = head;
        twos.chunks_exact_mut(2).for_each(|c| c.swap(0, 1));
        let mut fours = head;
        fours.chunks_exact_mut(4).for_each(|c| c.reverse());
        for bytes in [head, twos, fours] {
            let g = read("mm.z64", &bytes).unwrap();
            assert_eq!((g.key.as_str(), g.code.as_str(), g.title.as_str()), ("n64:nzsp01", "nzsp01", "The Legend of Zelda - Majora's Mask"));
            assert!(g.cover.starts_with("Legend of Zelda, The - Majora's Mask (Europe)"));
        }
        assert_eq!(read("F1_World_Grand_Prix2(USA).z64", &head).unwrap().title, "F1 World Grand Prix2");
        head[0x3B..0x3F].copy_from_slice(&[0xFF, 0, 0xE9, 0]);
        assert!(read("homebrew.z64", &head).is_some_and(|g| g.cover.is_empty() && g.title == "homebrew"));
        assert!(read("x.z64", &[0; 0x40]).is_none());
    }

    #[test]
    fn gamecube_banner_is_found_past_a_folder() {
        // Racine, un dossier « d » qui contient « x », puis opening.bnr ; la bannière à 0x1000.
        let mut disc = vec![0u8; 0x1000 + 0x1820 + 0x140];
        let fst = 0x500;
        disc[0x424..0x428].copy_from_slice(&(fst as u32).to_be_bytes());
        let names = b"d\0x\0opening.bnr\0";
        let entries: [[u32; 3]; 4] = [[0x0100_0000, 0, 4], [0x0100_0000, 0, 3], [2, 0x900, 4], [4, 0x1000, 0x1960]];
        let mut table: Vec<u8> = entries.iter().flatten().flat_map(|v| v.to_be_bytes()).collect();
        table.extend(names);
        disc[0x428..0x42C].copy_from_slice(&(table.len() as u32).to_be_bytes());
        disc[fst..fst + table.len()].copy_from_slice(&table);
        disc[0x1000..0x1004].copy_from_slice(b"BNR1");
        // Premier pixel : rouge opaque (RGB555).
        disc[0x1020..0x1022].copy_from_slice(&0xFC00u16.to_be_bytes());
        disc[0x2860..0x2865].copy_from_slice(b"Zelda");
        let banner = super::banner_gc(&mut |at, len| disc.get(at as usize..at as usize + len).map(<[u8]>::to_vec)).unwrap();
        assert_eq!(&banner.pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(banner.name, "Zelda");
    }

    /// `DISQUES="a.rvz;b.gcz" cargo test vrais_disques -- --ignored --nocapture` : la bannière de vrais disques.
    #[test]
    #[ignore]
    fn vrais_disques() {
        for path in std::env::var("DISQUES").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
            let banner = if path.ends_with(".zip") {
                super::identify(std::path::Path::new(path)).and_then(|g| super::gc_banner_zip(&g))
            } else {
                super::open_disc(std::path::Path::new(path)).and_then(|mut d| super::banner_gc(&mut d))
            };
            let b = banner.unwrap_or_else(|| panic!("{path} : pas de bannière"));
            println!("{path} : {} | {} | {}", b.name, b.maker, b.description);
            assert!(b.pixels.chunks(4).any(|p| p[3] > 0 && p[..3] != [0, 0, 0]), "{path} : image vide");
        }
    }

    #[test]
    fn compressed_discs_keep_their_place_once_named() {
        let gc = &crate::engines::ENGINES[1];
        let rom = std::path::PathBuf::from("D:/jeux\\Mario Golf.gcz");
        let old = format!("gc:{}", rom.display());
        let mut cfg = super::Config::default();
        cfg.favourites.insert(old.clone());
        cfg.style.grid = vec![format!("jeu:{old}"), "jeu:gc:GALE01:0".into()];
        let game = super::Game { engine: gc, key: "gc:GFTE01:0".into(), title: String::new(), rom, inner: String::new(), code: "GFTE01".into(), cover: String::new(), english: String::new(), encrypted: false, packed: false };
        assert!(super::follow_keys(&mut cfg, std::slice::from_ref(&game)));
        assert_eq!(cfg.favourites.iter().collect::<Vec<_>>(), ["gc:GFTE01:0"]);
        assert_eq!(cfg.style.grid, ["jeu:gc:GFTE01:0", "jeu:gc:GALE01:0"]);
        assert!(!super::follow_keys(&mut cfg, &[game]), "une seule fois");
    }

    #[test]
    fn icon_tiles_are_put_back_in_place() {
        // Le 3e pixel d'une tuile (k = 2) est en (0, 1) ; la 2e tuile commence en x = 8.
        let mut data = vec![0u8; 48 * 48 * 2];
        data[2 * 2..2 * 2 + 2].copy_from_slice(&0xF800u16.to_le_bytes());
        data[64 * 2..64 * 2 + 2].copy_from_slice(&0x001Fu16.to_le_bytes());
        let out = super::untile_565(&data);
        assert_eq!(&out[48 * 4..48 * 4 + 3], &[255, 0, 0]);
        assert_eq!(&out[8 * 4..8 * 4 + 3], &[0, 0, 255]);
    }

    use super::*;

    fn disc(id: &[u8; 6], title: &str) -> Vec<u8> {
        let mut d = vec![0; 0x200];
        d[..6].copy_from_slice(id);
        d[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        d[0x20..0x20 + title.len()].copy_from_slice(title.as_bytes());
        d
    }

    #[test]
    fn gamecube_discs() {
        let gc = &ENGINES[1];
        let read = |d: &[u8]| read_gc(gc, Path::new("x.iso"), "", &mut &d[..]);
        let plain = read(&disc(b"GMSP01", "SUPER MARIO SUNSHINE")).unwrap();
        assert_eq!((plain.code.as_str(), plain.title.as_str(), plain.key.as_str()), ("GMSP01", "Super Mario Sunshine", "gc:GMSP01:0"));
        let mut rvz = b"RVZ\x01".to_vec();
        rvz.resize(0x58, 0);
        rvz.extend(disc(b"GZLP01", "Zelda"));
        assert_eq!(read(&rvz).unwrap().code, "GZLP01");
        let zelda = read_gc(gc, Path::new("z.zip"), "Legend of Zelda, The - The Wind Waker (Europe) (En,Fr).rvz", &mut &rvz[..]).unwrap();
        assert_eq!(zelda.title, "The Legend of Zelda - The Wind Waker");
        assert!(read(&[0; 0x200]).is_none(), "une image d'une autre console est ignorée");
    }

    #[test]
    fn nintendo_3ds_rom() {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x104].copy_from_slice(b"NCSD");
        rom[0x120] = 2; // NCCH à 0x400
        let ncch = 0x400;
        rom[ncch + 0x100..ncch + 0x104].copy_from_slice(b"NCCH");
        rom[ncch + 0x108..ncch + 0x110].copy_from_slice(&0x0004000000053F00u64.to_le_bytes());
        rom[ncch + 0x150..ncch + 0x15A].copy_from_slice(b"CTR-P-AREP");
        rom[ncch + 0x1A0] = 1; // ExeFS à 0x600
        rom[0x600..0x605].copy_from_slice(b".code");
        rom[0x610..0x614].copy_from_slice(b"icon");
        rom[0x800..0x804].copy_from_slice(b"SMDH");
        let title: Vec<u8> = "SUPER MARIO\n3D LAND".encode_utf16().flat_map(u16::to_le_bytes).collect();
        rom[0xA08..0xA08 + title.len()].copy_from_slice(&title);
        let game = read_3ds(&ENGINES[0], Path::new("sm3dl.3ds"), &mut io::Cursor::new(&rom)).unwrap();
        assert_eq!((game.code.as_str(), game.cover.as_str()), ("0004000000053F00", "AREP"));
        assert_eq!((game.title.as_str(), game.encrypted), ("Super Mario 3d Land", false));
        assert!(game.matches("") && game.matches("LAND mario") && game.matches("süper") && !game.matches("mario kart"));
        rom[0x600] = 0x9A;
        assert!(read_3ds(&ENGINES[0], Path::new("x.3ds"), &mut io::Cursor::new(&rom)).unwrap().encrypted);
    }

    #[test]
    #[cfg(windows)]
    fn a_game_being_copied_waits() {
        let dir = std::env::temp_dir().join(format!("decompii-copie-{}", std::process::id()));
        fs::create_dir_all(dir.join("N64")).unwrap();
        let before = glance(std::slice::from_ref(&dir));
        let rom = dir.join("N64/Jeu.z64");
        let mut copy = File::create(&rom).unwrap();
        fs::write(dir.join("lisez-moi.txt"), "rien").unwrap();
        copy.write_all(&[1; 64]).unwrap();
        assert!(!settled(&rom));
        drop(copy);
        let after = glance(std::slice::from_ref(&dir));
        assert!(settled(&rom) && before.is_empty() && after.keys().eq([&rom]));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unreadable_config_is_kept() {
        let dir = std::env::temp_dir().join(format!("decompii-cfg-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.json"), "{oups").unwrap();
        let cfg = Config::load(&dir).unwrap();
        cfg.save(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("config.illisible.json")).unwrap(), "{oups");
        assert_eq!(Config::load(&dir).unwrap().name, "Joueur");
        // Tenue par un autre programme : refusée, jamais prise pour un premier démarrage.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _held = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("config.json")).unwrap();
            assert!(Config::load(&dir).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
