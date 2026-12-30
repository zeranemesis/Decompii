//! L'installation sur le PC, pour l'utilisateur seul et sans droits d'administrateur. Chaque système a son fichier.
#[cfg_attr(windows, path = "install/windows.rs")]
#[cfg_attr(not(windows), path = "install/linux.rs")]
mod os;

pub use os::{exe, home, register, start_with_session, starts_with_session};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

/// Lancé à l'ouverture de session : la fenêtre reste cachée.
pub const STARTUP: &str = "--demarrage";
/// Lancé depuis les applications installées.
pub const UNINSTALL: &str = "--desinstaller";

fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Ce programme est-il la copie installée ?
pub fn running_installed() -> bool {
    crate::updating::me().is_ok_and(|me| same(&me, &exe()))
}

/// Copie ce programme à sa place, puis raccourcis, inscription, et lancement avec la session si demandé.
pub fn install(startup: bool, desktop: bool) -> Result<(), String> {
    let me = crate::updating::me().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(home()).map_err(|e| format!("{e} ({})", home().display()))?;
    if !same(&me, &exe()) {
        // Une copie installée qui tourne encore ne s'écrase pas ; elle se laisse renommer.
        let (exe, fresh) = (exe(), exe().with_extension("neuf"));
        let copied = std::fs::copy(&me, &fresh).and_then(|_| std::fs::File::options().write(true).open(&fresh)?.sync_all());
        let placed = copied.and_then(|()| if exe.exists() { crate::updating::swap(&fresh, &exe, &exe.with_extension("ancien")) } else { std::fs::rename(&fresh, &exe) });
        placed.inspect_err(|_| drop(std::fs::remove_file(&fresh))).map_err(|e| format!("{e} ({})", exe.display()))?;
    }
    os::icon(&home().join(os::ICON)).map_err(|e| e.to_string())?;
    os::shortcuts(true, desktop)?;
    register().map_err(|e| e.to_string())?;
    start_with_session(startup)
}

/// Démarre la copie installée, qui attend que celle-ci soit fermée (voir `updating::AFTER`).
pub fn launch_installed() -> io::Result<()> {
    Command::new(exe()).current_dir(home()).args([crate::updating::AFTER, &std::process::id().to_string()]).spawn().map(drop)
}

/// La désinstallation, demandée par le joueur ou par le système : on confirme, puis on efface les traces.
pub fn uninstall() {
    if !os::ask(tr!("Désinstaller Decompii de ce PC ?"), true) {
        return;
    }
    let data = crate::library::data_dir();
    let wipe = os::ask(&tr!("Effacer aussi tes réglages, ton Mii et ta liste d'amis ({0}) ? Tes jeux ne sont jamais effacés.", data.display()), false);
    let _ = start_with_session(false);
    let _ = os::shortcuts(false, false);
    os::remove(&if wipe { ours(&data) } else { vec![] });
    os::say(tr!("Decompii est désinstallé."));
}

/// Ce que Decompii a écrit dans son dossier, et lui seul : le dossier de jeux par défaut, les captures, les copies de
/// sauvegardes et ce que le joueur y a mis restent. Un dossier vide à la fin s'efface aussi, voir `os::remove`.
fn ours(data: &Path) -> Vec<PathBuf> {
    const FILES: [&str; 10] = ["config.json", "config.illisible.json", "amis.json", "messages.json", "identite.key", "liste.json", "icone.png", "fond.jpg", "police.ttf", "decompii.part"];
    const DIRS: [&str; 11] = ["images", "musiques", "journaux", "succes", "icones", "jaquettes", "fonds", "packs", "accueils", "visite", "cartouches"];
    let engines = std::fs::read_dir(data.join("moteurs")).into_iter().flatten().flatten().map(|e| e.path());
    // Un moteur garde parfois des jeux ou des amiibo du joueur à côté de son programme.
    let engines = engines.filter(|e| !crate::engines::KEPT.iter().any(|k| e.join(k).exists()));
    let all = FILES.iter().chain(&DIRS).map(|n| data.join(n)).chain([data.join(crate::perso::SONG)]).chain(engines);
    all.filter(|p| p.symlink_metadata().is_ok()).chain([data.join("moteurs"), data.into()]).collect()
}

/// Les choix de l'écran d'installation.
pub struct Setup {
    startup: bool,
    desktop: bool,
    failed: Option<String>,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { startup: false, desktop: true, failed: None }
    }
}

