//! Les moteurs de recompilation statique : installation, mise à jour et lancement d'un jeu.
use crate::library::{Config, Game};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

pub struct Engine {
    pub id: &'static str,
    pub console: &'static str,
    /// Sigle affiché sur la tuile.
    pub short: &'static str,
    /// Logo de la console, sur fond transparent ; les marques restent à leurs propriétaires.
    pub logo: &'static [u8],
    pub color: [u8; 3],
    /// Largeur d'une jaquette pour une hauteur de 1.
    pub box_ratio: f32,
    pub repo: &'static str,
    pub exts: &'static [&'static str],
    script: &'static str,
    /// Clé de son menu.json qui liste les dossiers de jeux.
    dirs_key: &'static str,
    /// Fichier présent dans le cache d'un jeu une fois compilé.
    product: &'static str,
    tools: &'static [&'static str],
    /// Réglages du joueur (menu.json) → variable lue par le jeu, et valeur par défaut qu'on ne passe pas.
    vars: &'static [(&'static str, &'static str, &'static str)],
}

pub static ENGINES: &[Engine] = &[
    Engine {
        id: "ctrnative",
        console: "Nintendo 3DS",
        short: "3DS",
        logo: include_bytes!("../assets/consoles/3ds.png"),
        color: [206, 58, 62],
        box_ratio: 1.13,
        repo: "zeranemesis/ctrnative",
        exts: &["3ds", "cci"],
        script: "tools/ctrn.py",
        dirs_key: "roms",
        product: "module.dll",
        tools: &["python", "clang"],
        vars: &[
            ("language", "CTRN_LANG", "auto"),
            ("scale", "CTRN_SCALE", ""),
            ("layout", "CTRN_LAYOUT", ""),
            ("anisotropy", "PN_ANISOTROPY", "0"),
            ("stereo", "CTRN_STEREO", "off"),
            ("texture_upscale", "PN_TEXTURE_UPSCALE", "1"),
            ("ssaa", "CTRN_SSAA", "1"),
            ("fps", "CTRN_FPS", "original"),
            ("amiibo", "CTRN_AMIIBO_DIR", ""),
            ("3dsrecomp", "CTRN_3DSRECOMP", ""),
        ],
    },
    // dolnative n'a pas encore de version Android.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "dolnative",
        console: "GameCube",
        short: "GC",
        logo: include_bytes!("../assets/consoles/gamecube.png"),
        color: [112, 96, 206],
        box_ratio: 0.712,
        repo: "zeranemesis/dolnative",
        exts: &["iso", "gcm", "rvz", "wia", "gcz", "zip", "7z"],
        script: "tools/dolnative.py",
        dirs_key: "folders",
        product: "dolnative.exe",
        tools: &[], // Python et compilateur compris dans son paquet
        vars: &[
            ("scale", "DOLN_SCALE", "1"),
            ("aspect", "DOLN_ASPECT", "fit"),
            ("side_fill", "DOLN_SIDES", "fill"),
            ("backend", "DOLN_BACKEND", "d3d12"),
            ("language", "DOLN_LANG", "auto"),
            ("msaa", "DOLN_MSAA", "1"),
            ("anisotropy", "DOLN_ANISOTROPY", "1"),
            ("fullscreen", "DOLN_FULLSCREEN", "0"),
            ("vsync", "DOLN_VSYNC", "0"),
            ("pal60", "DOLN_PAL60", "0"),
            ("target_fps", "DOLN_TARGET_FPS", "0"),
            ("target_fps", "DOLN_SMS_FPS", "0"),
            ("fps", "DOLN_FPS", "0"),
            ("ra", "DOLN_RA", "1"),
            ("ra_hardcore", "DOLN_RA_HARDCORE", "0"),
            ("dolphintool", "DOLPHINTOOL", ""),
        ],
    },
    // ultranative n'existe que pour Windows.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "ultranative",
        console: "Nintendo 64",
        short: "N64",
        logo: include_bytes!("../assets/consoles/n64.png"),
        color: [122, 128, 146],
        box_ratio: 1.4,
        repo: "zeranemesis/ultranative",
        exts: &["z64", "n64", "v64"],
        script: "ultranative.exe",
        dirs_key: "roms",
        product: "",
        tools: &[],
        // Toutes passées, comme le fait son menu : voir `ultranative`.
        vars: &[
            ("echelle", "N64_SCALE", "2"),
            ("large", "N64_LARGE", "0"),
            ("textures", "N64_TEXTURES", "0"),
            ("lisse", "N64_FILTRE", "1"),
            ("rumble", "N64_RUMBLE", "0"),
        ],
    },
    // segamark3native non plus.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "segamark3native",
        console: "Master System",
        short: "SMS",
        logo: include_bytes!("../assets/consoles/sms.png"),
        color: [24, 112, 190],
        box_ratio: 0.71,
        repo: "zeranemesis/segamark3native",
        exts: &["sms"], // et dans un .zip, voir `library::identify`
        script: "segamark3native.exe",
        dirs_key: "dossier",
        product: "",
        tools: &[],
        vars: &[],
    },
    // mk-1601native aussi.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "mk-1601native",
        console: "Mega Drive",
        short: "MD",
        logo: include_bytes!("../assets/consoles/md.png"),
        color: [150, 34, 44],
        box_ratio: 0.71,
        repo: "zeranemesis/mk-1601native",
        exts: &["md", "gen", "smd", "68k", "bin"], // les deux extrêmes servent à bien d'autres fichiers, voir `library::mega_drive`
        script: "mk-1601native.exe",
        dirs_key: "dossier",
        product: "",
        tools: &[],
        vars: &[],
    },
    // gb-recomp a la même forme.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "gb-recomp",
        console: "Game Boy",
        short: "GB",
        logo: include_bytes!("../assets/consoles/gb.png"),
        color: [104, 128, 36],
        box_ratio: 1.0,
        repo: "zeranemesis/gb-recomp",
        exts: &["gb", "gbc", "gba"],
        script: "gb-recomp.exe",
        dirs_key: "dossier",
        product: "",
        tools: &[],
        vars: &[],
    },
    // nes-recomp encore.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "nes-recomp",
        console: "NES",
        short: "NES",
        logo: include_bytes!("../assets/consoles/nes.png"),
        color: [98, 86, 90],
        box_ratio: 0.71,
        repo: "zeranemesis/nes-recomp",
        exts: &["nes"],
        script: "nes-recomp.exe",
        dirs_key: "dossier",
        product: "",
        tools: &[],
        vars: &[],
    },
    // snes-recomp aussi, dans un dépôt d'un autre nom.
    #[cfg(not(target_os = "android"))]
    Engine {
        id: "snes-recomp",
        console: "Super Nintendo",
        short: "SNES",
        logo: include_bytes!("../assets/consoles/snes.png"),
        color: [30, 122, 98],
        box_ratio: 1.37,
        repo: "zeranemesis/snesnative",
        exts: &["sfc", "smc", "swc"],
        script: "snes-recomp.exe",
        dirs_key: "dossier",
        product: "",
        tools: &[],
        vars: &[],
    },
];

