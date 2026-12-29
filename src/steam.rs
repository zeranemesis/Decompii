//! Les jeux installés par Steam : lus dans ses fichiers, lancés par lui.
use crate::{Event, engines::{Progress, STEAM}, library::Game};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Weak,
    time::{Duration, Instant},
};

/// Steam peut demander une connexion, ou mettre le jeu à jour, avant de l'ouvrir.
const PATIENCE: Duration = Duration::from_secs(180);

#[cfg(not(windows))]
const FLATPAK: &str = ".var/app/com.valvesoftware.Steam/.local/share/Steam";

/// Ce que Steam range parmi les jeux sans en être.
fn tool(id: &str, name: &str) -> bool {
    id == "228980" || name.starts_with("Proton ") || name.starts_with("Steam Linux Runtime")
}

/// Les valeurs d'une clé, dans l'ordre : `"clé"  "valeur"`, une par ligne.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    let of_key = move |line: &str| {
        let (name, value) = line.trim().strip_prefix('"')?.split_once('"')?;
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        name.eq_ignore_ascii_case(key).then(|| value.replace("\\\\", "\\").replace("\\\"", "\""))
    };
    text.lines().filter_map(of_key)
}

pub fn games() -> Vec<Game> {
    root().map(|r| games_in(&r)).unwrap_or_default()
}

fn games_in(root: &Path) -> Vec<Game> {
    let listed = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut libraries: Vec<PathBuf> = values(&listed, "path").map(PathBuf::from).collect();
    if libraries.is_empty() {
        libraries.push(root.into());
    }
    let manifests = libraries.iter().flat_map(|l| fs::read_dir(l.join("steamapps")).into_iter().flatten().flatten());
    let named = manifests.filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf")));
    named.filter_map(|e| game(root, &e.path())).collect()
}

fn game(root: &Path, manifest: &Path) -> Option<Game> {
    let text = fs::read_to_string(manifest).ok()?;
    let value = |key| values(&text, key).next();
    let (id, title, dir) = (value("appid")?, value("name")?, value("installdir")?);
    // Le numéro part dans une commande et une adresse. 4 : installé en entier.
    let whole = value("StateFlags")?.parse::<u32>().ok()? & 4 != 0;
    if !whole || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || tool(&id, &title) {
        return None;
    }
    // Steam n'a pas toujours le nom : « appid_4000 ». Son dossier le dit mieux.
    let title = if title.starts_with("appid_") { dir.replace('_', " ") } else { title.replace(['™', '®'], "").split_whitespace().collect::<Vec<_>>().join(" ") };
    let cover = cover(&root.join("appcache/librarycache").join(&id));
    Some(Game {
        key: format!("steam:{id}"),
        english: title.clone(),
        title,
        engine: &STEAM,
        rom: manifest.with_file_name("common").join(dir),
        inner: String::new(),
        code: String::new(),
        cover: cover.map_or_else(|| format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg"), |p| p.to_string_lossy().into()),
        encrypted: false,
        packed: false,
    })
}

/// La jaquette que Steam a déjà téléchargée : droit dans le dossier du jeu, ou un dossier plus bas.
fn cover(dir: &Path) -> Option<PathBuf> {
    let inside = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let files: Vec<PathBuf> = inside(dir).into_iter().flat_map(|p| if p.is_dir() { inside(&p) } else { vec![p] }).collect();
    ["library_600x900", "library_capsule"].iter().find_map(|kind| files.iter().find(|f| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with(kind))).cloned())
}

/// Place prise, d'après Steam : parcourir des centaines de Go à chaque mesure serait trop long.
pub fn weight(game: &Game) -> u64 {
    let manifest = game.rom.ancestors().nth(2).map(|d| d.join(format!("appmanifest_{}.acf", id(game))));
    let text = manifest.and_then(|m| fs::read_to_string(m).ok()).unwrap_or_default();
    values(&text, "SizeOnDisk").next().and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn id(game: &Game) -> &str {
    game.key.trim_start_matches("steam:")
}

pub fn start(game: &Game) -> Result<(), String> {
    let root = root().ok_or(tr!("Steam est introuvable"))?;
    #[cfg(windows)]
    let mut cmd = crate::engines::quiet(root.join("steam.exe"));
    #[cfg(not(windows))]
    let mut cmd = if root.ends_with(FLATPAK) {
        let mut c = crate::engines::quiet("flatpak");
        c.args(["run", "com.valvesoftware.Steam"]);
        c
    } else {
        crate::engines::quiet("steam")
    };
    cmd.arg(format!("steam://rungameid/{}", id(game))).spawn().map(drop).map_err(|e| tr!("Steam ne s'ouvre pas : {0}", e))
}

/// Suit un jeu jusqu'à sa fin. `None` : le joueur n'attend plus, ou Decompii est passé à autre chose.
pub fn follow(game: &Game, wanted: &Weak<()>, tell: impl Fn(Progress)) -> Option<Event> {
    watch(|| running(id(game)), wanted, tell, Duration::from_secs(1), PATIENCE)
}

fn watch(running: impl Fn() -> bool, wanted: &Weak<()>, tell: impl Fn(Progress), tick: Duration, patience: Duration) -> Option<Event> {
    let asked = Instant::now();
    while !running() {
        if asked.elapsed() > patience {
            return Some(Event::Exited { played: Duration::ZERO, error: Some(tr!("Steam ne l'a pas ouvert").into()) });
        }
        std::thread::sleep(tick);
        wanted.upgrade()?;
    }
    let since = Instant::now();
    tell(Progress { playing: true, ..Progress::default() });
    while running() {
        std::thread::sleep(tick);
        wanted.upgrade()?;
    }
    Some(Event::Exited { played: since.elapsed(), error: None })
}

/// Steam note dans le registre où il est, et si chaque jeu tourne.
#[cfg(windows)]
fn registry(path: &str, name: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, name, mut out, mut len) = (wide(&format!("Software\\Valve\\Steam{path}")), wide(name), vec![0u8; 2048], 2048);
    // SAFETY: noms terminés par zéro, et `len` est la taille de `out` ; les deux vivent pendant l'appel.
    let code = unsafe { RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_DWORD, std::ptr::null_mut(), out.as_mut_ptr().cast(), &mut len) };
    out.truncate(len as usize);
    (code == 0).then_some(out)
}
/// Installé par la distribution, par Valve, ou en Flatpak.
#[cfg(not(windows))]
fn root() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [".steam/steam", ".local/share/Steam", FLATPAK].iter().map(|d| home.join(d)).find(|d| d.join("steamapps").is_dir())
}

