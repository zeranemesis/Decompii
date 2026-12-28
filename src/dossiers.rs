//! Choisir un dossier ou un fichier à la manette, sans quitter Decompii. À la souris, la fenêtre de Windows reste meilleure.
use crate::{
    App, Event, Pick,
    ui::{self, Icon, Kind, text},
};
use eframe::egui::{Align2, Context, Id, Key, Rect, pos2, vec2};
use std::path::{Path, PathBuf};

/// Le nom de la copie des sauvegardes.
pub const COPY: &str = "sauvegardes-decompii.zip";
pub const HOME: &str = "accueil-decompii.zip";

pub struct Browser {
    what: Pick,
    /// `None` : la liste des disques et des dossiers du joueur.
    at: Option<PathBuf>,
    /// `None` : lecture en cours.
    list: Option<Listing>,
    /// Le dossier dont on vient, à retrouver sous le curseur.
    from: Option<PathBuf>,
    /// La ligne où mettre le curseur.
    goal: Option<Id>,
    /// Le bouton qui a ouvert la fenêtre : le curseur y reviendra.
    opener: Option<Id>,
}

#[derive(Default)]
pub struct Listing {
    /// Dossiers d'abord, puis fichiers qui conviennent.
    rows: Vec<(PathBuf, String, bool)>,
    /// Les jeux posés là, pour reconnaître le bon dossier.
    games: usize,
    unreadable: bool,
}

/// Les fichiers que ce choix accepte ; `None` : il attend un dossier.
fn wanted(what: Pick) -> Option<&'static [&'static str]> {
    match what {
        Pick::Games(_) | Pick::Place(..) | Pick::SavesOut | Pick::HomeOut => None,
        Pick::Backdrop | Pick::PartArt => Some(&crate::PICTURES),
        Pick::SavesIn | Pick::HomeIn => Some(&["zip"]),
        Pick::Pack => Some(&crate::PACKS),
        Pick::Font => Some(&["ttf", "otf"]),
        Pick::Song => Some(&crate::SONGS),
        Pick::Program => Some(&crate::PROGRAMS),
        Pick::Mii => Some(&[]), // tous : un Mii n'a pas d'extension sûre
    }
}

fn hidden(entry: &std::fs::DirEntry, name: &str) -> bool {
    #[cfg(windows)]
    if entry.metadata().is_ok_and(|m| std::os::windows::fs::MetadataExt::file_attributes(&m) & 6 != 0) {
        return true; // caché ou du système
    }
    let _ = entry;
    name.starts_with(['.', '$'])
}

/// Lent : un disque endormi met des secondes à répondre. Hors de l'interface.
fn read(dir: Option<&Path>, exts: Option<&[&str]>) -> Listing {
    let Some(dir) = dir else { return Listing { rows: roots(), ..Default::default() } };
    let Ok(entries) = std::fs::read_dir(dir) else { return Listing { unreadable: true, ..Default::default() } };
    let (mut rows, mut games) = (vec![], 0);
    for entry in entries.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if hidden(&entry, &name) {
            continue;
        }
        // `is_dir` suit les raccourcis de dossiers, que `file_type` donnerait comme tels.
        let folder = path.is_dir();
        let ext = crate::library::extension(&name);
        // Comme la bibliothèque : tous les .zip ne sont pas des jeux.
        games += usize::from(!folder && exts.is_none() && crate::library::recognise(&path).is_some());
        if folder || exts.is_some_and(|e| e.is_empty() || e.contains(&&*ext)) {
            rows.push((path, name, folder));
        }
    }
    rows.sort_by_cached_key(|(_, name, folder)| (!folder, name.to_lowercase()));
    Listing { rows, games, unreadable: false }
}

fn roots() -> Vec<(PathBuf, String, bool)> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let mut all: Vec<(PathBuf, String)> = vec![];
    if let Some(home) = home {
        let own = [("Desktop", tr!("Bureau")), ("Downloads", tr!("Téléchargements")), ("Documents", tr!("Documents")), ("Pictures", tr!("Images"))];
        all.extend(own.map(|(dir, name)| (home.join(dir), name.into())));
        all.push((home, tr!("Dossier personnel").into()));
    }
    #[cfg(windows)]
    all.extend(('A'..='Z').map(|c| (PathBuf::from(format!("{c}:\\")), tr!("Disque {0}", format!("{c}:")))));
    #[cfg(not(windows))]
    all.extend(["/", "/media", "/run/media", "/mnt"].map(|d| (d.into(), d.into())));
    all.retain(|(path, _)| path.is_dir());
    all.into_iter().map(|(path, name)| (path, name, true)).collect()
}