/// Les jeux Steam n'ont pas de moteur : hors de `ENGINES`, rien ne s'installe ni ne se compile pour eux.
pub static STEAM: Engine = Engine {
    id: "steam",
    console: "Steam",
    short: "STEAM",
    logo: include_bytes!("../assets/consoles/steam.png"),
    color: [36, 84, 136],
    box_ratio: 2.0 / 3.0,
    repo: "",
    exts: &[],
    script: "",
    dirs_key: "",
    product: "",
    tools: &[],
    vars: &[],
};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Installed {
    pub version: String,
    pub digest: String,
    pub root: PathBuf,
}

const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
const LLVM: &str = r"C:\Program Files\LLVM\bin";

/// git, qui renonce quand rien n'arrive pendant 30 secondes au lieu d'attendre sans fin.
fn git() -> Command {
    let mut cmd = quiet("git");
    cmd.args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=30"]).env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

fn on_path(tool: &str) -> bool {
    let exe = format!("{tool}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(&exe).is_file())
}

/// Windows cherche d'abord un programme à côté de celui qui l'appelle : un faux « powershell.exe » posé dans « Téléchargements »
/// passerait avant le vrai. Un nom seul est donc cherché dans Windows, puis dans le PATH.
#[cfg(windows)]
fn genuine(program: &std::ffi::OsStr) -> PathBuf {
    let name = Path::new(program);
    if name.components().count() != 1 {
        return name.into();
    }
    let file = if name.extension().is_some() { name.into() } else { name.with_extension("exe") };
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or(r"C:\Windows".into()));
    let own = [windows.join("System32"), windows.join(r"System32\WindowsPowerShell\v1.0"), windows];
    let path = std::env::var_os("PATH").unwrap_or_default();
    // Sans suivre les liens : le python du Microsoft Store n'est qu'un renvoi.
    let found = own.into_iter().chain(std::env::split_paths(&path).filter(|d| d.is_absolute())).map(|d| d.join(&file)).find(|p| p.symlink_metadata().is_ok());
    // Introuvable : un chemin qui n'existe pas, plutôt que de laisser Windows chercher à côté.
    found.unwrap_or_else(|| Path::new(r"C:\introuvable").join(file))
}

/// Programme sans fenêtre de console.
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg(windows)]
    let program = genuine(program.as_ref());
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd
}

