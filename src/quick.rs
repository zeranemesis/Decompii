//! Le menu rapide : Select + Start tenus le font venir par-dessus le jeu, sans clavier ni souris.
use crate::{App, ui, window};
use eframe::egui::{Align2, Context, Id, Rect, pos2, vec2};

impl App {
    pub fn close_quick(&mut self) -> bool {
        std::mem::take(&mut self.quick_menu)
    }

    pub fn show_quick(&mut self, ctx: &Context) {
        if !self.quick_menu {
            return;
        }
        let game = self.running.as_ref().map(|r| (r.title.clone(), r.pid));
        let shoots = self.running.as_ref().is_some_and(|r| r.progress.playing && r.pid != 0);
        (self.ux.first, self.ux.last) = (None, None);
        let (mut close, mut links) = (false, false);
        let beside = ui::popup(ctx, "menu rapide", vec2(640.0, 412.0), 150, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let title = game.as_ref().map_or_else(|| "Decompii".to_string(), |(t, _)| t.clone());
            let top = ui::text(&p, rect.min + vec2(32.0, 26.0), Align2::LEFT_TOP, &title, 26.0, true, pal.text, 576.0);
            let pads = self.charges.iter().map(|c| format!("{}  {} %", if c.player == 0 { tr!("Batterie").to_string() } else { crate::battery::player(c.player) }, c.percent)).collect::<Vec<_>>().join("   ·   ");
            let line = if pads.is_empty() { tr!("Select + Start, tenus : ce menu, de partout").to_string() } else { pads };
            self.ux.spoken = format!("{title}. {line}");
            ui::text(&p, top.left_bottom() + vec2(0.0, 8.0), Align2::LEFT_TOP, &line, 15.0, false, pal.muted, 576.0);
            let slot = |row: f32, i: f32| Rect::from_min_size(pos2(rect.left() + 32.0 + i * 196.0, rect.top() + 120.0 + row * 70.0), vec2(184.0, 50.0));
            if let Some((_, pid)) = game {
                if self.ux.button(ui, slot(0.0, 0.0), Id::unique("rapide reprendre"), tr!("Reprendre"), ui::Kind::Primary) {
                    close = true;
                    #[cfg(windows)]
                    if !window::bring_front(pid) {
                        self.toast(tr!("La fenêtre du jeu est introuvable"));
                    }
                    // Decompii s'efface : le bureau rend la main au jeu.
                    #[cfg(not(windows))]
                    {
                        let _ = pid;
                        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(true));
                    }
                }
                if self.ux.button(ui, slot(0.0, 1.0), Id::unique("rapide quitter"), tr!("Quitter le jeu"), ui::Kind::Plain) {
                    close = true;
                    self.stop(false);
                }
            }
            if self.ux.button(ui, slot(0.0, if game.is_some() { 2.0 } else { 0.0 }), Id::unique("rapide decompii"), "Decompii", ui::Kind::Plain) {
                close = true;
            }
            if self.ux.button(ui, slot(3.0, 0.0).with_max_x(slot(3.0, 2.0).right()), Id::unique("rapide connexions"), tr!("Wi-Fi, Bluetooth et son"), ui::Kind::Plain) {
                (close, links) = (true, true);
            }
            for (i, (up, label)) in [(false, tr!("Volume −")), (true, tr!("Volume +"))].into_iter().enumerate() {
                if self.ux.button(ui, slot(2.0, i as f32), Id::unique(("rapide volume", i)), label, ui::Kind::Plain) {
                    window::volume(up);
                }
            }
            if shoots && self.ux.button(ui, slot(2.0, 2.0), Id::unique("rapide capture"), tr!("Capture"), ui::Kind::Plain) {
                self.shoot(false);
            }
            for (i, (what, label)) in [(window::Power::Sleep, tr!("Veille")), (window::Power::Off, tr!("Éteindre le PC")), (window::Power::Restart, tr!("Redémarrer"))].into_iter().enumerate() {
                if self.ux.button(ui, slot(1.0, i as f32), Id::unique(("rapide pc", i)), label, ui::Kind::Plain) {
                    close = true;
                    // Le jeu reste ouvert pendant la veille ; pour éteindre, Windows le prie de se fermer.
                    if let Err(e) = window::power(what) {
                        self.toast(tr!("Impossible : {0}", e));
                    }
                }
            }
        });
        if beside || close {
            self.quick_menu = false;
            if links {
                self.open_links();
            }
        } else if self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }
}
