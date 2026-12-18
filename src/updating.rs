//! Decompii se met à jour depuis ses versions GitHub : la nouvelle prend la place de l'ancienne, et s'ouvre au démarrage suivant.
use crate::engines::{Release, fetch, latest};
use std::fs;
use std::path::Path;

pub const REPO: &str = "zeranemesis/Decompii";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Suivi du numéro du programme à laisser finir avant de s'ouvrir.
pub const AFTER: &str = "--apres";

#[derive(Clone)]
pub enum State {
    Looking,
    Current,
    /// Installée : il ne manque qu'un redémarrage.
    Ready(String),
    Failed(String),
}

/// Jamais en arrière : une version retirée de GitHub ne fait pas revenir à la précédente.
fn newer(tag: &str, than: &str) -> bool {
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>();
    parts(tag).zip(parts(than)).is_some_and(|(a, b)| a > b)
}

pub async fn update(http: &reqwest::Client, dir: &Path) -> State {
    match latest(http, REPO, false).await {
        Ok(rel) if newer(&rel.tag, VERSION) => match install(http, &rel, dir).await {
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
    let (asset, sha) = rel.package.as_ref().ok_or(tr!("paquet absent"))?;
    let part = dir.join("decompii.part");
    fetch(http, asset, sha, &part, |_| ()).await?;
    fs::rename(&part, apk(dir)).map_err(|e| e.to_string())
}

/// Où attend l'APK téléchargé.
#[cfg(target_os = "android")]
pub fn apk(dir: &Path) -> std::path::PathBuf {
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
    let (asset, sha) = rel.package.as_ref().ok_or(tr!("paquet absent"))?;
    let part = dir.join("decompii.part");
    fetch(http, asset, sha, &part, |_| ()).await?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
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
    let mut inside = zip.by_name("decompii.exe").map_err(|e| e.to_string())?;
    let written = fs::File::create(&fresh).and_then(|mut f| std::io::copy(&mut inside, &mut f).and_then(|_| f.sync_all()));
    let swapped = written.and_then(|()| fs::rename(exe, &old)).and_then(|()| fs::rename(&fresh, exe).inspect_err(|_| drop(fs::rename(&old, exe))));
    if swapped.is_err() {
        let _ = fs::remove_file(fresh);
    }
    swapped.map_err(text)
}

/// Ce que la mise à jour précédente a laissé : l'ancien programme, qui tournait encore.
pub fn clean() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(exe.with_extension("ancien"));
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
        pack("decompii.exe");
        replace(&package, &exe).unwrap();
        assert_eq!((fs::read(&exe).unwrap(), fs::read(dir.join("decompii.ancien")).unwrap()), (b"neuf".to_vec(), b"vieux".to_vec()));
        fs::remove_dir_all(dir).unwrap();
    }
}