fn bare(program: &'static str) -> &'static str {
    if cfg!(windows) { program } else { program.trim_end_matches(".exe") }
}

impl Engine {
    pub fn is_steam(&self) -> bool {
        self.id == STEAM.id
    }

    pub fn is_n64(&self) -> bool {
        self.id == "ultranative"
    }

    pub fn is_mega_drive(&self) -> bool {
        self.id == "mk-1601native"
    }

    pub fn is_nes(&self) -> bool {
        self.id == "nes-recomp"
    }

    pub fn is_snes(&self) -> bool {
        self.id == "snes-recomp"
    }

    /// Vendus dans une boîte en carton, et non dans un boîtier qui s'ouvre.
    pub fn cardboard(&self) -> bool {
        self.is_n64() || self.is_nes() || self.is_snes() || self.id == "gb-recomp"
    }

    /// Boîtier noir en plastique, cartouche noire et large.
    pub fn is_sega(&self) -> bool {
        self.id == "segamark3native" || self.is_mega_drive()
    }

    /// Ouvre le fichier du jeu tel quel, le connaît par son nom, et garde tout dans %APPDATA% : segamark3native, mk-1601native, gb-recomp, nes-recomp, snes-recomp.
    pub fn by_name(&self) -> bool {
        self.is_sega() || self.is_nes() || self.is_snes() || self.id == "gb-recomp"
    }

    /// Son F12 prend déjà une capture, que l'album lit chez lui.
    #[cfg(not(target_os = "android"))]
    pub fn shoots(&self) -> bool {
        self.by_name() && self.id != "gb-recomp"
    }

    /// Un programme et non des scripts Python : rien à préparer avant de jouer.
    pub fn is_program(&self) -> bool {
        self.is_n64() || self.by_name()
    }

    /// Là où le moteur range jeux compilés, sauvegardes et mods.
    pub fn home(&self) -> PathBuf {
        #[cfg(target_os = "android")]
        return crate::android::home();
        #[cfg(not(target_os = "android"))]
        std::env::var_os(if self.by_name() { "APPDATA" } else { "LOCALAPPDATA" }).or_else(|| std::env::var_os("XDG_DATA_HOME").filter(|d| Path::new(d).is_absolute())).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))).unwrap_or_else(|| ".".into()).join(if self.is_n64() { "n64native" } else { self.id })
    }

    pub fn settings(&self) -> serde_json::Map<String, serde_json::Value> {
        fs::read(self.home().join("menu.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn known_dirs(&self) -> Vec<PathBuf> {
        if self.is_program() {
            let kept = pairs(&self.home().join(if self.by_name() { "reglages.txt" } else { "menu.txt" })).remove(self.dirs_key).unwrap_or_default();
            return kept.split(';').map(str::trim).filter(|d| !d.is_empty()).map(PathBuf::from).collect();
        }
        let listed = self.settings().get(self.dirs_key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        listed.split(';').filter(|d| !d.is_empty()).map(PathBuf::from).collect()
    }

    /// Lent (il lance Python) : à appeler en arrière-plan.
    pub fn missing_tools(&self) -> Vec<&'static str> {
        let found = |tool: &str| {
            // Windows fournit un faux python.exe, qui ne fait qu'ouvrir sa boutique : seul un vrai sait dire sa version.
            if tool == "python" {
                return quiet(PYTHON).arg("--version").output().is_ok_and(|out| out.status.success());
            }
            on_path(tool) || tool == "clang" && Path::new(LLVM).join(format!("clang{}", std::env::consts::EXE_SUFFIX)).is_file()
        };
        self.tools.iter().copied().filter(|t| !found(t)).collect()
    }

    /// Ce qui se lance dans son dossier. Les programmes n'ont pas d'extension sous Linux.
    fn script(&self) -> &'static str {
        bare(self.script)
    }

    fn is_root(&self, dir: &Path) -> bool {
        dir.join(self.script()).is_file()
    }

    /// Une commande python d'un outil du moteur, avec les réglages du joueur dans l'environnement.
    fn python(&self, root: &Path, script: &str) -> Command {
        // dolnative apporte le sien.
        let own = root.join("python/python.exe");
        let mut cmd = quiet(if own.is_file() { own } else { PYTHON.into() });
        cmd.arg("-u").arg(root.join(script)).current_dir(root).env("PYTHONIOENCODING", "utf-8");
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths([LLVM.into()].into_iter().chain(std::env::split_paths(&path))) {
            cmd.env("PATH", path);
        }
        cmd.envs(self.variables());
        cmd
    }

    /// Les réglages du joueur qui changent quelque chose, en variables lues par le jeu.
    fn variables(&self) -> Vec<(String, String)> {
        let settings = self.settings();
        let value = |key: &str| settings.get(key).and_then(|v| v.as_str()).unwrap_or_default();
        let chosen = self.vars.iter().filter(|(key, _, default)| !value(key).is_empty() && value(key) != *default);
        let mut vars: Vec<(String, String)> = chosen.map(|(key, var, _)| (var.to_string(), value(key).into())).collect();
        if self.id == "ctrnative" {
            let on: Vec<_> = ["sharpen", "lcd", "scanlines"].into_iter().filter(|k| value(k) == "on").collect();
            if !on.is_empty() {
                vars.push(("CTRN_EFFECTS".into(), on.join(",")));
            }
            // shortcut: une disposition « personnalisée » jamais placée à la souris garde celle du moteur ;
            // la calculer comme le fait son menu si quelqu'un l'utilise.
            match (value("layout"), value("layout_top"), value("layout_bottom")) {
                ("custom", "", _) | ("custom", _, "") => vars.retain(|(var, _)| var != "CTRN_LAYOUT"),
                ("custom", top, bottom) => vars.extend([("CTRN_LAYOUT_TOP".into(), top.into()), ("CTRN_LAYOUT_BOTTOM".into(), bottom.into())]),
                _ => {}
            }
            vars.push(("CTRN_LAYOUT_SAVE".into(), self.home().join("disposition.txt").to_string_lossy().into()));
        }
        vars
    }

    /// Les mêmes pour le moteur d'Android, qui a ses propres fichiers de réglages : une valeur vide y éteint ce que le joueur
    /// a éteint. S'il n'a jamais rien réglé, ces fichiers, accordés à la console, décident seuls.
    #[cfg(target_os = "android")]
    pub fn passed(&self) -> Vec<(String, String)> {
        if self.settings().is_empty() {
            return vec![];
        }
        let mut vars = self.variables();
        for var in self.vars.iter().map(|v| v.1).chain(["CTRN_EFFECTS"]).filter(|v| *v != "CTRN_LANG") {
            if vars.iter().all(|(known, _)| known != var) {
                vars.push((var.into(), String::new()));
            }
        }
        vars
    }

    pub fn handles_mods(&self, root: &Path) -> bool {
        root.join("tools/mods.py").is_file()
    }

    pub fn mods_script(&self, root: &Path) -> Option<Command> {
        self.handles_mods(root).then(|| {
            let mut cmd = self.python(root, "tools/mods.py");
            cmd.env("CTRN_LANG", "fr");
            cmd
        })
    }

    /// Déjà traduit et compilé ? Pour cet identifiant, quelle que soit la révision du jeu.
    #[cfg(target_os = "android")]
    pub fn is_built(&self, game: &Game) -> bool {
        crate::android::is_built(game)
    }

    #[cfg(not(target_os = "android"))]
    pub fn is_built(&self, game: &Game) -> bool {
        if self.is_program() {
            return true; // compilé pendant qu'il démarre
        }
        let code = &game.code;
        let of_game = |e: &fs::DirEntry| e.file_name().to_str().is_some_and(|n| n.starts_with(&format!("{code}-")) && !n.ends_with(".supprime"));
        let dirs = fs::read_dir(self.home().join("games"));
        !code.is_empty() && dirs.into_iter().flatten().flatten().any(|e| of_game(&e) && e.path().join(bare(self.product)).is_file())
    }
}