/// `sauvegardes-decompii.zip`, ou le premier numéro libre : la fenêtre de Windows demandait avant de remplacer.
fn fresh(dir: &Path, name: &str) -> PathBuf {
    let numbered = (2..).map(|n| dir.join(name.replace(".zip", &format!(" ({n}).zip"))));
    std::iter::once(dir.join(name)).chain(numbered).find(|p| !p.exists()).unwrap_or_else(|| dir.join(name))
}

impl App {
    pub fn browse(&mut self, what: Pick) {
        // Plusieurs moteurs installés d'affilée le demandent chacun : une fenêtre à la fois.
        if self.browser.is_some() {
            return;
        }
        self.browser = Some(Browser { what, at: None, list: None, from: None, goal: None, opener: self.ux.last });
        self.enter_folder(None);
    }

    fn enter_folder(&mut self, to: Option<PathBuf>) {
        let Some(b) = &mut self.browser else { return };
        // En remontant, le curseur retrouve le dossier quitté.
        let up = b.at.as_ref().is_some_and(|old| to.as_ref().is_none_or(|new| old.starts_with(new)));
        b.from = b.at.take().filter(|_| up);
        (b.at, b.list) = (to.clone(), None);
        let exts = wanted(b.what);
        self.background(async move {
            let dir = to.clone();
            let list = tokio::task::spawn_blocking(move || read(dir.as_deref(), exts)).await.ok()?;
            Some(Event::Listed(to, list))
        });
    }

    /// Une réponse tardive d'un dossier déjà quitté ne compte pas.
    pub fn listed(&mut self, dir: Option<PathBuf>, list: Listing) {
        let Some(b) = self.browser.as_mut().filter(|b| b.at == dir) else { return };
        let back = b.from.take().filter(|f| list.rows.iter().any(|(p, ..)| p == f));
        b.goal = back.or_else(|| list.rows.first().map(|r| r.0.clone())).map(|p| Id::unique(("choix", p)));
        b.list = Some(list);
    }

    /// Un dossier plus haut ; depuis la liste des disques, ferme.
    pub fn folder_up(&mut self) {
        let Some(b) = &self.browser else { return };
        match &b.at {
            None => {
                self.ux.refocus = b.opener;
                self.browser = None;
            }
            Some(dir) => {
                let parent = dir.parent().map(Path::to_path_buf);
                self.enter_folder(parent);
            }
        }
    }

    pub fn folders(&mut self, ctx: &Context) {
        let Some(mut b) = self.browser.take() else { return };
        let (folder, start) = (wanted(b.what).is_none(), self.keys.contains(&Key::T));
        // Les écrans du dessous ont pu demander le curseur : il est à cette fenêtre.
        self.ux.refocus = b.goal.take();
        let (mut go, mut take, mut up, mut close) = (None, None, false, false);
        (self.ux.first, self.ux.last) = (None, None);
        let beside = ui::popup(ctx, "dossiers", vec2(860.0, 560.0), 170, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let inside = rect.shrink(28.0);
            let title = text(&p, inside.min, Align2::LEFT_TOP, &crate::pick_title(b.what), 24.0, true, pal.text, inside.width());
            let place = b.at.as_ref().map_or_else(|| tr!("Tes disques et tes dossiers").into(), |d| d.display().to_string());
            text(&p, title.left_bottom() + vec2(0.0, 4.0), Align2::LEFT_TOP, &place, 14.0, false, pal.muted, inside.width());

            let foot = inside.with_min_y(inside.bottom() - 46.0);
            let view = Rect::from_min_max(pos2(inside.left(), title.bottom() + 36.0), pos2(inside.right(), foot.top() - 16.0));
            let said = match &b.list {
                None => tr!("Ouverture du dossier…"),
                Some(l) if l.unreadable => tr!("Ce dossier ne se laisse pas ouvrir"),
                Some(l) if l.rows.is_empty() => if folder { tr!("Aucun dossier à l'intérieur") } else { tr!("Rien à choisir ici") },
                _ => "",
            };
            text(&p, view.center(), Align2::CENTER_CENTER, said, 17.0, true, pal.muted, view.width());
            let rows = b.list.as_ref().map_or(&[][..], |l| &l.rows);
            crate::screens::scroll(ui, view, &format!("dossiers {place}"), |ui, space| {
                let shown = ui.clip_rect().expand(300.0);
                for (i, (path, name, dir)) in rows.iter().enumerate() {
                    let r = Rect::from_min_size(space.min + vec2(6.0, 6.0 + i as f32 * 52.0), vec2(space.width() - 12.0, 46.0));
                    let id = Id::unique(("choix", path));
                    // Des milliers de fichiers : on ne dessine que ceux de la vue, et leurs voisins pour que la manette y aille.
                    if !shown.intersects(r) && self.ux.refocus != Some(id) && !ui.memory(|m| m.has_focus(id)) {
                        continue;
                    }
                    let resp = self.ux.hit(ui, r, id, name);
                    ui.painter().rect_filled(r, 14.0, pal.plate[0]);
                    ui::icon(ui.painter(), r.left_center() + vec2(26.0, 0.0), 10.0, if *dir { Icon::Folder } else { Icon::Sheet }, pal.ink(if *dir { pal.accent } else { pal.second }));
                    text(ui.painter(), r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, name, 16.0, true, pal.text, r.width() - 66.0);
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 14.0);
                    }
                    if resp.clicked() {
                        if *dir { go = Some(path.clone()) } else { take = Some(path.clone()) }
                    }
                }
                ui.allocate_space(vec2(1.0, rows.len() as f32 * 52.0 + 12.0));
            });

