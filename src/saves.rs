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

/// Où un import se prépare, dans le dossier même des sauvegardes.
const STAGE: &str = ".decompii-import";

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        // Un dossier illisible compte pour un fichier : `pack` le dira.
        Err(e) if e.kind() != io::ErrorKind::NotFound => return out.push(dir.into()),
        Err(_) => return,
    };
    for path in entries.flatten().map(|e| e.path()).filter(|p| !p.ends_with(STAGE)) {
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
            // Un dossier illisible n'a pas d'extension à juger ; ceux de ctrnative se jugent à leur nom, sa carte SD ne compte pas.
            if wanted(rel) || path.is_dir() && *engine != "ctrnative" {
                found.push((format!("{engine}/{}", rel.to_string_lossy().replace('\\', "/")), path));
            }
        }
    }
    found
}

/// Rend les noms de ceux qui n'ont pas pu être lus.
fn pack(files: &[(String, PathBuf)], to: &Path) -> io::Result<Vec<String>> {
    let mut missing = vec![];
    let part = to.with_extension("part");
    let mut zip = zip::ZipWriter::new(fs::File::create(&part)?);
    for (name, path) in files {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue, // effacé entre-temps
            Err(_) => {
                missing.push(name.clone());
                continue;
            }
        };
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(io::Error::other)?;
        zip.write_all(&bytes)?;
    }
    zip.finish().map_err(io::Error::other)?.sync_all()?;
    fs::rename(part, to)?;
    Ok(missing)
}

/// Une copie des sauvegardes, et ce qui y manque faute d'avoir pu être lu.
pub struct Copied {
    pub archive: PathBuf,
    missing: Vec<String>,
}

impl Copied {
    /// Ce qui manque, en une phrase.
    pub fn gap(&self) -> Option<String> {
        let more = if self.missing.len() > 3 { ", …" } else { "" };
        (!self.missing.is_empty()).then(|| tr!("copie incomplète, fichiers illisibles : {0}", self.missing.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + more))
    }
}

/// Copie toutes les sauvegardes dans `dir/sauvegardes`. Rien s'il n'y avait rien à copier.
pub fn backup(dir: &Path, why: &str) -> io::Result<Option<Copied>> {
    backup_from(&roots(), &dir.join("sauvegardes"), why)
}

/// La même, avant un geste qui pourrait les abîmer : une copie incomplète est une erreur.
pub fn backup_all(dir: &Path, why: &str) -> Result<(), String> {
    let done = backup(dir, why).map_err(|e| e.to_string())?;
    done.and_then(|c| c.gap()).map_or(Ok(()), Err)
}