/// Lit d'avance, sans rien garder, ce que le lancement d'un jeu ouvrira : le jeu compilé et la copie du joueur.
/// Windows les garde alors en mémoire ; sur un disque dur ou une carte SD, le jeu s'ouvre bien plus vite.
pub fn warm(game: &Game) {
    // Au-delà, la lecture prendrait plus de place en mémoire qu'elle ne ferait gagner de temps.
    const MOST: u64 = 768 << 20;
    let mut files = vec![];
    #[cfg(not(target_os = "android"))]
    if !game.code.is_empty() {
        let prefix = format!("{}-", game.code);
        for dir in fs::read_dir(game.engine.home().join("games")).into_iter().flatten().flatten() {
            if dir.file_name().to_string_lossy().starts_with(&prefix) {
                files.extend(fs::read_dir(dir.path()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()));
            }
        }
    }
    files.push(game.rom.clone());
    let mut left = MOST;
    let mut chunk = vec![0u8; 1 << 20];
    for path in files {
        let Ok(mut file) = fs::File::open(&path) else { continue };
        if file.metadata().map_or(u64::MAX, |m| m.len()) > left {
            continue;
        }
        while let Ok(n @ 1..) = std::io::Read::read(&mut file, &mut chunk) {
            left = left.saturating_sub(n as u64);
        }
    }
}

/// dolnative reconnaît les fonctions d'un jeu grâce à sa décompilation ; sans elle, le jeu compile mais s'arrête au démarrage.
const DECOMPS: [(&str, &str); 10] = [
    ("GAL", "doldecomp/melee"),
    ("GM4", "doldecomp/mkdd"),
    ("GMS", "doldecomp/sms"),
    ("G8M", "doldecomp/ttyd"),
    ("GZ2", "zeldaret/tp"),
    ("GZL", "zeldaret/tww"),
    ("GMP", "mariopartyrd/marioparty4"),
    ("GP5", "mariopartyrd/marioparty5"),
    ("GP6", "mariopartyrd/marioparty6"),
    ("GP7", "mariopartyrd/marioparty7"),
];

/// Le dépôt des noms de ce jeu et sa place ici. Rien quand dolnative les a déjà pour cette édition, ni sans git pour les prendre.
pub fn names_of(cfg: &Config, game: &Game, data: &Path) -> Option<(&'static str, PathBuf)> {
    let (_, repo) = DECOMPS.iter().find(|(code, _)| game.engine.id == "dolnative" && game.code.starts_with(code))?;
    let (dir, own) = (data.join("decomps").join(repo.rsplit('/').next()?), cfg.engines.get("dolnative")?.root.join("tools/names"));
    let mine = format!("{}-", game.code);
    let known = fs::read_dir(own).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().starts_with(&mine));
    (!known && (dir.is_dir() || on_path("git"))).then_some((*repo, dir))
}

/// Seulement `config/` : des listes de noms, et non le code du jeu.
pub fn fetch_names(repo: &str, dir: &Path) -> Result<(), String> {
    let part = dir.with_extension("part");
    let _ = fs::remove_dir_all(&part); // reste d'un téléchargement coupé
    fs::create_dir_all(dir.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
    let run = |cmd: &mut Command| {
        let out = cmd.output().map_err(|_| tr!("git est introuvable"))?;
        let why = String::from_utf8_lossy(&out.stderr);
        out.status.success().then_some(()).ok_or_else(|| why.lines().last().unwrap_or(tr!("échec de git")).to_string())
    };
    let url = format!("https://github.com/{repo}.git");
    run(git().args(["clone", "--quiet", "--depth", "1", "--filter=blob:none", "--sparse", &url]).arg(&part))?;
    run(git().arg("-C").arg(&part).args(["sparse-checkout", "set", "config"]))?;
    fs::rename(&part, dir).map_err(|e| e.to_string())
}

/// Les réglages d'ultranative, de segamark3native, de mk-1601native, de gb-recomp, de nes-recomp et de snes-recomp : « clé=valeur », une par ligne.
pub fn pairs(path: &Path) -> std::collections::HashMap<String, String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().into(), v.trim().into())).collect()
}

/// Le jeu tel que le menu d'ultranative le lance : même dossier (sauvegardes, code déjà vu) et mêmes réglages, en plein écran.
fn ultranative(engine: &Engine, root: &Path, game: &Game) -> Command {
    let jobs = engine.home().join("jeux");
    let (place, patches) = crate::cartridge::n64_place(game, &jobs);
    let dir = jobs.join(&place);
    if place != game.code && !dir.exists() {
        // Un jeu modifié part des réglages de l'original, comme dans son menu ; ses sauvegardes sont à lui.
        let _ = fs::create_dir_all(&dir).and_then(|()| fs::copy(jobs.join(&game.code).join("reglages.txt"), dir.join("reglages.txt")));
    }
    let chosen = pairs(&dir.join("reglages.txt"));
    let mut cmd = quiet(root.join(engine.script()));
    cmd.current_dir(root).arg("--moteur").arg(&game.rom).arg("--dir").arg(dir).env("N64_PLEIN", "1");
    cmd.arg("--mods").arg(crate::cartridge::dir(game)).args(["--correctifs", &patches]);
    cmd.envs(engine.vars.iter().map(|(key, var, default)| (*var, chosen.get(*key).map_or(*default, String::as_str).to_string())));
    cmd
}

