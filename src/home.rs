//! « Personnaliser l'accueil » : ses rubriques, ses widgets et les jeux qu'on y veut, sur une seule page.
//! Les jeux choisis sont les favoris : ils forment la rubrique Favoris de l'accueil.
use crate::{App, ui::{Kind, gradient, text}};
use eframe::egui::{Align2, Color32, Id, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

impl App {
    pub fn open_home_edit(&mut self) {
        self.home_editing = true;
        self.ux.refocus = None;
        self.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }

    pub fn close_home_edit(&mut self) -> bool {
        let open = std::mem::take(&mut self.home_editing);
        if open {
            self.ux.refocus = Some(Id::unique(("action", crate::langue::t(EDIT))));
        }
        open
    }

    pub fn home_editor(&mut self, ui: &mut Ui, space: Rect) {
        let (pal, before) = (self.ux.pal, (self.cfg.style.clone(), self.cfg.favourites.clone()));
        let p = ui.painter().clone();
        let title = text(&p, space.min + vec2(4.0, 4.0), Align2::LEFT_TOP, tr!("Ton accueil"), 28.0, true, pal.text, space.width());
        let hint = tr!("Choisis ce qui s'y affiche. Ensuite, R ou Y sur l'accueil pour tout ranger dans l'ordre voulu.");
        let mut y = text(&p, title.left_bottom() + vec2(0.0, 6.0), Align2::LEFT_TOP, hint, 15.0, false, pal.muted, space.width()).bottom() + 18.0;
        let kind = |on| if on { Kind::Primary } else { Kind::Plain };
        let step = ((space.width() - 150.0) / 5.0).min(170.0);
        let mut row = |ui: &Ui, label: &str| {
            let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 60.0));
            y += 70.0;
            gradient(ui.painter(), r, 20.0, pal.plate);
            text(ui.painter(), r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, label, 16.0, true, pal.text, 130.0);
            move |i: usize| Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * step, r.center().y - 19.0), vec2(step - 10.0, 38.0))
        };

        let slot = row(ui, tr!("Rubriques"));
        let style = &mut self.cfg.style;
        let parts = [(tr!("Consoles"), &mut style.consoles), ("Big Picture", &mut style.big_picture), (tr!("Récents"), &mut style.recent), (tr!("Favoris"), &mut style.favourites)];
        for (i, (name, on)) in parts.into_iter().enumerate() {
            *on ^= self.ux.button(ui, slot(i), Id::unique(("accueil perso", i)), name, kind(*on));
        }
        if self.ux.button(ui, slot(4), Id::unique("accueil ranger"), tr!("Ranger"), Kind::Plain) {
            self.home_editing = false;
            self.toggle_arranging();
            return;
        }
        for (line, chunk) in crate::widgets::WIDGETS.chunks(5).enumerate() {
            let slot = row(ui, if line == 0 { tr!("Widgets") } else { "" });
            for (i, (id, name)) in chunk.iter().enumerate() {
                let on = self.cfg.style.widgets.iter().any(|w| w == id);
                if self.ux.button(ui, slot(i), Id::unique(("accueil widget", *id)), crate::langue::t(name), kind(on)) {
                    if on { self.cfg.style.widgets.retain(|w| w != id) } else { self.cfg.style.widgets.push(id.to_string()) }
                }
            }
        }

        // Les jeux : un appui les met sur l'accueil, un autre les retire.
        let games = self.games.clone();
        let chosen = games.iter().filter(|g| self.cfg.favourites.contains(&g.key)).count();
        y += 8.0;
        let head = text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &tr!("Jeux sur l'accueil  ·  {0} sur {1}", chosen, games.len()), 20.0, true, pal.text, space.width());
        y = head.bottom() + 4.0;
        y = text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, tr!("Appuie sur un jeu pour le mettre dans Favoris, sur l'accueil ; encore une fois pour l'en retirer."), 14.0, false, pal.muted, space.width()).bottom() + 14.0;
        if games.is_empty() {
            y = text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, tr!("Aucun jeu trouvé pour l'instant"), 15.0, false, pal.muted, space.width()).bottom() + 10.0;
        }
        let (tall, gap) = (150.0, 14.0);
        let mut x = space.left();
        for game in games.iter() {
            let wide = tall * self.ratio(game);
            if x + wide > space.right() && x > space.left() {
                (x, y) = (space.left(), y + tall + 30.0 + gap);
            }
            let r = Rect::from_min_size(pos2(x, y), vec2(wide, tall));
            x += wide + gap;
            let on = self.cfg.favourites.contains(&game.key);
            let resp = self.ux.hit(ui, r, Id::unique(("accueil choix", &game.key)), &self.called(game));
            if resp.clicked() {
                self.toggle_favourite(&game.key);
            }
            if !ui.is_rect_visible(r.expand(30.0)) {
                continue;
            }
            self.artwork(&p, r, 14.0, game);
            if !on {
                p.rect_filled(r, 14.0, Color32::from_black_alpha(140));
            } else {
                p.rect_stroke(r, 14.0, Stroke::new(3.0, pal.ink(pal.second)), StrokeKind::Inside);
                let badge = pos2(r.right() - 16.0, r.top() + 16.0);
                p.circle_filled(badge, 12.0, pal.second);
                // Une coche tracée : la police n'a pas forcément le signe.
                let tick = Stroke::new(2.6, Color32::BLACK);
                p.line_segment([badge + vec2(-5.5, 0.5), badge + vec2(-1.5, 4.5)], tick);
                p.line_segment([badge + vec2(-1.5, 4.5), badge + vec2(5.5, -4.0)], tick);
            }
            if resp.has_focus() {
                self.ux.ring(ui, r, 14.0);
            }
            text(&p, r.left_bottom() + vec2(2.0, 6.0), Align2::LEFT_TOP, &game.title, 13.5, on, if on { pal.text } else { pal.muted }, wide);
        }
        y += tall + 40.0;
        ui.allocate_space(vec2(1.0, y - space.top()));
        if before != (self.cfg.style.clone(), self.cfg.favourites.clone()) {
            self.save();
        }
    }
}

/// Le nom de la tuile qui ouvre cette page, aussi son identifiant (voir `action_tile`).
pub const EDIT: &str = later!("Personnaliser l'accueil");
