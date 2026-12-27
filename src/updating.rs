//! Decompii se met à jour depuis ses versions GitHub : la nouvelle prend la place de l'ancienne, et s'ouvre au démarrage suivant.
use crate::engines::{Release, fetch, latest};
use std::fs;
use std::path::{Path, PathBuf};

pub const REPO: &str = "zeranemesis/Decompii";
/// La page de dons de son auteur. Elle s'ouvre dans le navigateur : aucun paiement ne passe par Decompii.
pub const TIP: &str = "https://buymeacoffee.com/zeranemesir";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Suivi du numéro du programme à laisser finir avant de s'ouvrir.
pub const AFTER: &str = "--apres";
/// Suivi de la version qui a planté : l'ancienne, revenue, le dit.
pub const BACK: &str = "--revenu";

/// Le nom du programme dans son paquet.
const PROGRAM: &str = if cfg!(windows) { "decompii.exe" } else { "decompii" };

/// Ce programme, là où il a démarré : renommé par une mise à jour, il se croirait sous Linux à la place de l'ancien.
/// `main` le demande avant tout échange.
pub fn me() -> std::io::Result<PathBuf> {
    static ME: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| std::env::current_exe().ok());
    ME.clone().ok_or(std::io::ErrorKind::NotFound.into())
}

#[derive(Clone)]
pub enum State {
    Looking,
    Current,
    /// Publiée, et le joueur a coupé les mises à jour automatiques : il la demande lui-même.
    Available(String),
    /// Installée : il ne manque qu'un redémarrage.
    Ready(String),
    Failed(String),
}

/// Jamais en arrière : une version retirée de GitHub ne fait pas revenir à la précédente.
fn newer(tag: &str, than: &str) -> bool {
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>();
    parts(tag).zip(parts(than)).is_some_and(|(a, b)| a > b)
}

/// `install_it` : faux, elle est seulement annoncée.
pub async fn update(http: &reqwest::Client, dir: &Path, install_it: bool) -> State {
    match latest(http, REPO).await {
        Ok(rel) if newer(&rel.tag, VERSION) && !refused(&rel.tag) && !install_it => State::Available(rel.tag.trim_start_matches('v').into()),
        Ok(rel) if newer(&rel.tag, VERSION) && !refused(&rel.tag) => match install(http, &rel, dir).await {
            Ok(()) => State::Ready(rel.tag.trim_start_matches('v').into()),
            Err(e) => State::Failed(tr!("{0} n'a pas pu s'installer : {1}", rel.tag, e)),
        },
        Ok(_) => State::Current,
        Err(e) => State::Failed(e),
    }
}

/// Android : l'APK vérifié attend que l'utilisateur confirme son installation (voir `install_apk`).
#[cfg(target_os = "android")]
async fn install(http: &reqwest::Client, rel: &Release, dir: &Path) -> Result<(), String> {
    let (asset, sha) = &rel.package;
    let part = dir.join("decompii.part");
    fetch(http, asset, sha, &part, |_| ()).await?;
    fs::rename(&part, apk(dir)).map_err(|e| e.to_string())
}

/// Où attend l'APK téléchargé.
#[cfg(target_os = "android")]
pub fn apk(dir: &Path) -> PathBuf {
    dir.join("decompii-maj.apk")
}

/// Montre la fenêtre d'installation d'Android ; `Err` dit pourquoi elle ne s'ouvre pas.
#[cfg(target_os = "android")]
pub fn install_apk(dir: &Path) -> Result<(), String> {
    match crate::android::call("installer", &[&apk(dir).to_string_lossy()]).as_deref() {
        Some("") => Ok(()),
        Some("autoriser") => Err(tr!("Autorise Decompii à installer des applications, puis touche à nouveau Installer").into()),
        Some(e) => Err(e.into()),
        None => Err(tr!("Installation impossible : {0}", "Java")),
    }
}

/// L'APK d'une version déjà installée n'a plus rien à faire là.
#[cfg(target_os = "android")]
pub fn clean_apk(dir: &Path) {
    let _ = fs::remove_file(apk(dir));
}

#[cfg(not(target_os = "android"))]
async fn install(http: &reqwest::Client, rel: &Release, dir: &Path) -> Result<(), String> {
    let (asset, sha) = &rel.package;
    let part = dir.join("decompii.part");
    fetch(http, asset, sha, &part, |_| ()).await?;
    let exe = me().map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        let done = replace(&part, &exe);
        let _ = fs::remove_file(part);
        done
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Windows interdit d'écrire sur un programme ouvert, mais laisse le renommer.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn replace(package: &Path, exe: &Path) -> Result<(), String> {
    let (fresh, old) = (exe.with_extension("neuf"), exe.with_extension("ancien"));
    let text = |e: std::io::Error| format!("{e} ({})", exe.display());
    let mut zip = zip::ZipArchive::new(fs::File::open(package).map_err(text)?).map_err(|e| e.to_string())?;
    let mut inside = zip.by_name(PROGRAM).map_err(|e| e.to_string())?;
    let written = fs::File::create(&fresh).and_then(|mut f| std::io::copy(&mut inside, &mut f).and_then(|_| f.sync_all()));
    // Un fichier sorti d'un zip n'a pas le droit de s'exécuter.
    #[cfg(unix)]
    let written = written.and_then(|()| fs::set_permissions(&fresh, std::os::unix::fs::PermissionsExt::from_mode(0o755)));
    let swapped = written.and_then(|()| fs::rename(exe, &old)).and_then(|()| fs::rename(&fresh, exe).inspect_err(|_| drop(fs::rename(&old, exe))));
    if swapped.is_err() {
        let _ = fs::remove_file(fresh);
    } else {
        let _ = fs::write(exe.with_extension("essai"), "");
    }
    swapped.map_err(text)
}