#[cfg(windows)]
fn root() -> Option<PathBuf> {
    // `DECOMPII_STEAM` : un essai regarde ailleurs, et ne lance aucun vrai jeu.
    if let Some(other) = std::env::var_os("DECOMPII_STEAM") {
        return Some(other.into());
    }
    let text: Vec<u16> = registry("", "SteamPath")?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&text).into()).filter(|p: &PathBuf| p.is_dir())
}

/// Les captures faites avec la touche de Steam : le numéro du jeu, et son dossier.
#[cfg(not(target_os = "android"))]
pub fn shots() -> Vec<(String, PathBuf)> {
    let inside = |d: PathBuf| fs::read_dir(d).into_iter().flatten().flatten();
    let Some(root) = root() else { return vec![] };
    let apps = inside(root.join("userdata")).flat_map(|user| inside(user.path().join("760/remote")));
    apps.filter_map(|a| Some((a.file_name().into_string().ok()?, a.path().join("screenshots")))).collect()
}

/// La grande image large du jeu et son logo détouré, que Steam a déjà téléchargés : sa « bannière » dans le bandeau.
pub fn wide_art(id: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(dir) = root().map(|r| r.join("appcache/librarycache").join(id)) else { return (None, None) };
    let inside = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let files: Vec<PathBuf> = inside(&dir).into_iter().flat_map(|p| if p.is_dir() { inside(&p) } else { vec![p] }).collect();
    let find = |name: &str| files.iter().find(|f| f.file_name().is_some_and(|n| n == name)).cloned();
    (find("library_hero.jpg"), find("logo.png"))
}

/// Steam lance chaque jeu, Proton compris, sous un petit programme qui porte son numéro.
#[cfg(not(windows))]
fn running(id: &str) -> bool {
    let mark = format!("AppId={id}");
    let plays = |command: Vec<u8>| command.split(|&b| b == 0).any(|word| word == mark.as_bytes());
    fs::read_dir("/proc").into_iter().flatten().flatten().any(|p| fs::read(p.path().join("cmdline")).is_ok_and(plays))
}

#[cfg(windows)]
fn running(id: &str) -> bool {
    registry(&format!("\\Apps\\{id}"), "Running").is_some_and(|v| v.iter().any(|&b| b != 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, sync::Arc};

    #[test]
    fn reads_the_installed_games() {
        let dir = std::env::temp_dir().join(format!("decompii-steam-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let other = dir.join("autre");
        let app = |id: &str, name: &str, flags: u32| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"installdir\"\t\t\"Dossier\"\n\t\"SizeOnDisk\"\t\t\"42\"\n}}\n");
        put("steamapps/libraryfolders.vdf", &format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", dir.display().to_string().replace('\\', "\\\\"), other.display().to_string().replace('\\', "\\\\")));
        put("steamapps/appmanifest_10.acf", &app("10", "Un \\\"jeu\\\"", 4));
        put("steamapps/appmanifest_20.acf", &app("20", "En téléchargement", 1026));
        put("steamapps/appmanifest_228980.acf", &app("228980", "Steamworks Common Redistributables", 4));
        put("steamapps/appmanifest_40.acf", &app("40 & calc", "Piégé", 4));
        put("autre/steamapps/appmanifest_30.acf", &app("30", "Ailleurs", 6));
        put("appcache/librarycache/10/abc/library_600x900.jpg", "");

        let mut found = games_in(&dir);
        found.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(found.iter().map(|g| (g.key.as_str(), g.title.as_str())).collect::<Vec<_>>(), [("steam:10", "Un \"jeu\""), ("steam:30", "Ailleurs")]);
        assert!(found[0].cover.ends_with("library_600x900.jpg") && !found[0].cover.starts_with("http") && found[1].cover.starts_with("https://"));
        assert_eq!((found[1].rom.clone(), weight(&found[1])), (other.join("steamapps/common/Dossier"), 42));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn follows_a_game_until_it_closes() {
        let (tick, long) = (Duration::from_millis(1), Duration::from_secs(60));
        let (wanted, looks, told) = (Arc::new(()), Cell::new(0), Cell::new(false));
        // Fermé, fermé, ouvert trois fois, puis fermé.
        let running = || (3..6).contains(&looks.replace(looks.get() + 1));
        let end = watch(running, &Arc::downgrade(&wanted), |p| told.set(p.playing), tick, long);
        assert!(told.get() && matches!(end, Some(Event::Exited { error: None, .. })));
        assert!(matches!(watch(|| false, &Arc::downgrade(&wanted), |_| (), tick, Duration::ZERO), Some(Event::Exited { error: Some(_), .. })));
        let gone = Arc::downgrade(&wanted);
        drop(wanted);
        assert!(watch(|| false, &gone, |_| (), tick, long).is_none());
    }
}
