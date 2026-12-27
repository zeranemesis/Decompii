//! Où vont les gros dossiers, si le joueur veut les mettre ailleurs. Le dossier déplacé laisse un lien à sa place :
//! les moteurs et leurs propres menus le retrouvent sans rien savoir.
use crate::{
    App, Event, Pick, Tab,
    engines::{ENGINES, Engine},
    storage,
    ui::{Kind, gradient, text},
};
use crate::langue::t;
use eframe::egui::{Align2, Id, Rect, Ui, pos2, vec2};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Nom, explication, et dossier de chaque moteur.
const PLACES: [(&str, &str, &str); 3] = [
    (later!("Jeux compilés"), later!("Se refont au besoin"), "games"),
    (later!("Disques convertis"), later!("GameCube seulement, souvent le plus gros"), "discs"),
    (later!("Mods"), later!("Ceux que tu as installés"), "mods"),
];

type Tell<'a> = &'a mut dyn FnMut(u64);

/// Un lien de dossier. Sous Windows c'est une jonction : contrairement à un lien symbolique, elle se crée sans droits d'administrateur.
fn link(at: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        // Les chemins passent par l'environnement : écrits dans la commande, « & » ou « % » y seraient interprétés.
        let mut cmd = crate::engines::quiet("cmd");
        std::os::windows::process::CommandExt::raw_arg(&mut cmd, r#"/d /c mklink /J "%DECOMPII_LIEN%" "%DECOMPII_CIBLE%""#);
        let out = cmd.env("DECOMPII_LIEN", at).env("DECOMPII_CIBLE", to).output()?;
        if out.status.success() { Ok(()) } else { Err(io::Error::other(tr!("ce disque n'accepte pas d'être relié ; choisis un disque branché à ce PC, pas un dossier du réseau"))) }
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(to, at)
}

/// Retire un lien, jamais ce qu'il montre.
fn unlink(at: &Path) -> io::Result<()> {
    if cfg!(windows) { fs::remove_dir(at) } else { fs::remove_file(at) }
}

/// Copie un dossier entier, et annonce chaque fichier copié.
fn copy(from: &Path, to: &Path, tell: Tell) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let (entry, kind) = entry.and_then(|e| e.file_type().map(|k| (e, k)))?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy(&entry.path(), &target, tell)?;
        } else if kind.is_file() {
            tell(fs::copy(entry.path(), target)?);
        } else {
            return Err(io::Error::other(tr!("ce lien ne peut pas être déplacé : {0}", entry.path().display())));
        }
    }
    Ok(())
}

fn beside(place: &Path, ext: &str) -> PathBuf {
    place.with_extension(ext)
}

fn empty(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none())
}

