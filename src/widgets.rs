//! Les widgets de l'accueil : de petites fenêtres d'information que le joueur choisit et range.
use crate::{
    App, Tab, battery,
    library::Game,
    ui::{self, AMBER, CORAL, GREEN, TEAL, gradient, text},
};
use eframe::egui::{Align2, Color32, Id, Rect, Ui, pos2, vec2};

/// Chaque widget : son nom dans la configuration, et celui qu'on lit.
pub const WIDGETS: [(&str, &str); 7] = [
    ("horloge", later!("Horloge")),
    ("batteries", later!("Batteries")),
    ("musique", later!("Musique")),
    ("temps", later!("Temps de jeu")),
    ("succes", later!("Succès")),
    ("amis", later!("Amis")),
    ("stockage", later!("Stockage")),
];

/// Ceux d'un premier démarrage.
pub fn default() -> Vec<String> {
    ["horloge", "batteries", "musique", "temps"].map(String::from).to_vec()
}

const DAYS: [&str; 7] = [later!("lundi"), later!("mardi"), later!("mercredi"), later!("jeudi"), later!("vendredi"), later!("samedi"), later!("dimanche")];

/// Le temps de tous les jeux, et le rang du plus joué avec le sien.
fn playtime<'a>(keys: impl Iterator<Item = &'a str>, stats: &std::collections::BTreeMap<String, crate::library::Stat>) -> (u64, Option<(usize, u64)>) {
    let secs: Vec<u64> = keys.map(|k| stats.get(k).map_or(0, |s| s.secs)).collect();
    let best = secs.iter().copied().enumerate().filter(|(_, s)| *s > 0).max_by_key(|(_, s)| *s);
    (secs.iter().sum(), best)
}