pub fn launch_command(cfg: &Config, game: &Game, data: &Path) -> Result<Command, String> {
    let engine = game.engine;
    let installed = cfg.engines.get(engine.id).ok_or_else(|| tr!("{0} n'est pas installé", engine.id))?;
    if !engine.is_root(&installed.root) {
        return Err(tr!("{0} introuvable dans {1}", engine.script(), installed.root.display()));
    }
    if game.encrypted {
        return Err(tr!("Cette ROM est chiffrée : il faut ta copie déchiffrée").into());
    }
    if !game.rom.is_file() {
        return Err(tr!("Fichier introuvable : {0}", game.rom.display()));
    }
    if engine.is_n64() {
        fs::create_dir_all(engine.home().join("jeux").join(&game.code)).map_err(|e| e.to_string())?; // ses sauvegardes y vont
        return Ok(ultranative(engine, &installed.root, game));
    }
    if engine.by_name() {
        // Il lit lui-même ses réglages, plein écran compris ; celui-ci part d'une fenêtre tant que le joueur n'a rien choisi.
        let settings = engine.home().join("reglages.txt");
        if engine.is_mega_drive() && !settings.exists() {
            let _ = fs::create_dir_all(engine.home()).and_then(|()| fs::write(settings, "plein_ecran=1\n"));
        }
        let mut cmd = quiet(installed.root.join(engine.script()));
        cmd.current_dir(&installed.root).arg(crate::cartridge::to_play(game, data)?);
        return Ok(cmd);
    }
    let mut cmd = engine.python(&installed.root, engine.script());
    cmd.arg(&game.rom);
    if let Some((_, names)) = names_of(cfg, game, data).filter(|(_, dir)| dir.is_dir()) {
        cmd.arg("--decomp").arg(names);
    }
    let host = installed.root.join("ctrnative.exe");
    if engine.id == "ctrnative" && host.is_file() {
        cmd.arg("--host").arg(host);
    }
    // ctrn.py et le paquet de dolnative savent seuls ce qu'une nouvelle version change ; ses sources, il faut le leur dire.
    if engine.id == "dolnative" && !installed.root.join("engine").is_dir() && cfg.built.get(&game.key).is_some_and(|v| *v != installed.version) {
        cmd.arg("--rebuild");
    }
    // ctrnative n'a pas ce réglage : voir `window.rs`.
    if engine.id == "dolnative" {
        cmd.env("DOLN_FULLSCREEN", "1");
    }
    Ok(cmd)
}

/// La même commande, qui s'arrête une fois le jeu prêt ; en basse priorité, comme les compilateurs qu'elle lance.
#[cfg(not(target_os = "android"))]
pub fn prepare_command(cfg: &Config, game: &Game, data: &Path) -> Result<Command, String> {
    let mut cmd = launch_command(cfg, game, data)?;
    if game.engine.is_n64() {
        // Une partie sans fenêtre, qui récolte le code du jeu et n'écrit aucune sauvegarde.
        cmd = quiet(cmd.get_program());
        cmd.arg("--preparer").arg(&game.rom);
    } else {
        cmd.arg(if game.engine.id == "dolnative" { "--no-run" } else { "--build-only" });
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000 | 0x4000);
    Ok(cmd)
}

/// Où en est un lancement, d'après ce qu'écrit le moteur.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Progress {
    pub label: String,
    pub share: Option<f32>,
    pub playing: bool,
    /// Succès débloqués, sur combien : le moteur les annonce quand RetroAchievements reconnaît le jeu.
    pub achievements: Option<(u32, u32)>,
    /// Dernière ligne utile, montrée si le lancement échoue.
    pub last: String,
    pub todo: u32,
    pub done: u32,
}

const UNSUPPORTED: &str = later!("cette version de dolnative ne sait pas encore faire tourner ce jeu");

impl Progress {
    pub fn line(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        // Après un arrêt brutal viennent la pile d'appels et ses adresses : elles cacheraient la vraie cause.
        if self.last == crate::langue::t(UNSUPPORTED) {
            return;
        }
        self.last = line.into();
        if line.starts_with("dolnative: ") && (line.contains("needs a native replacement") || line.starts_with("dolnative: abort")) {
            self.last = crate::langue::t(UNSUPPORTED).into();
        }
        if line.starts_with("Python was not found") {
            self.last = tr!("Python 3 est introuvable : il fait tourner les outils du moteur").into();
        }
        if line.contains("DolphinTool") {
            self.last = tr!("ce disque est compressé, installe Dolphin pour que dolnative puisse le convertir").into();
        }
        if line.contains("RetroAchievements: ")
            && let Some((done, total)) = line.strip_suffix(" achievements").and_then(|l| l.rsplit(' ').next()?.split_once('/'))
            && let (Ok(done), Ok(total)) = (done.parse(), total.parse())
        {
            self.achievements = Some((done, total));
        }
        let mut step = |label: &str, share| (self.label, self.share, self.playing) = (label.into(), share, false);
        if line.contains("translating the code") {
            step(tr!("Traduction du code"), None);
        } else if let Some((_, rest)) = line.split_once(" objects kept, ") {
            self.todo = rest.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            self.done = 0;
            step(tr!("Compilation"), Some(0.0));
        } else if line.starts_with("compiled ") {
            self.done += 1;
            step(tr!("Compilation"), (self.todo > 0).then(|| (self.done as f32 / self.todo as f32).min(1.0)));
        } else if let Some((Ok(done), Ok(todo))) = line.split_once('/').map(|(a, b)| (a.parse::<f32>(), b.parse::<f32>())) {
            step(tr!("Compilation"), Some((done / todo.max(1.0)).min(1.0)));
        } else if let Some(rest) = line.strip_prefix("[ctrn] GPU pipelines ") {
            step(tr!("Préparation des shaders"), rest.split('%').next().and_then(|n| n.parse::<f32>().ok()).map(|p| p / 100.0));
        } else if line.starts_with("[host]") || line.starts_with("[code] ") && line.contains(", compilé en ") {
            (self.label, self.share, self.playing) = (String::new(), None, true);
        } else if let Some(name) = line.strip_suffix("...").filter(|_| !line.starts_with('[')) {
            let label = match name {
                "function discovery" => tr!("Recherche des fonctions"),
                "translation" => tr!("Traduction du code"),
                "configuration" => tr!("Configuration"),
                "compilation" => tr!("Compilation"),
                "disc conversion" => tr!("Conversion du disque"),
                n if n.starts_with("extracting ") => tr!("Extraction du disque"),
                "model meshes" | "game display lists" => tr!("Modèles du jeu"),
                "sound routines" => tr!("Sons"),
                n if n.starts_with("program ") => tr!("Traduction du code"),
                "mods" => tr!("Préparation des mods"),
                n if n.starts_with("names ") || n == "OS names" || n == "function list" => tr!("Noms des fonctions"),
                other => other,
            };
            step(label, None);
        } else if line.starts_with("disc: ") || line.ends_with(" s") && line.contains(": ") && !line.starts_with('[') {
            // dolnative n'annonce pas la partie : elle commence quand plus aucune étape ne court.
            (self.label, self.share, self.playing) = (String::new(), None, true);
        }
    }
}