/// Met le contenu de `place` dans `dest`, ou le ramène (`None`). `far` : sur un autre disque, donc à copier.
/// L'original n'est effacé qu'une fois la copie finie et le lien en service.
fn relocate(place: &Path, dest: Option<&Path>, far: bool, tell: Tell) -> io::Result<()> {
    let linked = fs::read_link(place).ok();
    if linked.as_deref() == dest {
        return Ok(()); // déjà là, ou jamais déplacé
    }
    let from = linked.clone().unwrap_or_else(|| place.into());
    if linked.is_some() && !from.is_dir() {
        return Err(io::Error::other(tr!("rebranche le disque de {0}", from.display())));
    }
    let (spare, old, fresh) = (beside(place, "lien"), beside(place, "ancien"), beside(place, "neuf"));
    let to = dest.unwrap_or(&fresh);
    if to.exists() && !empty(to) {
        return Err(io::Error::other(tr!("il y a déjà des fichiers dans {0}", to.display())));
    }
    if let Some(home) = place.parent() {
        fs::create_dir_all(home)?;
    }
    fs::create_dir_all(to)?;
    let _ = unlink(&spare); // d'un déplacement coupé
    if dest.is_some() {
        link(&spare, to)?; // avant toute copie : un disque qui ne convient pas se voit tout de suite
    }
    let undo = |e: io::Error| {
        let _ = unlink(&spare);
        e
    };
    let used = |_| io::Error::other(tr!("un jeu ou un moteur s'en sert : ferme-le, puis réessaie"));
    let moved = if !from.exists() {
        false
    } else if far {
        if linked.is_none() {
            // Un fichier ouvert empêcherait l'échange : autant le savoir avant de tout copier.
            fs::rename(place, &old).and_then(|()| fs::rename(&old, place)).map_err(used).map_err(undo)?;
        }
        let part = beside(to, "part");
        let _ = fs::remove_dir_all(&part);
        let copied = copy(&from, &part, tell).and_then(|()| fs::remove_dir(to)).and_then(|()| fs::rename(&part, to));
        copied.inspect_err(|_| drop(fs::remove_dir_all(&part))).map_err(undo)?;
        false
    } else {
        fs::remove_dir(to).and_then(|()| fs::rename(&from, to)).map_err(used).map_err(undo)?;
        true
    };
    // L'échange. `mend` le termine si le PC s'éteint au milieu.
    let swap = || {
        if linked.is_some() {
            unlink(place)?; // le lien seul
        } else if place.exists() {
            fs::rename(place, &old)?;
        }
        fs::rename(if dest.is_some() { &spare } else { &fresh }, place)
    };
    if let Err(e) = swap() {
        let _ = if moved { fs::rename(to, &from) } else { fs::remove_dir_all(to) }; // `to` n'est que notre copie
        if fs::symlink_metadata(place).is_err() {
            let _ = match &linked {
                Some(target) => link(place, target),
                None => fs::rename(&old, place),
            };
        }
        return Err(undo(e));
    }
    if !moved {
        let left = if linked.is_some() { &from } else { &old };
        if left.exists() {
            fs::remove_dir_all(left).map_err(|e| io::Error::other(tr!("c'est déplacé, mais l'ancien dossier n'a pas pu être effacé ({0}) : {1}", e, left.display())))?;
        }
    }
    if let Some(engine) = linked.as_deref().and_then(Path::parent) {
        let _ = fs::remove_dir(engine); // seulement s'il est vide
    }
    Ok(())
}

/// Termine un échange coupé en plein milieu : le dossier n'est jamais perdu, seulement mal nommé.
pub fn mend() {
    let homes = ENGINES.iter().flat_map(|e| PLACES.map(|(.., folder)| e.home().join(folder)));
    homes.for_each(|place| mend_one(&place));
}

fn mend_one(place: &Path) {
    if fs::symlink_metadata(place).is_err() {
        let _ = ["lien", "neuf", "ancien"].iter().any(|ext| fs::rename(beside(place, ext), place).is_ok());
    }
}

/// Le dossier d'un moteur qui est sur un disque débranché.
pub fn lost(engine: &Engine) -> Option<PathBuf> {
    PLACES.iter().map(|(.., folder)| engine.home().join(folder)).find_map(|place| fs::read_link(&place).ok().filter(|_| !place.is_dir()))
}

/// Là où les dossiers ont été déplacés.
pub fn targets() -> Vec<PathBuf> {
    ENGINES.iter().flat_map(|e| PLACES.map(|(.., folder)| fs::read_link(e.home().join(folder)))).flatten().collect()
}

/// « D:\Jeux », ou où c'est d'habitude.
fn whereabouts(folder: &str) -> Option<PathBuf> {
    ENGINES.iter().find_map(|e| fs::read_link(e.home().join(folder)).ok()?.ancestors().nth(2).map(Path::to_path_buf))
}