/// Une version qui a planté au démarrage n'est plus jamais réinstallée ; la suivante, si.
fn refused(tag: &str) -> bool {
    let file = me().map(|exe| exe.with_extension("refusee"));
    file.and_then(fs::read_to_string).is_ok_and(|v| v.trim() == tag.trim_start_matches('v'))
}

/// Au démarrage d'une nouvelle version, la marque d'essai est notée ; si elle l'est déjà, le lancement d'avant
/// a planté avant d'arriver à `clean` : l'ancien programme reprend sa place. Rend vrai s'il l'a reprise.
pub fn roll_back(exe: &Path, version: &str) -> bool {
    let (trial, old, broken) = (exe.with_extension("essai"), exe.with_extension("ancien"), exe.with_extension("casse"));
    match fs::read_to_string(&trial) {
        Err(_) => false,
        Ok(seen) if seen.is_empty() || !old.exists() => {
            let _ = if seen.is_empty() { fs::write(&trial, "lancée") } else { fs::remove_file(&trial) };
            false
        }
        Ok(_) => {
            let _ = fs::remove_file(&broken);
            // Windows laisse renommer un programme ouvert, pas l'effacer : `clean` le fera depuis l'ancien.
            let back = fs::rename(exe, &broken).and_then(|()| fs::rename(&old, exe).inspect_err(|_| drop(fs::rename(&broken, exe))));
            let _ = fs::remove_file(&trial);
            back.is_ok() && fs::write(exe.with_extension("refusee"), version).is_ok()
        }
    }
}

/// Fermée normalement pendant son essai : elle n'a pas planté. Une mise à jour juste téléchargée, elle, garde sa marque.
pub fn closed_cleanly() {
    let trial = me().map(|exe| exe.with_extension("essai"));
    if trial.and_then(fs::read_to_string).is_ok_and(|seen| !seen.is_empty()) {
        clean();
    }
}

/// Démarrée sans planter : la nouvelle version est gardée, et ce que la mise à jour a laissé s'efface.
pub fn clean() {
    if let Ok(exe) = me() {
        for end in ["ancien", "essai", "casse"] {
            let _ = fs::remove_file(exe.with_extension(end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_goes_forward() {
        assert!(newer("v0.1.1", "0.1.0") && newer("v0.10.0", "0.9.9") && newer("v1.0.0", "0.9.9"));
        assert!(!newer("v0.1.0", "0.1.0") && !newer("v0.0.9", "0.1.0") && !newer("essai", "0.1.0"));
    }

    #[test]
    fn replaces_the_program_or_leaves_it() {
        let dir = std::env::temp_dir().join(format!("decompii-maj-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (exe, package) = (dir.join("decompii.exe"), dir.join("p.zip"));
        let pack = |name: &str| {
            let mut z = zip::ZipWriter::new(fs::File::create(&package).unwrap());
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"neuf").unwrap();
            z.finish().unwrap();
        };
        fs::write(&exe, "vieux").unwrap();
        pack("autre.exe");
        assert!(replace(&package, &exe).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"vieux");
        pack(PROGRAM);
        replace(&package, &exe).unwrap();
        assert_eq!((fs::read(&exe).unwrap(), fs::read(dir.join("decompii.ancien")).unwrap()), (b"neuf".to_vec(), b"vieux".to_vec()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_version_that_crashes_gives_back_its_place() {
        let dir = std::env::temp_dir().join(format!("decompii-retour-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("decompii.exe");
        fs::write(&exe, "neuf").unwrap();
        fs::write(dir.join("decompii.ancien"), "vieux").unwrap();
        assert!(!roll_back(&exe, "9.9.9"), "sans essai, rien ne change");
        fs::write(dir.join("decompii.essai"), "").unwrap();
        assert!(!roll_back(&exe, "9.9.9"), "premier lancement : noté");
        assert!(roll_back(&exe, "9.9.9"), "deuxième sans `clean` : il a planté");
        assert_eq!(fs::read(&exe).unwrap(), b"vieux");
        assert_eq!(fs::read_to_string(dir.join("decompii.refusee")).unwrap(), "9.9.9");
        assert!(!dir.join("decompii.essai").exists() && !roll_back(&exe, "9.9.9"));
        fs::remove_dir_all(dir).unwrap();
    }
}
