//! L'accueil en grille d'icônes, à la manière d'une console : elle défile de côté, se zoome de une à six rangées, garde
//! des cases vides où l'on veut, et range des jeux dans des dossiers (les rubriques du joueur, voir `home.rs`).
use crate::{
    App, Tab,
    engines::ENGINES,
    library::Game,
    screens::Cell,
    style,
    ui::{self, Kind, text},
};
use eframe::egui::{Align2, Color32, Id, Rect, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use std::collections::{HashMap, HashSet};

const GAP: f32 = 12.0;
/// La page qui choisit les jeux et les tuiles de la grille (voir `part_editor`).
pub const PICK: &str = "partie:grille";

/// Une case : une tuile, un jeu, un dossier, ou rien.
fn swap_into(grid: &mut Vec<String>, from: usize, to: usize) {
    let len = grid.len().max(from + 1).max(to + 1);
    grid.resize(len, String::new());
    grid.swap(from, to);
    while grid.last().is_some_and(String::is_empty) {
        grid.pop();
    }
}

impl App {
    /// Les cases dans l'ordre du joueur : un nouveau venu prend la suite, un disparu laisse sa case vide.
    fn grid_slots(&self, games: &[Game]) -> (Vec<String>, HashMap<String, Cell>) {
        let style = &self.cfg.style;
        let mut known: Vec<(String, Cell)> = vec![];
        let mut tile = |c: Cell| {
            if let Some((_, key)) = c.spot(games, Tab::Home) {
                known.push((key, c));
            }
        };
        ENGINES.iter().filter_map(|e| Some(Cell::Update(e, self.update_of(e)?.tag.clone()))).for_each(&mut tile);
        if style.consoles {
            crate::screens::consoles(games).for_each(&mut tile);
        }
        if style.big_picture {
            tile(Cell::BigPicture);
        }
        // Modifier est au-dessus de la grille : la tuile Personnaliser y ferait doublon.
        tile(Cell::AddFolder);
        if self.cfg.engines.len() < ENGINES.len() {
            tile(Cell::ToEngines);
        }
        for (n, s) in style.sections.iter().enumerate() {
            known.push((s.id.clone(), Cell::Folder(n)));
        }
        let foldered: HashSet<&str> = style.sections.iter().flat_map(|s| s.games.iter().map(String::as_str)).collect();
        for (i, g) in games.iter().enumerate().filter(|(_, g)| !foldered.contains(g.key.as_str())) {
            known.push((format!("jeu:{}", g.key), Cell::Game(i)));
        }
        known.retain(|(k, c)| matches!(c, Cell::Update(..)) || !style.hidden.contains(k));
        let mut seen = HashSet::new();
        let mut slots: Vec<String> = style.grid.iter().map(|k| if known.iter().any(|(x, _)| x == k) && seen.insert(k.clone()) { k.clone() } else { String::new() }).collect();
        for (k, _) in &known {
            if !seen.contains(k) {
                slots.push(k.clone());
            }
        }
        while slots.last().is_some_and(String::is_empty) {
            slots.pop();
        }
        (slots, known.into_iter().collect())
    }

    pub fn close_folder(&mut self) -> bool {
        let Some(id) = self.folder_open.take() else { return false };
        self.grid_held = None;
        self.ux.refocus = Some(Id::unique(("dossier", &id)));
        true
    }

    fn zoom(&mut self, bigger: bool) {
        let rows = self.cfg.style.rows.clamp(1, 6);
        self.cfg.style.rows = if bigger { rows.saturating_sub(1).max(1) } else { (rows + 1).min(6) };
        self.grid_snap = true;
        self.save();
    }

    /// Retirer : un dossier se défait (ses jeux reviennent), un jeu sort de son dossier ou de l'accueil.
    fn grid_remove(&mut self, key: &str) {
        if self.cfg.style.sections.iter().any(|s| s.id == key) {
            return self.remove_part(key);
        }
        match self.folder_open.clone() {
            Some(folder) => self.unpin(&format!("{folder}|{key}")),
            None => self.unpin_hidden(key),
        }
    }

    fn unpin_hidden(&mut self, key: &str) {
        if !self.cfg.style.hidden.iter().any(|k| k == key) {
            self.cfg.style.hidden.push(key.to_string());
        }
        self.save();
    }

    /// Pose l'icône tenue dans la case `to` : sur un dossier, un jeu y entre ; ailleurs, les deux cases s'échangent.
    fn place(&mut self, held: &str, to: usize, list: &[String]) {
        let target = list.get(to).cloned().unwrap_or_default();
        let style = &mut self.cfg.style;
        match &self.folder_open {
            Some(folder) => {
                if let Some(s) = style.sections.iter_mut().find(|s| s.id == *folder) {
                    let keys: Vec<String> = s.games.iter().map(|g| format!("jeu:{g}")).collect();
                    if let Some(from) = keys.iter().position(|k| k == held) {
                        let to = to.min(s.games.len() - 1);
                        let game = s.games.remove(from);
                        s.games.insert(to, game);
                    }
                }
            }
            None => {
                if let (Some(game), Some(n)) = (held.strip_prefix("jeu:"), style.sections.iter().position(|s| s.id == target)) {
                    style.sections[n].games.push(game.to_string());
                } else if let Some(from) = list.iter().position(|k| k == held) {
                    let mut grid = list.to_vec();
                    swap_into(&mut grid, from, to);
                    style.grid = grid;
                }
            }
        }
        self.grid_held = None;
        self.save();
    }

    pub fn home_grid(&mut self, ui: &mut Ui, area: Rect, games: &[Game]) {
        let (slots, cells) = self.grid_slots(games);
        if slots != self.cfg.style.grid {
            self.cfg.style.grid = slots.clone();
            self.save();
        }
        let (zoom_out, zoom_in) = ui.input(|i| (i.key_pressed(eframe::egui::Key::Home) || i.key_pressed(eframe::egui::Key::Minus), i.key_pressed(eframe::egui::Key::End) || i.key_pressed(eframe::egui::Key::Plus) || i.key_pressed(eframe::egui::Key::Equals)));
        if zoom_out != zoom_in && !self.ux.was_editing() {
            self.zoom(zoom_in);
        }
        let editing = self.arranging.is_some();
        let folder = self.folder_open.clone().filter(|id| self.cfg.style.sections.iter().any(|s| s.id == *id));
        let list: Vec<String> = match &folder {
            Some(id) => self.cfg.style.sections.iter().find(|s| s.id == *id).map(|s| s.games.iter().map(|g| format!("jeu:{g}")).collect()).unwrap_or_default(),
            None => slots,
        };
        let pal = self.ux.pal;
        let bar = Rect::from_min_size(area.min + vec2(16.0, 10.0), vec2(area.width() - 32.0, 44.0));
        self.grid_bar(ui, bar, folder.as_deref());
        let mut top = bar.bottom() + 14.0;

        // Les widgets choisis, en bandeau au-dessus des icônes ; le curseur arrive pourtant sur la première icône.
        let first = self.ux.first;
        if folder.is_none() && !self.cfg.style.widgets.is_empty() {
            let unit = (area.width() - 32.0 - 5.0 * GAP) / 6.0;
            let mut x = area.left() + 16.0;
            let chosen: Vec<&'static str> = crate::widgets::WIDGETS.iter().filter(|w| self.cfg.style.widgets.iter().any(|c| c == w.0)).map(|w| w.0).collect();
            for id in chosen {
                let span = 1 + self.cfg.style.sizes.get(&format!("widget:{id}")).copied().unwrap_or(1).min(2) as usize;
                let w = unit * span as f32 + GAP * (span - 1) as f32;
                if x + w > area.right() - 16.0 + 1.0 {
                    break; // une seule rangée : le reste attend un widget plus petit
                }
                let r = Rect::from_min_size(pos2(x, top), vec2(w, 132.0));
                self.widget_tile(ui, r, games, id);
                if editing {
                    self.badges(ui, r, &format!("widget:{id}"), true);
                }
                x += w + GAP;
            }
            top += 132.0 + 16.0;
        }
        self.ux.first = first;

        let view = Rect::from_min_max(pos2(area.left() + 16.0, top), area.max - vec2(16.0, 12.0));
        let rows = self.cfg.style.rows.clamp(1, 6) as usize;
        let side = ((view.height() - GAP * (rows - 1) as f32) / rows as f32).min(view.width()).max(40.0);
        let step = side + GAP;
        let shown_cols = ((view.width() + GAP) / step).floor().max(1.0) as usize;
        let used = list.len().div_ceil(rows);
        // En mode édition, deux colonnes libres de plus pour poser une icône plus loin.
        let cols = (used + if editing && folder.is_none() { 2 } else { 0 }).max(shown_cols);
        let most = (cols as f32 * step - GAP - view.width()).max(0.0);

        // La molette, et le doigt ou la souris qui glisse, font défiler.
        let (wheel, dragging, delta, dt) = ui.input(|i| (i.smooth_scroll_delta, i.pointer.is_decidedly_dragging() && i.pointer.primary_down(), i.pointer.delta(), i.stable_dt.min(0.05)));
        if ui.rect_contains_pointer(view) {
            self.grid_goal -= wheel.x + wheel.y;
            if dragging && !editing {
                self.grid_goal -= delta.x;
                self.grid_x = self.grid_goal;
            }
        }

        // Après un zoom, la case du curseur reste en vue dès cette image : hors de vue, egui lâcherait le curseur.
        if std::mem::take(&mut self.grid_snap)
            && let Some(i) = self.grid_focus
        {
            let left = (i / rows) as f32 * step;
            self.grid_goal = self.grid_goal.clamp(left + side - view.width(), left).clamp(0.0, most);
            self.grid_x = self.grid_goal;
        }

        let mut focused: Option<(usize, String)> = None;
        let mut clicked: Option<(usize, String)> = None;
        let grid_x = self.grid_x;
        ui.scope_builder(UiBuilder::new().max_rect(view.expand(8.0)), |ui| {
            ui.set_clip_rect(view.expand(8.0).intersect(ui.clip_rect()));
            for i in 0..cols * rows {
                let (col, row) = (i / rows, i % rows);
                let r = Rect::from_min_size(pos2(view.left() + col as f32 * step - grid_x, view.top() + row as f32 * step), vec2(side, side));
                if r.right() < view.left() - step || r.left() > view.right() + step {
                    continue; // loin de la vue : ni dessin ni curseur
                }
                let key = list.get(i).cloned().unwrap_or_default();
                let p = ui.painter().clone();
                if key.is_empty() {
                    p.rect_filled(r, 18.0, pal.text.gamma_multiply(0.035));
                    if editing {
                        let resp = self.ux.hit(ui, r, Id::unique(("case", i)), tr!("Case libre"));
                        if resp.has_focus() {
                            self.ux.ring(ui, r, 18.0);
                            focused = Some((i, key.clone()));
                        }
                        if resp.clicked() {
                            clicked = Some((i, key.clone()));
                        }
                    }
                    continue;
                }
                let held = self.grid_held.as_deref() == Some(key.as_str());
                self.touched = None;
                match cells.get(&key) {
                    Some(Cell::Game(g)) if folder.is_none() => self.icon_tile(ui, r, &games[*g]),
                    Some(Cell::Folder(n)) => self.folder_tile(ui, r, *n, games),
                    Some(cell) if folder.is_none() => {
                        let cell = match cell {
                            Cell::Console(e, c) => Cell::Console(e, *c),
                            Cell::Update(e, t) => Cell::Update(e, t.clone()),
                            Cell::BigPicture => Cell::BigPicture,
                            Cell::AddFolder => Cell::AddFolder,
                            Cell::ToEngines => Cell::ToEngines,
                            _ => Cell::Customize,
                        };
                        self.cell(ui, r, games, cell, &[]);
                    }
                    _ => {
                        // Dans un dossier : ses jeux.
                        if let Some(game) = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)) {
                            self.icon_tile(ui, r, game);
                        }
                    }
                }
                if held {
                    p.rect_stroke(r.expand(5.0), 22.0, Stroke::new(3.0, pal.second), StrokeKind::Outside);
                }
                if self.grid_follow.as_deref() == Some(key.as_str())
                    && let Some((id, ..)) = self.touched
                {
                    self.ux.refocus = Some(id);
                    self.grid_follow = None;
                    self.grid_snap = true;
                }
                if let Some((_, hit, focus)) = self.touched {
                    if focus {
                        focused = Some((i, key.clone()));
                    }
                    if hit {
                        clicked = Some((i, key.clone()));
                    }
                }
                if editing {
                    self.badges(ui, r, &key, false);
                }
            }
        });

        if focused.is_some() {
            self.grid_focus = focused.as_ref().map(|f| f.0);
        }
        // La vue suit le curseur ; elle glisse jusqu'à sa place.
        if let Some((i, _)) = &focused {
            let left = (i / rows) as f32 * step;
            self.grid_goal = self.grid_goal.clamp(left + side - view.width(), left);
        }
        self.grid_goal = self.grid_goal.clamp(0.0, most);
        let gap = self.grid_goal - self.grid_x;
        self.grid_x += gap * (1.0 - (-dt * 14.0).exp());
        if gap.abs() > 0.5 {
            ui.ctx().request_repaint();
        } else {
            self.grid_x = self.grid_goal;
        }
        if cols > shown_cols {
            // Où l'on est dans la grille : une fine barre en bas.
            let track = Rect::from_min_size(pos2(view.left(), view.bottom() + 2.0), vec2(view.width(), 4.0));
            ui.painter().rect_filled(track, 2.0, pal.text.gamma_multiply(0.08));
            let part = view.width() / (cols as f32 * step);
            let knob = Rect::from_min_size(pos2(track.left() + track.width() * (self.grid_x / (cols as f32 * step)), track.top()), vec2(track.width() * part, 4.0));
            ui.painter().rect_filled(knob, 2.0, pal.accent.gamma_multiply(0.7));
        }

        if editing {
            if let (Some((i, key)), true) = (&focused, ui.input(|i| i.key_pressed(eframe::egui::Key::F))) {
                if !key.is_empty() {
                    let key = key.clone();
                    self.grid_remove(&key);
                    self.ux.refocus = Some(Id::unique(("case", *i)));
                }
            }
            if let Some((i, key)) = clicked {
                match self.grid_held.clone() {
                    Some(held) => {
                        self.place(&held, i, &list);
                        self.grid_follow = Some(held);
                        self.grid_focus = Some(i);
                    }
                    None if !key.is_empty() => self.grid_held = Some(key),
                    None => {}
                }
            }
        } else if let Some((_, key)) = clicked {
            if let Some(game) = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)) {
                self.opened_from = Some(Id::unique(("jeu", &game.key)));
                self.open_sheet(game);
            } else if key.starts_with("rubrique:") {
                self.folder_open = Some(key);
                self.ux.refocus = None;
                (self.grid_x, self.grid_goal) = (0.0, 0.0);
            }
        }
    }

    /// Un jeu dans sa case : sa jaquette recadrée au carré.
    fn icon_tile(&mut self, ui: &Ui, rect: Rect, game: &Game) {
        let id = Id::unique(("jeu", &game.key));
        let (r, _, focus) = self.tile(ui, rect, id, &self.called(game));
        if !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter();
        self.want_cover(game);
        match self.covers.get(&game.key) {
            Some(Some(c)) => ui::picture(p, r, 18.0, c.tex.id(), style::fill(c.tex.resolution_vec2(), r.size()), Color32::WHITE),
            _ => drop(self.artwork(p, r, 18.0, game)),
        }
        if self.cfg.favourites.contains(&game.key) && r.width() > 70.0 {
            let c = r.right_bottom() - vec2(16.0, 16.0);
            p.circle_filled(c, 11.0, Color32::from_black_alpha(150));
            ui::heart(p, c, 5.5, ui::CORAL);
        }
        if focus {
            self.ux.ring(ui, r, 18.0);
        }
    }

    /// Un dossier : sa couleur, ses quatre premiers jeux en vignettes, son nom.
    fn folder_tile(&mut self, ui: &Ui, rect: Rect, n: usize, games: &[Game]) {
        let Some(section) = self.cfg.style.sections.get(n).cloned() else { return };
        let name = if section.name.trim().is_empty() { tr!("Nouveau dossier").to_string() } else { section.name.clone() };
        let (r, _, focus) = self.tile(ui, rect, Id::unique(("dossier", &section.id)), &name);
        let pal = self.ux.pal;
        let tint = self.cfg.style.looks.get(&section.id).and_then(|l| style::tint(l.tint)).unwrap_or(pal.accent);
        let p = ui.painter().clone();
        ui::gradient(&p, r, 18.0, [tint.gamma_multiply(0.55), tint.gamma_multiply(0.3)]);
        // L'onglet du dossier, en haut à gauche.
        p.rect_filled(Rect::from_min_size(r.min + vec2(14.0, -6.0), vec2(r.width() * 0.36, 12.0)), 5.0, tint.gamma_multiply(0.7));
        let inner = r.shrink(r.width() * 0.12);
        let cell = (inner.width() - 6.0) / 2.0;
        let mut shown = 0;
        for key in &section.games {
            let Some(game) = games.iter().find(|g| g.key == *key) else { continue };
            let at = Rect::from_min_size(inner.min + vec2((shown % 2) as f32 * (cell + 6.0), (shown / 2) as f32 * (cell + 6.0) - r.height() * 0.04), vec2(cell, cell));
            self.want_cover(game);
            if let Some(Some(c)) = self.covers.get(&game.key) {
                ui::picture(&p, at, 8.0, c.tex.id(), style::fill(c.tex.resolution_vec2(), at.size()), Color32::WHITE);
            } else {
                p.rect_filled(at, 8.0, Color32::from_white_alpha(30));
            }
            shown += 1;
            if shown == 4 {
                break;
            }
        }
        if r.width() > 80.0 {
            let band = Rect::from_min_max(pos2(r.left(), r.bottom() - 26.0), r.max);
            p.rect_filled(band, eframe::egui::CornerRadius { nw: 0, ne: 0, sw: 18, se: 18 }, Color32::from_black_alpha(120));
            text(&p, band.center(), Align2::CENTER_CENTER, &name, 13.0, true, Color32::WHITE, r.width() - 12.0);
        }
        if focus {
            self.ux.ring(ui, r, 18.0);
        }
    }

    /// Au-dessus de la grille : le zoom, puis Modifier ; dans un dossier, Retour et son nom.
    fn grid_bar(&mut self, ui: &Ui, bar: Rect, folder: Option<&str>) {
        let pal = self.ux.pal;
        let editing = self.arranging.is_some();
        // Le curseur arrive sur une icône, pas sur ces boutons.
        let first = self.ux.first;
        let mut x = bar.left();
        let mut left = |app: &mut App, id: &str, label: &str, width: f32| {
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
            x += width + 10.0;
            app.ux.button(ui, r, Id::unique(("grille", id)), label, Kind::Plain)
        };
        if let Some(id) = folder {
            if left(self, "retour", &format!("‹ {}", tr!("Retour")), 130.0) {
                self.close_folder();
            }
            let name = self.part_name(id);
            text(ui.painter(), pos2(x + 6.0, bar.center().y), Align2::LEFT_CENTER, &name, 20.0, true, pal.text, bar.width() / 2.0);
        } else {
            if left(self, "moins", "−", 50.0) {
                self.zoom(false);
            }
            if left(self, "plus", "+", 50.0) {
                self.zoom(true);
            }
            if editing {
                let hint = tr!("Choisis une icône, puis sa nouvelle case ; sur un dossier, un jeu y entre.");
                text(ui.painter(), pos2(x + 6.0, bar.center().y), Align2::LEFT_CENTER, hint, 13.0, false, pal.muted, bar.width() - x + bar.left() - 780.0);
            }
        }
        let mut right = bar.right();
        let mut button = |app: &mut App, id: &str, label: &str, kind: Kind, width: f32| {
            right -= width;
            let r = Rect::from_min_size(pos2(right, bar.top()), vec2(width, bar.height()));
            right -= 10.0;
            app.ux.button(ui, r, Id::unique(("grille", id)), label, kind)
        };
        match (editing, folder) {
            (true, _) => {
                if button(self, "terminer", tr!("Terminer"), Kind::Primary, 140.0) {
                    self.toggle_arranging();
                }
                if folder.is_none() {
                    if button(self, "dossier", tr!("Nouveau dossier"), Kind::Plain, 180.0) {
                        self.new_folder();
                    }
                    if button(self, "jeux", tr!("Jeux et tuiles"), Kind::Plain, 170.0) {
                        self.open_part(PICK);
                    }
                    // Facultatifs : aucun par défaut, on en coche autant qu'on veut, ou aucun.
                    if button(self, "widgets", tr!("Widgets"), Kind::Plain, 130.0) {
                        self.open_part(crate::arrange::PARTS[3]);
                    }
                }
            }
            (false, Some(id)) => {
                if button(self, "modifier dossier", tr!("Modifier"), Kind::Plain, 140.0) {
                    self.open_part(id);
                }
            }
            (false, None) => {
                if button(self, "modifier", tr!("Modifier"), Kind::Plain, 140.0) {
                    self.toggle_arranging();
                }
            }
        }
        self.ux.first = first;
    }

    /// Un dossier vide dans la première case libre ; sa page s'ouvre pour le nommer.
    fn new_folder(&mut self) {
        let style = &mut self.cfg.style;
        let n = style.sections.iter().filter_map(|s| s.id.strip_prefix("rubrique:")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        let id = format!("rubrique:{n}");
        style.sections.push(style::Section { id: id.clone(), ..Default::default() });
        match style.grid.iter().position(String::is_empty) {
            Some(free) => style.grid[free] = id.clone(),
            None => style.grid.push(id.clone()),
        }
        self.save();
        self.open_part(&id);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_icon_goes_anywhere_even_past_the_end() {
        let mut grid: Vec<String> = ["a", "", "b"].map(String::from).to_vec();
        super::swap_into(&mut grid, 0, 5);
        assert_eq!(grid, ["", "", "b", "", "", "a"].map(String::from).to_vec());
        super::swap_into(&mut grid, 5, 0);
        assert_eq!(grid, ["a", "", "b"].map(String::from).to_vec());
    }
}