/// Déplace ce dossier pour les moteurs qui en ont un ; ceux des cartouches ne gardent rien de gros. `chosen` : le dossier choisi, qui en reçoit un par moteur.
fn relocate_all(folder: &str, chosen: Option<&Path>, tell: impl Fn(f32)) -> Result<(), String> {
    let home = |e: &Engine| e.home().join(folder);
    #[cfg(windows)]
    let disk = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_uppercase());
    // Un dossier pas encore créé ira sur le disque de son parent.
    #[cfg(not(windows))]
    let disk = |p: &Path| p.ancestors().find_map(|a| fs::metadata(a).ok()).map(|m| std::os::unix::fs::MetadataExt::dev(&m));
    let real = |e: &Engine| fs::read_link(home(e)).unwrap_or_else(|_| home(e));
    let dest = |e: &Engine| chosen.map(|c| c.join(e.id).join(folder));
    if chosen.is_some_and(|c| ENGINES.iter().any(|e| fs::canonicalize(c).ok().is_some_and(|c| fs::canonicalize(e.home()).is_ok_and(|h| c.join(e.id) == h || c.starts_with(&h))))) {
        return Err(tr!("C'est là que les moteurs les rangent déjà : utilise « Par défaut »").into());
    }
    let far = |e: &Engine| disk(&real(e)) != disk(&dest(e).unwrap_or_else(|| home(e)));
    let total: u64 = ENGINES.iter().filter(|e| far(e)).map(|e| storage::weigh(&real(e))).sum();
    let engines = || ENGINES.iter().filter(|e| !e.is_program() && (folder != "discs" || e.id == "dolnative"));
    let goal = chosen.map_or_else(|| ENGINES[0].home(), Path::to_path_buf);
    if let Some(room) = storage::disks([goal.as_path()].into_iter()).first().filter(|d| total > 0 && d.free < total + (1 << 30)) {
        return Err(tr!("Pas assez de place sur {0} : il faut {1} et il reste {2}", room.name, storage::size(total), storage::size(room.free)));
    }
    let (mut done, mut told) = (0, 0.0);
    let mut count = |n: u64| {
        done += n;
        let share = done as f32 / total.max(1) as f32;
        if share >= told + 0.01 {
            told = share;
            tell(share);
        }
    };
    engines().try_for_each(|e| relocate(&home(e), dest(e).as_deref(), far(e), &mut count).map_err(|e2| format!("{} : {e2}", e.id)))
}

impl App {
    /// Un déplacement en cours bloque ce qui touche aux mêmes fichiers.
    pub fn moving_files(&mut self) -> bool {
        if self.moving.is_some() {
            self.toast(tr!("Attends la fin du déplacement des dossiers"));
        }
        self.moving.is_some()
    }

    /// 0 : les copies du joueur ; ensuite, `PLACES`.
    pub fn change_place(&mut self, i: usize, chosen: Option<PathBuf>) {
        match i {
            0 => self.move_games(chosen),
            i => self.move_place(i - 1, chosen),
        }
    }