            let slot = |from: f32, wide: f32| Rect::from_min_size(pos2(foot.right() - from, foot.top()), vec2(wide, 46.0));
            if let Some(n) = b.list.as_ref().map(|l| l.games).filter(|n| folder && *n > 0) {
                text(&p, foot.left_center(), Align2::LEFT_CENTER, &tr!("{0} jeu{1} ici", n, if n > 1 { "x" } else { "" }), 15.0, true, pal.ink(pal.second), foot.width() - 560.0);
            }
            let with = |label: &str, key| if self.pad.used { format!("{label}  ({})", self.pad.label(key)) } else { label.into() };
            let (above, choose) = (with(tr!("Dossier du dessus"), Key::Escape), with(tr!("Choisir ce dossier"), Key::T));
            let shift = if b.at.is_none() { 430.0 } else if folder { 0.0 } else { 236.0 };
            close = self.ux.button(ui, slot(550.0 - shift, 120.0), Id::unique("dossiers annuler"), tr!("Annuler"), Kind::Plain);
            if b.at.is_some() {
                up = self.ux.button(ui, slot(420.0 - shift, 184.0), Id::unique("dossiers dessus"), &above, Kind::Plain);
                if folder && (self.ux.button(ui, slot(226.0, 226.0), Id::unique("dossiers choisir"), &choose, Kind::Primary) || start) {
                    take = b.at.clone();
                }
            }
        });
        // Les gâchettes sautent de lettre en lettre, comme dans les jeux.
        let step = self.keys.contains(&Key::End) as i32 - self.keys.contains(&Key::Home) as i32;
        if let Some(rows) = b.list.as_ref().map(|l| &l.rows).filter(|_| step != 0) {
            let id = |i: usize| Id::unique(("choix", &rows[i].0));
            let letters: Vec<char> = rows.iter().map(|r| ui::initial(&r.1)).collect();
            let at = (0..rows.len()).find(|&i| self.ux.last == Some(id(i)));
            self.ux.refocus = at.and_then(|at| ui::next_letter(&letters, at, step)).map(id).or(self.ux.refocus);
        }
        if self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
        let what = b.what;
        if let Some(path) = take {
            let path = match what {
                Pick::SavesOut => fresh(&path, COPY),
                Pick::HomeOut => fresh(&path, HOME),
                _ => path,
            };
            self.ux.refocus = b.opener;
            return self.background(async move { Some(Event::Picked(what, path)) });
        }
        if close || beside {
            self.ux.refocus = b.opener;
            return;
        }
        self.browser = Some(b);
        if let Some(dir) = go {
            self.enter_folder(Some(dir));
        } else if up {
            self.folder_up();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_only_what_fits() {
        let dir = std::env::temp_dir().join(format!("decompii-dossiers-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Zelda")).unwrap();
        for name in ["b.PNG", "a.jpg", "jeu.gba", "photos.zip", ".cache", "texte.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let names = |l: &Listing| l.rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>();
        let images = read(Some(&dir), wanted(Pick::Backdrop));
        assert_eq!(names(&images), ["Zelda", "a.jpg", "b.PNG"]);
        let folders = read(Some(&dir), wanted(Pick::Games("")));
        assert_eq!((names(&folders), folders.games), (vec!["Zelda".to_string()], 1));
        assert!(read(Some(&dir.join("absent")), None).unreadable);
        // Une copie déjà là n'est jamais remplacée.
        assert_eq!(fresh(&dir, COPY), dir.join(COPY));
        std::fs::write(dir.join(COPY), b"x").unwrap();
        assert_eq!(fresh(&dir, COPY), dir.join("sauvegardes-decompii (2).zip"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