#[derive(Deserialize, Clone)]
pub struct Asset {
    name: String,
    pub browser_download_url: String,
    pub size: u64,
    /// « sha256:… »
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Clone)]
pub struct Release {
    pub tag: String,
    /// Paquet et son SHA-256.
    pub package: (Asset, String),
    /// Sa signature, que seul Decompii publie (voir `updating`).
    pub seal: Option<Asset>,
}

impl Release {
    pub fn replaces(&self, installed: &Installed) -> bool {
        self.tag != installed.version || self.package.1 != installed.digest
    }
}

/// Le paquet de cette plateforme : le zip pour Windows, l'APK pour Android, le tar.gz ou le zip pour Linux.
const PACKAGE: (&str, &[&str]) = if cfg!(target_os = "android") { ("android", &[".apk"]) } else if cfg!(windows) { ("windows", &[".zip"]) } else { ("linux", &[".tar.gz", ".zip"]) };

fn choose(releases: Vec<GithubRelease>) -> Result<Release, String> {
    // mk-1601native ne nomme pas Windows, sa seule plateforme.
    let mine = |r: &GithubRelease| {
        let zips: Vec<_> = r.assets.iter().filter(|a| PACKAGE.1.iter().any(|end| a.name.ends_with(end))).collect();
        zips.iter().find(|a| a.name.contains(PACKAGE.0)).or(zips.first().filter(|_| cfg!(windows) && zips.len() == 1)).map(|a| (*a).clone())
    };
    let usable = |r: &&GithubRelease| mine(r).is_some();
    // Une version stable passe avant une préversion, même plus récente.
    let found = releases.iter().filter(|r| !r.prerelease).find(usable).or_else(|| releases.iter().find(usable));
    let (release, asset) = found.and_then(|r| Some((r, mine(r)?))).ok_or(if cfg!(target_os = "android") { tr!("Aucune version publiée pour Android") } else if cfg!(windows) { tr!("Aucune version publiée pour Windows") } else { tr!("Aucune version publiée pour Linux") })?;
    let sha = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or(tr!("Paquet sans empreinte, impossible à vérifier"))?.to_lowercase();
    let seal = release.assets.iter().find(|a| a.name.strip_suffix(".sig") == Some(&asset.name)).cloned();
    Ok(Release { tag: release.tag_name.clone(), package: (asset, sha), seal })
}

pub async fn latest(http: &reqwest::Client, repo: &str) -> Result<Release, String> {
    choose(releases(http, repo).await?)
}

/// Les paquets de moteurs approuvés par l'auteur, signés avec la même clé que Decompii (voir `updating::approved`).
const APPROVED: &str = "https://raw.githubusercontent.com/zeranemesis/Decompii/main/moteurs.txt";

/// La dernière version approuvée d'un moteur : une version publiée sans l'accord de l'auteur n'est pas proposée.
pub async fn latest_engine(http: &reqwest::Client, repo: &str) -> Result<Release, String> {
    let list = async {
        let resp = http.get(APPROVED).send().await.and_then(|r| r.error_for_status()).map_err(|_| tr!("GitHub est injoignable"))?;
        let list = body(resp, 1 << 20).await.ok_or(tr!("GitHub est injoignable"))?;
        String::from_utf8(list).map_err(|e| e.to_string())
    };
    let (list, mut found) = tokio::try_join!(list, releases(http, repo))?;
    keep_approved(&mut found, repo, crate::updating::approved(&list).ok_or(tr!("signature absente ou fausse, installation refusée"))?);
    choose(found)
}

/// Une ligne par paquet : « dépôt version empreinte ».
fn keep_approved(releases: &mut [GithubRelease], repo: &str, list: &str) {
    for r in releases {
        let tag = &r.tag_name;
        r.assets.retain(|a| a.digest.as_ref().is_some_and(|d| list.lines().any(|l| l.eq_ignore_ascii_case(&format!("{repo} {tag} {d}")))));
    }
}

/// Ce que peut peser la réponse d'un site, hors fichiers à télécharger.
pub const ANSWER: usize = 32 << 20;

