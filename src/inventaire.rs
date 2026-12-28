//! L'inventaire du pass : tout ce que le joueur a gagné ou acheté, rangé par sorte, et mis d'ici.
use crate::{App, gacha, pass, style, ui};
use eframe::egui::{Align2, Id, Rect, Ui, pos2, vec2};

impl App {
    pub fn inventory_screen(&mut self, ui: &mut Ui, space: Rect) {
        let pal = self.ux.pal;
        let mine: Vec<style::Theme> = style::shop_themes().into_iter().filter(|t| self.cfg.pass.bought(&t.name)).collect();
        let pins: Vec<usize> = self.cfg.pass.badges.keys().copied().collect();
        self.ux.first = Some(match (mine.first(), pins.first()) {
            (Some(_), _) => Id::unique(("inventaire", 0usize)),
            (_, Some(n)) => Id::unique(("badge", *n)),
            _ => Id::unique("vers la boutique"),
        });
        let mut y = space.top();
        let head = |ui: &Ui, y: &mut f32, name: &str, count: String| {
            let r = ui::text(ui.painter(), pos2(space.left() + 4.0, *y + 14.0), Align2::LEFT_CENTER, name, 19.0, true, pal.text, 420.0);
            ui::text(ui.painter(), r.right_center() + vec2(12.0, 1.0), Align2::LEFT_CENTER, &count, 14.0, true, pal.muted, 120.0);
            *y += 36.0;
        };

        head(ui, &mut y, tr!("Thèmes"), format!("{} / {}", mine.len(), style::shop_themes().len()));
        if mine.is_empty() && self.empty_shelf(ui, space, &mut y, tr!("Les thèmes achetés à la boutique arrivent ici."), "vers la boutique", tr!("Boutique")) {
            self.shop = 1;
        }
        let chosen = self.gallery(space, &mut y, mine.len(), 4, 150.0, |app, r, i| {
            let on = app.worn_theme(&mine[i]);
            let note = if on { tr!("Porté") } else { tr!("Acheté") };
            app.poster(ui, r, Id::unique(("inventaire", i)), &mine[i], on, &(note.into(), ui::GREEN))
        });
        if let Some(i) = chosen {
            self.wear_theme(mine[i].clone());
        }

        y += 8.0;
        head(ui, &mut y, tr!("Badges"), format!("{} / {}", pins.len(), gacha::ALL));
        if pins.is_empty() && self.empty_shelf(ui, space, &mut y, tr!("Les badges gagnés dans la machine à capsules arrivent ici."), "vers la machine", tr!("Badges")) {
            self.shop = 2;
        }
        self.gallery(space, &mut y, pins.len(), 10, 104.0, |app, r, i| {
            app.badge_cell(ui, r, pins[i]);
            false
        });

        y += 8.0;
        let mut at = pos2(space.left(), y);
        self.decorate(ui, &mut at, space.width(), true);
        ui.allocate_space(vec2(1.0, at.y - space.top()));
    }

    /// Un rayon vide dit d'où viennent ses objets, avec le chemin. Rend l'appui.
    fn empty_shelf(&mut self, ui: &Ui, space: Rect, y: &mut f32, why: &str, id: &str, door: &str) -> bool {
        let r = Rect::from_min_size(pos2(space.left(), *y), vec2(space.width(), 60.0));
        *y += 68.0;
        ui::gradient(ui.painter(), r, 18.0, self.ux.pal.plate);
        pass::star(ui.painter(), r.left_center() + vec2(28.0, 0.0), 11.0, 0.0, self.ux.pal.muted);
        ui::text(ui.painter(), r.left_center() + vec2(52.0, 0.0), Align2::LEFT_CENTER, why, 14.0, false, self.ux.pal.text, r.width() - 260.0);
        self.ux.button(ui, Rect::from_min_max(pos2(r.right() - 190.0, r.top() + 11.0), r.max - vec2(12.0, 11.0)), Id::unique(id), door, ui::Kind::Plain)
    }
}