impl App {
    /// Un widget : une plaque, son titre en petit, ce qu'il montre ; un clic mène à l'écran qui en dit plus.
    pub fn widget_tile(&mut self, ui: &Ui, rect: Rect, games: &[Game], id: &'static str) {
        let name = WIDGETS.iter().find(|w| w.0 == id).map_or(id, |w| crate::langue::t(w.1));
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("widget", id)), name);
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        gradient(&p, r, 22.0, pal.plate);
        text(&p, r.left_top() + vec2(18.0, 14.0), Align2::LEFT_TOP, name, 13.0, true, pal.muted, r.width() - 36.0);
        let body = r.shrink2(vec2(18.0, 14.0)).with_min_y(r.top() + 38.0);
        let big = |s: &str, color: Color32| text(&p, body.left_top(), Align2::LEFT_TOP, s, 30.0, true, color, body.width());
        let line = |y: f32, s: &str, color: Color32| text(&p, pos2(body.left(), y), Align2::LEFT_TOP, s, 14.0, false, color, body.width());
        match id {
            "horloge" => {
                let now = chrono::Local::now();
                use chrono::Datelike;
                let day = crate::langue::t(DAYS[now.weekday().num_days_from_monday() as usize]);
                big(&now.format("%H:%M").to_string(), pal.text);
                line(body.top() + 44.0, &format!("{day} {}", now.format("%d/%m/%Y")), pal.muted);
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            }
            "batteries" if self.charges.is_empty() => {
                line(body.top() + 4.0, tr!("Aucune batterie à afficher"), pal.muted);
            }
            "batteries" => {
                for (i, c) in self.charges.iter().take(4).enumerate() {
                    let y = body.top() + 4.0 + i as f32 * 22.0;
                    let who = if c.player == 0 { tr!("Appareil").to_string() } else { battery::player(c.player) };
                    text(&p, pos2(body.left(), y), Align2::LEFT_TOP, &who, 14.0, true, pal.text, 70.0);
                    let bar = Rect::from_min_size(pos2(body.left() + 76.0, y + 3.0), vec2(body.width() - 136.0, 11.0));
                    p.rect_filled(bar, 5.0, pal.text.gamma_multiply(0.15));
                    p.rect_filled(bar.with_max_x(bar.left() + bar.width() * c.percent as f32 / 100.0), 5.0, battery::color(c));
                    let mark = format!("{} %{}", c.percent, if c.charging { " ⚡" } else { "" });
                    text(&p, pos2(body.right(), y), Align2::RIGHT_TOP, &mark, 14.0, true, pal.text, 56.0);
                }
            }
            "musique" => match self.now_playing() {
                Some(song) => {
                    ui::icon(&p, body.left_top() + vec2(10.0, 14.0), 9.0, ui::Icon::Note, pal.ink(pal.second));
                    text(&p, body.left_top() + vec2(30.0, 2.0), Align2::LEFT_TOP, &song, 17.0, true, pal.text, body.width() - 30.0);
                    let hint = if self.music_paused() { tr!("En pause  ·  appuie pour reprendre") } else { tr!("Appuie pour mettre en pause") };
                    line(body.top() + 34.0, hint, pal.muted);
                }
                None => {
                    big("♪", pal.muted);
                    line(body.top() + 44.0, tr!("Rien en cours  ·  ouvrir le juke-box"), pal.muted);
                }
            },
            "temps" => {
                let (total, best) = playtime(games.iter().map(|g| g.key.as_str()), &self.cfg.stats);
                big(&crate::screens::duration(total), pal.text);
                if let Some((i, secs)) = best {
                    line(body.top() + 44.0, &tr!("Le plus joué : {0} ({1})", games[i].title, crate::screens::duration(secs)), pal.muted);
                }
            }
            "succes" => {
                let (done, all) = games.iter().filter_map(|g| self.cfg.stats.get(&g.key)).fold((0, 0), |(d, a), s| (d + s.done, a + s.total));
                big(&format!("{done} / {all}"), if all > 0 && done == all { AMBER } else { pal.text });
                let bar = Rect::from_min_size(pos2(body.left(), body.top() + 50.0), vec2(body.width(), 10.0));
                p.rect_filled(bar, 5.0, pal.text.gamma_multiply(0.15));
                if all > 0 {
                    p.rect_filled(bar.with_max_x(bar.left() + bar.width() * done as f32 / all as f32), 5.0, AMBER);
                }
                line(body.top() + 66.0, tr!("succès RetroAchievements"), pal.muted);
            }
            "amis" => {
                let friends = self.social.friends();
                let online: Vec<_> = friends.iter().filter(|(_, f)| f.online()).collect();
                big(&online.len().to_string(), if online.is_empty() { pal.muted } else { TEAL });
                for (i, (id, f)) in online.iter().take(6).enumerate() {
                    self.portrait(&p, pos2(body.left() + 80.0 + i as f32 * 34.0, body.top() + 18.0), 15.0, id.as_bytes(), f.mii.as_deref(), false);
                }
                line(body.top() + 44.0, if online.is_empty() { tr!("Personne en ligne") } else { tr!("en ligne") }, pal.muted);
            }
            "stockage" => self.storage_widget(&p, body),
            _ => {}
        }
        if focus {
            self.ux.ring(ui, r, 22.0);
        }
        if clicked {
            match id {
                "musique" if self.now_playing().is_some() => self.toggle_music(),
                "musique" => self.switch(Tab::Music),
                "amis" => self.switch(Tab::Friends),
                "stockage" => self.switch(Tab::Storage),
                "batteries" => self.switch(Tab::Settings),
                _ => self.switch(Tab::Games),
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn storage_widget(&self, p: &eframe::egui::Painter, body: Rect) {
        let pal = self.ux.pal;
        let dir = self.cfg.games_dir(&self.dir);
        let disks = crate::storage::disks(std::iter::once(dir.as_path()));
        let Some(disk) = disks.first() else {
            text(p, body.left_top(), Align2::LEFT_TOP, tr!("Espace libre inconnu"), 14.0, false, pal.muted, body.width());
            return;
        };
        let used = 1.0 - disk.free as f32 / disk.total.max(1) as f32;
        text(p, body.left_top(), Align2::LEFT_TOP, &tr!("{0} Go libres", disk.free >> 30), 30.0, true, pal.text, body.width());
        let bar = Rect::from_min_size(pos2(body.left(), body.top() + 50.0), vec2(body.width(), 10.0));
        p.rect_filled(bar, 5.0, pal.text.gamma_multiply(0.15));
        p.rect_filled(bar.with_max_x(bar.left() + bar.width() * used), 5.0, if used > 0.9 { CORAL } else { GREEN });
        text(p, pos2(body.left(), body.top() + 66.0), Align2::LEFT_TOP, &tr!("sur {0} Go, disque {1}", disk.total >> 30, disk.name), 14.0, false, pal.muted, body.width());
    }

    // shortcut: pas d'espace libre sur Android ; l'ajouter via StatFs si le widget y est demandé.
    #[cfg(target_os = "android")]
    fn storage_widget(&self, p: &eframe::egui::Painter, body: Rect) {
        text(p, body.left_top(), Align2::LEFT_TOP, tr!("Espace libre inconnu"), 14.0, false, self.ux.pal.muted, body.width());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_played_game_wins() {
        let stats = [("a", 60), ("b", 3600)].map(|(k, secs)| (k.to_string(), crate::library::Stat { secs, ..Default::default() })).into();
        assert_eq!(playtime(["a", "b", "c"].into_iter(), &stats), (3660, Some((1, 3600))));
        assert_eq!(playtime(["c"].into_iter(), &stats), (0, None));
        assert!(default().iter().all(|d| WIDGETS.iter().any(|w| w.0 == d)));
    }
}