/// Une réponse entière ; rien si elle est coupée, ou plus grosse que `max` : elle ne remplit pas la mémoire.
pub async fn body(mut resp: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![];
    while let Some(chunk) = resp.chunk().await.ok()? {
        if bytes.len() + chunk.len() > max {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

async fn releases(http: &reqwest::Client, repo: &str) -> Result<Vec<GithubRelease>, String> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=10", repo);
    let resp = http.get(url).send().await.map_err(|_| tr!("GitHub est injoignable"))?;
    if resp.status() == 403 || resp.status() == 429 {
        return Err(tr!("Limite de requêtes GitHub atteinte, réessaie dans une heure").into());
    }
    let body = body(resp.error_for_status().map_err(|e| e.to_string())?, ANSWER).await.ok_or(tr!("GitHub est injoignable"))?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

/// Prépare la nouvelle version à côté, puis l'échange d'un coup avec l'ancienne.
pub async fn install(http: &reqwest::Client, engine: &'static Engine, rel: &Release, base: &Path, progress: impl Fn(f32)) -> Result<Installed, String> {
    let (dir, fresh, part) = (base.join(engine.id), base.join(format!("{}.neuf", engine.id)), base.join(format!("{}.part", engine.id)));
    let _ = fs::remove_dir_all(&fresh); // d'une installation coupée
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let (asset, sha) = &rel.package;
    fetch(http, asset, sha, &part, progress).await?;
    let unpacked = fresh.clone();
    let result = tokio::task::spawn_blocking(move || {
        unzip(&part, &unpacked)?;
        swap(&find_root(engine, &unpacked).ok_or(tr!("Cette version n'a pas la forme attendue"))?, &dir)?;
        Ok::<_, String>(dir)
    });
    let result = result.await.map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&fresh);
    Ok(Installed { version: rel.tag.clone(), digest: sha.clone(), root: result? })
}

pub async fn fetch(http: &reqwest::Client, asset: &Asset, sha: &str, part: &Path, progress: impl Fn(f32)) -> Result<(), String> {
    let text = |e: reqwest::Error| tr!("Téléchargement interrompu : {0}", e.without_url());
    let mut resp = http.get(&asset.browser_download_url).send().await.and_then(|r| r.error_for_status()).map_err(text)?;
    let mut file = File::create(part).map_err(|e| e.to_string())?;
    let (mut hash, mut got) = (Sha256::new(), 0u64);
    while let Some(chunk) = resp.chunk().await.map_err(text)? {
        got += chunk.len() as u64;
        if got > asset.size {
            return Err(tr!("Paquet plus gros qu'annoncé, installation refusée").into());
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        progress(got as f32 / asset.size as f32);
    }
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != sha {
        return Err(tr!("Empreinte SHA-256 incorrecte, installation refusée").into());
    }
    Ok(())
}

fn unzip(part: &Path, dir: &Path) -> Result<(), String> {
    let mut magic = [0; 2];
    let gzip = File::open(part).and_then(|mut f| io::Read::read_exact(&mut f, &mut magic)).is_ok() && magic == [0x1f, 0x8b];
    // Un .tar.gz ne vient que sous Linux, où tar est toujours là et refuse de lui-même de sortir du dossier.
    let done = if gzip { untar(part, dir) } else { File::open(part).map_err(|e| e.to_string()).and_then(|file| {
        zip::ZipArchive::new(file).and_then(|mut z| z.extract(dir)).map_err(|e| tr!("Archive illisible : {0}", e))
    }) };
    let _ = fs::remove_file(part);
    done
}

fn untar(part: &Path, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let out = quiet("tar").arg("-xzf").arg(part).arg("-C").arg(dir).arg("--no-same-owner").output().map_err(|e| e.to_string())?;
    out.status.success().then_some(()).ok_or_else(|| tr!("Archive illisible : {0}", String::from_utf8_lossy(&out.stderr).trim()))
}

/// Le paquet a parfois un dossier de tête.
fn find_root(engine: &Engine, dir: &Path) -> Option<PathBuf> {
    let inside = fs::read_dir(dir).ok()?.flatten().map(|e| e.path());
    [dir.to_path_buf()].into_iter().chain(inside).find(|d| engine.is_root(d))
}

/// Ce que le joueur peut avoir posé dans le dossier d'un moteur, et qui doit survivre à une mise à jour.
pub const KEPT: [&str; 2] = ["jeux", "amiibo"];

/// Renommer un dossier échoue tant qu'un de ses fichiers sert : l'échange a lieu en entier, ou pas du tout.
fn swap(new: &Path, dir: &Path) -> Result<(), String> {
    let old = dir.with_extension("ancien");
    if !dir.exists() && old.exists() {
        fs::rename(&old, dir).map_err(|e| e.to_string())?; // coupé au milieu la fois d'avant
    }
    let keep = || KEPT.iter().try_for_each(|name| move_missing(&old.join(name), &dir.join(name))).map_err(|e| tr!("Tes fichiers restent dans {0} : {1}", old.display(), e));
    if dir.exists() {
        if old.exists() {
            keep()?; // ce que la mise à jour précédente n'a pas pu reprendre
            fs::remove_dir_all(&old).map_err(|e| e.to_string())?;
        }
        fs::rename(dir, &old).map_err(|_| tr!("Le moteur est en cours d'utilisation : ferme ses jeux et son menu, puis réessaie"))?;
    }
    if let Err(e) = fs::rename(new, dir) {
        let _ = fs::rename(&old, dir);
        return Err(e.to_string());
    }
    keep()?;
    let _ = fs::remove_dir_all(old);
    Ok(())
}

fn move_missing(from: &Path, to: &Path) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(from) else { return Ok(()) };
    fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if target.is_dir() && entry.path().is_dir() {
            move_missing(&entry.path(), &target)?;
        } else if !target.exists() {
            fs::rename(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool, names: &[&str]) -> GithubRelease {
        let asset = |n: &&str| Asset { name: n.to_string(), browser_download_url: String::new(), size: 1, digest: Some("sha256:AB".into()) };
        GithubRelease { tag_name: tag.into(), prerelease, assets: names.iter().map(asset).collect() }
    }

    /// Un vrai paquet de moteur sous Linux : un .tar.gz, un dossier de tête, un programme sans extension.
    #[cfg(target_os = "linux")]
    #[test]
    fn opens_a_linux_package() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("decompii-paquet-{}", std::process::id()));
        let inside = base.join("nes-recomp-linux-x64");
        fs::create_dir_all(&inside).unwrap();
        fs::write(inside.join("nes-recomp"), "x").unwrap();
        fs::set_permissions(inside.join("nes-recomp"), fs::Permissions::from_mode(0o755)).unwrap();
        let (part, to) = (base.join("p.part"), base.join("neuf"));
        assert!(quiet("tar").arg("-czf").arg(&part).arg("-C").arg(&base).arg("nes-recomp-linux-x64").status().unwrap().success());
        unzip(&part, &to).unwrap();
        let engine = ENGINES.iter().find(|e| e.is_nes()).unwrap();
        let root = find_root(engine, &to).unwrap();
        assert!(!part.exists() && fs::metadata(root.join("nes-recomp")).unwrap().permissions().mode() & 0o111 != 0);
        fs::write(&part, [0x1f, 0x8b, 0]).unwrap();
        assert!(unzip(&part, &to).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn picks_the_release() {
        let zip = ["x-android-arm64.apk", "x-windows-x64.zip", "x-linux-x64.zip", "x-linux-x64.zip.sig", "x-windows-x64.zip.sig"];
        let found = choose(vec![release("v2-beta", true, &zip), release("v1", false, &zip)]).unwrap();
        assert_eq!(found.seal.unwrap().name, format!("{}.sig", found.package.0.name));
        let found = choose(vec![release("v1", false, &zip[..3])]).unwrap();
        assert!(found.seal.is_none());
        assert_eq!((found.tag.as_str(), found.package.1.as_str()), ("v1", "ab"));
        assert!(choose(vec![release("v1", false, &zip[..1])]).is_err());
        // Un seul zip : c'est lui, même sans le nom de Windows ; entre deux, on ne devine pas.
        #[cfg(windows)]
        assert_eq!(choose(vec![release("v3", false, &[]), release("v1", true, &["mk.zip", "mk.zip.sha256"])]).unwrap().package.0.name, "mk.zip");
        assert!(choose(vec![release("v1", false, &["a.zip", "b.zip"])]).is_err());
        #[cfg(target_os = "linux")]
        assert_eq!(choose(vec![release("v4", false, &["mk.zip", "mk-linux-x64.tar.gz"])]).unwrap().package.0.name, "mk-linux-x64.tar.gz");

        let have = |version: &str, digest: &str| Installed { version: version.into(), digest: digest.into(), root: PathBuf::new() };
        assert!(!found.replaces(&have("v1", "ab")));
        assert!(found.replaces(&have("v0", "ab")) && found.replaces(&have("v1", "cd")));
    }

    #[test]
    fn only_approved_engines_are_offered() {
        let zip = ["x-android-arm64.apk", "x-windows-x64.zip", "x-linux-x64.zip"];
        let mut found = vec![release("v2", false, &zip), release("v1", false, &zip)];
        keep_approved(&mut found, "z/moteur", "z/moteur v1 sha256:ab\nz/autre v2 sha256:ab\nz/moteur v2 sha256:cd\n");
        assert_eq!(choose(found).unwrap().tag, "v1", "v2 n'a ni ce dépôt, ni cette empreinte");
    }

    #[cfg(windows)]
    #[test]
    fn windows_tools_are_the_real_ones() {
        for tool in ["powershell", "cmd", "shutdown", "taskkill", "explorer", "compact"] {
            let path = genuine(tool.as_ref());
            assert!(path.starts_with(std::env::var_os("SystemRoot").unwrap()) && path.is_file(), "{}", path.display());
        }
        assert!(!genuine("faux-outil".as_ref()).exists());
        assert_eq!(genuine(r"D:\jeux\moteur.exe".as_ref()), Path::new(r"D:\jeux\moteur.exe"));
    }

    #[test]
    fn update_keeps_the_players_files() {
        let base = std::env::temp_dir().join(format!("decompii-moteur-{}", std::process::id()));
        let (dir, new) = (base.join("m"), base.join("neuf"));
        let put = |path: &Path, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put(&dir.join("jeux/a.3ds"), "ma rom");
        put(&dir.join("jeux/RPG/b.3ds"), "mon rpg");
        put(&new.join("jeux/RPG/lisez.txt"), "");
        // Restée là après une mise à jour coupée.
        put(&base.join("m.ancien/jeux/RPG/c.3ds"), "oubliée");
        put(&dir.join("vieux.py"), "");
        put(&new.join("jeux/lisez.txt"), "");
        put(&new.join("neuf.py"), "");
        swap(&new, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("jeux/a.3ds")).unwrap(), "ma rom");
        assert_eq!(fs::read_to_string(dir.join("jeux/RPG/b.3ds")).unwrap(), "mon rpg");
        assert_eq!(fs::read_to_string(dir.join("jeux/RPG/c.3ds")).unwrap(), "oubliée");
        assert!(dir.join("neuf.py").is_file() && dir.join("jeux/lisez.txt").is_file() && !dir.join("vieux.py").exists());
        assert!(!base.join("m.ancien").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn n64_game_starts_like_from_its_own_menu() {
        let engine = ENGINES.iter().find(|e| e.is_n64()).unwrap();
        let game = Game { engine, key: String::new(), title: String::new(), english: String::new(), rom: "D:/a b.z64".into(), inner: String::new(), code: "nsme00".into(), cover: String::new(), encrypted: false, packed: false };
        let cmd = ultranative(engine, Path::new("D:/moteur"), &game);
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!((args[0].as_str(), args[1].as_str(), args[2].as_str()), ("--moteur", "D:/a b.z64", "--dir"));
        assert!(Path::new(&args[3]).ends_with("n64native/jeux/nsme00"));
        let var = |name: &str| cmd.get_envs().find(|(k, _)| *k == name).and_then(|(_, v)| v).map(|v| v.to_string_lossy().into_owned());
        assert_eq!((var("N64_PLEIN").as_deref(), var("N64_SCALE").as_deref()), (Some("1"), Some("2")));
    }

    #[test]
    fn follows_every_engine() {
        let mut p = Progress::default();
        p.line("[ctrn] 0004000000053F00: translating the code");
        assert_eq!(p.label, "Traduction du code");
        p.line("3 objects kept, 4 to compile");
        p.line("compiled a.c");
        assert_eq!(p.share, Some(0.25));
        p.line("[ctrn] GPU pipelines 50% (5/10)");
        assert_eq!(p.share, Some(0.5));
        p.line("[host] prêt");
        assert!(p.playing);

        let mut p = Progress::default();
        p.line("[code] 812 régions, 90114 instructions, 3.1 Mo, compilé en 0.84 s (analyse 0.21 s, 40 régions ensuite)");
        assert!(p.playing);

        let mut p = Progress::default();
        p.line("compilation...");
        assert!(!p.playing && p.label == "Compilation");
        p.line("compilation: 212 s");
        assert!(p.playing);
        p.line("  3/12");
        assert!(!p.playing && p.share == Some(0.25));
        p.line("compilation: 12 s");
        p.line("dolnative: RetroAchievements: Luigi's Mansion, 12/52 achievements");
        assert!(p.playing && p.achievements == Some((12, 52)));
        p.line("translation failed (exit 1): see build.log");
        assert_eq!(p.last, "translation failed (exit 1): see build.log");
        for line in ["dolnative: hardware register 0xCC006000 touched: that SDK function needs a native replacement", "  ntdll.dll 0xc9c6c"] {
            p.line(line);
        }
        assert_eq!(p.last, UNSUPPORTED);
    }
}
