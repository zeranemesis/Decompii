//! L'installation sous Linux : Decompii se copie dans `~/.local/lib/decompii` et se range dans le menu des applications
//! (et, au choix, sur le bureau) ; un clic droit sur son icône le désinstalle.
use super::{STARTUP, UNINSTALL};
use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// Où va l'icône.
pub const ICON: &str = "decompii.png";
const ENTRY: &str = "decompii.desktop";

fn user() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| ".".into(), PathBuf::from)
}

/// Un dossier de l'utilisateur que son bureau peut avoir mis ailleurs.
fn place(name: &str, usual: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| user().join(usual))
}

/// Le dossier où Decompii s'installe.
pub fn home() -> PathBuf {
    user().join(".local/lib/decompii")
}

pub fn exe() -> PathBuf {
    home().join("decompii")
}

fn menu() -> PathBuf {
    place("XDG_DATA_HOME", ".local/share").join("applications").join(ENTRY)
}

fn autostart() -> PathBuf {
    place("XDG_CONFIG_HOME", ".config").join("autostart").join(ENTRY)
}

fn desktop() -> Option<PathBuf> {
    let told = crate::engines::quiet("xdg-user-dir").arg("DESKTOP").output().ok().filter(|o| o.status.success()).map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    // Sans bureau, xdg-user-dir répond le dossier personnel.
    told.filter(|d| *d != user()).or_else(|| Some(user().join("Desktop"))).filter(|d| d.is_dir()).map(|d| d.join(ENTRY))
}

/// Un chemin entre guillemets, comme le demande la clé Exec : « % » s'y double, et quatre signes prennent deux barres.
fn quoted(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out + "\""
}

fn entry(exe: &Path, more: &str) -> String {
    let run = quoted(exe);
    format!(
        "[Desktop Entry]\nType=Application\nName=Decompii\nExec={run}{more}\nIcon={}\nCategories=Game;\nStartupWMClass=decompii\nActions=desinstaller;\n\n[Desktop Action desinstaller]\nName={}\nExec={run} {UNINSTALL}\n",
        home().join(ICON).display(),
        tr!("Désinstaller")
    )
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(path, text)?;
    // Sur le bureau, un raccourci ne s'ouvre que s'il est exécutable.
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Decompii se lance-t-il avec la session ?
pub fn starts_with_session() -> bool {
    autostart().is_file()
}

/// Inscrit ou retire le lancement à l'ouverture de session, sur ce programme-ci.
pub fn start_with_session(on: bool) -> Result<(), String> {
    if !on {
        let _ = fs::remove_file(autostart());
        return Ok(());
    }
    let me = if exe().exists() { exe() } else { crate::updating::me().map_err(|e| e.to_string())? };
    write(&autostart(), &entry(&me, &format!(" {STARTUP}"))).map_err(|e| e.to_string())
}

pub fn icon(path: &Path) -> io::Result<()> {
    let image = image::RgbaImage::from_raw(256, 256, crate::tray::logo(256)).ok_or(io::ErrorKind::InvalidData)?;
    image.save(path).map_err(io::Error::other)
}

pub fn shortcuts(make: bool, on_desktop: bool) -> Result<(), String> {
    if !make {
        [Some(menu()), desktop()].into_iter().flatten().for_each(|p| drop(fs::remove_file(p)));
        return Ok(());
    }
    [Some(menu()), desktop().filter(|_| on_desktop)].into_iter().flatten().try_for_each(|p| write(&p, &entry(&exe(), ""))).map_err(|e| e.to_string())
}

/// Le raccourci du menu ; refait à chaque démarrage, pour suivre les mises à jour et la langue.
pub fn register() -> io::Result<()> {
    write(&menu(), &entry(&exe(), ""))
}

/// GNOME et les siens ont zenity, KDE a kdialog. `None` : ni l'un ni l'autre.
fn dialog(zenity: &str, kdialog: &str, text: &str) -> Option<bool> {
    let run = |program: &str, args: &[&str]| crate::engines::quiet(program).args(args).status().ok().map(|s| s.success());
    run("zenity", &[zenity, "--title=Decompii", "--no-markup", &format!("--text={text}")]).or_else(|| run("kdialog", &["--title", "Decompii", kdialog, text]))
}

/// Oui ou non. `silent` : la réponse quand ce bureau ne sait pas poser de question.
pub fn ask(text: &str, silent: bool) -> bool {
    dialog("--question", "--yesno", text).unwrap_or(silent)
}

pub fn say(text: &str) {
    let _ = dialog("--info", "--msgbox", text);
}

/// Ferme les autres copies installées encore ouvertes, puis efface : Linux laisse effacer un programme qui tourne.
pub fn remove(wipe: &[PathBuf]) {
    let me = std::process::id();
    let ours = |id: &u32| *id != me && fs::read_link(format!("/proc/{id}/exe")).is_ok_and(|p| p.starts_with(home()));
    for (id, _) in crate::window::processes().into_iter().filter(|(id, _)| ours(id)) {
        // SAFETY: un numéro déjà libéré fait seulement échouer l'envoi. Un jeu qu'elle a lancé, lui, continue.
        unsafe { libc::kill(id as i32, libc::SIGTERM) };
    }
    let _ = fs::remove_dir_all(home());
    erase(wipe);
}

/// Les deux derniers dossiers ne partent que vides.
pub fn erase(wipe: &[PathBuf]) {
    let (all, last) = wipe.split_at(wipe.len().saturating_sub(2));
    for path in all {
        let _ = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    }
    last.iter().for_each(|dir| drop(fs::remove_dir(dir)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_keeps_odd_paths_whole() {
        assert_eq!(quoted(Path::new("/home/a b/100%/decompii")), "\"/home/a b/100%%/decompii\"");
        assert_eq!(quoted(Path::new("/a$b")), "\"/a\\\\$b\"");
        let text = entry(Path::new("/x/decompii"), " --demarrage");
        assert!(text.starts_with("[Desktop Entry]\n") && text.contains("\nExec=\"/x/decompii\" --demarrage\n") && text.contains("\nExec=\"/x/decompii\" --desinstaller\n"));
    }
}
