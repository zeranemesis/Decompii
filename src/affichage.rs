//! Le panneau « Affichage » : la disposition de l'accueil et la taille de ses tuiles, à un appui de l'accueil.
use crate::{
    App,
    style::{self, Plan},
    ui::{self, Kind, text},
};
use eframe::egui::{Align2, Context, Id, Rect, Ui, pos2, vec2};

/// Les tailles de jaquettes, de la plus petite à la plus grande.
pub const COVERS: [usize; 3] = [8, 6, 5];

impl App {
    /// Le rang de la disposition du moment dans `style::HOMES`.
    pub fn home_now(&self) -> usize {
        match self.plan() {
            Plan::Grid => 0,
            Plan::Channels => 1,
            Plan::Pages => 2,
            Plan::Cross => 3,
            Plan::Sections => 4,
            Plan::Rail => 5,
        }
    }

    /// Change la disposition que l'on voit : en Big Picture, le défilement est celle d'origine.
    fn set_home(&mut self, i: usize) {
        let style = &mut self.cfg.style;
        if self.cfg.big_picture {
            style.big_grid = i != 5;
        }
        if !self.cfg.big_picture || i != 5 {
            (style.plan, style.classic, style.rail) = style::HOMES[i];
        }
        (self.folder_open, self.grid_focus, self.grid_snap) = (None, None, true);
        self.save();
    }

    pub fn size_covers(&mut self, bigger: bool) {
        let now = COVERS.iter().position(|c| *c == self.cfg.style.covers).unwrap_or(1);
        self.cfg.style.covers = COVERS[if bigger { (now + 1).min(COVERS.len() - 1) } else { now.saturating_sub(1) }];
        self.save();
    }

    /// « − » et « + », côte à côte : rend vrai pour plus grand.
    pub fn sizer(&mut self, ui: &Ui, at: eframe::egui::Pos2, name: &str, height: f32) -> Option<bool> {
        let mut chosen = None;
        for (i, (sign, label, bigger)) in [("−", tr!("Plus petit"), false), ("+", tr!("Plus grand"), true)].into_iter().enumerate() {
            let r = Rect::from_min_size(at + vec2(i as f32 * 60.0, 0.0), vec2(50.0, height));
            if self.ux.sign(ui, r, Id::unique((name, i)), label, sign, Kind::Plain) {
                chosen = Some(bigger);
            }
        }
        chosen
    }

    /// Le bouton qui ouvre le panneau. Le curseur n'y arrive jamais de lui-même.
    pub fn display_button(&mut self, ui: &Ui, r: Rect) {
        let first = self.ux.first;
        if self.ux.button(ui, r, Id::unique("affichage"), tr!("Affichage"), Kind::Plain) {
            self.displaying = true;
        }
        self.ux.first = first;
    }

    pub fn close_display(&mut self) -> bool {
        let open = std::mem::take(&mut self.displaying);
        if open {
            self.ux.refocus = Some(Id::unique("affichage"));
        }
        open
    }

    pub fn show_display(&mut self, ctx: &Context) {
        if !self.displaying {
            return;
        }
        (self.ux.first, self.ux.last) = (None, None);
        if ui::popup(ctx, "panneau affichage", vec2(820.0, 500.0), 130, self.upper, |ui, rect| self.display_panel(ui, rect)) {
            self.close_display();
        } else if self.displaying && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }

    fn display_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let (pal, p, now) = (self.ux.pal, ui.painter().clone(), self.home_now());
        self.ux.shadow(&p, rect, 30.0, 24);
        ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
        let space = rect.shrink(28.0);
        let title = text(&p, space.min, Align2::LEFT_TOP, tr!("Affichage"), 26.0, true, pal.text, space.width());
        let mut y = title.bottom() + 16.0;
        // Le curseur arrive sur la disposition du moment.
        self.ux.first = Some(Id::unique(("disposition", now)));
        if let Some(i) = self.homes(ui, space, &mut y, 146.0, now) {
            self.set_home(i);
            self.close_display();
        }
        let row = Rect::from_min_size(pos2(space.left(), y + 8.0), vec2(space.width(), 44.0));
        let grid = now < 3;
        if grid || now == 4 {
            let label = text(&p, row.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, tr!("Taille"), 17.0, true, pal.text, 180.0);
            if let Some(bigger) = self.sizer(ui, pos2(label.right() + 18.0, row.top()), "taille affichage", row.height()) {
                if grid { self.zoom(bigger) } else { self.size_covers(bigger) }
            }
        }
        let wide = 230.0;
        if self.ux.button(ui, Rect::from_min_size(pos2(row.right() - 150.0, row.top()), vec2(150.0, row.height())), Id::unique("fermer affichage"), tr!("Fermer"), Kind::Plain) {
            self.close_display();
        }
        if self.ux.button(ui, Rect::from_min_size(pos2(row.right() - 160.0 - wide, row.top()), vec2(wide, row.height())), Id::unique("tout affichage"), tr!("Tous les réglages"), Kind::Plain) {
            self.displaying = false;
            self.switch(crate::Tab::Settings);
            (self.styling, self.style_page) = (true, 3);
        }
    }
}