impl crate::App {
    /// L'écran d'installation : Deco salue, deux cases à cocher, installer ou continuer sans.
    pub fn setup_screen(&mut self, ui: &mut eframe::egui::Ui, screen: eframe::egui::Rect) {
        use crate::ui::{Kind, paragraph, text};
        use eframe::egui::{Align2, Id, Rect, Stroke, pos2, vec2};
        let Some(mut setup) = self.setup.take() else { return };
        (self.ux.first, self.ux.last) = (None, None);
        let pal = self.ux.pal;
        let r = Rect::from_center_size(screen.center(), vec2(940.0_f32.min(screen.width() - 60.0), 540.0_f32.min(screen.height() - 60.0)));
        self.ux.glass(ui.painter(), r, 34.0);
        let p = ui.painter().clone();
        let stage = Rect::from_min_size(r.min, vec2(300.0_f32.min(r.width() * 0.32), r.height()));
        crate::guide::wave(&p, stage.center_bottom() - vec2(0.0, r.height() * 0.2), stage.width() * 0.75, ui.input(|i| i.time) as f32, pal.accent, pal.second);
        ui.ctx().request_repaint();
        let (x, width) = (stage.right() + 10.0, r.right() - stage.right() - 50.0);
        let title = text(&p, pos2(x, r.top() + 36.0), Align2::LEFT_TOP, tr!("Installer Decompii sur ce PC"), 32.0, true, pal.text, width);
        let intro = if cfg!(windows) {
            tr!("Pour toi seul, sans droits d'administrateur : Decompii rejoint le menu Démarrer et se désinstalle depuis les Paramètres de Windows. Tes jeux, tes réglages et ton Mii ne bougent pas.")
        } else {
            tr!("Pour toi seul, sans droits d'administrateur : Decompii rejoint le menu des applications, d'où un clic droit le désinstalle. Tes jeux, tes réglages et ton Mii ne bougent pas.")
        };
        let line = paragraph(&p, title.left_bottom() + vec2(0.0, 10.0), intro, 17.0, false, pal.muted, width, 4);
        let mut y = line.bottom() + 22.0;
        for (id, label, detail, on) in [
            ("au démarrage", if cfg!(windows) { tr!("Lancer Decompii au démarrage de Windows") } else { tr!("Lancer Decompii au démarrage du PC") }, tr!("Caché près de l'horloge : tes amis et leurs messages arrivent dès l'allumage."), &mut setup.startup),
            ("bureau", tr!("Raccourci sur le bureau"), if cfg!(windows) { tr!("En plus du menu Démarrer.") } else { tr!("En plus du menu des applications.") }, &mut setup.desktop),
        ] {
            let row = Rect::from_min_size(pos2(x, y), vec2(width, 62.0));
            let resp = self.ux.hit(ui, row, Id::unique(("installation", id)), label);
            p.rect_filled(row, 18.0, pal.plate[0]);
            let tick = Rect::from_center_size(pos2(row.left() + 30.0, row.center().y), vec2(26.0, 26.0));
            if *on {
                p.rect_filled(tick, 8.0, pal.accent);
                p.line(vec![tick.center() + vec2(-6.0, 0.0), tick.center() + vec2(-1.5, 5.0), tick.center() + vec2(7.0, -5.0)], Stroke::new(3.0, crate::ui::INK));
            } else {
                p.rect_stroke(tick, 8.0, Stroke::new(2.0, pal.muted), eframe::egui::StrokeKind::Inside);
            }
            text(&p, pos2(row.left() + 56.0, row.top() + 11.0), Align2::LEFT_TOP, label, 16.0, true, pal.text, width - 70.0);
            text(&p, pos2(row.left() + 56.0, row.top() + 34.0), Align2::LEFT_TOP, detail, 13.5, false, pal.muted, width - 70.0);
            if resp.has_focus() {
                self.ux.ring(ui, row, 18.0);
            }
            if resp.clicked() {
                *on = !*on;
            }
            y += 74.0;
        }
        let go = Rect::from_min_size(pos2(x, y + 8.0), vec2(width, 50.0));
        let mut keep = true;
        if self.ux.button(ui, go, Id::unique("installer"), tr!("Installer"), Kind::Primary) {
            match install(setup.startup, setup.desktop).and_then(|()| launch_installed().map_err(|e| e.to_string())) {
                Ok(()) => {
                    self.cfg.install_asked = true;
                    self.save();
                    self.leave();
                    keep = false;
                }
                Err(e) => setup.failed = Some(tr!("Installation impossible : {0}", e)),
            }
        }
        let later = Rect::from_min_size(pos2(x, go.bottom() + 12.0), vec2(width, 44.0));
        if self.ux.button(ui, later, Id::unique("sans installer"), tr!("Continuer sans installer"), Kind::Plain) {
            self.cfg.install_asked = true;
            self.save();
            keep = false;
        }
        if let Some(why) = &setup.failed {
            paragraph(&p, pos2(x, later.bottom() + 12.0), why, 14.0, true, crate::ui::CORAL, width, 2);
        } else {
            text(&p, pos2(x, later.bottom() + 14.0), Align2::LEFT_TOP, &home().display().to_string(), 13.0, false, pal.muted.gamma_multiply(0.8), width);
        }
        if keep {
            self.setup = Some(setup);
            // Au clavier ou à la manette, le focus part d'« Installer » : les cases sont déjà bien réglées.
            if self.ux.last.is_none() && self.ux.refocus.is_none() {
                self.ux.refocus = Some(Id::unique("installer"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn uninstalling_never_touches_the_games() {
        let dir = std::env::temp_dir().join(format!("decompii-effacer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let kept = ["jeux/zelda.iso", "captures/Zelda/1.jpg", "sauvegardes/avant.zip", "moteurs/a/jeux/x.3ds", "autre.txt"];
        let gone = ["config.json", "images/1.png", "moteurs/b/b.exe"];
        for file in kept.iter().chain(&gone) {
            fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
            fs::write(dir.join(file), "x").unwrap();
        }
        os::erase(&ours(&dir));
        assert!(kept.iter().all(|f| dir.join(f).exists()) && !gone.iter().any(|f| dir.join(f).exists()));
        // Rien au joueur : le dossier part en entier.
        let alone = dir.join("seul");
        fs::create_dir_all(alone.join("moteurs/b")).unwrap();
        fs::write(alone.join("config.json"), "x").unwrap();
        os::erase(&ours(&alone));
        assert!(!alone.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
