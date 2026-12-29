//! L'accueil en grille d'icônes, à la manière d'une console : elle défile de côté, se zoome de une à six rangées, garde
//! des cases vides où l'on veut, et range des jeux dans des dossiers (les rubriques du joueur, voir `home.rs`).
use crate::habillage::Skin;
use crate::{
    App, Tab, consoles,
    engines::ENGINES,
    library::Game,
    perso::{self, What},
    screens::Cell,
    style::{self, Plan},
    ui::{self, Kind, text},
};
use eframe::egui::{Align2, Color32, Id, Rect, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use std::collections::{HashMap, HashSet};

const GAP: f32 = 14.0;

/// La page qui choisit les jeux et les tuiles de la grille, et celle qui ajoute une case (voir `part_editor`).
pub const PICK: &str = "partie:grille";
pub const ADD: &str = "partie:ajouter";

/// Pose `key` dans la case `to` (comptée colonne après colonne) d'une grille de `rows` rangées, et rend le nouveau rangement.
/// Rien d'autre ne bouge que ce qu'elle recouvre : cela prend sa place d'avant, sinon la première libre.
fn put(list: &[String], size: impl Fn(&str) -> [u8; 2], rows: usize, key: &str, to: usize) -> Vec<String> {
    let sizes: Vec<[u8; 2]> = list.iter().map(|k| size(k)).collect();
    let (spots, _) = perso::lay(&sizes, rows);
    let [w, h] = size(key).map(|n| n.max(1) as usize);
    let h = h.min(rows);
    let to = to - to % rows + (to % rows).min(rows - h);
    let cells = |at: usize, w: usize, h: usize| (0..w).flat_map(move |c| (0..h).map(move |r| at + c * rows + r));
    let mut taken: HashMap<usize, usize> = HashMap::new(); // case -> rang dans `placed`
    let mut placed: Vec<(usize, &str)> = vec![(to, key)];
    cells(to, w, h).for_each(|c| _ = taken.insert(c, 0));
    let mut pushed = vec![];
    let mut old = None;
    for (k, &[col, row, w, h]) in list.iter().zip(&spots) {
        let at = col * rows + row;
        if k == key {
            old = Some(at);
        } else if !k.is_empty() {
            if cells(at, w, h).any(|c| taken.contains_key(&c)) {
                pushed.push((k, w, h));
            } else {
                cells(at, w, h).for_each(|c| _ = taken.insert(c, placed.len()));
                placed.push((at, k));
            }
        }
    }
    for (k, w, h) in pushed {
        let fits = |at: &usize| at % rows + h <= rows && cells(*at, w, h).all(|c| !taken.contains_key(&c));
        let at = old.filter(fits).or_else(|| (0..).find(fits)).unwrap_or(0);
        cells(at, w, h).for_each(|c| _ = taken.insert(c, placed.len()));
        placed.push((at, k));
    }
    // Rangées dans l'ordre des cases, avec une chaîne vide par case libre, `lay` les remet exactement là.
    let last = taken.keys().max().copied().unwrap_or(0);
    let mut out = vec![];
    for c in 0..=last {
        match taken.get(&c) {
            Some(&n) if placed[n].0 == c => out.push(placed[n].1.to_string()),
            None => out.push(String::new()),
            _ => {}
        }
    }
    out
}

/// Un peu trop grande, puis à sa taille : le petit rebond des menus de console. `t` : de 0 à 1.
fn surge(ui: &mut Ui, r: Rect, t: f32, draw: impl FnOnce(&mut Ui)) {
    if t >= 1.0 {
        return draw(ui);
    }
    let u = t - 1.0;
    let size = 0.45 + 0.55 * (1.0 + 2.9 * u * u * u + 1.9 * u * u);
    let shift = r.center().to_vec2() * (1.0 - size) + vec2(0.0, 30.0 * u * u);
    ui.with_visual_transform(eframe::egui::emath::TSTransform::new(shift, size), |ui| {
        ui.set_opacity((t * 2.5).min(1.0));
        draw(ui);
    });
}

impl App {
    /// Les cases dans l'ordre du joueur : un nouveau venu prend la suite, un disparu laisse sa case vide.
    pub fn grid_slots(&self, games: &[Game]) -> (Vec<String>, HashMap<String, Cell>) {
        let style = &self.cfg.style;
        let mut known: Vec<(String, Cell)> = vec![];
        let mut tile = |c: Cell| {
            if let Some((_, key)) = c.spot(games, Tab::Home) {
                known.push((key, c));
            }
        };
        ENGINES.iter().filter_map(|e| Some(Cell::Update(e, self.update_of(e)?.tag.clone()))).for_each(&mut tile);
        // Par défaut, des jeux seulement : consoles, Big Picture et dossiers à ajouter ont leur place ailleurs ;
        // le joueur peut les remettre (Raccourcis). Une mise à jour reste toujours en vue.
        if style.grid_tiles {
            if style.consoles {
                crate::screens::consoles(games).for_each(&mut tile);
            }
            if style.big_picture {
                tile(Cell::BigPicture);
            }
            tile(Cell::AddFolder);
        }
        for (n, s) in style.sections.iter().enumerate() {
            known.push((s.id.clone(), Cell::Folder(n)));
        }
        known.extend(style.pieces.iter().map(|p| (p.key(), Cell::Piece)));
        let foldered: HashSet<&str> = style.sections.iter().flat_map(|s| s.games.iter().map(String::as_str)).collect();
        for (i, g) in games.iter().enumerate().filter(|(_, g)| !foldered.contains(g.key.as_str())) {
            known.push((format!("jeu:{}", g.key), Cell::Game(i)));
        }
        // Refait à chaque image : des ensembles, sinon 1 500 jeux se comparent tous entre eux.
        let hidden: HashSet<&String> = style.hidden.iter().collect();
        known.retain(|(k, c)| matches!(c, Cell::Update(..)) || !hidden.contains(k));
        let there: HashSet<&String> = known.iter().map(|(k, _)| k).collect();
        let mut seen: HashSet<&String> = HashSet::new();
        // Une case laissée vide par le joueur le reste ; celle d'une icône qui n'existe plus disparaît.
        let mut slots: Vec<String> = style.grid.iter().filter(|k| k.is_empty() || there.contains(k) && seen.insert(k)).cloned().collect();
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
        self.ux.refocus = Some(if id.starts_with("case:") { Id::unique(("case à soi", id.as_str())) } else { Id::unique(("dossier", &id)) });
        true
    }

    pub fn zoom(&mut self, bigger: bool) {
        let (rows, most) = (self.grid_rows() as u8, if self.paged() { 4 } else { 6 });
        self.cfg.style.rows = if bigger { rows.saturating_sub(1).max(if self.paged() { 2 } else { 1 }) } else { (rows + 1).min(most) };
        self.grid_snap = true;
        self.save();
    }

    /// Retirer : un dossier se défait (ses jeux reviennent), un jeu sort de son dossier ou de l'accueil.
    pub fn grid_remove(&mut self, key: &str) {
        if key.starts_with("case:") {
            return self.remove_piece(key);
        }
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

    /// L'arrondi d'une case, selon la forme choisie.
    pub fn round(&self, side: f32) -> f32 {
        let own = self.skin.as_ref().map_or(0, |a| a.shape);
        match if own > 0 { own - 1 } else { self.cfg.style.shape } {
            1 => 3.0,
            2 => side * 0.36,
            3 => side * 0.5,
            _ => (side * 0.16).clamp(6.0, 26.0),
        }
    }

    fn grid_rows(&self) -> usize {
        if self.paged() { self.cfg.style.rows.clamp(2, 4) as usize } else { self.cfg.style.rows.clamp(1, 6) as usize }
    }

    /// Chaînes et pages d'icônes : la grille tourne ses pages au lieu de défiler.
    fn paged(&self) -> bool {
        matches!(self.plan(), Plan::Channels | Plan::Pages)
    }

    /// Le bas de l'accueil en chaînes : l'heure en grand entre les boutons.
    fn base(&self, ui: &Ui, bar: Rect, clock: bool) {
        let (p, pal) = (ui.painter(), self.ux.pal);
        let r = bar.expand2(vec2(8.0, 12.0));
        if self.cfg.style.scene == consoles::WII {
            consoles::wii_base(ui, r.top() - 26.0, 34.0);
        } else if self.ux.skin != Skin::Standard {
            self.ux.glass(p, r, 26.0);
        } else {
            ui::gradient(p, r, 26.0, pal.plate);
            p.line_segment([r.left_top() + vec2(26.0, 1.0), r.right_top() + vec2(-26.0, 1.0)], Stroke::new(2.5, pal.accent.gamma_multiply(0.7)));
        }
        if clock {
            let now = chrono::Local::now();
            text(p, bar.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, &now.format("%H:%M").to_string(), 36.0, true, pal.text, 200.0);
            text(p, bar.center() + vec2(0.0, 20.0), Align2::CENTER_CENTER, &now.format("%d/%m/%Y").to_string(), 13.0, true, pal.muted, 200.0);
        }
    }

    /// Tourne la page de la grille, vers la prochaine qui a une case ; le curseur y va.
    fn turn_page(&mut self, turn: i32, now: usize, per: usize, owner: &[Option<usize>], list: &[String]) {
        let full = |page: &usize| (page * per..(page + 1) * per).find_map(|i| owner.get(i).copied().flatten().filter(|n| !list[*n].is_empty()).map(|n| (i, n)));
        let last = owner.len().div_ceil(per);
        let found = if turn > 0 { (now + 1..last).find_map(|p| full(&p)) } else { (0..now).rev().find_map(|p| full(&p)) };
        if let Some((i, n)) = found {
            (self.grid_focus, self.grid_follow) = (Some(i), Some(list[n].clone()));
        }
    }

    /// Une nouvelle case arrive là où est le curseur : dans la case libre choisie, sinon devant ce qui s'y trouve.
    pub fn grid_insert(&mut self, key: &str) {
        let (rows, list) = (self.grid_rows(), self.cfg.style.grid.clone());
        let sizes: Vec<[u8; 2]> = list.iter().map(|k| self.case_size(k)).collect();
        let owner = perso::lay(&sizes, rows).1;
        let at = self.grid_focus.unwrap_or(0);
        match owner.get(at).copied().flatten() {
            Some(i) if !list[i].is_empty() => self.cfg.style.grid.insert(i, key.into()),
            _ => self.cfg.style.grid = put(&list, |k| self.case_size(k), rows, key, at),
        }
    }

    /// Le curseur revient sur cette case, et la vue avec lui.
    pub fn grid_return(&mut self, key: &str) {
        let list = &self.cfg.style.grid;
        let sizes: Vec<[u8; 2]> = list.iter().map(|k| self.case_size(k)).collect();
        if let Some(i) = list.iter().position(|k| k == key) {
            let rows = self.grid_rows();
            let [col, row, ..] = perso::lay(&sizes, rows).0[i];
            (self.grid_focus, self.grid_snap, self.grid_follow) = (Some(col * rows + row), true, Some(key.into()));
        }
    }

    /// Pose l'icône tenue dans la case `to` : sur un dossier, un jeu y entre ; ailleurs, les deux cases s'échangent.
    fn place(&mut self, held: &str, to: usize, target: &str, list: &[String]) {
        let moved = put(list, |k| self.case_size(k), self.grid_rows(), held, to);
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
                } else {
                    style.grid = moved;
                }
            }
        }
        self.grid_held = None;
        self.land(held);
        self.save();
    }

    /// La page sur laquelle Decompii s'ouvre : « Mes jeux » avec deux écrans.
    pub fn opens_on(&self) -> bool {
        self.tab == if self.dual { Tab::Games } else { Tab::Home }
    }

    /// À l'ouverture de Decompii, les tuiles de la première page surgissent l'une après l'autre ; `rank` : leur tour.
    pub fn arrive(&mut self, ui: &mut Ui, r: Rect, rank: f32, draw: impl FnOnce(&mut Self, &mut Ui)) {
        let t = ((self.arrival - rank.clamp(0.0, 14.0) * 0.055) / 0.42).clamp(0.0, 1.0);
        surge(ui, r, if self.opens_on() { t } else { 1.0 }, |ui| draw(self, ui));
    }

    /// Dans « Ajouter » et la page d'une case, ce qui est en `r` surgit à son tour, du coin en haut à gauche au coin opposé.
    pub fn unfold(&mut self, ui: &mut Ui, space: Rect, r: Rect, draw: impl FnOnce(&mut Self, &mut Ui)) {
        let far = (r.min - space.min) / vec2(140.0, 70.0);
        let t = if self.light() || self.cfg.style.still { 1.0 } else { ((self.unfolded.elapsed().as_secs_f32() - (far.x + far.y).clamp(0.0, 14.0) * 0.04) / 0.42).clamp(0.0, 1.0) };
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        surge(ui, r, t, |ui| draw(self, ui));
    }

    /// Une case de ces pages sous le curseur : elle grossit, et un reflet la traverse. Rend sa place et son élan (de 0 à 1).
    pub fn stir(&self, ui: &Ui, r: Rect, resp: &eframe::egui::Response) -> (Rect, f32) {
        let on = ui.ctx().animate_bool_with_time(resp.id.with("taille"), resp.has_focus(), 0.14);
        (r.expand(on * 5.0 - if resp.is_pointer_button_down_on() { 5.0 } else { 0.0 }), on)
    }

    pub fn gleam(&self, ui: &Ui, r: Rect, resp: &eframe::egui::Response) {
        let t = ui.ctx().animate_bool_with_time(resp.id.with("reflet"), resp.has_focus(), 0.6);
        if !resp.has_focus() || t >= 1.0 || self.light() {
            return;
        }
        let (p, h) = (ui.painter().with_clip_rect(r.intersect(ui.clip_rect())), r.height());
        let x = r.left() - h + (r.width() + 1.6 * h) * t;
        for (k, wide) in [0.34, 0.2].into_iter().enumerate() {
            let x = x + k as f32 * 0.07 * h;
            let band = vec![pos2(x + 0.4 * h, r.top()), pos2(x + (0.4 + wide) * h, r.top()), pos2(x + wide * h, r.bottom()), pos2(x, r.bottom())];
            p.add(eframe::egui::Shape::convex_polygon(band, Color32::from_white_alpha((70.0 * (t * std::f32::consts::PI).sin()) as u8), eframe::egui::Stroke::NONE));
        }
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
        if editing {
            self.remember();
            if ui.input_mut(|i| i.consume_key(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z)) {
                return self.undo_last();
            }
        } else {
            self.undo.clear();
        }
        let inside = self.folder_open.clone().and_then(|id| Some((self.folder_games(&id, games)?, id)));
        let (list, folder): (Vec<String>, _) = match inside {
            Some((all, id)) => (all.iter().map(|g| format!("jeu:{g}")).collect(), Some(id)),
            None => (slots, None),
        };
        let pal = self.ux.pal;
        let (plan, paged) = (self.plan(), self.paged());
        let mut bar = Rect::from_min_size(area.min + vec2(16.0, 10.0), vec2(area.width() - 32.0, 44.0));
        let (mut top, mut low) = (bar.bottom() + 14.0, area.bottom() - 12.0);
        if plan == Plan::Channels {
            bar = bar.translate(vec2(0.0, area.height() - 76.0));
            (top, low) = (area.top() + 18.0, bar.top() - 38.0);
            self.base(ui, bar, !editing && folder.is_none());
        }
        self.grid_bar(ui, bar, folder.as_deref());

        // En haut, comme l'écran du haut d'une console : ce que le curseur montre ; les widgets choisis à sa droite.
        // Le curseur arrive pourtant sur la première icône.
        let first = self.ux.first;
        let band = 120.0;
        let mut right = area.right() - 16.0;
        if folder.is_none() && !self.cfg.style.widgets.is_empty() {
            let unit = (area.width() - 32.0 - 5.0 * GAP) / 6.0;
            let chosen: Vec<&'static str> = crate::widgets::WIDGETS.iter().filter(|w| self.cfg.style.widgets.iter().any(|c| c == w.0)).map(|w| w.0).collect();
            for id in chosen.into_iter().rev() {
                let span = 1 + self.cfg.style.sizes.get(&format!("widget:{id}")).copied().unwrap_or(1).min(2) as usize;
                let w = unit * span as f32 + GAP * (span - 1) as f32;
                if right - w < area.left() + 16.0 + 320.0 {
                    break; // une seule rangée, et la place du bandeau : le reste attend un widget plus petit
                }
                let r = Rect::from_min_max(pos2(right - w, top), pos2(right, top + band));
                self.arrive(ui, r, (r.left() - area.left()) / unit, |app, ui| app.widget_tile(ui, r, games, id, ""));
                if editing {
                    self.badges(ui, r, &format!("widget:{id}"), true);
                }
                right -= w + GAP;
            }
        }
        self.ux.first = first;
        let banner = Rect::from_min_max(pos2(area.left() + 16.0, top), pos2(right, top + band));
        let rows = self.grid_rows();
        // Dans un dossier, chaque jeu a une case ; sur l'accueil, celle que le joueur lui a donnée.
        let sizes: Vec<[u8; 2]> = list.iter().map(|k| if folder.is_some() { [1, 1] } else { self.case_size(k) }).collect();
        let (spots, owner) = perso::lay(&sizes, rows);
        let at_cell = |c: usize| owner.get(c).copied().flatten().map(|i| list[i].clone()).unwrap_or_default();
        let shown = self.grid_focus.map(at_cell).unwrap_or_default();
        // Sur une console à deux écrans, l'écran du haut montre déjà la bannière du jeu choisi, comme une 3DS.
        let banner_here = self.cfg.style.grid_banner && self.upper.is_none() && plan != Plan::Channels;
        if banner_here || right < area.right() - 16.0 {
            if banner_here {
                self.banner(ui, banner, &shown, &cells, games);
            }
            top += band + 16.0;
        }

        let edge = if paged { 54.0 } else { 16.0 }; // la place des flèches qui tournent les pages
        let view = Rect::from_min_max(pos2(area.left() + edge, top), pos2(area.right() - edge, low - if plan == Plan::Pages { 16.0 } else { 0.0 }));
        // Un dossier ouvert montre son fond à lui (couleur ou image), choisi dans sa page.
        if let Some(id) = &folder {
            let idx = ui.painter().add(eframe::egui::Shape::Noop);
            self.paint_band(ui, idx, id, view.shrink(6.0));
        }
        let tall = ((view.height() - GAP * (rows - 1) as f32) / rows as f32).max(40.0);
        let shown_cols = match plan {
            Plan::Channels => rows + 1,
            Plan::Pages => rows + 2,
            _ => ((view.width() + GAP) / (tall.min(view.width()) + GAP)).floor().max(1.0) as usize,
        };
        let wide = if paged { ((view.width() + GAP) / shown_cols as f32 - GAP).max(40.0) } else { tall.min(view.width()) };
        let side = wide.min(tall);
        let step = vec2(wide, if paged { tall } else { side }) + vec2(GAP, GAP);
        let page = step.x * shown_cols as f32;
        let used = owner.len().div_ceil(rows);
        // En mode édition, deux colonnes libres de plus pour poser une icône plus loin.
        let cols = (used + if editing && folder.is_none() { 2 } else { 0 }).max(shown_cols);
        let cols = if paged { cols.div_ceil(shown_cols) * shown_cols } else { cols };
        let most = (cols as f32 * step.x - GAP - view.width()).max(0.0);

        // La molette, et le doigt ou la souris qui glisse, font défiler.
        let (wheel, dragging, delta, dt) = ui.input(|i| (i.smooth_scroll_delta, i.pointer.is_decidedly_dragging() && i.pointer.primary_down(), i.pointer.delta(), i.stable_dt.min(0.05)));
        if ui.rect_contains_pointer(view) {
            if !paged {
                self.grid_goal -= wheel.x + wheel.y;
            }
            if dragging && !editing {
                self.grid_goal -= delta.x;
                self.grid_x = self.grid_goal;
            }
        }

        // Après un zoom, la case du curseur reste en vue dès cette image : hors de vue, egui lâcherait le curseur.
        if std::mem::take(&mut self.grid_snap)
            && let Some(i) = self.grid_focus
        {
            let left = (i / rows) as f32 * step.x;
            self.grid_goal = if paged { (left / page + 0.01).floor() * page } else { self.grid_goal.max(left + side - view.width()).min(left) }.clamp(0.0, most);
            self.grid_x = self.grid_goal;
        }
        if paged {
            // Une page entière, toujours ; la molette et les flèches des bords en changent.
            let now = (self.grid_goal / page).round();
            if !dragging && self.grid_drag.is_none() {
                self.grid_goal = (now * page).min(most);
            }
            let mut turn = ui::wheel(ui, area);
            for (side, x) in [(-1, area.left() + 28.0), (1, area.right() - 28.0)] {
                if if side < 0 { now < 0.5 } else { self.grid_goal > most - 1.0 } {
                    continue;
                }
                let c = pos2(x, view.center().y);
                let resp = ui.interact(Rect::from_center_size(c, vec2(44.0, 90.0)), Id::unique(("page", side)), eframe::egui::Sense::CLICK);
                let (p, ink) = (ui.painter(), if resp.hovered() { pal.accent } else { pal.muted });
                let d = 9.0 * side as f32;
                p.line(vec![c + vec2(-d * 0.6, -14.0), c + vec2(d * 0.6, 0.0), c + vec2(-d * 0.6, 14.0)], Stroke::new(5.0, ink));
                if resp.clicked() {
                    self.ux.pressed = true;
                    turn = side;
                }
            }
            if turn != 0 {
                self.turn_page(turn, now as usize, shown_cols * rows, &owner, &list);
            }
        }

        let mut focused: Option<(usize, String)> = None;
        let mut here: Option<String> = None;
        let mut clicked: Option<(usize, String)> = None;
        let (mut gone, mut tune): (Option<String>, Option<(usize, String)>) = (None, None);
        let grid_x = self.grid_x;
        // De quoi voir l'anneau du curseur, sans montrer la page d'à côté.
        let around = view.expand(if paged { 10.0 } else { 8.0 });
        ui.scope_builder(UiBuilder::new().max_rect(around), |ui| {
            ui.set_clip_rect(around.intersect(ui.clip_rect()));
            for i in 0..cols * rows {
                let (col, row) = (i / rows, i % rows);
                let index = owner.get(i).copied().flatten();
                // Une grande case se dessine une fois, depuis son coin.
                if index.is_some_and(|n| spots[n][..2] != [col, row]) {
                    continue;
                }
                let [w, h] = index.map_or([1, 1], |n| [spots[n][2], spots[n][3]]);
                let size = vec2(w as f32, h as f32) * step - vec2(GAP, GAP);
                let mut r = Rect::from_min_size(pos2(view.left() + col as f32 * step.x - grid_x, view.top() + row as f32 * step.y), size);
                if plan == Plan::Pages && w == 1 && h == 1 {
                    r = Rect::from_center_size(r.center(), vec2(side, side));
                }
                if r.right() < view.left() - step.x || r.left() > view.right() + step.x {
                    continue; // loin de la vue : ni dessin ni curseur
                }
                let key = index.map(|n| list[n].clone()).unwrap_or_default();
                let p = ui.painter().clone();
                if key.is_empty() {
                    if plan == Plan::Channels && !editing {
                        // Une chaîne vide se voit, comme un écran éteint.
                        p.rect_filled(r, self.round(side), pal.text.gamma_multiply(0.045));
                        p.rect_stroke(r, self.round(side), Stroke::new(1.5, pal.text.gamma_multiply(0.09)), StrokeKind::Inside);
                    }
                    if plan == Plan::Pages && !editing && self.cfg.style.scene >= consoles::FIRST {
                        consoles::slot(&p, r, self.round(side), pal.dark);
                    }
                    if editing {
                        // Les cases libres ne se voient qu'en mode édition, là où l'on peut y poser une icône.
                        p.rect_stroke(r.shrink(3.0), self.round(side), Stroke::new(1.5, pal.text.gamma_multiply(0.12)), StrokeKind::Inside);
                        let resp = self.ux.hit(ui, r, Id::unique(("case", i)), tr!("Case libre"));
                        if resp.has_focus() {
                            self.ux.ring(ui, r, self.round(side));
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
                let rank = (r.left() - view.left()) / step.x + row as f32;
                let skin = self.cfg.style.arts.get(&key).cloned().unwrap_or_default();
                let (clear, motion) = (skin.opacity(), skin.motion);
                self.skin = Some(skin);
                r = self.sway(ui, r, &key);
                let usual = ui.opacity();
                ui.set_opacity(usual * clear);
                self.arrive(ui, r, rank, |app, ui| match cells.get(&key) {
                    Some(Cell::Game(g)) if folder.is_none() => app.icon_tile(ui, r, &games[*g]),
                    Some(Cell::Folder(n)) => app.folder_tile(ui, r, *n, games),
                    Some(Cell::Piece) => app.piece_tile(ui, r, &key, games),
                    Some(cell) if folder.is_none() => {
                        let cell = match cell {
                            Cell::Console(e, c) => Cell::Console(e, *c),
                            Cell::Update(e, t) => Cell::Update(e, t.clone()),
                            Cell::BigPicture => Cell::BigPicture,
                            Cell::AddFolder => Cell::AddFolder,
                            _ => Cell::Customize,
                        };
                        app.cell(ui, r, games, cell, &[]);
                    }
                    _ => {
                        // Dans un dossier : ses jeux.
                        if let Some(game) = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)) {
                            app.icon_tile(ui, r, game);
                        }
                    }
                });
                ui.set_opacity(usual);
                if motion == 3 {
                    self.shine(ui, r, &key);
                }
                self.skin = None;
                if held {
                    p.rect_stroke(r.expand(5.0), self.round(side) + 4.0, Stroke::new(3.0, pal.second), StrokeKind::Outside);
                }
                if self.grid_follow.as_deref() == Some(key.as_str())
                    && let Some((id, ..)) = self.touched
                {
                    self.ux.refocus = Some(id);
                    self.grid_follow = None;
                    self.grid_snap = !paged;
                }
                if let Some((id, hit, focus)) = self.touched {
                    if ui.memory(|m| m.has_focus(id)) {
                        here = Some(key.clone());
                    }
                    if focus {
                        focused = Some((i, key.clone()));
                    }
                    if hit {
                        clicked = Some((i, key.clone()));
                    }
                }
                if editing {
                    if self.badge(ui, r.left_top() + vec2(8.0, 8.0), ("retirer", &key), None) {
                        gone = Some(key.clone());
                    }
                    // Trois points : la page de cette case (taille, image, couleur).
                    if folder.is_none() && !key.starts_with("maj:") && self.badge(ui, r.right_top() + vec2(-8.0, 8.0), ("régler", &key), Some(())) {
                        tune = Some((i, key.clone()));
                    }
                }
            }
        });

        // Pendant qu'une page tourne, le curseur est encore sur l'ancienne : la vue ne doit pas y revenir.
        let turning = paged && self.grid_follow.is_some();
        let moved = focused.as_ref().is_some_and(|f| self.grid_focus != Some(f.0));
        if focused.is_some() && !turning {
            self.grid_focus = focused.as_ref().map(|f| f.0);
        }
        if turning && let Some(i) = self.grid_focus {
            self.grid_goal = (((i / rows) / shown_cols) as f32 * page).min(most);
        }

        // En mode édition, une icône se fait aussi glisser à la souris ou au doigt jusqu'à sa nouvelle case.
        let scrolled = self.grid_x;
        let slot_at = move |pos: eframe::egui::Pos2| -> Option<usize> {
            if !view.contains(pos) {
                return None;
            }
            let col = ((pos.x - view.left() + scrolled) / step.x).floor() as usize;
            let row = ((pos.y - view.top()) / step.y).floor() as usize;
            (row < rows).then_some(col * rows + row)
        };
        if editing {
            let (pressed_at, pos, down, released) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos(), i.pointer.primary_down(), i.pointer.primary_released()));
            if self.grid_drag.is_none()
                && down
                && dragging
                && let Some(key) = pressed_at.and_then(slot_at).map(at_cell).filter(|k| !k.is_empty())
            {
                self.grid_drag = Some(key);
                self.grid_held = None;
            }
            if let (Some(key), Some(pos)) = (self.grid_drag.clone(), pos) {
                self.drift(Some(pos));
                clicked = None; // relâcher pose, sans rien ouvrir ni reprendre
                // Près d'un bord, la grille défile pour aller poser plus loin.
                let edge = 60.0;
                if pos.x > view.right() - edge {
                    self.grid_goal += 9.0;
                } else if pos.x < view.left() + edge {
                    self.grid_goal -= 9.0;
                }
                let p = ui.ctx().layer_painter(eframe::egui::LayerId::new(eframe::egui::Order::Tooltip, Id::unique("icône glissée")));
                let r = Rect::from_center_size(pos, vec2(side, side) * 1.08);
                self.ux.shadow(&p, r, self.round(side), 26);
                if let Some(slot) = slot_at(pos) {
                    let [w, h] = if folder.is_some() { [1, 1] } else { self.case_size(&key) }.map(usize::from);
                    let h = h.min(rows);
                    let corner = pos2((slot / rows) as f32, (slot % rows).min(rows - h) as f32);
                    let at = Rect::from_min_size(pos2(view.left() + corner.x * step.x - scrolled, view.top() + corner.y * step.y), vec2(w as f32, h as f32) * step - vec2(GAP, GAP));
                    ui.painter().rect_stroke(at.expand(4.0), self.round(side) + 4.0, Stroke::new(3.0, pal.second), StrokeKind::Outside);
                }
                match key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)) {
                    Some(game) => {
                        p.rect_filled(r, self.round(side), Color32::from_white_alpha(235));
                        self.emblem(ui, &p, r.shrink((side * 0.06).max(3.0)), self.round(side) * 0.7, game, self.cfg.style.grid_icons);
                    }
                    None if self.badge_of(&key).is_some() => self.badge_drawn(ui, &p, r, self.badge_of(&key).unwrap_or(0)),
                    None => {
                        let name = self.case_name(&key);
                        p.rect_filled(r, self.round(side), pal.accent.gamma_multiply(0.85));
                        text(&p, r.center(), Align2::CENTER_CENTER, &name, 14.0, true, Color32::WHITE, side - 12.0);
                    }
                }
                ui.ctx().request_repaint();
                if released || !down {
                    if let Some(slot) = slot_at(pos).filter(|_| self.arranging.as_ref().is_some_and(|m| !m.brief || m.moved)) {
                        self.place(&key, slot, &at_cell(slot), &list);
                        self.grid_follow = Some(key);
                        self.grid_focus = Some(slot);
                    }
                    self.grid_drag = None;
                    self.finish_move();
                }
            }
        } else {
            self.grid_drag = None;
            if self.liftable(ui) {
                let under = self.lift(ui).and_then(|p| Some((p, slot_at(p).map(at_cell).filter(|k| !k.is_empty())?)));
                self.pad.patient = here.is_some();
                if let Some((p, key)) = under {
                    self.pick_up(None, Some(p));
                    self.grid_drag = Some(key);
                } else if let Some(key) = here.filter(|_| self.pad.took) {
                    self.pick_up(None, None);
                    self.grid_held = Some(key);
                }
            }
        }
        // La vue suit le curseur ; elle glisse jusqu'à sa place.
        if let Some((i, _)) = &focused {
            let left = (i / rows) as f32 * step.x;
            if !paged {
                self.grid_goal = self.grid_goal.max(left + side - view.width()).min(left);
            } else if moved && !turning {
                self.grid_goal = ((i / rows) / shown_cols) as f32 * page;
            }
        }
        self.grid_goal = self.grid_goal.clamp(0.0, most);
        let gap = self.grid_goal - self.grid_x;
        self.grid_x += gap * (1.0 - (-dt * 14.0).exp());
        if gap.abs() > 0.5 {
            ui.ctx().request_repaint();
        } else {
            self.grid_x = self.grid_goal;
        }
        if paged && cols > shown_cols {
            let (n, now) = (cols / shown_cols, (self.grid_goal / page).round() as usize);
            for k in 0..n {
                let c = pos2(view.center().x + (k as f32 - (n - 1) as f32 / 2.0) * 18.0, view.bottom() + 13.0);
                ui.painter().circle_filled(c, if k == now { 5.0 } else { 3.5 }, if k == now { pal.accent } else { pal.text.gamma_multiply(0.25) });
            }
        } else if cols > shown_cols {
            // Où l'on est dans la grille : une fine barre en bas.
            let track = Rect::from_min_size(pos2(view.left(), view.bottom() + 2.0), vec2(view.width(), 4.0));
            ui.painter().rect_filled(track, 2.0, pal.text.gamma_multiply(0.08));
            let part = view.width() / (cols as f32 * step.x);
            let knob = Rect::from_min_size(pos2(track.left() + track.width() * (self.grid_x / (cols as f32 * step.x)), track.top()), vec2(track.width() * part, 4.0));
            ui.painter().rect_filled(knob, 2.0, pal.accent.gamma_multiply(0.7));
        }

        if editing {
            let (remove, open) = ui.input(|i| (i.key_pressed(eframe::egui::Key::F), i.key_pressed(eframe::egui::Key::T)));
            if let Some((i, key)) = focused.as_ref().filter(|(_, k)| !k.is_empty()) {
                if remove {
                    gone = Some(key.clone());
                    self.ux.refocus = Some(Id::unique(("case", *i)));
                } else if open && folder.is_none() && !key.starts_with("maj:") {
                    tune = Some((*i, key.clone()));
                }
            }
            if let Some(key) = gone {
                return self.grid_remove(&key);
            }
            if let Some((i, key)) = tune {
                (self.grid_focus, self.grid_held) = (Some(i), None);
                return self.open_part(&format!("allure:{key}"));
            }
            if let Some((i, key)) = clicked {
                match self.grid_held.clone() {
                    Some(held) => {
                        self.place(&held, i, &at_cell(i), &list);
                        self.grid_follow = Some(held);
                        self.grid_focus = Some(i);
                        self.finish_move();
                    }
                    None if !key.is_empty() => self.grid_held = Some(key),
                    // Une case libre choisie : ce qu'on y pose.
                    None if folder.is_none() => {
                        self.grid_focus = Some(i);
                        self.open_part(ADD);
                    }
                    None => {}
                }
            }
        } else if let Some((_, key)) = clicked {
            if let Some(game) = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k)) {
                self.opened_from = Some(Id::unique(("jeu", &game.key)));
                self.open_sheet(game);
            } else if key.starts_with("rubrique:") {
                self.enter_case(key);
            } else if let Some(piece) = self.piece(&key).cloned() {
                match piece.what {
                    What::Recent | What::Loved | What::Shelf => self.enter_case(key),
                    What::Shortcut => self.take_shortcut(&piece.text),
                    What::Lucky => self.lucky_game(games),
                    What::Last => {
                        if let Some(game) = perso::last_played(&self.cfg.stats, games) {
                            self.opened_from = Some(Id::unique(("case à soi", key.as_str())));
                            self.open_sheet(game);
                        }
                    }
                    What::Badge => self.look_at(piece.text.parse().unwrap_or(0)),
                    #[cfg(not(target_os = "android"))]
                    What::Program => self.open_program(&piece.path),
                    _ => {} // un widget s'ouvre de lui-même, un décor ne fait rien
                }
            }
        }
    }

    fn enter_case(&mut self, key: String) {
        self.folder_open = Some(key);
        self.ux.refocus = None;
        (self.grid_x, self.grid_goal) = (0.0, 0.0);
    }

    pub fn case_name(&self, key: &str) -> String {
        if let Some(name) = self.cfg.style.arts.get(key).map(|a| a.name.trim()).filter(|n| !n.is_empty()) {
            return name.to_string();
        }
        match (key.strip_prefix("jeu:"), self.piece(key)) {
            (Some(k), _) => self.games.iter().find(|g| g.key == k).map(|g| g.title.clone()).unwrap_or_default(),
            (_, Some(piece)) => self.piece_name(piece),
            _ if key.starts_with("rubrique:") => self.part_name(key),
            _ => self.tile_name(key),
        }
    }

    /// L'image d'un jeu en carré : l'icône de la ROM pour un jeu 3DS, sinon sa jaquette sans la tranche.
    pub fn emblem(&mut self, ui: &Ui, p: &eframe::egui::Painter, r: Rect, radius: f32, game: &Game, icons: bool) {
        if icons && !self.icons.contains_key(&game.key) {
            // Quelques lectures par image : un disque lent ne fige pas l'accueil.
            let frame = ui.ctx().cumulative_frame_nr();
            let read_now = ui.ctx().data_mut(|d| {
                let n = d.get_temp_mut_or_insert_with(Id::unique("icônes lues"), || (0u64, 0u32));
                if n.0 != frame {
                    *n = (frame, 0);
                }
                n.1 += 1;
                n.1 <= 4
            });
            if !game.inner.is_empty() {
                self.icons.insert(game.key.clone(), None);
                self.zip_icon(game);
            } else if !read_now {
                ui.ctx().request_repaint();
            } else {
                let (img, texts) = crate::library::icon(game);
                if let Some(texts) = texts {
                    self.gc_texts.insert(game.key.clone(), texts);
                }
                let tex = img.map(|img| {
                    let image = eframe::egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    ui.ctx().load_texture(format!("icône {}", game.key), image, eframe::egui::TextureOptions::LINEAR.with_mipmap_mode(Some(eframe::egui::TextureFilter::Linear)))
                });
                self.icons.insert(game.key.clone(), tex);
            }
        }
        if let Some(Some(tex)) = self.icons.get(&game.key).filter(|_| icons) {
            p.rect_filled(r, radius, Color32::WHITE);
            let size = tex.resolution_vec2();
            // Une bannière de disque, plus large que haute : au milieu, sur toute la largeur.
            let at = if size.x > size.y * 1.2 { Rect::from_center_size(r.center(), vec2(r.width(), r.width() * size.y / size.x)) } else { r };
            return ui::picture(p, at, if at == r { radius } else { radius * 0.4 }, tex.id(), ui::FULL, Color32::WHITE);
        }
        self.want_cover(game);
        match self.covers.get(&game.key) {
            Some(Some(c)) => {
                let size = c.tex.resolution_vec2();
                // Les jaquettes 3DS gardent leur tranche blanche à droite : on la laisse hors du carré.
                // Celles de la Nintendo 64, une bande rouge.
                let keep = match () {
                    _ if game.key.starts_with("3ds:") && size.x > size.y * 0.8 => 0.87,
                    _ if game.engine.is_n64() && size.x > size.y => 0.82,
                    _ => 1.0,
                };
                let uv = style::fill(vec2(size.x * keep, size.y), r.size());
                let uv = Rect::from_min_max(pos2(uv.min.x * keep, uv.min.y), pos2(uv.max.x * keep, uv.max.y));
                ui::picture(p, r, radius, c.tex.id(), uv, Color32::WHITE);
            }
            _ => drop(self.artwork(p, r, radius, game)),
        }
    }

    /// Un jeu dans sa case : son icône dans un cadre clair, comme sur une console portable.
    fn icon_tile(&mut self, ui: &Ui, rect: Rect, game: &Game) {
        let style = &self.cfg.style;
        let art = style.arts.get(&format!("jeu:{}", game.key)).cloned().unwrap_or_default();
        let (frame, icons, named) = (style.frame, style.grid_icons, style.named || art.named);
        let id = Id::unique(("jeu", &game.key));
        let title = if art.name.trim().is_empty() { game.title.clone() } else { art.name.clone() };
        let label = if art.name.trim().is_empty() { self.called(game) } else { art.name.clone() };
        let (r, _, focus) = self.tile(ui, rect, id, &label);
        if !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter().clone();
        let small = r.width().min(r.height());
        let round = self.round(small);
        let own = if art.mode == 4 { self.own_image(ui, art.image) } else { None };
        // Grandes, les cases montrent la boîte entière : l'icône de 48 pixels y serait floue. Larges, une carte.
        let done = if art.mode == 5 {
            self.character(&p, r, art.image as usize, Some(game), art.tint);
            Some(round)
        } else if let Some(tex) = own {
            ui::picture(&p, r, round, tex.id(), style::fill(tex.resolution_vec2(), r.size()), Color32::WHITE);
            Some(round)
        } else if art.mode == 0 && r.width() > r.height() * 1.4 && r.width() > 190.0 {
            self.wide_card(ui, r, game, false);
            Some(round)
        } else if art.mode == 2 || art.mode == 0 && (small > 230.0 || r.height() > r.width() * 1.4) {
            self.artwork(&p, r, 12.0, game);
            Some(12.0)
        } else if art.mode == 3 {
            self.emblem(ui, &p, r, round, game, false);
            Some(round)
        } else {
            None
        };
        if let Some(round) = done {
            if let Some([a, b, c]) = art.tint.filter(|_| art.mode != 5) {
                p.rect_stroke(r, round, Stroke::new(4.0, Color32::from_rgb(a, b, c)), StrokeKind::Inside);
            }
            if named {
                self.name_pill(ui, r, &title);
            }
            if focus {
                self.ux.ring(ui, r, round);
            }
            return;
        }
        let edge = match (art.tint, frame) {
            (Some([a, b, c]), _) => Some(Color32::from_rgb(a, b, c)),
            (_, 0) => Some(Color32::from_white_alpha(235)),
            (_, 1) => Some(Color32::from_rgb(38, 36, 48)),
            _ => None,
        };
        let inner = match edge {
            Some(c) => {
                p.rect_filled(r, round, c);
                Rect::from_center_size(r.center(), vec2(small, small)).shrink((small * 0.06).max(3.0))
            }
            None => Rect::from_center_size(r.center(), vec2(small, small)),
        };
        self.emblem(ui, &p, inner, if edge.is_some() { round * 0.7 } else { round }, game, icons || art.mode == 1);
        // Un reflet en haut, léger, pour le cadre.
        p.rect_filled(Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.45)), eframe::egui::CornerRadius { nw: round as u8, ne: round as u8, sw: 0, se: 0 }, Color32::from_white_alpha(18));
        self.ux.skin.tile_frame(&p, r, round, &self.ux.pal);
        if self.cfg.favourites.contains(&game.key) && r.width() > 70.0 {
            let c = r.right_bottom() - vec2(15.0, 15.0);
            p.circle_filled(c, 10.0, Color32::from_black_alpha(150));
            ui::heart(&p, c, 5.0, ui::CORAL);
        }
        if named {
            self.name_pill(ui, r, &title);
        }
        if focus {
            self.ux.ring(ui, r, round);
        }
    }

    /// Un dossier : sa couleur, ses quatre premiers jeux en petites icônes, son nom.
    fn folder_tile(&mut self, ui: &Ui, rect: Rect, n: usize, games: &[Game]) {
        let Some(section) = self.cfg.style.sections.get(n).cloned() else { return };
        let name = if section.name.trim().is_empty() { tr!("Nouveau dossier").to_string() } else { section.name.clone() };
        let inert = std::mem::replace(&mut self.ux.inert, false); // le dossier d'un ami s'ouvre
        let (r, _, focus) = self.tile(ui, rect, Id::unique(("dossier", &section.id)), &name);
        self.ux.inert = inert;
        let tint = self.folder_tint(&section.id);
        let round = self.round(r.width().min(r.height()));
        if !self.skin_image(ui, r, round) {
            self.paint_folder(ui, r, tint, &section.games, games);
        }
        if self.cfg.style.named {
            self.name_pill(ui, r, &name);
        }
        if focus {
            self.ux.ring(ui, r, self.round(r.width().min(r.height())));
        }
    }

    pub fn folder_tint(&self, id: &str) -> Color32 {
        self.cfg.style.looks.get(id).and_then(|l| style::tint(l.tint)).unwrap_or(self.ux.pal.accent)
    }

    /// Le dessin d'un dossier : sa couleur et ses premiers jeux, quatre par case, sur la grille comme dans le bandeau.
    pub fn paint_folder(&mut self, ui: &Ui, r: Rect, tint: Color32, keys: &[String], games: &[Game]) {
        let p = ui.painter().clone();
        let unit = r.width().min(r.height());
        let round = self.round(unit);
        ui::gradient(&p, r, round, [tint.lerp_to_gamma(Color32::WHITE, 0.25), tint.lerp_to_gamma(Color32::BLACK, 0.15)]);
        let inner = r.shrink(unit * 0.13);
        let gap = unit * 0.06;
        let (columns, lines) = ((r.width() / unit * 2.0).round() as usize, (r.height() / unit * 2.0).round() as usize);
        let cell = ((inner.width() + gap) / columns as f32).min((inner.height() + gap) / lines as f32) - gap;
        let block = vec2(columns as f32, lines as f32) * (cell + gap) - vec2(gap, gap);
        let corner = inner.center() - block / 2.0;
        let shown: Vec<&Game> = keys.iter().filter_map(|k| games.iter().find(|g| g.key == *k)).take(columns * lines).collect();
        for k in 0..columns * lines {
            let at = Rect::from_min_size(corner + vec2((k % columns) as f32, (k / columns) as f32) * (cell + gap), vec2(cell, cell));
            p.rect_filled(at, round * 0.45, Color32::from_white_alpha(if k < shown.len() { 230 } else { 40 }));
            if let Some(game) = shown.get(k) {
                self.emblem(ui, &p, at.shrink(2.0), round * 0.35, game, self.cfg.style.grid_icons);
            }
        }
    }

    /// La bannière d'un disque dans une archive : lue une fois hors de l'interface, puis gardée dans `icones/`.
    fn zip_icon(&self, game: &Game) {
        let (key, game, dir) = (game.key.clone(), game.clone(), self.dir.join("icones"));
        self.background(async move {
            let work = move || {
                let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                let (png, txt) = (dir.join(format!("{name}.png")), dir.join(format!("{name}.txt")));
                let kept = image::open(&png).ok().map(|i| i.to_rgba8()).zip(std::fs::read_to_string(&txt).ok());
                let (img, texts) = match kept {
                    Some((img, txt)) => {
                        let mut lines = txt.lines().map(str::to_string);
                        (img, [(); 3].map(|_| lines.next().unwrap_or_default()))
                    }
                    None => {
                        let b = crate::library::gc_banner_zip(&game)?;
                        let img = image::imageops::resize(&image::RgbaImage::from_raw(96, 32, b.pixels)?, 288, 96, image::imageops::FilterType::CatmullRom);
                        let texts = [b.name, b.maker, b.description];
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = img.save(&png).and_then(|()| std::fs::write(&txt, texts.join("\n")).map_err(image::ImageError::IoError));
                        (img, texts)
                    }
                };
                let image = eframe::egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                Some(crate::Event::Icon(key, Some(image), Some(texts)))
            };
            tokio::task::spawn_blocking(work).await.ok().flatten()
        });
    }

    /// L'image large et le logo d'un jeu Steam, lus une fois hors de l'interface.
    fn want_wide(&mut self, game: &Game) {
        let Some(id) = game.key.strip_prefix("steam:").map(str::to_string) else { return };
        if self.wides.contains_key(&game.key) {
            return;
        }
        self.wides.insert(game.key.clone(), None);
        let key = game.key.clone();
        self.background(async move {
            let work = move || {
                let (hero, logo) = crate::steam::wide_art(&id);
                let load = |p: Option<std::path::PathBuf>, w: u32| {
                    let img = image::open(p?).ok()?;
                    let img = if img.width() > w { img.resize(w, w, image::imageops::FilterType::Triangle) } else { img }.to_rgba8();
                    Some(eframe::egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
                };
                crate::Event::Wide(key, load(hero, 1280), load(logo, 640))
            };
            tokio::task::spawn_blocking(work).await.ok()
        });
    }

    /// La bannière animée d'un jeu 3DS dans `at` ; elle est lue à part la première fois. Vrai si elle est montrée.
    #[cfg(not(target_os = "android"))]
    fn live_banner(&mut self, ui: &Ui, at: Rect, game: &Game) -> bool {
        if !game.key.starts_with("3ds:") || self.live.is_none() {
            return false;
        }
        if self.live_wanted.as_deref() != Some(game.key.as_str()) {
            self.live_wanted = Some(game.key.clone());
            let (key, rom) = (game.key.clone(), game.rom.clone());
            self.background(async move {
                // Le curseur file peut-être vers un autre jeu : un instant d'attente, et l'arrivée d'un autre l'emporte.
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                let banner = tokio::task::spawn_blocking(move || crate::banner::Banner::open(&rom, crate::langue::code())).await.ok().flatten();
                Some(crate::Event::Live(key, banner))
            });
        }
        let Some(live) = self.live.as_mut().filter(|l| l.key.as_deref() == Some(game.key.as_str())) else { return false };
        let Some(id) = live.id else { return false };
        if live.render() && ui.ctx().input(|i| i.focused) {
            ui.ctx().request_repaint();
        }
        // L'image est dessinée de bas en haut.
        let p = ui.painter();
        p.rect_filled(at.expand(2.0), 14.0, Color32::from_black_alpha(60));
        ui::picture(p, at, 12.0, id, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)), Color32::WHITE);
        true
    }

    /// Le bandeau du haut : l'icône, le nom et quelques mots sur ce que montre le curseur, sur sa jaquette floutée.
    fn banner(&mut self, ui: &Ui, r: Rect, key: &str, cells: &HashMap<String, Cell>, games: &[Game]) {
        let pal = self.ux.pal;
        let p = ui.painter().clone();
        let game = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k));
        // Rien sous le curseur : le dernier jeu lancé, plutôt qu'un grand vide.
        let last = || games.iter().filter_map(|g| Some((self.cfg.stats.get(&g.key)?.last, g))).max_by_key(|(at, _)| *at).map(|(_, g)| g);
        let game = game.or_else(|| if cells.contains_key(key) { None } else { last().or(games.first()) });
        if let Some(g) = game {
            self.want_cover(g);
        }
        let blur = game.and_then(|g| match self.covers.get(&g.key) {
            Some(Some(c)) => Some(c.blur.id()),
            _ => None,
        });
        let (round, skinned) = (22.0, self.ux.skin != Skin::Standard);
        // Un jeu Steam : sa grande image large en fond, son logo à droite, comme sa page dans Steam.
        let wide = game.and_then(|g| {
            self.want_wide(g);
            self.wides.get(&g.key).cloned().flatten()
        });
        let hero = wide.as_ref().and_then(|w| w.0.clone());
        let logo = wide.and_then(|w| w.1);
        match blur {
            _ if let Some(hero) = &hero => {
                ui::picture(&p, r, round, hero.id(), style::fill(hero.resolution_vec2(), r.size()), Color32::WHITE);
                p.rect_filled(r, round, Color32::from_black_alpha(if self.cfg.dark { 120 } else { 80 }));
            }
            _ if skinned => self.ux.glass(&p, r, round),
            Some(blur) => {
                ui::picture(&p, r, round, blur, style::fill(vec2(16.0, 9.0), r.size()), Color32::WHITE);
                p.rect_filled(r, round, Color32::from_black_alpha(if self.cfg.dark { 120 } else { 70 }));
            }
            None => ui::gradient(&p, r, round, self.ux.pal.plate),
        }
        let ink = if blur.is_some() && !skinned || hero.is_some() { Color32::WHITE } else { pal.text };
        let soft = ink.gamma_multiply(0.75);
        let side = r.height() - 28.0;
        let pic = Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(side, side));
        let x = pic.right() + 20.0;
        let mut width = r.right() - x - 20.0;
        if let Some(n) = self.badge_of(key) {
            self.badge_drawn(ui, &p, pic.expand(8.0), n);
        }
        let face = self.piece(key).filter(|p| p.what == What::Tile).map(|p| (p.text.parse().unwrap_or(0), p.tint));
        if let Some((n, tint)) = face {
            self.character(&p, pic, n, None, tint);
        }
        // À droite, la bannière animée du jeu 3DS, comme sur l'écran du haut de la console.
        #[cfg(not(target_os = "android"))]
        if let Some(g) = game {
            let h = r.height() - 16.0;
            let at = Rect::from_min_size(pos2(r.right() - 8.0 - h * 5.0 / 3.0, r.top() + 8.0), vec2(h * 5.0 / 3.0, h));
            if at.left() > x + 240.0 && self.live_banner(ui, at, g) {
                width = at.left() - x - 16.0;
            }
        }
        if let Some(logo) = &logo {
            let size = logo.resolution_vec2();
            let room = vec2((r.width() - side - 360.0).min(r.height() * 2.6), r.height() - 32.0);
            let scale = (room.x / size.x).min(room.y / size.y);
            if scale > 0.0 && room.x > 120.0 {
                let at = Rect::from_min_size(pos2(r.right() - 24.0 - size.x * scale, r.center().y - size.y * scale / 2.0), size * scale);
                ui::picture(&p, at, 0.0, logo.id(), ui::FULL, Color32::WHITE);
                width = at.left() - x - 22.0;
            }
        }
        // Un disque GameCube : sa bannière en grand, comme dans le menu des cartes mémoire de la console. Elle ne bouge pas.
        if let Some(g) = game.filter(|g| self.gc_texts.contains_key(&g.key))
            && let Some(Some(tex)) = self.icons.get(&g.key).filter(|_| self.cfg.style.grid_icons)
        {
            let h = (r.height() - 40.0).min((r.width() - side - 320.0) / 3.0);
            if h > 40.0 {
                let at = Rect::from_min_size(pos2(r.right() - 20.0 - h * 3.0, r.center().y - h / 2.0), vec2(h * 3.0, h));
                p.rect_filled(at.expand(6.0), 12.0, Color32::from_white_alpha(235));
                ui::picture(&p, at, 6.0, tex.id(), ui::FULL, Color32::WHITE);
                width = at.left() - x - 22.0;
            }
        }
        let (title, line) = match (game, cells.get(key)) {
            (Some(g), _) => {
                p.rect_filled(pic, self.round(side), Color32::from_white_alpha(235));
                self.emblem(ui, &p, pic.shrink(5.0), self.round(side) * 0.7, g, self.cfg.style.grid_icons);
                let stat = self.cfg.stats.get(&g.key).filter(|s| s.secs > 0);
                let mut line = g.engine.console.to_string();
                if let Some([_, maker, _]) = self.gc_texts.get(&g.key).filter(|t| !t[1].is_empty()) {
                    line += &format!("  ·  {maker}");
                }
                if let Some(s) = stat {
                    line += &format!("  ·  {}", tr!("{0} de jeu", crate::screens::duration(s.secs)));
                }
                (g.title.clone(), line)
            }
            (None, Some(Cell::Folder(n))) => {
                let n = *n;
                if let Some(section) = self.cfg.style.sections.get(n).cloned() {
                    let tint = self.folder_tint(&section.id);
                    self.paint_folder(ui, pic, tint, &section.games, games);
                }
                let count = self.cfg.style.sections.get(n).map_or(0, |s| s.games.len());
                (self.part_name(key), tr!("{0} jeu(x)", count).to_string())
            }
            (None, Some(_)) => (self.case_name(key), self.badge_of(key).map(|n| self.badge_line(n)).unwrap_or_default()),
            _ => (tr!("Accueil").to_string(), tr!("Choisis un jeu ; Modifier pour tout ranger.").to_string()),
        };
        // Et la petite phrase que l'éditeur a mise sur le disque.
        let about = game.and_then(|g| self.gc_texts.get(&g.key)).map(|t| t[2].clone()).filter(|d| !d.is_empty());
        let lift = if about.is_some() { 24.0 } else if line.is_empty() { 0.0 } else { 12.0 };
        let at = text(&p, pos2(x, r.center().y - lift), Align2::LEFT_CENTER, &title, 24.0, true, ink, width);
        if !line.is_empty() {
            let below = text(&p, pos2(x, at.bottom() + 14.0), Align2::LEFT_CENTER, &line, 15.0, false, soft, width);
            if let Some(about) = about {
                text(&p, pos2(x, below.bottom() + 14.0), Align2::LEFT_CENTER, &about, 14.0, false, soft, width);
            }
        }
    }

    /// Au-dessus de la grille : le zoom, puis Modifier ; dans un dossier, Retour et son nom.
    fn grid_bar(&mut self, ui: &Ui, bar: Rect, folder: Option<&str>) {
        let inert = std::mem::replace(&mut self.ux.inert, false); // chez un ami aussi, on zoome et on sort d'un dossier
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
            let name = self.case_name(id);
            text(ui.painter(), pos2(x + 6.0, bar.center().y), Align2::LEFT_CENTER, &name, 20.0, true, pal.text, bar.width() / 2.0);
        } else {
            if let Some(bigger) = self.sizer(ui, bar.min, "grille", bar.height()) {
                self.zoom(bigger);
            }
            x += 120.0;
            let room = bar.right() - x - 640.0;
            if editing && room > 120.0 {
                let hint = tr!("Choisis une icône, puis sa nouvelle case ; sur un dossier, un jeu y entre.");
                text(ui.painter(), pos2(x + 6.0, bar.center().y), Align2::LEFT_CENTER, hint, 13.0, false, pal.muted, room);
            } else if !editing && !inert && self.plan() != Plan::Channels && room > 0.0 {
                text(ui.painter(), pos2(x + 6.0, bar.center().y), Align2::LEFT_CENTER, tr!("Appui long sur une icône : la déplacer"), 13.0, false, pal.muted, room + 300.0);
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
            _ if inert => {}
            (true, _) => {
                if button(self, "terminer", tr!("Terminer"), Kind::Primary, 140.0) {
                    self.toggle_arranging();
                }
                if folder.is_none() {
                    if button(self, "ajouter", tr!("Ajouter"), Kind::Plain, 140.0) {
                        self.open_part(ADD);
                    }
                    if button(self, "jeux", tr!("Jeux et tuiles"), Kind::Plain, 170.0) {
                        self.open_part(PICK);
                    }
                    if self.undo.len() > 1 && button(self, "défaire", tr!("Défaire"), Kind::Plain, 130.0) {
                        self.undo_last();
                    }
                }
            }
            (false, Some(id)) => {
                if button(self, "modifier dossier", tr!("Modifier"), Kind::Plain, 140.0) {
                    self.open_part(&if id.starts_with("case:") { format!("allure:{id}") } else { id.to_string() });
                }
            }
            (false, None) => {
                self.home_buttons(ui, bar);
            }
        }
        (self.ux.first, self.ux.inert) = (first, inert);
    }

    /// Un dossier vide dans la première case libre ; sa page s'ouvre pour le nommer.
    pub fn new_folder(&mut self) {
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
    use super::*;

    fn list(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_icon_goes_anywhere_even_past_the_end() {
        let one = |_: &str| [1, 1];
        let grid = put(&list(&["a", "", "b"]), one, 3, "a", 5);
        assert_eq!(grid, list(&["", "", "b", "", "", "a"]));
        assert_eq!(put(&grid, one, 3, "a", 0), list(&["a", "", "b"]));
        assert_eq!(put(&list(&["a", "b", "c"]), one, 3, "a", 2), list(&["c", "b", "a"])); // elles s'échangent
    }

    #[test]
    fn a_big_case_only_moves_what_it_covers() {
        let size = |k: &str| if k == "G" { [2, 2] } else { [1, 1] };
        // Trois rangées : a b c, puis d e f.
        let grid = put(&list(&["a", "b", "c", "d", "e", "f"]), size, 3, "G", 0);
        assert_eq!(grid, list(&["G", "c", "f", "a", "b", "d", "e"]));
        // Trop bas, elle remonte ; et le rangement rendu est stable.
        let low = put(&grid, size, 3, "G", 2);
        assert_eq!(low, put(&low, size, 3, "G", 1));
        let mut all: Vec<_> = low.iter().filter(|k| !k.is_empty()).cloned().collect();
        all.sort();
        assert_eq!(all, list(&["G", "a", "b", "c", "d", "e", "f"]));
    }
}