    fn move_place(&mut self, i: usize, chosen: Option<PathBuf>) {
        let (name, _, folder) = PLACES[i];
        let name = t(name);
        if self.running.is_some() || self.squeezing.is_some() || self.freeing.is_some() || self.packing.is_some() || self.modding.is_some() || !self.installs.is_empty() {
            return self.toast(tr!("Ferme d'abord le jeu et attends la fin des installations"));
        }
        if self.moving_files() {
            return;
        }
        #[cfg(windows)]
        self.stop_building();
        self.moving = Some((i, 0.0));
        let tell = self.remote();
        self.background(async move {
            let work = move || relocate_all(folder, chosen.as_deref(), |share| tell(Event::Moving(i, share)));
            let done = tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string()));
            Some(Event::Moved(done.map(|()| tr!("{0} : c'est déplacé", name))))
        });
    }

    /// Le dossier des copies du joueur change de place, mais ses fichiers ne bougent pas : l'ancien reste lu.
    fn move_games(&mut self, chosen: Option<PathBuf>) {
        let old = self.cfg.games_dir(&self.dir);
        self.cfg.games_home = chosen;
        let new = self.cfg.games_dir(&self.dir);
        if let Err(e) = fs::create_dir_all(&new) {
            self.toast(tr!("Dossier inaccessible : {0}", e));
        }
        self.cfg.game_dirs.retain(|d| *d != new);
        if old != new && !empty(&old) && old.is_dir() && !self.cfg.game_dirs.contains(&old) {
            self.cfg.game_dirs.push(old);
        }
        self.save();
        self.rescan();
    }

    pub fn close_places(&mut self) -> bool {
        let open = std::mem::take(&mut self.placing);
        if open {
            self.ux.refocus = Some(Id::unique("dossiers"));
        }
        open
    }

    pub fn places_screen(&mut self, ui: &mut Ui, space: Rect) {
        let pal = self.ux.pal;
        let note = tr!("Facultatif : sans choix, tout reste à sa place habituelle. Tes sauvegardes ne bougent jamais.");
        text(ui.painter(), space.min + vec2(4.0, 2.0), Align2::LEFT_TOP, note, 14.0, false, pal.muted, space.width());
        let mut y = space.top() + 34.0;
        let mut back = None;
        let rows = [(later!("Tes copies de jeux"), later!("Là où tu déposes tes jeux"), "")].into_iter().chain(PLACES);
        for (i, (name, detail, folder)) in rows.enumerate() {
            let (name, detail) = (t(name), t(detail));
            let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 76.0));
            y += 86.0;
            gradient(ui.painter(), r, 20.0, pal.plate);
            let chosen = if i == 0 { self.cfg.games_home.clone() } else { whereabouts(folder) };
            let title = text(ui.painter(), r.left_center() + vec2(22.0, -12.0), Align2::LEFT_CENTER, name, 16.0, true, pal.text, 300.0);
            text(ui.painter(), title.right_center() + vec2(12.0, 1.0), Align2::LEFT_CENTER, detail, 13.0, false, pal.muted, 360.0);
            let place = match (&self.moving, &chosen) {
                (Some((at, share)), _) if at + 1 == i => tr!("Déplacement… {0} %", format!("{:.0}", share * 100.0)),
                (_, Some(dir)) => dir.display().to_string(),
                _ => tr!("Par défaut").into(),
            };
            text(ui.painter(), r.left_center() + vec2(22.0, 13.0), Align2::LEFT_CENTER, &place, 14.0, false, pal.ink(pal.second), r.width() - 350.0);
            let slot = |n: f32| Rect::from_min_size(pos2(r.right() - 14.0 - 146.0 * n, r.center().y - 19.0), vec2(136.0, 38.0));
            if chosen.is_some() && self.ux.button(ui, slot(2.0), Id::unique(("place par défaut", i)), tr!("Par défaut"), Kind::Plain) {
                back = Some(i);
            }
            if self.ux.button(ui, slot(1.0), Id::unique(("place", i)), tr!("Changer"), Kind::Primary) {
                self.pick(Pick::Place(i, name));
            }
        }
        if let Some(i) = back {
            self.change_place(i, None);
        }
        ui.allocate_space(vec2(1.0, y - space.top()));
    }

    pub fn open_places(&mut self) {
        self.switch(Tab::Settings);
        self.placing = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_move_and_come_back_whole() {
        let base = std::env::temp_dir().join(format!("decompii-places & co %PATH% é-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let place = base.join("moteur").join("games");
        let file = |dir: &Path| fs::read_to_string(dir.join("jeu/code.bin")).unwrap_or_default();
        fs::create_dir_all(place.join("jeu")).unwrap();
        fs::write(place.join("jeu/code.bin"), "compilé").unwrap();
        // Même disque, puis « autre disque », puis d'un disque à l'autre, puis retour ; deux fois.
        for (i, far) in [false, true, false, true].into_iter().enumerate() {
            let (a, b) = (base.join(format!("a{i}/games")), base.join(format!("b{i}/games")));
            let mut bytes = 0;
            for dest in [Some(&a), Some(&b), None] {
                relocate(&place, dest.map(PathBuf::as_path), far, &mut |n| bytes += n).unwrap();
                assert_eq!(file(&place), "compilé");
                assert_eq!(fs::read_link(&place).ok().as_ref(), dest);
                assert!(dest == Some(&a) || !a.exists());
            }
            assert!(!b.exists() && (bytes > 0) == far);
            assert_eq!(fs::read_dir(base.join("moteur")).unwrap().count(), 1, "il reste des traces");
        }
        // Une destination occupée est refusée, et rien ne bouge.
        let full = base.join("plein");
        fs::create_dir_all(full.join("photos")).unwrap();
        assert!(relocate(&place, Some(&full), true, &mut |_| {}).is_err());
        assert!(full.join("photos").is_dir() && file(&place) == "compilé" && fs::read_link(&place).is_err());
        // Un fichier ouvert : refusé avant la copie, et rien ne bouge.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let open = fs::OpenOptions::new().read(true).share_mode(1).open(place.join("jeu/code.bin")).unwrap();
            for far in [true, false] {
                assert!(relocate(&place, Some(&base.join("c/games")), far, &mut |_| {}).is_err());
                assert_eq!(file(&place), "compilé");
                assert_eq!(fs::read_dir(base.join("moteur")).unwrap().count(), 1, "il reste des traces");
            }
            drop(open);
        }
        // Le courant saute entre les deux renommages.
        relocate(&place, Some(&base.join("d/games")), false, &mut |_| {}).unwrap();
        fs::rename(&place, beside(&place, "lien")).unwrap();
        mend_one(&place);
        assert_eq!(file(&place), "compilé");
        unlink(&place).unwrap();
        fs::remove_dir_all(base).unwrap();
    }
}