fn backup_from(roots: &[(&'static str, PathBuf, fn(&Path) -> bool)], keep: &Path, why: &str) -> io::Result<Option<Copied>> {
    let files = files(roots);
    if files.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(keep)?;
    let to = keep.join(format!("{}-{why}.zip", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
    let missing = pack(&files, &to).inspect_err(|_| drop(fs::remove_file(to.with_extension("part"))))?;
    let mut old: Vec<PathBuf> = fs::read_dir(keep)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "zip")).collect();
    old.sort();
    for path in old.iter().rev().skip(KEEP) {
        let _ = fs::remove_file(path);
    }
    Ok(Some(Copied { archive: to, missing }))
}

/// Remet les sauvegardes d'une archive à leur place, après avoir copié celles d'ici.
/// Rend le nombre de fichiers remis.
pub fn restore(dir: &Path, archive: &Path) -> Result<usize, String> {
    backup_all(dir, "avant-import")?;
    restore_into(&roots(), archive)
}

/// Renomme, ou copie si une partie du dossier est un lien vers un autre disque.
fn shift(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(to))?;
    fs::rename(from, to).or_else(|_| fs::copy(from, to).and_then(|_| fs::remove_file(from)))
}

/// Tout est d'abord sorti de l'archive à côté ; les sauvegardes d'ici ne bougent qu'ensuite, et reviennent si l'une coince.
fn restore_into(roots: &[(&'static str, PathBuf, fn(&Path) -> bool)], archive: &Path) -> Result<usize, String> {
    let clean = || roots.iter().for_each(|(_, root, _)| drop(fs::remove_dir_all(root.join(STAGE))));
    clean(); // d'un import coupé
    let done = unpack(roots, archive).and_then(|new| {
        let (mut moved, mut failed) = (vec![], None);
        for (root, rel) in &new {
            let (to, kept) = (root.join(rel), root.join(STAGE).join("avant").join(rel));
            let old = to.exists();
            let step = if old { shift(&to, &kept) } else { Ok(()) };
            let step = step.and_then(|()| {
                moved.push((to.clone(), old.then_some(kept)));
                shift(&root.join(STAGE).join("neuf").join(rel), &to)
            });
            if let Err(e) = step {
                failed = Some(format!("{e} ({})", to.display()));
                break;
            }
        }
        let Some(why) = failed else { return Ok(new.len()) };
        for (to, kept) in moved.iter().rev() {
            let _ = fs::remove_file(to);
            let _ = kept.as_ref().map(|k| shift(k, to));
        }
        Err(why)
    });
    clean();
    done
}

/// Sort les sauvegardes de l'archive dans `STAGE` ; rend leur dossier et leur nom.
fn unpack<'a>(roots: &'a [(&'static str, PathBuf, fn(&Path) -> bool)], archive: &Path) -> Result<Vec<(&'a Path, PathBuf)>, String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).map_err(|e| e.to_string())?).map_err(|_| tr!("ce fichier n'est pas une copie de sauvegardes").to_string())?;
    let mut done = vec![];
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
        let (to, size) = (root.join(STAGE).join("neuf").join(rel), item.size());
        let text = |e: io::Error| format!("{e} ({})", to.display());
        fs::create_dir_all(to.parent().unwrap_or(root)).map_err(text)?;
        if let Some((free, _)) = crate::storage::space(root).filter(|(free, _)| free / 2 < size) {
            return Err(tr!("Pas assez de place sur {0} : il faut {1} et il reste {2}", root.display(), crate::storage::size(size * 2), crate::storage::size(free)));
        }
        // Un octet de trop se lit : la taille annoncée ment, ou la somme de contrôle est vérifiée.
        let wrote = fs::File::create(&to).and_then(|mut f| io::copy(&mut (&mut item).take(size + 1), &mut f).and_then(|n| f.sync_all().map(|()| n))).map_err(text)?;
        if wrote != size {
            return Err(text(io::ErrorKind::InvalidData.into()));
        }
        done.push((root.as_path(), rel.to_path_buf()));
    }
    if done.is_empty() {
        return Err(tr!("aucune sauvegarde dans ce fichier").into());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_of(to: &Path, names: &[&str]) -> PathBuf {
        let mut zip = zip::ZipWriter::new(fs::File::create(to).unwrap());
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"importe").unwrap();
        }
        zip.finish().unwrap();
        to.into()
    }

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
        let archive = backup_from(&roots, &dir.join("copies"), "essai").unwrap().unwrap().archive;
        fs::write(user.join("savedata/00040000/a.bin"), "perdue").unwrap();
        assert_eq!(restore_into(&roots, &archive).unwrap(), 2);
        assert_eq!(fs::read_to_string(user.join("savedata/00040000/a.bin")).unwrap(), "partie");
        let names: Vec<String> = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap().file_names().filter_map(Result::ok).map(|n| n.to_string()).collect();
        assert!(!names.iter().any(|n| n.contains("sdmc")));
        assert!(!user.join(STAGE).exists());
        // Abîmée après son premier fichier : rien n'a bougé ici.
        fs::write(user.join("savedata/00040000/a.bin"), "actuelle").unwrap();
        fs::write(user.join("mii.bin"), "actuel").unwrap();
        let mut bytes = fs::read(&archive).unwrap();
        let at = bytes.windows(3).rposition(|w| w == b"PK\x03").unwrap();
        let data = at + 30 + bytes[at + 26] as usize + bytes[at + 28] as usize;
        bytes[data] ^= 0xFF;
        fs::write(dir.join("abimee.zip"), bytes).unwrap();
        assert!(restore_into(&roots, &dir.join("abimee.zip")).is_err() && !user.join(STAGE).exists());
        // Une sauvegarde qui ne peut pas être remplacée : les autres reviennent.
        let other = zip_of(&dir.join("autre.zip"), &["ctrnative/savedata/00040000/a.bin", "ctrnative/savedata/neuve.bin", "ctrnative/mii.bin/occupe"]);
        assert!(restore_into(&roots, &other).is_err());
        assert_eq!(fs::read_to_string(user.join("savedata/00040000/a.bin")).unwrap(), "actuelle");
        assert!(!user.join("savedata/neuve.bin").exists() && fs::read_to_string(user.join("mii.bin")).unwrap() == "actuel");
        // Illisible : la copie se fait, et le dit.
        let gap = pack(&[("a/lu".into(), archive.clone()), ("a/bloqué".into(), user.clone()), ("a/parti".into(), dir.join("absent"))], &dir.join("p.zip")).unwrap();
        assert_eq!(gap, ["a/bloqué"]);
        // Rien à remettre : une erreur, pas un succès silencieux.
        fs::write(dir.join("vide.zip"), []).unwrap();
        assert!(restore_into(&roots, &dir.join("vide.zip")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
