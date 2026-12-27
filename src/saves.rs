//! Les sauvegardes des jeux : copiées avant chaque mise à jour d'un moteur, et emportées d'une machine à l'autre.
//! Une archive range chaque fichier sous le nom de son moteur : « ctrnative/savedata/… ».
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Copies gardées : les plus anciennes s'effacent.
const KEEP: usize = 20;

/// Où chaque moteur range ses sauvegardes, et ce qui en fait partie.
fn roots() -> Vec<(&'static str, PathBuf, fn(&Path) -> bool)> {
    let ctr = crate::engines::ENGINES.iter().find(|e| e.id == "ctrnative").map(|e| e.home().join("user"));
    let mut found: Vec<(&'static str, PathBuf, fn(&Path) -> bool)> = vec![];
    if let Some(user) = ctr {
        // Ni la carte SD, qui peut porter des gigaoctets de mods, ni les fichiers du système.
        found.push(("ctrnative", user, |rel| ["savedata", "extdata", "savestates", "mii.bin"].iter().any(|top| rel.starts_with(top))));
    }
    // dolnative : %APPDATA%\dolnative\MemoryCardA.<région>.raw
    #[cfg(windows)]
    if let Some(roaming) = std::env::var_os("APPDATA") {
        found.push(("dolnative", PathBuf::from(roaming).join("dolnative"), |rel| rel.extension().is_some_and(|e| e == "raw" || e == "gci")));
    }
    // ultranative : jeux\<code>\save.eep, save.sra, save.fla et pak0.mpk (Controller Pak).
    if let Some(n64) = crate::engines::ENGINES.iter().find(|e| e.is_n64()) {
        found.push(("ultranative", n64.home().join("jeux"), |rel| rel.extension().is_some_and(|e| ["eep", "sra", "fla", "mpk"].iter().any(|x| e == *x))));
    }
    // segamark3native, mk-1601native et gb-recomp : sauvegardes\<jeu>.sms.sav, et leurs états .etat ; nes-recomp numérote les
    // siens .etat2, .etat3…, et garde la partie quittée dans .reprise ; snes-recomp sauve en .srm.
    for engine in crate::engines::ENGINES.iter().filter(|e| e.by_name()) {
        found.push((engine.id, engine.home().join("sauvegardes"), |rel| rel.extension().is_some_and(|e| e == "sav" || e == "srm" || e == "reprise" || e.to_string_lossy().starts_with("etat"))));
    }
    found
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() { walk(&path, out) } else { out.push(path) }
    }
}

/// Les fichiers à copier, sous leur nom dans l'archive.
fn files(roots: &[(&'static str, PathBuf, fn(&Path) -> bool)]) -> Vec<(String, PathBuf)> {
    let mut found = vec![];
    for (engine, root, wanted) in roots {
        let mut all = vec![];
        walk(root, &mut all);
        for path in all {
            let Ok(rel) = path.strip_prefix(root) else { continue };
            if wanted(rel) {
                found.push((format!("{engine}/{}", rel.to_string_lossy().replace('\\', "/")), path));
            }
        }
    }
    found
}

fn pack(files: &[(String, PathBuf)], to: &Path) -> io::Result<usize> {
    let part = to.with_extension("part");
    let mut zip = zip::ZipWriter::new(fs::File::create(&part)?);
    for (name, path) in files {
        // Un fichier tenu par le jeu se lit quand même ; illisible, il manquera, sans arrêter le reste.
        let Ok(bytes) = fs::read(path) else { continue };
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(io::Error::other)?;
        zip.write_all(&bytes)?;
    }
    zip.finish().map_err(io::Error::other)?.sync_all()?;
    fs::rename(part, to)?;
    Ok(files.len())
}

/// Copie toutes les sauvegardes dans `dir/sauvegardes`. Rend l'archive, ou rien s'il n'y avait rien à copier.
pub fn backup(dir: &Path, why: &str) -> io::Result<Option<PathBuf>> {
    backup_from(&roots(), &dir.join("sauvegardes"), why)
}

fn backup_from(roots: &[(&'static str, PathBuf, fn(&Path) -> bool)], keep: &Path, why: &str) -> io::Result<Option<PathBuf>> {
    let files = files(roots);
    if files.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(keep)?;
    let to = keep.join(format!("{}-{why}.zip", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
    pack(&files, &to)?;
    let mut old: Vec<PathBuf> = fs::read_dir(keep)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "zip")).collect();
    old.sort();
    for path in old.iter().rev().skip(KEEP) {
        let _ = fs::remove_file(path);
    }
    Ok(Some(to))
}

/// Remet les sauvegardes d'une archive à leur place, après avoir copié celles d'ici.
/// Rend le nombre de fichiers remis.
pub fn restore(dir: &Path, archive: &Path) -> Result<usize, String> {
    backup(dir, "avant-import").map_err(|e| e.to_string())?;
    restore_into(&roots(), archive)
}

fn restore_into(roots: &[(&'static str, PathBuf, fn(&Path) -> bool)], archive: &Path) -> Result<usize, String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).map_err(|e| e.to_string())?).map_err(|_| tr!("ce fichier n'est pas une copie de sauvegardes").to_string())?;
    let mut done = 0;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i).map_err(|e| e.to_string())?;
        // Un nom qui sortirait de son dossier (« ../ ») est ignoré.
        let Some(name) = item.enclosed_name() else { continue };
        let mut parts = name.components();
        let Some(engine) = parts.next().map(|c| c.as_os_str().to_string_lossy().to_string()) else { continue };
        let rel = parts.as_path();
        let Some((_, root, wanted)) = roots.iter().find(|r| r.0 == engine) else { continue };
        if item.is_dir() || !wanted(rel) {
            continue;
        }
        let mut bytes = vec![];
        item.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let to = root.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(root)).and_then(|()| crate::library::write_atomic(&to, &bytes)).map_err(|e| format!("{e} ({})", to.display()))?;
        done += 1;
    }
    if done == 0 {
        return Err(tr!("aucune sauvegarde dans ce fichier").into());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_go_and_come_back_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("decompii-sauv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let user = dir.join("user");
        for (file, text) in [("savedata/00040000/a.bin", "partie"), ("sdmc/gros.bin", "mod"), ("mii.bin", "mii")] {
            fs::create_dir_all(user.join(file).parent().unwrap()).unwrap();
            fs::write(user.join(file), text).unwrap();
        }
        let roots: Vec<(&'static str, PathBuf, fn(&Path) -> bool)> = vec![("ctrnative", user.clone(), |rel| rel.starts_with("savedata") || rel.starts_with("mii.bin"))];
        let archive = backup_from(&roots, &dir.join("copies"), "essai").unwrap().unwrap();
        fs::write(user.join("savedata/00040000/a.bin"), "perdue").unwrap();
        assert_eq!(restore_into(&roots, &archive).unwrap(), 2);
        assert_eq!(fs::read_to_string(user.join("savedata/00040000/a.bin")).unwrap(), "partie");
        let names: Vec<String> = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap().file_names().filter_map(Result::ok).map(|n| n.to_string()).collect();
        assert!(!names.iter().any(|n| n.contains("sdmc")));
        // Rien à remettre : une erreur, pas un succès silencieux.
        fs::write(dir.join("vide.zip"), []).unwrap();
        assert!(restore_into(&roots, &dir.join("vide.zip")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
