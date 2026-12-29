//! La fiche d'un jeu : jouer, mods, favori, inviter.
use crate::{
    App,
    library::Game,
    screens::record,
    ui::{self, Kind, gradient, paragraph, text},
};
use eframe::egui::{Align2, Context, Id, Painter, Pos2, Rect, Ui, pos2, vec2};
use std::{path::Path, time::Duration};

pub fn open_folder(path: &Path) -> std::io::Result<()> {
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    crate::engines::quiet(opener).arg(path).spawn().map(drop)
}

/// Boutons posés à la suite, avec retour à la ligne.
pub struct Flow {
    pub at: Pos2,
    pub left: f32,
    pub width: f32,
}

impl Flow {
    pub fn button(&mut self, app: &mut App, ui: &Ui, id: Id, label: &str, kind: Kind) -> bool {
        let w = (ui::breadth(label) * 8.6 + 44.0).clamp(100.0, self.width);
        if self.at.x + w > self.left + self.width {
            self.at = pos2(self.left, self.at.y + 52.0);
        }
        let r = Rect::from_min_size(self.at, vec2(w, 42.0));
        self.at.x += w + 12.0;
        app.ux.button(ui, r, id, label, kind)
    }
}

pub fn progress_bar(p: &Painter, at: Pos2, width: f32, share: Option<f32>, label: &str, pal: &ui::Pal) {
    let bar = Rect::from_min_size(at, vec2(width, 14.0));
    p.rect_filled(bar, 7.0, pal.bg[0].lerp_to_gamma(pal.text, 0.1));
    let full = match share {
        Some(s) => bar.with_max_x(bar.left() + width * s.clamp(0.03, 1.0)),
        // Durée inconnue : un segment qui va et vient.
        None => {
            let t = (p.ctx().input(|i| i.time) as f32 * 1.4).sin() * 0.5 + 0.5;
            Rect::from_min_size(pos2(bar.left() + t * width * 0.75, bar.top()), vec2(width * 0.25, 14.0))
        }
    };
    p.rect_filled(full, 7.0, pal.second);
    text(p, bar.left_bottom() + vec2(0.0, 8.0), Align2::LEFT_TOP, label, 14.0, true, pal.text, width);
}

impl App {
    pub fn open_sheet(&mut self, game: &Game) {
        (self.sheet, self.confirm) = (Some(game.key.clone()), None);
        self.built = game.engine.is_built(game);
        self.want_disc(game); // prêt quand le boîtier s'ouvrira
    }

    pub fn show_sheet(&mut self, ctx: &Context) {
        let Some(key) = self.sheet.clone() else { return };
        // Deux fenêtres se disputeraient le curseur : la fiche revient quand le menu rapide se ferme.
        #[cfg(not(target_os = "android"))]
        if self.quick_menu || self.links.is_some() {
            return;
        }
        let games = self.games.clone();
        let Some(game) = games.iter().find(|g| g.key == key) else {
            self.sheet = None;
            return;
        };
        // Le focus doit aller au premier bouton de la fiche, pas rester sur la tuile en dessous.
        (self.ux.first, self.ux.last) = (None, None);
        if ui::popup(ctx, "fiche", vec2(900.0, 452.0), 130, self.upper, |ui, rect| self.sheet_content(ui, rect, game)) {
            self.back();
        } else if self.sheet.is_some() && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }

    fn sheet_content(&mut self, ui: &mut Ui, rect: Rect, game: &Game) {
        let (pal, engine) = (self.ux.pal, game.engine);
        let painter = ui.painter().clone();
        self.ux.shadow(&painter, rect, 32.0, 24);
        gradient(&painter, rect, 32.0, [pal.plate[1], pal.bg[0]]);
        let art = Rect::from_min_size(rect.min + vec2(28.0, 28.0), vec2(300.0, rect.height() - 56.0));
        self.artwork(&painter, art, 24.0, game);

        let x = art.right() + 30.0;
        let width = rect.right() - x - 28.0;
        let title = paragraph(&painter, pos2(x, rect.top() + 30.0), &game.title, 28.0, true, pal.text, width, 2);
        let line = if engine.is_steam() { engine.console.into() } else { engine.console.to_string() };
        let line = text(&painter, title.left_bottom() + vec2(0.0, 6.0), Align2::LEFT_TOP, &line, 16.0, true, pal.ink(pal.second), width);
        let stat = self.cfg.stats.get(&game.key).copied().unwrap_or_default();
        let played = match chrono::DateTime::from_timestamp(stat.last, 0).filter(|_| stat.last > 0) {
            Some(d) => tr!("{0}  ·  dernière partie le {1}", record(stat.secs, stat.done, stat.total), d.with_timezone(&chrono::Local).format(tr!("%d/%m/%Y"))),
            None => tr!("Jamais lancé depuis Decompii").into(),
        };
        let line = text(&painter, line.left_bottom() + vec2(0.0, 8.0), Align2::LEFT_TOP, &played, 14.0, false, pal.muted, width);
        let note_at = line.left_bottom() + vec2(0.0, 14.0);

        let mut flow = Flow { at: pos2(x, rect.top() + 236.0), left: x, width };
        let mut button = |app: &mut App, name: &str, label: &str, kind: Kind| flow.button(app, ui, Id::unique(("fiche", &game.key, name)), label, kind);

        let mut note = String::new();
        let installed = self.cfg.engines.get(engine.id).cloned();
        let here = self.running.as_ref().filter(|r| r.key == game.key).map(|r| (r.progress.clone(), r.stopped));
        let fresh = self.running.as_ref().is_some_and(|r| r.since.elapsed() > Duration::from_secs(1));
        match (&installed, here) {
            // shortcut: Steam ne dit pas quel programme est le jeu, donc rien à arrêter d'ici ; le chercher dans son dossier si cela manque.
            (_, Some((p, _))) if p.playing && engine.is_steam() => note = tr!("Partie en cours. Quitte le jeu depuis son propre menu.").into(),
            (_, Some((p, asked))) if p.playing => {
                let doomed = format!("partie:{}", game.key);
                if let Some(asked) = asked {
                    note = tr!("Le jeu se ferme…").into();
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                    if asked.elapsed() > Duration::from_secs(5) {
                        note = tr!("Le jeu ne se ferme pas. Forcer l'arrêt perd ce qui n'est pas sauvegardé.").into();
                        if button(self, "forcer", tr!("Forcer l'arrêt"), Kind::Plain) {
                            self.stop(true);
                        }
                    }
                } else if self.confirm.as_ref() == Some(&doomed) {
                    note = tr!("Arrêter {0} ? Ce que tu n'as pas sauvegardé dans le jeu sera perdu.", game.title);
                    self.ux.spoken = note.clone();
                    // « Annuler » prend le curseur : un double appui n'arrête rien.
                    if button(self, "arrêter", tr!("Annuler"), Kind::Plain) {
                        self.confirm = None;
                    }
                    if button(self, "confirmer", tr!("Arrêter le jeu"), Kind::Primary) {
                        self.confirm = None;
                        self.stop(false);
                    }
                } else {
                    note = tr!("Partie en cours.").into();
                    #[cfg(target_os = "android")]
                    if button(self, "reprendre", tr!("Reprendre"), Kind::Primary) {
                        crate::android::call("reprendre", &[]);
                    }
                    if button(self, "finir", tr!("Arrêter le jeu"), Kind::Plain) {
                        self.confirm = Some(doomed);
                    }
                }
            }
            (_, Some((p, stopped))) => {
                let label = match p.share {
                    _ if stopped.is_some() => tr!("Arrêt…").to_string(),
                    Some(s) => format!("{}  {:.0} %", p.label, s * 100.0),
                    None => format!("{}…", p.label),
                };
                let label = [Some(label), self.remaining(&game.key)].into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
                progress_bar(&painter, note_at, width, p.share, &label, &pal);
                // Le bouton vient de remplacer « Jouer » sous le curseur : un double appui ne doit pas tout arrêter.
                if button(self, "arrêter", if engine.is_steam() { tr!("Ne plus attendre") } else { tr!("Arrêter la préparation") }, Kind::Plain) && fresh {
                    self.stop(true);
                }
            }
            _ if engine.is_steam() => {
                if button(self, "jouer", tr!("Jouer"), Kind::Primary) {
                    self.launch(game);
                }
            }
            (None, _) if let Some(&share) = self.installs.get(engine.id) => {
                let some = share > 0.0 && share < 1.0;
                let label = if some { tr!("Téléchargement  {0} %", format!("{:.0}", share * 100.0)) } else { tr!("Installation…").into() };
                progress_bar(&painter, note_at, width, some.then_some(share), &label, &pal);
            }
            (None, _) => {
                note = tr!("{0} fait tourner ce jeu sans émulateur. Installe-le une fois pour tous tes jeux {1}.", engine.id, engine.console);
                if button(self, "moteur", &tr!("Installer {0}", engine.id), Kind::Primary) {
                    // D'ici même ; sa page n'explique que ce qui l'en empêche.
                    match self.releases.get(engine.id).cloned().flatten() {
                        Some(Ok(rel)) if self.missing.get(engine.id).is_none_or(Vec::is_empty) => self.install(engine, rel),
                        _ => return self.open_drawer(crate::screens::ENGINES_DRAWER, None),
                    }
                }
            }
            _ if game.encrypted => note = tr!("Cette ROM est chiffrée : il faut ta copie déchiffrée pour la traduire.").into(),
            (Some(i), _) => {
                if !self.built {
                    note = if cfg!(target_os = "android") {
                        tr!("Premier lancement : le code du jeu est traduit puis compilé pour cette console, en quelques minutes. Les suivants sont immédiats.").into()
                    } else {
                        tr!("Premier lancement : le code du jeu est traduit puis compilé pour ton PC, en quelques minutes. Les suivants sont immédiats.").into()
                    };
                } else if engine.id == "dolnative" && self.cfg.built.get(&game.key).is_some_and(|v| *v != i.version) {
                    note = tr!("Le moteur est passé en {0} : le jeu sera recompilé à ce lancement.", i.version);
                }
                #[cfg(windows)]
                if let Some(step) = self.build_of(&game.key).filter(|_| !engine.is_n64()) {
                    note = tr!("En train d'être compilé en arrière-plan ({0}). Lance-le : il s'ouvrira dès qu'il est prêt.", step);
                }
                if game.packed {
                    note = tr!("Archivé : ta copie se restaure d'abord, puis le jeu s'ouvre.").into();
                }
                if button(self, "jouer", tr!("Jouer"), Kind::Primary) {
                    self.launch(game);
                }
            }
        }
        if !cfg!(target_os = "android") && installed.is_some() && button(self, "mods", tr!("Mods"), Kind::Plain) {
            return self.open_mods(game);
        }
        let liked = self.cfg.favourites.contains(&game.key);
        if button(self, "favori", if liked { tr!("Retirer des favoris") } else { tr!("Ajouter aux favoris") }, Kind::Plain) {
            self.toggle_favourite(&game.key);
        }
        if let Some(dir) = if engine.is_steam() { Some(&*game.rom) } else { game.rom.parent() }
            && cfg!(not(target_os = "android"))
            && button(self, "dossier", tr!("Ouvrir le dossier"), Kind::Plain)
            && let Err(e) = open_folder(dir)
        {
            self.toast(tr!("Dossier inaccessible : {0}", e));
        }
        if stat.last > 0 && !engine.is_steam() && button(self, "journal", tr!("Voir le journal"), Kind::Plain) {
            let log = self.log_of(&game.key);
            // Sans ce test, l'Explorateur ouvrirait un autre dossier.
            if !log.is_file() {
                self.toast(tr!("Pas de journal : relance d'abord le jeu"));
            } else {
                #[cfg(target_os = "android")]
                {
                    let words = String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                    let lines: Vec<&str> = words.lines().collect();
                    crate::android::call("montrer", &[&game.title, &lines[lines.len().saturating_sub(200)..].join("\n")]);
                }
                #[cfg(not(target_os = "android"))]
                if let Err(e) = open_folder(&log) {
                    self.toast(tr!("Journal inaccessible : {0}", e));
                }
            }
        }
        let feats = self.cfg.retro.games.get(&game.key).map_or(stat.total, |l| l.total.max(stat.total));
        if feats > 0 && crate::profile::earns(engine.id) && button(self, "succès", &tr!("Succès {0}/{1}", stat.done, feats), Kind::Plain) {
            return self.open_feats(Some(game));
        }
        #[cfg(not(target_os = "android"))]
        if stat.last > 0 && button(self, "captures", tr!("Captures"), Kind::Plain) {
            return self.open_captures(Some(game));
        }
        // shortcut: trois amis au plus tiennent sur la fiche ; passer à une liste si cela gêne.
        for (id, friend) in self.social.friends().into_iter().filter(|(_, f)| f.online()).take(3) {
            if button(self, &id.to_string(), &tr!("Inviter {0}", friend.name), Kind::Plain) {
                self.social.invite(id, game.title.clone(), self.rt.handle());
            }
        }
        paragraph(&painter, note_at, &note, 14.0, false, pal.muted, width, 4);
    }
}
