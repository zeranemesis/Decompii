//! Les écrans : accueil, jeux, stockage, moteurs, amis et réglages. La fiche d'un jeu et ses mods sont dans `sheet.rs`.
use crate::{
    App, Pick, Tab, Wall,
    arrange::{self, Seen, ranks},
    engines::{ENGINES, Engine, STEAM},
    friends::{EndpointId, Friend, Net, Played, State},
    langue::t,
    library::{Game, Sort},
    sheet::{open_folder, progress_bar},
    storage::{Usage, size},
    style::Style,
    ui::{self, AMBER, CORAL, GREEN, Kind, TEAL, gradient, paragraph, text},
    updating,
    style::Plan,
};
use eframe::egui::{Align2, Color32, FontId, Id, Key, OpenUrl, Painter, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};
use std::path::PathBuf;

/// Hauteur des tuiles d'action, et place de la légende sous une jaquette.
const SHORT: f32 = 150.0;
const CAPTION: f32 = 50.0;
/// Dans l'ordre de `Usage::parts`.
const PARTS: [(&str, Color32); 4] = [(later!("Copies"), ui::IRIS), (later!("Compilés"), TEAL), (later!("Disques convertis"), AMBER), (later!("Mods"), CORAL)];
const GAP: f32 = 18.0;
const RADIUS: f32 = 22.0;
const DARK_INK: Color32 = Color32::from_rgb(38, 26, 44);

pub enum Cell {
    Resume(usize),
    Welcome,
    AddFolder,
    /// Les captures prises pendant les parties.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Album,
    Feats,
    BigPicture,
    /// Ouvre « Personnaliser l'accueil ».
    Customize,
    Update(&'static Engine, String),
    Widget(&'static str),
    Console(&'static Engine, usize),
    Game(usize),
    /// Un favori de l'accueil, qui peut aussi être dans les récents.
    Liked(usize),
    Title(String),
    /// Titre d'une rubrique de l'accueil (clé, nom, montré), qu'on peut monter en mode édition ; il ouvre aussi son fond.
    Part(String, String, bool),
    /// Un jeu d'une rubrique du joueur : le jeu, le rang de la rubrique, sa clé.
    Pinned(usize, u8, String),
    /// En mode édition, au bout d'une rubrique : de quoi y ajouter.
    Fill(String),
    /// En haut, en mode édition : Terminer, Nouvelle rubrique.
    EditBar,
    /// Au même endroit le reste du temps : Affichage, Modifier.
    Bar,
    /// Un dossier de la grille : le rang de la rubrique du joueur (voir `grille.rs`).
    Folder(usize),
    /// Une case à soi de la grille : dessinée par `App::piece_tile`.
    Piece,
    /// Titre de la liste, tri et recherche ; puis le premier jeu trouvé.
    Tools(String, Option<Id>),
}

#[cfg(not(target_os = "android"))]
const MORE: [Cell; 2] = [Cell::Album, Cell::Feats];
#[cfg(target_os = "android")]
const MORE: [Cell; 1] = [Cell::Feats];

impl Cell {
    fn span(&self) -> usize {
        match self {
            Cell::Resume(_) | Cell::Welcome => 3,
            Cell::Widget(_) => 2,
            _ => 1,
        }
    }
}

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn duration(secs: u64) -> String {
    match secs / 60 {
        0 => tr!("Moins d'une minute").into(),
        m @ 1..60 => format!("{m} min"),
        m => format!("{} h {:02}", m / 60, m % 60),
    }
}

/// « 2 h 10  ·  12/52 succès »
pub fn record(secs: u64, done: u32, total: u32) -> String {
    let time = duration(secs);
    if total > 0 { tr!("{0}  ·  {1}/{2} succès", time, done, total) } else { time }
}

pub fn consoles(games: &[Game]) -> impl Iterator<Item = Cell> {
    let count = |e: &Engine| games.iter().filter(|g| g.engine.id == e.id).count();
    ENGINES.iter().chain([&STEAM]).map(move |e| (e, count(e))).filter(|(_, n)| *n > 0).map(|(e, n)| Cell::Console(e, n))
}

/// Les rubriques des Réglages.
const DRAWERS: [(ui::Icon, &str, Color32); 7] = [
    (ui::Icon::Screen, later!("Affichage et son"), CORAL),
    (ui::Icon::Pad, later!("Jeux et manette"), TEAL),
    (ui::Icon::Box, later!("Moteurs"), AMBER),
    (ui::Icon::Disk, later!("Stockage"), ui::GREEN),
    (ui::Icon::Save, later!("Sauvegardes"), Color32::from_rgb(92, 178, 236)),
    (ui::Icon::Smile, later!("En ligne"), ui::GREEN),
    (ui::Icon::Sliders, later!("Système"), ui::IRIS),
];

pub const ENGINES_DRAWER: usize = 2;
pub const STORAGE_DRAWER: usize = 3;

/// Leur colonne et l'espace qui suit.
fn drawers_width(area: Rect) -> f32 {
    (area.width() * 0.26).clamp(210.0, 300.0)
}

/// Une tuile est emportée par le doigt : la page ne doit pas glisser avec elle.
pub fn carried() -> Id {
    Id::unique("tuile emportée")
}

/// Contenu défilant dans un panneau de verre.
pub fn scroll(ui: &mut Ui, area: Rect, salt: &str, content: impl FnOnce(&mut Ui, Rect)) {
    let inner = area.shrink(8.0);
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        // Sans l'animation d'egui : c'est `Ux::reach` qui fait glisser la vue.
        let drag = if ui.data(|d| d.get_temp(carried()).unwrap_or(false)) { eframe::egui::containers::scroll_area::DragScroll::Never } else { Default::default() };
        ScrollArea::vertical().scroll_source(eframe::egui::containers::scroll_area::ScrollSource { drag, ..Default::default() }).id_salt(salt).auto_shrink(false).animated(false).show(ui, |ui| {
            let space = Rect::from_min_size(ui.cursor().min, inner.size()).shrink(16.0);
            content(ui, space);
        });
    });
}

/// La dernière tuile de la rangée du dessous, quand cette rangée s'arrête avant celle-ci : egui, qui ne cherche que droit
/// devant, la sauterait.
fn below(tiles: &[(Id, Rect)], from: Id) -> Option<Id> {
    let at = tiles.iter().find(|t| t.0 == from)?.1;
    let top = tiles.iter().map(|t| t.1.top()).filter(|y| *y > at.top() + 1.0).min_by(f32::total_cmp)?;
    let last = tiles.iter().rfind(|t| t.1.top() == top)?;
    (last.1.right() < at.left()).then_some(last.0)
}

impl App {
    /// L'écran du moment ; chez un ami, son accueil avec ses jeux, où le curseur se promène sans rien ouvrir.
    pub fn screen(&mut self, ui: &mut Ui, area: Rect) {
        if self.tab != Tab::Home || !self.visiting() {
            return self.draw_screen(ui, area);
        }
        let fenced = std::mem::replace(&mut self.ux.fenced, self.door.is_some() || self.leaving);
        ui.input_mut(|i| [Key::F, Key::T].map(|k| i.consume_key(eframe::egui::Modifiers::NONE, k)));
        self.swap_host();
        self.draw_screen(ui, area);
        self.swap_host();
        self.ux.fenced = fenced;
    }

    /// Une page qui s'ouvre monte d'un rien en apparaissant ; l'accueil a déjà l'arrivée de ses tuiles.
    fn draw_screen(&mut self, ui: &mut Ui, area: Rect) {
        let deep = (self.styling, self.reading, self.placing, self.mapping, self.mods.is_some(), self.console.is_some(), self.feats.page.is_some());
        let t = ui::arriving(ui.ctx(), Id::unique(("page", self.tab as u8, deep)), 0.24);
        ui::rise(ui, area, if self.opens_on() && self.arrival < 2.0 { 1.0 } else { t }, (1.0, 16.0, 0.5), |ui| self.page(ui, area));
    }

    fn page(&mut self, ui: &mut Ui, area: Rect) {
        // Ni caché près de l'horloge, ni sous les nouveautés : l'arrivée des tuiles attend d'être vue.
        if self.opens_on() && self.arrival < 2.0 && !self.hidden && !self.notes_open {
            if self.arrival == 0.0 && !self.games.is_empty() {
                self.sound(crate::sounds::Cue::Arrive);
            }
            self.arrival += ui.input(|i| i.stable_dt.min(0.034));
            ui.ctx().request_repaint();
        }
        if self.on_rail() {
            return self.rail(ui, area);
        }
        if self.tab == Tab::Pass && self.mods.is_none() {
            return self.pass_screen(ui, area);
        }
        // Une colonne à gauche, et le reste à droite.
        let aside = match self.tab {
            Tab::Friends => 360.0,
            Tab::Settings if self.mods.is_none() && !(self.styling || self.reading || self.placing || self.mapping) => drawers_width(area),
            _ => 0.0,
        };
        if self.tab == Tab::Settings && aside > 0.0 {
            self.ux.glass(ui.painter(), area.with_max_x(area.left() + aside - 18.0), 28.0);
        }
        // L'accueil d'une console se pose à même son décor.
        if self.tab != Tab::Home || self.cfg.style.scene < crate::consoles::FIRST {
            self.ux.glass(ui.painter(), area.with_min_x(area.left() + aside), 28.0);
        }
        if self.mods.is_some() {
            return self.mods_screen(ui, area);
        }
        if self.feats.page.is_some() {
            return self.feats_screen(ui, area);
        }
        let games = self.games.clone();
        // Le personnage du décor garde la droite de l'écran.
        let guest = self.tab == Tab::Home && self.home_editing.is_none() && area.width() > 900.0 && self.plan() != Plan::Sections && self.cfg.style.back == crate::style::Back::Colors && crate::univers::shown(self.cfg.style.scene);
        let area = if guest { area.with_max_x(area.left() + area.width() * 0.64) } else { area };
        match self.tab {
            Tab::Home if self.home_editing.is_some() => scroll(ui, area, "rubrique", |ui, space| self.part_editor(ui, space)),
            Tab::Home if self.plan() == Plan::Cross && !games.is_empty() => self.cross(ui, area, &games),
            Tab::Home if self.plan() != Plan::Sections && !games.is_empty() => self.home_grid(ui, area, &games),
            Tab::Home => self.grid(ui, area, "accueil", &games, self.home_cells(&games)),
            Tab::Games => {
                let console = self.console;
                let shown = (0..games.len()).filter(|&i| console.is_none_or(|c| c.id == games[i].engine.id));
                let mut cells: Vec<Cell> = if console.is_none() && !(self.dual && !games.is_empty()) { self.tidy(consoles(&games).chain([Cell::AddFolder]).chain(MORE).collect(), &games) } else { vec![] };
                let mut shown: Vec<usize> = shown.filter(|&i| games[i].matches(&self.search)).collect();
                let stat = |i: usize| self.cfg.stats.get(&games[i].key).copied().unwrap_or_default();
                let weight = |i: usize| self.usage.as_ref().and_then(|u| u.get(&games[i].key)).map_or(0, Usage::total);
                // La bibliothèque est déjà par titre, et ces tris gardent cet ordre à égalité.
                match self.cfg.sort {
                    Sort::Title => {}
                    Sort::Recent => shown.sort_by_key(|&i| std::cmp::Reverse(stat(i).last)),
                    Sort::Time => shown.sort_by_key(|&i| std::cmp::Reverse(stat(i).secs)),
                    Sort::Size => shown.sort_by_key(|&i| std::cmp::Reverse(weight(i))),
                    Sort::Mine => {
                        let rank = ranks(&self.cfg.style.order);
                        shown.sort_by_cached_key(|&i| rank(&format!("jeu:{}", games[i].key)));
                    }
                }
                let plural = if shown.len() > 1 { "x" } else { "" };
                let first = shown.first().map(|&i| Id::unique(("jeu", &games[i].key)));
                cells.push(Cell::Tools(tr!("{0}  ·  {1} jeu{2}", console.map_or(tr!("Tous mes jeux"), |c| c.console), shown.len(), plural), first));
                cells.extend(shown.into_iter().map(Cell::Game));
                if self.dual && !games.is_empty() {
                    cells.push(Cell::AddFolder);
                }
                self.grid(ui, area, console.map_or("jeux", |c| c.id), &games, cells);
            }
            Tab::Mods if !games.iter().any(|g| self.moddable(g.engine)) => {
                let hint = tr!("Installe un moteur, puis ajoute tes jeux : leurs mods seront ici.");
                if self.nothing(ui, area, ui::Icon::Banana, tr!("Aucun de tes jeux n'accepte encore de mods"), hint, tr!("Moteurs")) {
                    self.open_drawer(ENGINES_DRAWER, None);
                }
            }
            Tab::Mods => {
                let cells = self.mods_cells(&games);
                self.grid(ui, area, "jeux moddables", &games, cells);
            }
            Tab::Music => self.jukebox_screen(ui, area),
            Tab::Pass => {}
            Tab::Friends => self.friends(ui, area),
            Tab::Settings if self.styling => scroll(ui, area, "personnaliser", |ui, space| self.style_screen(ui, space)),
            Tab::Settings if self.reading => scroll(ui, area, "messages reçus", |ui, space| self.news_screen(ui, space)),
            Tab::Settings if self.placing => scroll(ui, area, "dossiers", |ui, space| self.places_screen(ui, space)),
            Tab::Settings if self.mapping => scroll(ui, area, "manette", |ui, space| self.pad_screen(ui, space)),
            Tab::Settings => self.settings(ui, area),
        }
    }

    /// Le défilement : tous les jeux sur une rangée, les derniers joués puis les favoris d'abord, et le choisi en grand.
    fn rail(&mut self, ui: &mut Ui, area: Rect) {
        let games = self.games.clone();
        let id = |g: &Game| Id::unique(("jeu", &g.key));
        let focused = ui.memory(|m| m.focused());
        let stat = |g: &Game| self.cfg.stats.get(&g.key).copied().unwrap_or_default();
        let mut row: Vec<&Game> = games.iter().collect();
        if self.cfg.sort == Sort::Mine {
            let rank = ranks(&self.cfg.style.order);
            row.sort_by_cached_key(|g| rank(&format!("jeu:{}", g.key)));
        } else {
            row.sort_by_key(|g| (std::cmp::Reverse(stat(g).last), !self.cfg.favourites.contains(&g.key)));
        }
        if let Some(g) = row.iter().find(|g| Some(id(g)) == focused) {
            self.rail = g.key.clone();
        }
        let at = row.iter().position(|g| g.key == self.rail).unwrap_or(0);
        self.ux.first.get_or_insert(id(row[at]));

        let height = |g: &Game, on| 225.0 + 125.0 * ui.ctx().animate_bool_with_time(id(g).with("grand"), on, 0.16);
        let sizes: Vec<Vec2> = row.iter().enumerate().map(|(i, g)| height(g, i == at)).zip(&row).map(|(h, g)| vec2(h * self.ratio(g), h)).collect();
        let before: f32 = sizes[..at].iter().map(|s| s.x + 26.0).sum();
        let floor = area.bottom() - 116.0;
        let mut seen = vec![];
        let mut x = area.left() + 96.0 - ui.ctx().animate_value_with_time(Id::unique("rangée"), before, 0.18);
        for (i, (game, size)) in row.iter().zip(sizes).enumerate() {
            let rect = Rect::from_min_size(pos2(x, floor - size.y), size);
            x += size.x + 26.0;
            self.touched = None;
            self.arrive(ui, rect, i as f32 - at as f32 + 1.0, |app, ui| {
                let (r, clicked, focus) = app.tile(ui, rect, id(game), &app.called(game));
                if clicked {
                    app.open_sheet(game);
                }
                if ui.is_rect_visible(r) {
                    let wall = app.artwork(ui.painter(), r, 16.0, game);
                    app.faces(ui.painter(), r, game);
                    if i == at {
                        app.next_wall = Some(wall);
                    }
                }
                if focus {
                    app.ux.ring(ui, r, 16.0);
                    if app.arranging.is_none() && ui.input(|i| i.key_pressed(Key::F)) {
                        app.toggle_favourite(&game.key);
                    }
                }
            });
            if let Some((id, clicked, focus)) = self.touched {
                seen.push(Seen { group: 2, key: format!("jeu:{}", game.key), rect, id, clicked, focus });
            }
        }
        if self.arranging.is_some() {
            self.arrange(ui, &seen, true);
        } else {
            self.catch(ui, &seen);
        }
        if self.trial.is_none() && !self.ux.inert {
            self.home_buttons(ui, Rect::from_min_size(area.min + vec2(0.0, 8.0), vec2(area.width() - 8.0, 42.0)));
        }

        let (game, pal, p) = (row[at], self.ux.pal, ui.painter());
        let title = text(p, pos2(area.left() + 96.0, floor + 22.0), Align2::LEFT_TOP, &game.title, 38.0, true, pal.text, area.width() - 192.0);
        let chip = Rect::from_min_size(title.left_bottom() + vec2(0.0, 8.0), vec2(60.0, 26.0));
        p.rect_filled(chip, 11.0, rgb(game.engine.color));
        text(p, chip.center(), Align2::CENTER_CENTER, game.engine.short, 14.0, true, Color32::WHITE, 56.0);
        let played = self.cfg.stats.get(&game.key).filter(|s| s.last > 0).map_or(tr!("Jamais joué").into(), |s| record(s.secs, s.done, s.total));
        let line = text(p, chip.right_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, &played, 18.0, false, pal.text, 400.0);
        if self.cfg.favourites.contains(&game.key) {
            ui::heart(p, line.right_center() + vec2(24.0, 0.0), 9.0, CORAL);
        }
    }

    fn home_cells(&self, games: &[Game]) -> Vec<Cell> {
        let last = |i: usize| self.cfg.stats.get(&games[i].key).map_or(0, |s| s.last);
        let mut recent: Vec<usize> = (0..games.len()).filter(|&i| last(i) > 0).collect();
        recent.sort_by_key(|&i| std::cmp::Reverse(last(i)));
        recent.truncate(7);

        let editing = self.editing() && self.tab == Tab::Home;
        let style = &self.cfg.style;
        let mut cells = vec![];
        match recent.first() {
            Some(&i) => cells.push(Cell::Resume(i)),
            None => {
                // Pas de tuile pour installer les moteurs : les jeux 3DS sont tous là, et la page Moteurs reste.
                // Sur PC, l'accueil propose déjà de choisir son dossier.
                cells.push(Cell::Welcome);
                if cfg!(target_os = "android") {
                    cells.push(Cell::AddFolder);
                }
            }
        }
        cells.extend(ENGINES.iter().filter_map(|e| Some(Cell::Update(e, self.update_of(e)?.tag.clone()))));
        cells.extend(consoles(games).filter(|_| style.consoles));
        cells.extend(style.big_picture.then_some(Cell::BigPicture));
        cells.push(Cell::Customize);
        // Les tuiles retirées par le joueur ; une mise à jour à installer se montre toujours.
        cells.retain(|c| matches!(c, Cell::Update(..)) || c.spot(games, self.tab).is_none_or(|(_, key)| !style.hidden.contains(&key)));
        let cells = self.tidy(cells, games);
        let others = recent.into_iter().skip(1).filter(|_| style.recent).map(Cell::Game).collect();
        let liked = (0..games.len()).filter(|&i| style.favourites && self.cfg.favourites.contains(&games[i].key)).map(Cell::Liked).collect();
        let [tiles, recents, favourites, widgets] = arrange::PARTS;
        let chosen = crate::widgets::WIDGETS.iter().filter(|w| style.widgets.iter().any(|c| c == w.0)).map(|w| Cell::Widget(w.0)).collect();
        let mut parts: Vec<(String, String, Vec<Cell>)> = vec![
            (tiles.into(), tr!("Consoles et raccourcis").into(), cells),
            (widgets.into(), tr!("Widgets").into(), self.tidy(chosen, games)),
            (recents.into(), tr!("Joués récemment").into(), others),
            (favourites.into(), tr!("Favoris").into(), self.tidy(liked, games)),
        ];
        let at = |key: &str| games.iter().position(|g| g.key == key);
        for (n, section) in style.sections.iter().enumerate() {
            let list = section.games.iter().filter_map(|k| at(k)).map(|i| Cell::Pinned(i, n as u8, section.id.clone())).collect();
            let name = if section.name.trim().is_empty() { tr!("Nouvelle rubrique").to_string() } else { section.name.clone() };
            parts.push((section.id.clone(), name, self.tidy(list, games)));
        }
        let rank = ranks(&style.order);
        parts.sort_by_key(|(part, ..)| rank(part));
        // En mode édition, chaque rubrique montrée garde sa place, même vide, avec de quoi la remplir.
        let shown = |part: &str| match part {
            p if p == recents => style.recent,
            p if p == favourites => style.favourites,
            p if p == widgets => !style.widgets.is_empty() || editing,
            _ => true,
        };
        let mut out = vec![];
        if editing {
            out.push(Cell::EditBar);
        } else if !games.is_empty() && self.trial.is_none() {
            out.push(Cell::Bar);
        }
        for (part, title, list) in parts {
            if !shown(&part) || list.is_empty() && !editing {
                continue;
            }
            let look = style.looks.get(&part).cloned().unwrap_or_default();
            // Les tuiles n'ont besoin d'un titre que pour être déplacées.
            let titled = editing || part != tiles && !look.untitled;
            let fillable = editing && part != recents;
            out.push(Cell::Part(part.clone(), title, titled));
            out.extend(list);
            if fillable {
                out.push(Cell::Fill(part));
            }
        }
        out
    }

    /// Les mêmes tuiles, dans l'ordre choisi par le joueur.
    fn tidy(&self, mut cells: Vec<Cell>, games: &[Game]) -> Vec<Cell> {
        let rank = ranks(&self.cfg.style.order);
        cells.sort_by_cached_key(|c| c.spot(games, self.tab).map_or(usize::MAX, |(_, key)| rank(&key)));
        cells
    }

    /// Les jeux dont le moteur installé accepte des mods, ceux qui en ont déjà d'abord.
    fn moddable(&self, e: &Engine) -> bool {
        self.cfg.engines.get(e.id).is_some_and(|i| e.is_program() || e.handles_mods(&i.root))
    }

    /// Un écran sans rien : ce qui manque, et le bouton qui y remédie.
    pub fn nothing(&mut self, ui: &Ui, area: Rect, icon: ui::Icon, title: &str, hint: &str, label: &str) -> bool {
        let (pal, c) = (self.ux.pal, area.center() - vec2(0.0, 80.0));
        ui::icon(ui.painter(), c, 34.0, icon, pal.muted);
        text(ui.painter(), c + vec2(0.0, 66.0), Align2::CENTER_CENTER, title, 20.0, true, pal.text, area.width() - 48.0);
        text(ui.painter(), c + vec2(0.0, 96.0), Align2::CENTER_CENTER, hint, 14.0, false, pal.muted, area.width() - 48.0);
        self.ux.button(ui, Rect::from_center_size(c + vec2(0.0, 150.0), vec2(280.0, 46.0)), Id::unique("remède"), label, Kind::Primary)
    }

    fn mods_cells(&self, games: &[Game]) -> Vec<Cell> {
        let mut shown: Vec<usize> = (0..games.len()).filter(|&i| self.moddable(games[i].engine)).collect();
        shown.sort_by_key(|&i| std::cmp::Reverse(self.mods_size(&games[i])));
        let mut cells = vec![Cell::Title(tr!("Choisis un jeu pour voir ses mods sur GameBanana").into())];
        let all: u64 = shown.iter().map(|&i| self.mods_size(&games[i])).sum();
        if all > 0 {
            cells.push(Cell::Title(tr!("Tes mods prennent {0} : les jeux qui en ont le plus sont en premier", size(all))));
        }
        cells.extend(shown.into_iter().map(Cell::Game));
        for e in ENGINES.iter().filter(|e| !self.moddable(e) && games.iter().any(|g| g.engine.id == e.id)) {
            let why = if self.cfg.engines.contains_key(e.id) { tr!("la version installée ne gère pas encore les mods") } else { tr!("moteur à installer d'abord") };
            cells.push(Cell::Title(format!("{} : {why}", e.console)));
        }
        cells
    }

    pub fn jukebox_cells(&self, games: &[Game]) -> Vec<Cell> {
        let mut notes = self.music_note(games).into_iter().map(Cell::Title);
        let first = notes.next();
        let full = (0..games.len()).filter(|&i| !self.songs(&games[i].key).is_empty()).map(Cell::Game);
        first.into_iter().chain(full).chain(notes).collect()
    }

    fn mods_size(&self, game: &Game) -> u64 {
        self.usage.as_ref().and_then(|u| u.get(&game.key)).map_or(0, |u| u.parts()[3])
    }

    pub fn grid(&mut self, ui: &mut Ui, area: Rect, salt: &str, games: &[Game], cells: Vec<Cell>) {
        scroll(ui, area, salt, |ui, space| {
            let part = |cols: usize| (space.width() - GAP * (cols - 1) as f32) / cols as f32;
            let side = part(Style::default().columns(space.width()));
            // Un boîtier 3DS, plus large qu'un GameCube, a la même hauteur.
            let mut tall = part(self.cfg.style.columns(space.width())) / 0.712;
            // Que des boîtiers 3DS ici : autant que leurs colonnes remplissent la rangée.
            if cfg!(target_os = "android") {
                let wide = games.iter().map(|g| self.ratio(g)).fold(1.0, f32::max);
                let cols = ((space.width() + GAP) / (tall * wide + GAP)).round().max(1.0);
                tall = part(cols as usize) / wide;
            }
            let (mut x, mut y, mut height) = (space.left(), space.top(), 0.0);
            let parts: Vec<String> = cells.iter().filter_map(|c| if let Cell::Part(part, ..) = c { Some(part.clone()) } else { None }).collect();
            let mut seen = vec![];
            let mut placed: Vec<(Id, Rect)> = vec![];
            let order: Vec<usize> = cells.iter().filter_map(|c| if let Cell::Game(i) = c { Some(*i) } else { None }).collect();
            let home = self.tab == Tab::Home;
            let editing = home && self.editing();
            let liftable = self.liftable(ui);
            // La taille choisie pour un widget ou un jeu ; ailleurs que sur l'accueil, tout est moyen.
            let sizes = if home { self.cfg.style.sizes.clone() } else { Default::default() };
            let size = |key: &str| sizes.get(key).copied().unwrap_or(1).min(2) as usize;
            // Le fond de la rubrique en cours, peint sous ses tuiles une fois sa hauteur connue.
            let mut band: Option<(eframe::egui::layers::ShapeIdx, String, f32)> = None;
            let mut tile_height = SHORT;
            for cell in cells {
                let (w, h) = match &cell {
                    Cell::Game(i) | Cell::Liked(i) | Cell::Pinned(i, ..) => {
                        let k = [0.75, 1.0, 1.3][size(&format!("jeu:{}", games[*i].key))];
                        (tall * k * self.ratio(&games[*i]), tall * k + self.caption())
                    }
                    Cell::Title(_) => (space.width(), 24.0),
                    Cell::Part(.., titled) => (space.width(), if *titled { 30.0 } else { 0.0 }),
                    Cell::EditBar => (space.width(), 64.0),
                    Cell::Bar => (space.width(), 42.0),
                    Cell::Tools(..) => (space.width(), 42.0),
                    Cell::Widget(id) => ((side + GAP) * (1 + size(&format!("widget:{id}"))) as f32 - GAP, SHORT),
                    // À la hauteur des tuiles de sa rubrique, pour rester sur leur rangée.
                    Cell::Fill(_) => (side * 0.62, tile_height),
                    _ => ((side + GAP) * cell.span() as f32 - GAP, SHORT),
                };
                if !matches!(cell, Cell::Part(..) | Cell::Fill(_)) {
                    tile_height = h;
                }
                // Une rangée ne mélange pas les hauteurs : jaquettes et tuiles d'action restent alignées.
                if x > space.left() && (x + w > space.right() + 1.0 || h != height) {
                    (x, y) = (space.left(), y + height + GAP);
                }
                height = h;
                if let Cell::Part(part, ..) = &cell {
                    // La rubrique d'avant s'arrête au-dessus de celle-ci.
                    if let Some((idx, key, top)) = band.take() {
                        self.paint_band(ui, idx, &key, Rect::from_x_y_ranges(space.x_range(), top..=y - GAP));
                    }
                    tile_height = SHORT;
                    band = Some((ui.painter().add(eframe::egui::Shape::Noop), part.clone(), y));
                }
                let mut rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
                x += w + GAP;
                let goal = rect;
                let spot = (self.arranging.is_some() || liftable && ui.is_rect_visible(rect)).then(|| cell.spot(games, self.tab)).flatten();
                if let Some((group, key)) = spot.as_ref().filter(|_| self.arranging.is_some()) {
                    // Les tuiles glissent vers leur nouvelle place ; `space` compense le défilement.
                    let id = Id::unique(("place", group, key));
                    let slide = |axis: &str, to: f32| ui.ctx().animate_value_with_time(id.with(axis), to, 0.14);
                    rect = Rect::from_min_size(space.min + vec2(slide("x", rect.left() - space.left()), slide("y", rect.top() - space.top())), rect.size());
                }
                self.touched = None;
                let rank = (rect.left() - space.left() + rect.top() - space.top()) / 170.0;
                self.arrive(ui, rect, rank, |app, ui| app.cell(ui, rect, games, cell, &parts));
                placed.extend(self.touched.map(|t| (t.0, goal)));
                if let (Some((group, key)), Some((id, clicked, focus))) = (spot, self.touched) {
                    if self.arranging.as_ref().is_some_and(|mode| mode.follow && mode.held.as_ref().is_some_and(|h| h.id == id)) {
                        self.ux.follow();
                    }
                    if editing {
                        self.badges(ui, rect, &key, true);
                    }
                    seen.push(Seen { group, key, rect: goal, id, clicked, focus });
                }
            }
            if let Some((idx, key, top)) = band.take() {
                self.paint_band(ui, idx, &key, Rect::from_x_y_ranges(space.x_range(), top..=y + height));
            }
            // À la manette : X retire la tuile visée, Start change sa taille.
            if editing && self.arranging.as_ref().is_some_and(|m| m.held.is_none())
                && let Some(s) = seen.iter().find(|s| s.focus)
            {
                let key = s.key.clone();
                // Le curseur passe à la voisine, dans le même groupe : sans elle, il repartirait tout en haut.
                let mates: Vec<_> = seen.iter().filter(|o| o.group == s.group).collect();
                let at = mates.iter().position(|o| o.key == key).unwrap_or(0);
                let next = mates.get(at + 1).or(at.checked_sub(1).and_then(|i| mates.get(i))).map(|o| o.id);
                let (gone, grow) = ui.input(|i| (i.key_pressed(Key::F), i.key_pressed(Key::T)));
                if gone {
                    self.unpin(&key);
                    self.ux.refocus = next;
                } else if grow {
                    self.resize(&key);
                }
            }
            if let Some(mode) = &mut self.arranging {
                mode.follow = false;
                self.arrange(ui, &seen, false);
            } else {
                self.catch(ui, &seen);
            }
            let step = ui::jump(ui);
            let focused = ui.memory(|m| m.focused());
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) && self.arranging.is_none()
                && let Some(id) = focused.and_then(|id| below(&placed, id))
            {
                self.ux.refocus = Some(id);
            }
            let at = order.iter().position(|i| Some(Id::unique(("jeu", &games[*i].key))) == focused);
            if let Some(at) = at.filter(|_| step != 0 && self.arranging.is_none()) {
                let letters: Vec<char> = order.iter().map(|i| ui::initial(&games[*i].title)).collect();
                if let Some(to) = ui::next_letter(&letters, at, step) {
                    self.ux.refocus = Some(Id::unique(("jeu", &games[order[to]].key)));
                }
            }
            ui.allocate_space(vec2(1.0, y + height - space.top() + GAP + 16.0));
        });
    }

    pub fn cell(&mut self, ui: &mut Ui, rect: Rect, games: &[Game], cell: Cell, parts: &[String]) {
        match cell {
            Cell::Game(i) => self.game_tile(ui, rect, &games[i], "jeu"),
            Cell::Liked(i) => self.game_tile(ui, rect, &games[i], "favori"),
            Cell::Part(part, title, titled) => {
                if titled {
                    self.part_title(ui, rect, &part, &title, parts);
                }
            }
            Cell::Pinned(i, _, part) => self.game_tile(ui, rect, &games[i], &part),
            Cell::Fill(part) => self.fill_tile(ui, rect, &part),
            Cell::EditBar => self.edit_bar(ui, rect),
            Cell::Bar => self.home_buttons(ui, rect),
            Cell::Folder(_) => {}
            Cell::Resume(i) => self.resume_tile(ui, rect, &games[i]),
            Cell::Widget(id) => self.widget_tile(ui, rect, games, id, ""),
            Cell::Piece => {} // seulement dans la grille (voir `grille.rs`)
            Cell::Title(title) => {
                text(ui.painter(), rect.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &title, 17.0, true, self.ux.pal.text, rect.width());
            }
            Cell::Tools(title, first) => {
                // On vient d'ouvrir une console pour ses jeux : le curseur y va, pas sur le tri.
                if let (Some(_), Some(first)) = (self.console, first) {
                    self.ux.first.get_or_insert(first);
                }
                let field = Rect::from_min_max(pos2(rect.right() - 300.0, rect.top()), rect.max);
                let sort = Rect::from_min_max(pos2(field.left() - 232.0, rect.top()), pos2(field.left() - 14.0, rect.bottom()));
                let sizer = pos2(sort.left() - 124.0, rect.top());
                text(ui.painter(), rect.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &title, 17.0, true, self.ux.pal.text, (sizer.x - rect.left() - 16.0).min(400.0));
                if let Some(bigger) = self.sizer(ui, sizer, "taille jaquettes", rect.height()) {
                    self.size_covers(bigger);
                }
                if self.ux.button(ui, sort, Id::unique("tri"), self.cfg.sort.label(), Kind::Plain) {
                    self.cfg.sort = self.cfg.sort.next();
                    self.save();
                }
                // Une image plus tard : le premier jeu est alors celui de la nouvelle recherche.
                if std::mem::take(&mut self.searched) && first.is_some() {
                    self.ux.refocus = first;
                }
                self.searched = self.ux.field(ui, field, Id::unique("recherche"), &mut self.search, tr!("Rechercher un jeu"), 60);
                if first.is_none() && !self.search.is_empty() {
                    let at = rect.center_bottom() + vec2(0.0, 70.0);
                    text(ui.painter(), at, Align2::CENTER_CENTER, tr!("Aucun jeu ne correspond"), 17.0, true, self.ux.pal.muted, rect.width());
                }
            }
            Cell::Console(console, count) => self.console_tile(ui, rect, console, count),
            Cell::Welcome => {
                let framed = self.ux.skin != crate::habillage::Skin::Standard;
                if framed {
                    self.ux.glass(ui.painter(), rect, 22.0);
                }
                let (p, pal) = (ui.painter(), self.ux.pal);
                let (pad_x, pad_y) = if framed { (16.0, 12.0) } else { (4.0, 0.0) };
                let max_w = (rect.width() - pad_x * 2.0 - 4.0).max(120.0);
                let title = text(p, rect.min + vec2(pad_x, pad_y), Align2::LEFT_TOP, tr!("Bienvenue dans Decompii"), if framed { 23.0 } else { 25.0 }, true, pal.text, max_w);
                let body = if cfg!(target_os = "android") {
                    tr!("Tes jeux 3DS recompilés pour cette console, sans émulateur.")
                } else {
                    tr!("Tes jeux Nintendo et Sega recompilés pour ton PC, sans émulateur. Choisis le dossier où ils sont déjà : rien n'est copié ni déplacé.")
                };
                let at = Rect::from_min_size(rect.left_bottom() + vec2(pad_x, -42.0 - if framed { 10.0 } else { 0.0 }), vec2(230.0, 40.0));
                // Plus petit si la traduction est longue : le texte s'arrête au-dessus du bouton.
                let start = title.left_bottom() + vec2(0.0, 6.0);
                let fits = |size: f32| paragraph(p, start, body, size, false, Color32::TRANSPARENT, max_w, 4).bottom() <= at.top() - 6.0;
                let size = [15.0, 14.0, 13.0].into_iter().find(|&s| fits(s)).unwrap_or(12.0);
                paragraph(p, start, body, size, false, pal.muted, max_w, 4);
                #[cfg(target_os = "android")]
                if games.is_empty() {
                    if self.ux.button(ui, at, Id::unique("ouvrir jeux"), tr!("Ajouter des jeux"), Kind::Primary) {
                        self.open_engine();
                    }
                } else if self.ux.button(ui, at, Id::unique("voir jeux"), tr!("Voir mes jeux"), Kind::Primary) {
                    self.switch(Tab::Games);
                }
                #[cfg(not(target_os = "android"))]
                if self.ux.button(ui, at, Id::unique("ouvrir jeux"), tr!("Choisir mon dossier"), Kind::Primary) {
                    self.pick(Pick::Games(""));
                }
            }
            Cell::AddFolder => {
                #[cfg(target_os = "android")]
                if self.action_tile(ui, rect, tr!("Ajouter des jeux"), TEAL, "+") {
                    self.open_engine();
                }
                #[cfg(not(target_os = "android"))]
                if self.action_tile(ui, rect, tr!("Ajouter un dossier de jeux"), TEAL, "+") {
                    self.pick(Pick::Games(""));
                }
            }
            Cell::Album => {
                #[cfg(not(target_os = "android"))]
                if self.action_tile(ui, rect, tr!("Album de captures"), CORAL, "photo") {
                    self.open_captures(None);
                }
            }
            Cell::Feats => {
                if self.action_tile(ui, rect, tr!("Succès"), ui::AMBER, "étoile") {
                    self.open_feats(None);
                }
            }
            Cell::BigPicture => {
                if self.action_tile(ui, rect, tr!("Passer en Big Picture"), ui::IRIS, "TV") {
                    self.toggle_big();
                }
            }
            Cell::Customize => {
                if self.action_tile(ui, rect, crate::langue::t(crate::home::EDIT), ui::GREEN, "*") {
                    self.toggle_arranging();
                }
            }
            Cell::Update(engine, tag) => {
                // Le logo de la console et une flèche : on voit de qui il s'agit sans passer dessus.
                let label = tr!("Mise à jour {0} {1}", engine.console, tag);
                let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("action", &label)), &label);
                let (p, color, round) = (ui.painter().clone(), rgb(engine.color), RADIUS.min(r.width() * 0.16));
                gradient(&p, r, round, [color.lerp_to_gamma(Color32::WHITE, 0.14), color.lerp_to_gamma(Color32::BLACK, 0.4)]);
                let large = r.width() >= 150.0;
                self.logo(&p, if large { r.shrink2(vec2(20.0, r.height() * 0.3)) } else { r.shrink(r.width() * 0.17) }, engine);
                let size = (r.width() * 0.13).clamp(9.0, 18.0);
                let c = r.right_top() + vec2(-size - 5.0, size + 5.0);
                p.circle_filled(c, size, AMBER);
                let (up, line) = (size * 0.5, eframe::egui::Stroke::new(size * 0.2, DARK_INK));
                p.line_segment([c + vec2(0.0, up), c - vec2(0.0, up)], line);
                p.line(vec![c + vec2(-up * 0.75, -up * 0.2), c - vec2(0.0, up), c + vec2(up * 0.75, -up * 0.2)], line);
                if large {
                    text(&p, r.center_bottom() - vec2(0.0, 12.0), Align2::CENTER_BOTTOM, &label, 14.0, true, Color32::WHITE, r.width() - 20.0);
                }
                if focus {
                    self.ux.ring(ui, r, round);
                }
                if clicked {
                    self.open_drawer(ENGINES_DRAWER, Some(Id::unique(("moteur", engine.id, "installer"))));
                }
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn open_games_dir(&mut self) {
        if let Err(e) = open_folder(&self.cfg.games_dir(&self.dir)) {
            self.toast(tr!("Dossier inaccessible : {0}", e));
        }
    }

    pub fn add_folder(&mut self, dir: PathBuf) {
        if !self.cfg.game_dirs.contains(&dir) {
            self.cfg.game_dirs.push(dir);
            self.save();
            self.rescan();
        }
    }

    /// Socle commun des tuiles. Rend le rectangle à peindre, le clic et le focus.
    pub fn tile(&mut self, ui: &Ui, rect: Rect, id: Id, label: &str) -> (Rect, bool, bool) {
        let resp = self.ux.hit(ui, rect, id, label);
        let grow = ui.ctx().animate_bool_with_time(id.with("taille"), resp.has_focus(), 0.14) * 4.0;
        let press = if resp.is_pointer_button_down_on() { 4.0 } else { 0.0 };
        let mut r = rect.expand(grow - press);
        self.touched = Some((id, resp.clicked(), resp.has_focus()));
        // En mode édition, les tuiles de l'accueil frémissent, chacune à son rythme.
        if self.tab == Tab::Home && self.arranging.as_ref().is_some_and(|m| m.held.as_ref().is_none_or(|h| h.id != id)) {
            let phase = (id.value() % 628) as f64 / 100.0;
            let t = ui.input(|i| i.time);
            r = r.translate(vec2((t * 7.0 + phase).sin() as f32 * 1.2, (t * 9.0 + phase).cos() as f32 * 1.2));
        }
        // Tenue, la tuile flotte au-dessus des autres.
        if self.arranging.as_ref().and_then(|mode| mode.held.as_ref()).is_some_and(|h| h.id == id) {
            let sway = ui.input(|i| (i.time * 7.0).sin()) as f32;
            r = r.expand(3.0).translate(vec2(0.0, -6.0 - 2.5 * sway));
            self.ux.shadow(ui.painter(), r, RADIUS, 26);
        }
        self.ux.shadow(ui.painter(), r, self.rounding(r, RADIUS), 9);
        // En mode rangement, un clic prend la tuile au lieu de l'ouvrir.
        (r, resp.clicked() && self.arranging.is_none(), resp.has_focus())
    }

    fn action_tile(&mut self, ui: &Ui, rect: Rect, label: &str, color: Color32, sign: &str) -> bool {
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("action", label)), label);
        let round = self.rounding(r, RADIUS.min(r.width() * 0.16));
        if self.ux.skin == crate::habillage::Skin::Standard {
            gradient(ui.painter(), r, round, self.ux.pal.plate);
        } else {
            self.ux.glass(ui.painter(), r, round);
        }
        let p = ui.painter();
        // Petite (grille zoomée), la tuile ne garde que son signe : son nom est dans le bandeau et le titre du haut.
        let small = r.width() < 150.0;
        let c = if small { r.center() } else { r.center_top() + vec2(0.0, r.height() * 0.34) };
        let size = if small { (r.width() * 0.22).clamp(12.0, 23.0) } else { 23.0 };
        self.ux.skin.action_badge(p, c, size, sign, color, &self.ux.pal);
        if !small {
            paragraph(p, pos2(r.left() + 14.0, r.top() + r.height() * 0.62), label, 14.0, true, self.ux.pal.text, r.width() - 24.0, 2);
        }
        if focus {
            self.ux.ring(ui, r, round);
        }
        clicked
    }

    /// Le logo de la console, le plus grand possible au milieu de cette place.
    pub fn logo(&self, p: &Painter, place: Rect, console: &Engine) {
        if let Some(logo) = self.logos.get(console.id) {
            let size = logo.resolution_vec2();
            let k = (place.size() / size).min_elem();
            ui::picture(p, Rect::from_center_size(place.center(), size * k), 0.0, logo.id(), ui::FULL, Color32::WHITE);
        }
    }

    fn console_tile(&mut self, ui: &Ui, rect: Rect, console: &'static Engine, count: usize) {
        let plural = if count > 1 { "x" } else { "" };
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("console", console.id)), &tr!("{0}  ·  {1} jeu{2}", console.console, count, plural));
        let color = self.skin.as_ref().and_then(|a| a.tint).map_or(rgb(console.color), rgb);
        let radius = self.rounding(r, RADIUS);
        if self.skin_image(ui, r, radius) {
            if focus {
                self.ux.ring(ui, r, radius);
            }
            if clicked {
                self.switch(Tab::Games);
                self.console = Some(console);
            }
            return;
        }
        let p = ui.painter();
        gradient(p, r, radius, [color.lerp_to_gamma(Color32::WHITE, 0.22), color.lerp_to_gamma(Color32::BLACK, 0.16)]);
        if r.width() < 150.0 {
            self.logo(p, r.shrink(r.width() * 0.18), console);
        } else {
            self.logo(p, Rect::from_min_max(r.min + vec2(26.0, 18.0), r.max - vec2(26.0, 42.0)), console);
            let name = self.skin.as_ref().map(|a| a.name.trim()).filter(|n| !n.is_empty()).unwrap_or(console.console);
            text(p, r.center_bottom() - vec2(0.0, 15.0), Align2::CENTER_BOTTOM, name, 12.0, true, Color32::from_white_alpha(225), r.width() - 20.0);
        }
        if focus {
            self.next_wall = Some(Wall { blur: None, accent: color });
            self.ux.ring(ui, r, radius);
        }
        if clicked {
            self.switch(Tab::Games);
            self.console = Some(console);
        }
    }

    /// Jaquette entière, centrée dans la place donnée, ou tuile typographique à défaut.
    /// Les cases prennent la forme de la jaquette.
    pub fn ratio(&self, game: &Game) -> f32 {
        let loaded = self.covers.get(&game.key).and_then(Option::as_ref).map(|c| c.tex.resolution_vec2());
        let out = if game.engine.cardboard() { ui::CARTON } else { Vec2::ZERO };
        loaded.map_or(game.engine.box_ratio, |size| ((size.x / size.y + out.x) / (1.0 + out.y)).clamp(0.6, 1.5))
    }

    pub fn artwork(&mut self, p: &Painter, r: Rect, radius: f32, game: &Game) -> Wall {
        self.want_cover(game);
        if game.engine.cardboard() {
            self.want_logo(game);
        }
        let color = rgb(game.engine.color);
        match self.covers.get(&game.key) {
            Some(Some(c)) => {
                let size = c.tex.resolution_vec2();
                let fit = Rect::from_center_size(r.center(), size * (r.width() / size.x).min(r.height() / size.y));
                if game.engine.cardboard() {
                    ui::carton(p, r, c.tex.id(), size, self.sides(game, c.frank));
                } else {
                    ui::picture(p, fit, radius, c.tex.id(), ui::FULL, Color32::WHITE);
                }
                Wall { blur: Some(c.blur.id()), accent: c.accent }
            }
            _ => {
                gradient(p, r, radius, [color.lerp_to_gamma(Color32::WHITE, 0.14), color.lerp_to_gamma(Color32::BLACK, 0.34)]);
                let size = (r.height() * 0.115).clamp(14.0, 26.0);
                if r.width() >= 90.0 {
                    paragraph(p, r.min + vec2(13.0, r.height() * 0.28), &game.title, size, true, Color32::WHITE, r.width() - 24.0, 4);
                } else {
                    // Une vignette trop petite : le titre n'y tiendrait pas, ses initiales si.
                    let short: String = game.title.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).take(2).collect();
                    text(p, r.center(), Align2::CENTER_CENTER, &short.to_uppercase(), r.width() * 0.4, true, Color32::WHITE, r.width());
                }
                Wall { blur: None, accent: color }
            }
        }
    }

    /// Le nom d'un jeu, et des amis qui y jouent : l'anneau et les lecteurs d'écran le disent.
    pub fn called(&self, game: &Game) -> String {
        let names: Vec<&str> = self.on(game).map(|(_, f)| f.name.as_str()).collect();
        if names.is_empty() { game.title.clone() } else { tr!("{0}  ·  {1} y joue{2}", game.title, names.join(", "), if names.len() > 1 { "nt" } else { "" }) }
    }

    fn on(&self, game: &Game) -> impl Iterator<Item = &(EndpointId, Friend)> {
        let title = game.title.to_lowercase();
        self.players.iter().filter(move |(_, f)| f.status().and_then(|s| s.playing.as_ref()).is_some_and(|p| p.to_lowercase() == title))
    }

    /// Les amis en train d'y jouer, en bas à droite de la jaquette.
    fn faces(&mut self, p: &Painter, r: Rect, game: &Game) {
        let here: Vec<_> = self.on(game).take(3).map(|(id, f)| (*id, f.mii.clone())).collect();
        for (i, (id, look)) in here.iter().enumerate() {
            let c = r.right_bottom() - vec2(27.0 + i as f32 * 30.0, 27.0);
            p.circle_filled(c, 22.5, TEAL);
            self.portrait(p, c, 20.0, id.as_bytes(), look.as_deref(), false);
        }
    }

    /// Avec deux écrans, le titre du jeu choisi est déjà sur l'autre : en bas, rien que les jaquettes.
    fn caption(&self) -> f32 {
        if self.dual && matches!(self.tab, Tab::Home | Tab::Games) { 0.0 } else { CAPTION }
    }

    fn game_tile(&mut self, ui: &Ui, rect: Rect, game: &Game, kind: &str) {
        let (cover, caption) = rect.split_top_bottom_at_y(rect.bottom() - self.caption());
        let id = Id::unique((kind, &game.key));
        // Le même jeu peut être sur les deux écrans : celui que la manette ne vise pas prend un autre nom.
        let name = if self.ux.fenced { id.with("dessous") } else { id };
        let (r, clicked, focus) = self.tile(ui, cover, name, &self.called(game));
        if clicked {
            self.opened_from = Some(id);
            match self.tab {
                Tab::Mods => self.open_mods(game),
                Tab::Music => (self.jukebox.open, self.ux.refocus) = (Some(game.key.clone()), Some(Id::unique(("musique", &game.key, 0usize)))),
                _ => self.open_sheet(game),
            }
        }
        // Hors de vue : ni peinture, ni téléchargement de jaquette.
        if !ui.is_rect_visible(rect.expand(4.0)) {
            return;
        }
        let pal = self.ux.pal;
        let p = ui.painter();
        let wall = self.artwork(p, r, 14.0, game);
        if caption.height() > 0.0 {
            let ink = if focus { pal.ink(pal.accent) } else { pal.text };
            let title = text(p, caption.min + vec2(2.0, 9.0), Align2::LEFT_TOP, &game.title, 14.5, true, ink, caption.width() - 4.0);
            let chip = Rect::from_min_size(title.left_bottom() + vec2(0.0, 3.0), vec2(12.0 + game.short().len() as f32 * 7.2, 17.0));
            p.rect_filled(chip, 7.0, rgb(game.engine.color));
            text(p, chip.center(), Align2::CENTER_CENTER, game.short(), 10.0, true, Color32::WHITE, chip.width());
            let played = match (self.tab, self.mods_size(game)) {
                (Tab::Mods, 0) => tr!("Aucun mod installé").into(),
                (Tab::Mods, n) => tr!("{0} de mods", size(n)),
                (Tab::Music, _) => match self.songs(&game.key).len() {
                    1 => tr!("1 musique").into(),
                    n => tr!("{0} musiques", n),
                },
                _ => self.cfg.stats.get(&game.key).filter(|s| s.last > 0).map_or(tr!("Jamais joué").into(), |s| duration(s.secs)),
            };
            text(p, chip.right_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, &played, 12.0, false, pal.muted, caption.right() - chip.right() - 9.0);
        }
        if self.cfg.favourites.contains(&game.key) {
            let c = r.right_top() + vec2(-19.0, 18.0);
            p.circle_filled(c, 13.0, Color32::from_black_alpha(150));
            ui::heart(p, c, 6.5, CORAL);
        }
        self.faces(p, r, game);
        if focus {
            self.next_wall = Some(wall);
            self.ux.ring(ui, r, 14.0);
            // En mode édition, X retire le jeu de sa rubrique (voir `grid`).
            if self.arranging.is_none() && ui.input(|i| i.key_pressed(Key::F)) {
                self.toggle_favourite(&game.key);
            }
        }
    }

    fn resume_tile(&mut self, ui: &Ui, rect: Rect, game: &Game) {
        self.want_cover(game);
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("jeu", &game.key)), &tr!("Reprendre {0}", self.called(game)));
        if clicked {
            self.opened_from = None;
        }
        let p = ui.painter();
        match self.covers.get(&game.key) {
            Some(Some(c)) => ui::picture(p, r, RADIUS, c.blur.id(), Rect::from_min_max(pos2(0.0, 0.2), pos2(1.0, 0.8)), Color32::from_gray(140)),
            _ => {
                let color = rgb(game.engine.color);
                gradient(p, r, RADIUS, [color.lerp_to_gamma(Color32::BLACK, 0.35), color.lerp_to_gamma(Color32::BLACK, 0.6)]);
            }
        }
        let art = Rect::from_min_size(r.min + vec2(14.0, 14.0), Vec2::splat(r.height() - 28.0));
        let wall = self.artwork(p, art, 14.0, game);
        let x = art.right() + 18.0;
        let width = r.right() - x - 14.0;
        let title = paragraph(p, pos2(x, r.top() + 18.0), &game.title, 19.0, true, Color32::WHITE, width, 2);
        let played = self.cfg.stats.get(&game.key).map_or(0, |s| s.secs);
        text(p, title.left_bottom() + vec2(0.0, 4.0), Align2::LEFT_TOP, &duration(played), 13.0, false, Color32::from_white_alpha(220), width);
        let pill = Rect::from_min_size(pos2(x, r.bottom() - 46.0), vec2(116.0, 32.0));
        p.rect_filled(pill, 16.0, Color32::from_white_alpha(235));
        text(p, pill.center(), Align2::CENTER_CENTER, tr!("Reprendre"), 14.0, true, DARK_INK, 110.0);
        self.faces(p, r, game);
        if focus {
            self.next_wall = Some(wall);
            self.ux.ring(ui, r, RADIUS);
        }
        if clicked {
            self.open_sheet(game);
        }
    }

    fn storage(&mut self, ui: &Ui, at: &mut Rect) {
        let (pal, space, games) = (self.ux.pal, *at, self.games.clone());
        let p = ui.painter().clone();
        let Some(usage) = self.usage.clone() else {
            text(&p, space.center_top() + vec2(0.0, 120.0), Align2::CENTER_CENTER, tr!("Mesure de la place…"), 19.0, true, pal.muted, space.width());
            return;
        };
        let mut y = space.top();
        {
            for d in &self.disks {
                let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 74.0));
                y += 84.0;
                gradient(&p, r, 22.0, pal.plate);
                text(&p, r.min + vec2(20.0, 14.0), Align2::LEFT_TOP, &if d.name.is_empty() { tr!("Disque interne").into() } else { tr!("Disque {0}", d.name) }, 17.0, true, pal.text, 300.0);
                let color = if d.free < d.total / 10 { CORAL } else { GREEN };
                let free = tr!("{0} libres sur {1}", size(d.free), size(d.total));
                text(&p, r.right_top() + vec2(-20.0, 15.0), Align2::RIGHT_TOP, &free, 15.0, true, color, 500.0);
                let bar = Rect::from_min_max(r.min + vec2(20.0, 46.0), r.max - vec2(20.0, 14.0));
                let used = (d.total - d.free) as f32 / d.total as f32;
                p.rect_filled(bar, 7.0, pal.bg[0]);
                p.rect_filled(bar.with_max_x(bar.left() + bar.width() * used.max(0.02)), 7.0, color);
            }
            // La mémoire vive : une autre place que celle des disques, mais c'est ici qu'on la cherche.
            if let Some((all, free)) = crate::library::memory() {
                let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 74.0));
                y += 84.0;
                gradient(&p, r, 22.0, pal.plate);
                let name = text(&p, r.min + vec2(20.0, 14.0), Align2::LEFT_TOP, tr!("Mémoire vive"), 17.0, true, pal.text, 220.0);
                let mine = crate::storage::own_memory();
                if mine > 0 {
                    text(&p, pos2(name.right() + 14.0, name.bottom() - 2.0), Align2::LEFT_BOTTOM, &tr!("Decompii en utilise {0}", size(mine)), 13.0, false, pal.muted, 300.0);
                }
                let color = if free < all / 10 { CORAL } else { GREEN };
                text(&p, r.right_top() + vec2(-20.0, 15.0), Align2::RIGHT_TOP, &tr!("{0} libres sur {1}", size(free), size(all)), 15.0, true, color, 400.0);
                let bar = Rect::from_min_max(r.min + vec2(20.0, 46.0), r.max - vec2(20.0, 14.0));
                p.rect_filled(bar, 7.0, pal.bg[0]);
                p.rect_filled(bar.with_max_x(bar.left() + bar.width() * ((all - free.min(all)) as f32 / all as f32).max(0.02)), 7.0, color);
            }
            let mut sum = [0; 4];
            usage.values().for_each(|u| (0..4).for_each(|i| sum[i] += u.parts()[i]));
            let line = y + 15.0;
            let all = tr!("Tes jeux : {0}", size(sum.iter().sum()));
            let mut x = text(&p, pos2(space.left() + 4.0, line), Align2::LEFT_CENTER, &all, 17.0, true, pal.text, 300.0).right() + 28.0;
            for ((name, color), bytes) in PARTS.into_iter().zip(sum) {
                let name = t(name);
                if x + 120.0 > space.right() {
                    break;
                }
                p.circle_filled(pos2(x, line), 6.0, color);
                x = text(&p, pos2(x + 13.0, line), Align2::LEFT_CENTER, &format!("{name}  {}", size(bytes)), 13.0, false, pal.muted, 260.0).right() + 26.0;
            }
            y += 40.0;
            let empty: u64 = usage.values().map(|u| u.empty).sum();
            if cfg!(windows) || empty > 0 || self.squeezing.is_some() {
                self.squeeze_row(ui, Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 76.0)), empty);
                y += 86.0;
            }
            let mut rows: Vec<(&Game, Usage)> = games.iter().filter_map(|g| Some((g, *usage.get(&g.key)?))).collect();
            rows.sort_by_key(|(_, u)| std::cmp::Reverse(u.total()));
            let largest = rows.first().map_or(1, |(_, u)| u.total().max(1));
            for (game, u) in rows {
                self.storage_row(ui, Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 76.0)), game, u, largest);
                y += 86.0;
            }
        }
        at.min.y = y;
    }

    fn squeeze_row(&mut self, ui: &Ui, r: Rect, empty: u64) {
        let pal = self.ux.pal;
        gradient(ui.painter(), r, 20.0, pal.plate);
        let button = Rect::from_min_size(pos2(r.right() - 158.0, r.center().y - 20.0), vec2(144.0, 40.0));
        let what = if cfg!(not(windows)) {
            tr!("Retire le vide à la fin de tes cartouches 3DS : {0}. Le jeu, lui, ne change pas.", size(empty))
        } else {
            tr!("Windows range tes jeux plus serrés, souvent d'un tiers. Tes copies restent identiques et rien n'est ralenti.").into()
        };
        let width = button.left() - r.left() - 38.0;
        text(ui.painter(), r.min + vec2(20.0, 10.0), Align2::LEFT_TOP, tr!("Gagner de la place"), 16.0, true, pal.text, width);
        ui::paragraph(ui.painter(), r.min + vec2(20.0, 32.0), &what, 13.0, false, pal.muted, width, 2);
        match self.squeezing {
            Some((done, all)) => {
                text(ui.painter(), button.center(), Align2::CENTER_CENTER, &format!("{done} / {all}"), 16.0, true, pal.ink(pal.second), 144.0);
            }
            None if self.ux.button(ui, button, Id::unique("compresser"), tr!("Compresser"), Kind::Primary) => self.squeeze(),
            None => {}
        }
    }

    fn storage_row(&mut self, ui: &Ui, r: Rect, game: &Game, u: Usage, largest: u64) {
        let pal = self.ux.pal;
        let asking = self.confirm.as_ref() == Some(&game.key);
        // Le moteur d'Android a ses propres mods : la ligne garde deux boutons.
        let tight = r.width() < 640.0 || cfg!(target_os = "android");
        let (doomed, packable) = (format!("archive:{}", game.key), game.packed || crate::archive::can(game));
        let shelving = packable && self.confirm.as_ref() == Some(&doomed);
        let packing = self.packing.as_ref().filter(|p| p.key == game.key).map(|p| p.progress.clone());
        let slot = |n: f32| Rect::from_min_size(pos2(r.right() - n * 132.0 - 6.0, r.center().y - 20.0), vec2(124.0, 40.0));
        if ui.is_rect_visible(r) {
            let p = ui.painter();
            gradient(p, r, 20.0, pal.plate);
            self.artwork(p, Rect::from_min_size(r.min + vec2(12.0, 8.0), vec2(43.0, 60.0)), 6.0, game);
            // Étroit, « Mods » s'efface : il reste sur la fiche du jeu.
            let (x, right) = (r.left() + 72.0, slot(if asking || shelving || packing.is_some() { 2.0 } else { 2.0 - f32::from(tight) + f32::from(packable) }).left() - 18.0);
            text(p, pos2(right, r.center().y), Align2::RIGHT_CENTER, &size(u.total()), 18.0, true, pal.text, 110.0);
            let width = right - 110.0 - x;
            text(p, pos2(x, r.top() + 10.0), Align2::LEFT_TOP, &game.title, 16.0, true, pal.text, width);
            if asking {
                self.ux.spoken = tr!("Supprimer {0} pour {1} ? Le jeu sera recompilé.", size(u.freeable()), game.title);
            }
            let ask = if game.inner.is_empty() { tr!("Archiver ? Ta copie revient, identique, au lancement.") } else { tr!("Archiver ? Le jeu est sorti de son .zip et vérifié ; le .zip est supprimé.") };
            if shelving {
                self.ux.spoken = ask.into();
            }
            let (detail, ink) = if shelving {
                (ask.into(), pal.ink(CORAL))
            } else if asking {
                (tr!("Supprimer {0} ? Copie, sauvegardes et mods restent ; le jeu sera recompilé.", size(u.freeable())), pal.ink(CORAL))
            } else {
                let named = [if game.packed { tr!("archive") } else { tr!("copie") }, tr!("compilé"), tr!("disque converti"), tr!("mods")].into_iter().zip(u.parts()).filter(|(_, n)| *n > 0);
                (named.map(|(name, n)| format!("{name} {}", size(n))).collect::<Vec<_>>().join("  ·  "), pal.muted)
            };
            text(p, pos2(x, r.top() + 32.0), Align2::LEFT_TOP, &detail, 13.0, asking || shelving, ink, width);
            let mut left = x;
            for ((_, color), part) in PARTS.into_iter().zip(u.parts()) {
                let w = width * (part as f64 / largest as f64) as f32;
                p.rect_filled(Rect::from_min_size(pos2(left, r.bottom() - 18.0), vec2(w, 7.0)), 2.0, color);
                left += w;
            }
        }
        let id = |what: &str| Id::unique(("place", what, &game.key));
        // La ligne elle-même se choisit : sans elle, la manette sauterait les jeux qui n'ont aucun bouton.
        let resp = self.ux.hit(ui, r, id("fiche"), &game.title);
        if resp.has_focus() {
            self.ux.ring(ui, r, 20.0);
        }
        if resp.clicked() {
            self.opened_from = Some(id("fiche"));
            self.open_sheet(game);
        }
        let mods = !tight && self.cfg.engines.contains_key(game.engine.id);
        // Les boutons sont sur la ligne : egui ne les trouve pas « à droite » d'elle, ni elle à leur gauche.
        let first = if self.freeing.as_ref() == Some(&game.key) {
            None
        } else if packing.is_some() {
            Some("arrêter")
        } else if shelving || packable && !asking {
            Some("archiver")
        } else if asking || !mods {
            (asking || u.freeable() > 0).then_some("libérer")
        } else {
            Some("mods")
        };
        if let Some(first) = first.map(id) {
            let (right, left) = ui.input(|i| (i.key_pressed(eframe::egui::Key::ArrowRight), i.key_pressed(eframe::egui::Key::ArrowLeft)));
            if right && resp.has_focus() {
                self.ux.refocus = Some(first);
            } else if left && ui.memory(|m| m.has_focus(first)) {
                self.ux.refocus = Some(id("fiche"));
            }
        }
        if self.freeing.as_ref() == Some(&game.key) {
            text(ui.painter(), slot(1.0).center(), Align2::CENTER_CENTER, tr!("En cours…"), 14.0, true, pal.ink(pal.second), 124.0);
        } else if let Some(p) = packing {
            let step = p.share.map_or_else(|| format!("{}…", p.label), |s| format!("{} {:.0} %", p.label, s * 100.0));
            text(ui.painter(), slot(2.0).center(), Align2::CENTER_CENTER, &step, 14.0, true, pal.ink(pal.second), 124.0);
            if self.ux.button(ui, slot(1.0), id("arrêter"), tr!("Annuler"), Kind::Plain) {
                self.ux.refocus = Some(id("fiche"));
                if self.packing.take().is_some_and(|p| p.auto) {
                    self.keep_whole(&game.key);
                }
            }
        } else if shelving {
            if self.ux.button(ui, slot(2.0), id("archiver"), tr!("Annuler"), Kind::Plain) {
                self.confirm = None;
            }
            if self.ux.button(ui, slot(1.0), id("confirmer"), tr!("Archiver"), Kind::Primary) {
                self.confirm = None;
                self.pack(game, false);
                self.ux.refocus = Some(id("fiche"));
            }
        } else if asking {
            if self.ux.button(ui, slot(2.0), id("libérer"), tr!("Annuler"), Kind::Plain) {
                self.confirm = None;
            }
            if self.ux.button(ui, slot(1.0), id("confirmer"), tr!("Supprimer"), Kind::Primary) {
                self.confirm = None;
                self.free(game);
            }
        } else {
            if mods && self.ux.button(ui, slot(2.0), id("mods"), tr!("Mods"), Kind::Plain) {
                self.open_mods(game);
            }
            if u.freeable() > 0 && self.ux.button(ui, slot(1.0), id("libérer"), tr!("Libérer"), Kind::Plain) {
                self.confirm = Some(game.key.clone());
            }
            if packable && self.ux.button(ui, slot(if tight { 2.0 } else { 3.0 }), id("archiver"), if game.packed { tr!("Restaurer") } else { tr!("Archiver") }, Kind::Plain) {
                if game.packed {
                    self.pack(game, false);
                    self.ux.refocus = Some(id("fiche"));
                } else {
                    self.confirm = Some(doomed);
                }
            }
        }
    }

    fn engines_list(&mut self, ui: &mut Ui, at: &mut Rect) {
        const STEP: f32 = 82.0;
        let space = *at;
        let row = |i: usize| Rect::from_min_size(space.min + vec2(0.0, i as f32 * STEP), vec2(space.width(), STEP - 10.0));
        self.own_card(ui, row(0));
        for (i, engine) in ENGINES.iter().enumerate() {
            self.engine_row(ui, row(i + 1), engine);
        }
        at.min.y = space.top() + (ENGINES.len() + 1) as f32 * STEP;
    }

    /// Decompii lui-même, au-dessus de ses moteurs.
    fn own_card(&mut self, ui: &Ui, r: Rect) {
        let pal = self.ux.pal;
        gradient(ui.painter(), r, 20.0, pal.plate);
        let badge = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(124.0, r.height() - 18.0));
        gradient(ui.painter(), badge, 14.0, [pal.accent.lerp_to_gamma(Color32::WHITE, 0.14), pal.accent]);
        text(ui.painter(), badge.center(), Align2::CENTER_CENTER, "Decompii", 19.0, true, ui::INK, badge.width() - 16.0);
        let button = Rect::from_min_size(pos2(r.right() - 184.0, r.center().y - 21.0), vec2(170.0, 42.0));
        let (note, ready) = match &self.update {
            updating::State::Looking => (tr!("Recherche d'une nouvelle version…").into(), false),
            updating::State::Current if !self.cfg.auto_update => (tr!("À jour.").into(), false),
            updating::State::Current => (tr!("À jour. Les nouvelles versions s'installent toutes seules.").into(), false),
            updating::State::Available(version) => (tr!("{0} est disponible. Tes jeux, sauvegardes et mods sont conservés.", version), false),
            updating::State::Ready(version) if cfg!(target_os = "android") => (tr!("La version {0} est téléchargée : Android demande ton accord pour l'installer. Tes jeux restent.", version), true),
            updating::State::Ready(version) => (tr!("La version {0} est installée, il ne manque qu'un redémarrage.", version), true),
            updating::State::Failed(e) => (e.clone(), false),
        };
        let name = text(ui.painter(), pos2(badge.right() + 18.0, r.top() + 12.0), Align2::LEFT_TOP, &tr!("Version {0}", updating::VERSION), 17.0, true, if ready { AMBER } else { pal.text }, 260.0);
        text(ui.painter(), name.left_bottom() + vec2(0.0, 1.0), Align2::LEFT_TOP, &note, 13.0, false, pal.muted, button.left() - name.left() - 16.0);
        if ready {
            if self.ux.button(ui, button, Id::unique("redémarrer"), if cfg!(target_os = "android") { tr!("Installer") } else { tr!("Redémarrer") }, Kind::Primary) {
                self.finish_update();
            }
        } else if matches!(self.update, updating::State::Available(_)) {
            if self.ux.button(ui, button, Id::unique("mettre à jour"), tr!("Mettre à jour"), Kind::Primary) {
                self.update_now();
            }
        } else if self.ux.button(ui, button, Id::unique("nouveautés"), tr!("Nouveautés"), Kind::Plain) {
            self.notes_open = true;
        }
    }

    /// Un moteur : le logo de sa console, où il en est, et à droite ce qu'on peut faire.
    fn engine_row(&mut self, ui: &mut Ui, r: Rect, engine: &'static Engine) {
        let pal = self.ux.pal;
        let p = ui.painter().clone();
        gradient(&p, r, 20.0, pal.plate);
        let badge = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(124.0, r.height() - 18.0));
        let color = rgb(engine.color);
        gradient(&p, badge, 14.0, [color.lerp_to_gamma(Color32::WHITE, 0.22), color.lerp_to_gamma(Color32::BLACK, 0.16)]);
        self.logo(&p, badge.shrink2(vec2(14.0, 7.0)), engine);

        let installed = self.cfg.engines.get(engine.id).cloned();
        let release = self.releases.get(engine.id).cloned().flatten();
        let update = self.update_of(engine).is_some();
        let id = |what: &str| Id::unique(("moteur", engine.id, what));
        let slot = |from_right: f32, width: f32| Rect::from_center_size(pos2(r.right() - 14.0 - from_right - width / 2.0, r.center().y), vec2(width, 42.0));
        // Étroit : la place va au texte, sans le lien vers les notes du moteur.
        let tight = r.width() < 780.0;
        let (news, main) = (slot(0.0, 130.0), if tight { slot(0.0, 170.0) } else { slot(142.0, 190.0) });
        let left = badge.right() + 18.0;
        let width = main.left() - left - 16.0;

        let name = text(&p, pos2(left, r.top() + 10.0), Align2::LEFT_TOP, engine.console, 17.0, true, pal.text, width * 0.6);
        let state = installed.as_ref().map_or(tr!("Pas encore installé").to_string(), |i| tr!("Version {0}", i.version));
        text(&p, pos2(name.right() + 12.0, name.center().y), Align2::LEFT_CENTER, &state, 13.0, true, if update { pal.ink(AMBER) } else { pal.muted }, left + width - name.right() - 12.0);
        let at = pos2(left, r.top() + 34.0);
        if let Some(&share) = self.installs.get(engine.id) {
            let label = if share > 0.0 && share < 1.0 { tr!("Téléchargement  {0} %", format!("{:.0}", share * 100.0)) } else { tr!("Installation…").into() };
            progress_bar(&p, at, main.right() - left, (share > 0.0 && share < 1.0).then_some(share), &label, &pal);
        } else {
            let (note, ink) = match (&release, self.missing.get(engine.id).filter(|m| !m.is_empty())) {
                _ if cfg!(target_os = "android") => (tr!("Fourni avec Decompii. Son menu ajoute des jeux depuis un PC ou un téléphone, et règle l'image et les codes.").into(), pal.muted),
                (_, Some(missing)) => (tr!(" Il manque sur ce PC : {0}.", missing.join(", ")).trim().to_string(), pal.ink(AMBER)),
                (Some(Err(e)), _) => (e.clone(), pal.ink(CORAL)),
                (Some(Ok(rel)), _) if update => (tr!("{0} est disponible. Tes jeux, sauvegardes et mods sont conservés.", rel.tag), pal.muted),
                _ => (tr!("Fait tourner tes jeux {0} sans émulateur. Fichiers reconnus : {1}", engine.console, engine.exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", ")), pal.muted),
            };
            paragraph(&p, at, &note, 13.0, false, ink, width, 2);
            match release {
                Some(Ok(rel)) if installed.is_none() || update => {
                    let verb = if update { tr!("Mettre à jour") } else { tr!("Installer") };
                    let label = format!("{verb}  ·  {}", size(rel.package.0.size));
                    if self.ux.sign(ui, main, id("installer"), &format!("{}  ·  {verb}", engine.console), &label, Kind::Primary) {
                        self.install(engine, rel);
                    }
                }
                None if !cfg!(target_os = "android") => drop(text(&p, main.center(), Align2::CENTER_CENTER, tr!("Recherche de la dernière version…"), 13.0, false, pal.muted, main.width())),
                Some(Ok(_)) => drop(text(&p, main.center(), Align2::CENTER_CENTER, tr!("À jour."), 15.0, true, pal.ink(GREEN), main.width())),
                _ => {}
            }
            #[cfg(target_os = "android")]
            if self.ux.button(ui, main, id("menu"), tr!("Ouvrir son menu"), Kind::Primary) {
                self.open_engine();
            }
        }
        if !tight && self.ux.sign(ui, news, id("page"), &format!("{}  ·  {}", engine.console, tr!("Nouveautés")), tr!("Nouveautés"), Kind::Plain) {
            self.ctx.open_url(OpenUrl::new_tab(format!("https://github.com/{}/releases", engine.repo)));
        }
    }

    fn friends(&mut self, ui: &mut Ui, area: Rect) {
        let left = area.with_max_x(area.left() + 342.0);
        self.ux.glass(ui.painter(), left, 28.0);
        let mut friends = self.social.friends();
        let chat = self.chat.and_then(|id| friends.iter().find(|(f, _)| *f == id).cloned());
        // Ni le curseur ni Échap n'arrivent dans un champ de texte : il retiendrait LB, RB et Page suivante.
        self.ux.first.get_or_insert(Id::unique(if chat.is_some() { "retour amis" } else if self.profile.is_some() { "retour profil" } else { "en ligne" }));
        self.my_card(ui, left.shrink(24.0));
        if let Some((id, friend)) = chat {
            return self.chat_screen(ui, area.with_min_x(area.left() + 360.0), id, &friend);
        }
        if let Some(id) = self.profile {
            let friend = friends.iter().find(|(f, _)| *f == id).map(|(_, f)| f.clone());
            if friend.is_some() || id == self.social.id() {
                return self.profile_screen(ui, area.with_min_x(area.left() + 360.0), id, friend.as_ref());
            }
            self.profile = None; // retiré entre-temps
        }
        let rank = |f: &Friend| match f.state {
            State::Incoming => 0,
            State::Friend if f.online() => 1,
            State::Friend => 2,
            State::Outgoing | State::Refused => 3,
        };
        friends.sort_by_key(|(_, f)| (rank(f), f.name.to_lowercase()));
        let pal = self.ux.pal;
        let unread = self.social.unread();
        scroll(ui, area.with_min_x(area.left() + 360.0), "amis", |ui, space| {
            if friends.is_empty() {
                let c = space.center();
                ui::icon(ui.painter(), c, 34.0, ui::Icon::Smile, pal.muted);
                text(ui.painter(), c + vec2(0.0, 66.0), Align2::CENTER_CENTER, tr!("Pas encore d'amis ici"), 20.0, true, pal.text, space.width());
                let hint = tr!("Échangez vos codes, puis passez tous les deux en ligne.");
                text(ui.painter(), c + vec2(0.0, 94.0), Align2::CENTER_CENTER, hint, 14.0, false, pal.muted, space.width());
            }
            let asking: Vec<EndpointId> = friends.iter().filter(|(_, f)| f.state == State::Incoming).map(|(id, _)| *id).collect();
            // Sa propre carte d'abord, telle que les amis la voient.
            let me = self.social.me();
            let r = Rect::from_min_size(space.min, vec2(space.width(), 88.0));
            let p = &ui.painter().clone();
            crate::pass::card(p, r, 22.0, me.color, me.effect);
            self.portrait(p, r.left_center() + vec2(44.0, 0.0), 29.0, self.social.id().as_bytes(), me.mii.as_deref(), false);
            crate::pass::dress(p, r.left_center() + vec2(44.0, 0.0), 29.0, me.frame, me.hat);
            self.worn_badge(ui, p, r.left_center() + vec2(44.0, 0.0), 29.0, me.badge);
            let name = text(p, r.left_center() + vec2(92.0, -11.0), Align2::LEFT_CENTER, &self.cfg.name, 18.0, true, Color32::WHITE, r.width() - 440.0);
            let worn = crate::pass::title(me.title);
            text(p, name.left_center() + vec2(0.0, 24.0), Align2::LEFT_CENTER, if worn.is_empty() { tr!("Mon profil") } else { worn }, 14.0, true, Color32::from_white_alpha(225), r.width() - 440.0);
            let slot = Rect::from_min_size(pos2(r.right() - 164.0, r.center().y - 20.0), vec2(148.0, 40.0));
            if self.ux.sign(ui, slot, Id::unique(("profil", &self.social.id())), &format!("{}  ·  {}", tr!("Mon profil"), tr!("Personnaliser")), tr!("Personnaliser"), Kind::Primary) {
                self.open_profile(self.social.id());
            }
            let word = if self.cfg.door { tr!("Fermer ma porte") } else { tr!("Ouvrir ma porte") };
            if self.ux.button(ui, slot.translate(vec2(-172.0, 0.0)).with_max_x(slot.left() - 12.0), Id::unique("ma porte"), word, Kind::Plain) {
                self.toggle_door();
            }
            let space = space.with_min_y(space.top() + 100.0);
            let top = if asking.len() > 2 { 54.0 } else { 0.0 };
            if top > 0.0 {
                let label = tr!("Refuser les {0} demandes", asking.len());
                if self.ux.button(ui, Rect::from_min_size(space.min, vec2(280.0, 42.0)), Id::unique("tout refuser"), &label, Kind::Plain) {
                    asking.iter().for_each(|id| self.social.refuse(*id));
                }
            }
            for (i, (id, friend)) in friends.iter().enumerate() {
                let r = Rect::from_min_size(space.min + vec2(0.0, top + i as f32 * 100.0), vec2(space.width(), 88.0));
                let p = &ui.painter().clone();
                gradient(p, r, 22.0, pal.plate);
                let shared = friend.status().cloned().unwrap_or_default();
                if friend.online() {
                    crate::pass::card(p, Rect::from_min_size(r.min, vec2(80.0, r.height())), 22.0, shared.color, shared.effect);
                }
                self.portrait(p, r.left_center() + vec2(40.0, 0.0), 29.0, id.as_bytes(), friend.mii.as_deref(), !friend.online());
                let name = text(p, r.left_center() + vec2(92.0, -24.0), Align2::LEFT_CENTER, &friend.name, 17.0, true, pal.text, 230.0);
                crate::pass::dress(p, r.left_center() + vec2(40.0, 0.0), 29.0, shared.frame, shared.hat);
                self.worn_badge(ui, p, r.left_center() + vec2(40.0, 0.0), 29.0, shared.badge);
                text(p, name.right_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, crate::pass::title(shared.title), 13.0, true, pal.ink(pal.accent), 200.0);
                let now = shared.playing.as_ref().map(|title| {
                    let known = shared.games.iter().find(|g| g.title == *title);
                    known.map_or(tr!("Joue à {0}", title), |g| tr!("Joue à {0}  ·  {1}", title, record(g.secs, g.done, g.total)))
                });
                let (status, dot) = match (friend.state, now) {
                    (State::Incoming, _) => (tr!("Veut être ton ami").to_string(), CORAL),
                    (State::Outgoing | State::Refused, _) => (tr!("En attente de sa réponse").into(), AMBER),
                    (State::Friend, Some(now)) => (now, TEAL),
                    (State::Friend, None) if friend.online() => (tr!("En ligne").into(), GREEN),
                    (State::Friend, None) => (tr!("Hors ligne").into(), pal.muted),
                };
                p.circle_filled(r.left_center() + vec2(98.0, 1.0), 5.0, dot);
                let room = r.width() - 110.0 - 140.0 - if shared.door > 0 { 122.0 } else { 0.0 };
                text(p, r.left_center() + vec2(110.0, 1.0), Align2::LEFT_CENTER, &status, 13.0, false, pal.text, if friend.state == State::Outgoing { room } else { room - 122.0 });
                let recent: Vec<String> = shared.games.iter().filter(|g| Some(&g.title) != shared.playing.as_ref()).take(2).map(|g: &Played| format!("{} ({})", g.title, record(g.secs, g.done, g.total))).collect();
                if !recent.is_empty() {
                    text(p, r.left_center() + vec2(92.0, 24.0), Align2::LEFT_CENTER, &tr!("Récemment : {0}", recent.join(", ")), 12.5, false, pal.muted, room - 104.0);
                }
                let slot = |n: f32| Rect::from_min_size(pos2(r.right() - 6.0 - n * 122.0, r.center().y - 20.0), vec2(112.0, 40.0));
                if friend.state == State::Incoming {
                    if self.ux.button(ui, slot(2.0), Id::unique(("accepter", id)), tr!("Accepter"), Kind::Primary) {
                        self.social.accept(*id);
                    }
                    if self.ux.button(ui, slot(1.0), Id::unique(("retirer", id)), tr!("Refuser"), Kind::Plain) {
                        self.social.refuse(*id);
                        self.toast(tr!("{0} est refusé. Pour changer d'avis, ajoute son code", friend.name));
                    }
                } else if friend.state == State::Outgoing {
                    if self.ux.button(ui, slot(1.0), Id::unique(("retirer", id)), tr!("Annuler"), Kind::Plain) {
                        self.social.remove(*id);
                    }
                } else {
                    let (label, kind) = unread.get(id).map_or((tr!("Message").into(), Kind::Plain), |n| (tr!("{0} non lu{1}", n, if *n > 1 { "s" } else { "" }), Kind::Primary));
                    if self.ux.button(ui, slot(1.0), Id::unique(("discuter", id)), &label, kind) {
                        self.open_chat(*id);
                    }
                    if self.ux.sign(ui, slot(2.0), Id::unique(("profil", id)), &format!("{}  ·  {}", friend.name, tr!("Profil")), tr!("Profil"), Kind::Plain) {
                        self.open_profile(*id);
                    }
                    // Porte fermée, on frappe : il saura qu'on aimerait venir.
                    let (word, kind) = if shared.door == 2 { (tr!("Visiter"), Kind::Primary) } else { (tr!("Frapper"), Kind::Plain) };
                    if shared.door > 0 && self.ux.sign(ui, slot(3.0), Id::unique(("visiter", id)), &format!("{}  ·  {word}", friend.name), word, kind) {
                        self.knock(*id);
                    }
                }
            }
            ui.allocate_space(vec2(1.0, 100.0 + top + friends.len() as f32 * 100.0 + 20.0));
        });
    }

    fn my_card(&mut self, ui: &mut Ui, area: Rect) {
        let pal = self.ux.pal;
        let row = |y: f32, h: f32| Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), h));
        let face = area.min + vec2(38.0, 36.0);
        let look = self.mii.as_ref().map(crate::mii::Mii::look);
        self.portrait(&ui.painter().clone(), face, 34.0, self.social.id().as_bytes(), look.as_deref(), false);
        crate::pass::dress(ui.painter(), face, 34.0, self.cfg.pass.frame, self.cfg.pass.hat);
        let name_rect = Rect::from_min_max(face + vec2(52.0, -38.0), pos2(area.right(), face.y - 1.0));
        let edit = Rect::from_min_max(face + vec2(52.0, 6.0), pos2(area.right(), face.y + 38.0));
        if self.ux.button(ui, edit, Id::unique("modifier mii"), if look.is_some() { tr!("Modifier mon Mii") } else { tr!("Créer mon Mii") }, Kind::Plain) {
            self.open_atelier(false);
        }
        if self.ux.field(ui, name_rect, Id::unique("pseudo"), &mut self.cfg.name, tr!("Ton pseudo"), crate::mii::MAX_NAME) {
            self.save();
            self.rename_mii();
            self.tell_friends();
        }

        let (status, color) = match self.social.net() {
            Net::Off => (tr!("Hors ligne : rien ne circule").to_string(), pal.muted),
            Net::Starting => (tr!("Connexion…").into(), AMBER),
            Net::On => (tr!("En ligne, sans serveur central").into(), GREEN),
            Net::Failed(e) => (e, CORAL),
        };
        let line = row(88.0, 20.0).left_center();
        ui.painter().circle_filled(line + vec2(8.0, 0.0), 6.0, color);
        text(ui.painter(), line + vec2(24.0, 0.0), Align2::LEFT_CENTER, &status, 14.0, true, pal.text, area.width() - 24.0);
        let (label, kind) = if self.cfg.online { (tr!("Passer hors ligne"), Kind::Plain) } else { (tr!("Passer en ligne"), Kind::Primary) };
        if self.ux.button(ui, row(120.0, 42.0), Id::unique("en ligne"), label, kind) {
            self.cfg.online = !self.cfg.online;
            self.save();
            self.go_online();
        }

        text(ui.painter(), row(188.0, 20.0).min, Align2::LEFT_TOP, tr!("Mon code ami"), 15.0, true, pal.text, area.width());
        let code = self.social.code();
        paragraph(ui.painter(), row(212.0, 40.0).min, &code, 13.0, false, pal.muted, area.width(), 2);
        if self.ux.button(ui, row(256.0, 42.0), Id::unique("copier"), tr!("Copier mon code"), Kind::Plain) {
            // egui ne dit pas si la copie a échoué.
            #[cfg(windows)]
            let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(code)).is_ok();
            #[cfg(not(windows))]
            let copied = {
                #[cfg(target_os = "android")]
                crate::android::call("copier", &[&code]);
                #[cfg(not(target_os = "android"))]
                self.ctx.copy_text(code);
                true
            };
            self.toast(if copied { tr!("Code copié : envoie-le à ton ami en privé") } else { tr!("Windows refuse la copie : réessaie, ou recopie le code à la main") });
        }

        text(ui.painter(), row(324.0, 20.0).min, Align2::LEFT_TOP, tr!("Ajouter un ami"), 15.0, true, pal.text, area.width());
        self.ux.field(ui, row(350.0, 44.0), Id::unique("code ami"), &mut self.friend_code, tr!("Colle son code ici"), 120);
        if self.ux.button(ui, row(406.0, 42.0), Id::unique("ajouter"), tr!("Envoyer la demande"), Kind::Primary) {
            match self.social.add(&self.friend_code) {
                Ok(()) => {
                    self.friend_code.clear();
                    let online = tr!("La demande partira dès que ton ami sera joignable");
                    self.toast(if self.cfg.online { online } else { tr!("Demande prête : passe en ligne pour l'envoyer") });
                }
                Err(e) => self.toast(e),
            }
        }
    }

    pub fn news_screen(&mut self, ui: &mut Ui, space: Rect) {
        let pal = self.ux.pal;
        let mut y = space.top();
        if self.news.is_empty() {
            y = text(ui.painter(), space.min, Align2::LEFT_TOP, tr!("Rien depuis l'ouverture de Decompii."), 15.0, false, pal.muted, space.width()).bottom();
        }
        for (i, (words, at)) in self.news.clone().iter().enumerate().rev() {
            let ink = FontId::proportional(15.0);
            let words_at = ui.painter().layout(words.clone(), ink, pal.text, space.width() - 110.0);
            let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), words_at.size().y + 24.0));
            y = r.bottom() + 8.0;
            // Atteignable au curseur : à la manette, c'est ainsi qu'on descend la liste.
            let focus = self.ux.hit(ui, r, Id::unique(("annonce", i)), words).has_focus();
            gradient(ui.painter(), r, 16.0, pal.plate);
            text(ui.painter(), r.left_top() + vec2(18.0, 13.0), Align2::LEFT_TOP, &at.format("%H:%M").to_string(), 13.0, true, pal.ink(pal.second), 60.0);
            ui.painter().galley(r.min + vec2(80.0, 12.0), words_at, pal.text);
            if focus {
                self.ux.ring(ui, r, 16.0);
            }
        }
        ui.allocate_space(vec2(1.0, y - space.top() + 16.0));
    }

    pub fn close_news(&mut self) -> bool {
        let open = std::mem::take(&mut self.reading);
        if open {
            self.ux.refocus = Some(Id::unique("derniers messages"));
        }
        open
    }

    /// Le bouton de chaque action : on choisit l'action, puis on appuie sur le bouton voulu.
    /// Le test des boutons : la manette dessinée, et ce qu'on appuie qui s'allume.
    fn pad_test(&mut self, ui: &mut Ui, space: Rect) {
        use crate::pad::Brand;
        ui.ctx().request_repaint(); // la manette ne réveille pas egui
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let live = self.pad.live();
        let note = if live.as_ref().is_some_and(|l| l.brand == Some(Brand::GameCube)) {
            tr!("Appuie sur les boutons : ils s'allument et ne font rien d'autre. Start + Z ensemble, ou Échap, pour finir.")
        } else if cfg!(target_os = "android") {
            tr!("Appuie sur les boutons : ils s'allument et ne font rien d'autre. Start + Select ensemble pour finir.")
        } else {
            tr!("Appuie sur les boutons : ils s'allument et ne font rien d'autre. Start + Select ensemble, ou Échap, pour finir.")
        };
        text(&p, space.min + vec2(4.0, 2.0), Align2::LEFT_TOP, note, 14.0, false, pal.muted, space.width());
        let area = Rect::from_min_size(pos2(space.left(), space.top() + 40.0), vec2(space.width(), (space.width() * 0.5).min(ui.clip_rect().height() - 150.0).max(220.0)));
        gradient(&p, area, 26.0, pal.plate);
        let shown = live.as_ref().map_or_else(crate::pad::Live::default, |l| crate::pad::Live { name: l.name.clone(), brand: l.brand, pressed: l.pressed.clone(), sticks: l.sticks, triggers: l.triggers });
        crate::padview::draw(&p, area.shrink(24.0), &shown, pal.accent);
        let mut y = area.bottom() + 16.0;
        let Some(live) = live else {
            text(&p, area.center(), Align2::CENTER_CENTER, tr!("Branche une manette"), 22.0, true, pal.text, area.width() - 40.0);
            ui.allocate_space(vec2(1.0, y - space.top() + 60.0));
            return;
        };
        let brand = live.brand.unwrap_or(Brand::Other);
        let family = match brand {
            Brand::Xbox => tr!("Manette Xbox"),
            Brand::PlayStation => tr!("Manette PlayStation"),
            Brand::Nintendo => tr!("Manette Nintendo"),
            Brand::GameCube => "", // son nom le dit déjà
            Brand::Other => tr!("Autre manette"),
        };
        text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &if brand == Brand::GameCube { live.name.clone() } else { format!("{family}  ·  {}", live.name) }, 16.0, true, pal.text, space.width() - 200.0);
        y += 28.0;
        let pressed = live.pressed.iter().map(|n| crate::langue::t(crate::padview::label(brand, n))).collect::<Vec<_>>().join("  ");
        let line = if pressed.is_empty() { tr!("Aucun bouton appuyé").to_string() } else { tr!("Appuyé : {0}", pressed) };
        text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &line, 15.0, false, pal.ink(pal.second), space.width() - 200.0);
        y += 26.0;
        let [lx, ly, rx, ry] = live.sticks;
        let axes = format!(
            "{} {lx:+.2} {ly:+.2}    {} {rx:+.2} {ry:+.2}    {} {:.0} %    {} {:.0} %",
            tr!("Stick gauche"),
            tr!("Stick droit"),
            crate::padview::label(brand, "LT"),
            live.triggers[0] * 100.0,
            crate::padview::label(brand, "RT"),
            live.triggers[1] * 100.0
        );
        text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &axes, 13.0, false, pal.muted, space.width() - 200.0);
        let done = Rect::from_min_size(pos2(space.right() - 180.0, area.bottom() + 16.0), vec2(180.0, 42.0));
        if self.ux.button(ui, done, Id::unique("fin du test"), tr!("Terminer"), Kind::Primary) {
            self.pad.testing = false;
        }
        ui.allocate_space(vec2(1.0, y + 40.0 - space.top()));
    }

    fn pad_screen(&mut self, ui: &mut Ui, space: Rect) {
        if self.pad.testing {
            return self.pad_test(ui, space);
        }
        let pal = self.ux.pal;
        let note = tr!("Choisis une action, puis appuie sur le bouton de la manette. La croix et le stick servent toujours à se déplacer.");
        text(ui.painter(), space.min + vec2(4.0, 2.0), Align2::LEFT_TOP, note, 14.0, false, pal.muted, space.width());
        let mut y = space.top() + 34.0;
        for (i, (name, battery)) in self.pad.pads().into_iter().enumerate() {
            let name = format!("{} {name}", crate::battery::player(i as u8 + 1));
            let line = match battery {
                Some(c) => tr!("{0}  ·  batterie {1} %", name, c.percent),
                None => name,
            };
            text(ui.painter(), pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &line, 14.0, true, pal.text, space.width());
            y += 26.0;
        }
        #[cfg(not(target_os = "android"))]
        let trouble = match crate::gcpad::status() {
            crate::gcpad::Status::NoDriver => Some(if cfg!(windows) { tr!("L'adaptateur GameCube est branché, mais sans son pilote WinUSB : installe-le avec Zadig, en choisissant WUP-028.") } else { tr!("L'adaptateur GameCube est branché, mais Linux en réserve l'accès : ajoute une règle udev pour 057e:0337.") }),
            crate::gcpad::Status::Busy => Some(tr!("L'adaptateur GameCube est pris par un autre programme.")),
            _ => None,
        };
        #[cfg(not(target_os = "android"))]
        if let Some(trouble) = trouble {
            text(ui.painter(), pos2(space.left() + 4.0, y), Align2::LEFT_TOP, trouble, 14.0, false, pal.ink(pal.second), space.width());
            y += 26.0;
        }
        let width = (space.width() - 12.0) / 2.0;
        for (i, (action, key, _)) in crate::pad::ACTIONS.iter().enumerate() {
            let r = Rect::from_min_size(pos2(space.left() + (i % 2) as f32 * (width + 12.0), y + (i / 2) as f32 * 58.0), vec2(width, 48.0));
            let waiting = self.pad.waiting == Some(i);
            let button = if waiting { tr!("Appuie sur un bouton…") } else { self.pad.label(*key) };
            let resp = self.ux.hit(ui, r, Id::unique(("bouton", i)), &format!("{}, {button}", crate::langue::t(action)));
            gradient(ui.painter(), r, 16.0, pal.plate);
            if waiting {
                ui.painter().rect_filled(r, 16.0, pal.second.gamma_multiply(0.22));
            }
            text(ui.painter(), r.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, crate::langue::t(action), 15.0, true, pal.text, width - 200.0);
            text(ui.painter(), r.right_center() - vec2(20.0, 0.0), Align2::RIGHT_CENTER, button, 15.0, true, pal.ink(pal.second), 180.0);
            if resp.has_focus() {
                self.ux.ring(ui, r, 16.0);
            }
            if resp.clicked() {
                self.pad.waiting = if waiting { None } else { Some(i) };
            }
        }
        y += crate::pad::ACTIONS.len().div_ceil(2) as f32 * 58.0 + 8.0;
        let slot = Rect::from_min_size(pos2(space.left(), y), vec2(180.0, 42.0));
        if self.ux.button(ui, slot, Id::unique("boutons par défaut"), tr!("Par défaut"), Kind::Plain) {
            self.cfg.pad.clear();
            self.pad.remap(&self.cfg.pad);
            self.pad.waiting = None;
            self.save();
        }
        let slot = slot.translate(vec2(192.0, 0.0)).expand2(vec2(40.0, 0.0)).translate(vec2(40.0, 0.0));
        if self.ux.button(ui, slot, Id::unique("tester boutons"), tr!("Tester les boutons"), Kind::Primary) {
            self.pad.testing = true;
            self.pad.waiting = None;
        }
        ui.allocate_space(vec2(1.0, y + 58.0 - space.top()));
    }

    /// Les réglages rangés par rubrique : la liste à gauche, la rubrique ouverte à droite.
    fn settings(&mut self, ui: &mut Ui, area: Rect) {
        let pal = self.ux.pal;
        let left = area.with_max_x(area.left() + drawers_width(area) - 18.0).shrink(16.0);
        let id = |i: usize| Id::unique(("rubrique", i));
        self.ux.first.get_or_insert(id(self.drawer));
        // Les flèches ouvrent la rubrique où elles arrivent ; venues de la droite, elles retrouvent celle qui est ouverte.
        let focused = (0..DRAWERS.len()).find(|&i| ui.memory(|m| m.has_focus(id(i))));
        let was_inside = std::mem::replace(&mut self.in_drawers, focused.is_some());
        if let Some(i) = focused.filter(|&i| i != self.drawer && !ui.input(|inp| inp.pointer.is_moving() || inp.pointer.any_down())) {
            if was_inside && !self.hovered_drawer {
                self.enter_drawer(i);
            } else if !was_inside {
                ui.memory_mut(|m| m.request_focus(id(self.drawer)));
            }
        }
        self.hovered_drawer = false;
        for (i, (icon, name, color)) in DRAWERS.into_iter().enumerate() {
            // Fenêtre basse : les rubriques se serrent.
            let step = ((left.height() - 22.0) / DRAWERS.len() as f32).min(62.0);
            let r = Rect::from_min_size(left.min + vec2(0.0, i as f32 * step), vec2(left.width(), step - step * 0.13));
            let resp = self.ux.hit(ui, r, id(i), t(name));
            self.hovered_drawer |= resp.hovered();
            let open = self.drawer == i;
            if open {
                gradient(ui.painter(), r, 18.0, [color.gamma_multiply(0.42), color.gamma_multiply(0.26)]);
            }
            let ink = if open { pal.ink(color) } else { pal.muted };
            ui::icon(ui.painter(), r.left_center() + vec2(28.0, 0.0), 11.0, icon, ink);
            text(ui.painter(), r.left_center() + vec2(54.0, 0.0), Align2::LEFT_CENTER, t(name), 16.0, true, if open { pal.text } else { pal.muted }, r.width() - 66.0);
            if resp.has_focus() {
                self.ux.ring(ui, r, 18.0);
            }
            if resp.clicked() {
                self.enter_drawer(i);
            }
        }
        let version = text(ui.painter(), left.left_bottom() + vec2(12.0, 0.0), Align2::LEFT_BOTTOM, &format!("Decompii {}", updating::VERSION), 13.0, false, pal.muted, left.width() - 24.0);
        if ui.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|at| version.expand(14.0).contains(at))) {
            self.poke();
        }
        let drawer = self.drawer;
        let first = self.ux.first.take();
        scroll(ui, area.with_min_x(area.left() + drawers_width(area)), &format!("réglages {drawer}"), |ui, space| {
            text(ui.painter(), space.min + vec2(4.0, 0.0), Align2::LEFT_TOP, t(DRAWERS[drawer].1), 22.0, true, pal.text, space.width());
            let mut at = Rect::from_min_max(space.min + vec2(0.0, 44.0), space.max);
            match drawer {
                0 => self.look_settings(ui, &mut at),
                1 => self.games_settings(ui, &mut at),
                ENGINES_DRAWER => self.engines_list(ui, &mut at),
                STORAGE_DRAWER => self.storage(ui, &mut at),
                4 => self.saves_settings(ui, &mut at),
                5 => self.online_settings(ui, &mut at),
                _ => self.system_settings(ui, &mut at),
            }
            ui.allocate_space(vec2(1.0, at.top() - space.top() + 16.0));
        });
        // Droite entre dans la page ; egui, lui, irait au plus proche, parfois dans la barre du bas.
        let inside = std::mem::replace(&mut self.ux.first, first);
        if focused.is_some() && ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            self.ux.refocus = inside.or(focused.map(id));
        }
    }

    /// Une ligne de réglage, en haut de `at`, qui descend d'autant ; `room` : la place gardée à droite.
    fn line(&self, ui: &Ui, at: &mut Rect, title: &str, detail: &str, room: f32) -> Rect {
        let pal = self.ux.pal;
        let width = at.width() - 22.0 - room;
        let two = ui.painter().layout_no_wrap(detail.into(), ui::font(13.0, false), pal.muted).size().x > width;
        let r = Rect::from_min_size(at.min, vec2(at.width(), if two { 84.0 } else { 66.0 }));
        at.min.y = r.bottom() + 12.0;
        gradient(ui.painter(), r, 20.0, pal.plate);
        text(ui.painter(), r.min + vec2(22.0, 11.0), Align2::LEFT_TOP, title, 16.0, true, pal.text, width);
        paragraph(ui.painter(), r.min + vec2(22.0, 36.0), detail, 13.0, false, pal.muted, width, if two { 2 } else { 1 });
        r
    }

    /// Un réglage qui ouvre ou lance quelque chose.
    pub fn action(&mut self, ui: &Ui, at: &mut Rect, (title, detail): (&str, &str), id: impl std::hash::Hash + std::fmt::Debug, label: &str, kind: Kind) -> bool {
        let r = self.line(ui, at, title, detail, 172.0);
        self.ux.button(ui, Rect::from_center_size(pos2(r.right() - 84.0, r.center().y), vec2(140.0, 42.0)), Id::unique(id), label, kind)
    }

    /// Un réglage à deux positions : toute la ligne le bascule.
    fn option(&mut self, ui: &Ui, at: &mut Rect, (title, detail): (&str, &str), id: &str, on: bool) -> bool {
        let r = self.line(ui, at, title, detail, 100.0);
        let state = if on { tr!("Activé") } else { tr!("Désactivé") };
        let resp = self.ux.hit(ui, r, Id::unique(id), &format!("{title}  ·  {state}"));
        let pal = self.ux.pal;
        let track = Rect::from_center_size(pos2(r.right() - 50.0, r.center().y), vec2(56.0, 30.0));
        ui::switch(ui, track, Id::unique(id), on, &pal);
        if resp.has_focus() {
            self.ux.ring(ui, r, 20.0);
        }
        resp.clicked()
    }

    fn look_settings(&mut self, ui: &mut Ui, at: &mut Rect) {
        if self.action(ui, at, (tr!("Apparence"), tr!("Thème, couleurs, fond, taille des jaquettes et contenu de l'accueil")), "apparence", tr!("Personnaliser"), Kind::Primary) {
            self.switch(Tab::Settings);
            self.styling = true;
        }
        #[cfg(target_os = "android")]
        if self.dual {
            let r = self.line(ui, at, tr!("Choisir ses jeux"), tr!("Dans Decompii. Un jeu à deux écrans garde sa disposition."), 312.0);
            for (i, (name, up)) in [(tr!("En haut"), true), (tr!("En bas"), false)].into_iter().enumerate() {
                let slot = Rect::from_center_size(pos2(r.right() - 226.0 + i as f32 * 142.0, r.center().y), vec2(130.0, 42.0));
                if self.ux.button(ui, slot, Id::unique(("écran", i)), name, if self.flipped == up { Kind::Primary } else { Kind::Plain }) && self.flipped != up {
                    self.flipped = up;
                    crate::android::call("ecrans", &[if up { "oui" } else { "" }]);
                }
            }
        }
        let big = if cfg!(target_os = "android") { tr!("Tes jeux en grand, sur une rangée. Select, de partout.") } else { tr!("Plein écran et carrousel, pour la télé et la manette. F11 ou Select, de partout.") };
        if self.option(ui, at, ("Big Picture", big), "big picture", self.cfg.big_picture) {
            self.toggle_big();
        }
        match self.cfg.menu_songs.len() {
            _ if self.universe().is_some() => {
                let detail = tr!("Celle du thème : les morceaux de tes jeux de cet univers, sinon un air de Decompii.");
                if self.option(ui, at, (tr!("Musique des menus"), detail), "musique des menus", self.cfg.style.music) {
                    self.cfg.style.music ^= true;
                    self.save();
                }
            }
            0 => {
                let detail = tr!("Choisis-les dans Musique : la maison à côté d'un morceau le fait tourner ici");
                if self.action(ui, at, (tr!("Musique des menus"), detail), "musique des menus", tr!("Choisir"), Kind::Plain) {
                    self.switch(Tab::Music);
                }
            }
            n => {
                let detail = tr!("{0} morceau{1} à toi, au hasard. Ajoutes-en dans Musique.", n, if n > 1 { "x" } else { "" });
                if self.option(ui, at, (tr!("Musique des menus"), &detail), "musique des menus", self.cfg.style.music) {
                    self.cfg.style.music ^= true;
                    self.save();
                }
            }
        }
        let images = if cfg!(target_os = "android") { tr!("Demande à GameTDB/RetroAchievements les jaquettes, et à Mii Studio (Nintendo) le dessin des Mii") } else { tr!("Demande à GameTDB, RetroAchievements, Steam et libretro (GitHub) jaquettes et disques, à GameBanana la page des mods, à Mii Studio (Nintendo) le dessin des Mii") };
        if self.option(ui, at, (tr!("Images en ligne"), images), "jaquettes", self.cfg.fetch_covers) {
            self.cfg.fetch_covers = !self.cfg.fetch_covers;
            self.covers.retain(|_, c| c.is_some());
            self.save();
        }
        if self.cfg.fetch_covers {
            self.iidb_setting(ui, at);
        }
        let light = if cfg!(target_os = "android") { tr!("Fond immobile, moins de mémoire et de processeur.") } else { tr!("Fond immobile, moins de mémoire et de processeur. Activé d'office sur les petits PC.") };
        if self.option(ui, at, (tr!("Mode léger"), light), "mode léger", self.light()) {
            self.cfg.light = Some(!self.light());
            self.save();
        }
    }

    #[cfg(target_os = "android")]
    fn games_settings(&mut self, ui: &Ui, at: &mut Rect) {
        if self.action(ui, at, (tr!("Mes jeux et le moteur"), tr!("Ajouter des jeux, régler l'image, la langue et les codes : le menu des jeux 3DS")), "menu moteur", tr!("Ouvrir"), Kind::Primary) {
            self.open_engine();
        }
        self.archive_setting(ui, at);
        if self.action(ui, at, (tr!("Manette"), tr!("Choisis ici le bouton de chaque action.")), "manette", tr!("Boutons"), Kind::Plain) {
            self.switch(Tab::Settings);
            self.mapping = true;
        }
    }

    fn archive_setting(&mut self, ui: &Ui, at: &mut Rect) {
        if self.option(ui, at, (tr!("Archiver les jeux délaissés"), tr!("Pas lancés depuis un mois, ils prennent moins de place et reviennent au lancement. Les autres logiciels ne savent pas lire une archive.")), "archiver d'office", self.cfg.auto_archive == Some(true)) {
            self.cfg.auto_archive = Some(self.cfg.auto_archive != Some(true));
            self.packing.take_if(|p| p.auto);
            self.save();
        }
    }

    #[cfg(not(target_os = "android"))]
    fn games_settings(&mut self, ui: &Ui, at: &mut Rect) {
        if self.action(ui, at, (tr!("Mes dossiers de jeux"), tr!("Tes copies : .3ds et .cci déchiffrés, disques GameCube .iso, .rvz, .zip, cartouches Nintendo 64 .z64, .n64, .v64, NES, SNES, Game Boy, Mega Drive…")), "ajout dossier", tr!("Ajouter"), Kind::Primary) {
            self.pick(Pick::Games(""));
        }
        for dir in self.cfg.game_dirs.clone() {
            if self.action(ui, at, (&dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy(), &dir.to_string_lossy()), ("retirer dossier", &dir), tr!("Retirer"), Kind::Plain) {
                self.cfg.game_dirs.retain(|d| *d != dir);
                self.save();
                self.rescan();
            }
        }
        let usual = self.cfg.games_dir(&self.dir);
        if self.action(ui, at, (tr!("Dossier par défaut"), &usual.to_string_lossy()), "ouvrir jeux", tr!("Ouvrir"), Kind::Plain) {
            self.open_games_dir();
        }
        #[cfg(not(target_os = "android"))]
        if self.option(ui, at, (tr!("Compiler les jeux d'avance"), &self.builds_note()), "compiler d'avance", self.cfg.prepare) {
            self.cfg.prepare ^= true;
            self.save();
        }
        self.archive_setting(ui, at);
        if self.action(ui, at, (tr!("Dossiers du disque"), tr!("Facultatif : mettre ailleurs jeux compilés, disques convertis, mods ou copies de jeux")), "dossiers", tr!("Choisir"), Kind::Plain) {
            self.open_places();
        }
        let pads = self.pad.pads();
        let detail = if pads.is_empty() {
            tr!("Aucune manette branchée. Choisis ici le bouton de chaque action.").to_string()
        } else {
            pads.iter().enumerate().map(|(i, (name, _))| format!("{} {name}", crate::battery::player(i as u8 + 1))).collect::<Vec<_>>().join("  ·  ")
        };
        if self.action(ui, at, (tr!("Manette"), &detail), "manette", tr!("Boutons"), Kind::Plain) {
            self.switch(Tab::Settings);
            self.mapping = true;
        }
    }

    /// Copiées seules avant chaque mise à jour d'un moteur ; ici, pour les emporter sur une autre machine.
    fn saves_settings(&mut self, ui: &Ui, at: &mut Rect) {
        if self.action(ui, at, (tr!("Sauvegardes de jeu"), tr!("Copiées avant chaque mise à jour d'un moteur. Exporte-les pour les reprendre sur un autre appareil.")), "exporter sauvegardes", tr!("Exporter"), Kind::Plain) {
            self.export_saves(None);
        }
        if self.action(ui, at, (tr!("Reprendre des sauvegardes"), tr!("Une copie exportée par Decompii ; celles d'ici sont copiées avant d'être remplacées.")), "importer sauvegardes", tr!("Importer"), Kind::Plain) {
            self.pick(Pick::SavesIn);
        }
    }

    fn online_settings(&mut self, ui: &Ui, at: &mut Rect) {
        if self.option(ui, at, (tr!("Partager mon activité"), tr!("Tes amis acceptés voient ton jeu en cours, tes temps de jeu et tes succès RetroAchievements.")), "partage", self.cfg.share) {
            self.cfg.share = !self.cfg.share;
            self.save();
            self.tell_friends();
        }
        if self.option(ui, at, (tr!("Ouvrir ma porte"), tr!("Tes amis acceptés peuvent visiter ton accueil : son thème, ses cases, ses images et les titres de tes jeux.")), "porte ouverte", self.cfg.door) {
            self.toggle_door();
        }
        if self.option(ui, at, (tr!("Relais de secours"), tr!("Utiles si ta box bloque le direct ; ils ne voient que du chiffré. Sans eux, ton adresse IP est publiée.")), "relais", self.cfg.relays) {
            self.cfg.relays = !self.cfg.relays;
            self.save();
            self.go_online();
        }
    }

    fn system_settings(&mut self, ui: &Ui, at: &mut Rect) {
        let note = if cfg!(target_os = "android") { tr!("Decompii s'installe seul dès qu'une version sort, jamais pendant une partie.") } else { tr!("Decompii et ses moteurs s'installent seuls dès qu'une version sort, jamais pendant une partie.") };
        if self.option(ui, at, (tr!("Mises à jour automatiques"), note), "mises à jour", self.cfg.auto_update) {
            self.toggle_auto_update();
        }
        #[cfg(target_os = "android")]
        if self.option(ui, at, (tr!("Menu de la console"), tr!("Il s'ouvrira à l'allumage et avec le bouton Accueil. Son bouton d'arrêt mènera au menu d'Android, avec tes autres applications.")), "menu de la console", crate::android::is_menu()) {
            crate::android::call("devenirMenu", &[""]);
        }
        #[cfg(not(target_os = "android"))]
        {
            let on = crate::install::starts_with_session();
            if self.option(ui, at, (if cfg!(windows) { tr!("Lancer au démarrage de Windows") } else { tr!("Lancer Decompii au démarrage du PC") }, tr!("Caché près de l'horloge : tes amis et leurs messages arrivent dès l'allumage.")), "au démarrage", on)
                && let Err(e) = crate::install::start_with_session(!on)
            {
                self.toast(e);
            }
            let active = self.cfg.console && on;
            if self.option(ui, at, (tr!("Mode console"), tr!("À l'allumage du PC, Decompii s'ouvre en Big Picture, en plein écran. Select + Start, tenus : menu rapide et veille.")), "mode console", active) {
                self.cfg.console = !active;
                // Sans démarrage avec Windows, le mode console n'aurait rien à faire.
                if self.cfg.console && !on
                    && let Err(e) = crate::install::start_with_session(true)
                {
                    self.toast(e);
                }
                self.save();
            }
            if crate::install::running_installed() {
                if self.action(ui, at, (tr!("Installation"), &crate::install::home().to_string_lossy()), "désinstaller", tr!("Désinstaller"), Kind::Plain) {
                    let _ = std::process::Command::new(crate::install::exe()).arg(crate::install::UNINSTALL).spawn();
                }
            } else if self.action(ui, at, (tr!("Installation"), if cfg!(windows) { tr!("Pas encore installé : menu Démarrer, raccourci, désinstallation par Windows") } else { tr!("Pas encore installé : menu des applications, raccourci, désinstallation") }), "installer", tr!("Installer"), Kind::Primary) {
                self.setup = Some(crate::install::Setup::default());
            }
        }
        if self.action(ui, at, (tr!("Derniers messages"), tr!("Les annonces et les erreurs passées en haut de l'écran, en entier")), "derniers messages", tr!("Relire"), Kind::Plain) {
            self.switch(Tab::Settings);
            self.reading = true;
        }
        if self.action(ui, at, (tr!("Soutenir Decompii"), tr!("Decompii est gratuit et le restera. Un don ne débloque rien : c'est juste un merci, sur buymeacoffee.com.")), "don", tr!("Offrir un café"), Kind::Plain) {
            self.ctx.open_url(OpenUrl::new_tab(updating::TIP));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_reaches_a_short_row() {
        let tile = |n: i32| (Id::unique(n), Rect::from_min_size(pos2((n % 3) as f32 * 100.0, (n / 3) as f32 * 120.0), vec2(90.0, 110.0)));
        let tiles: Vec<_> = (0..7).map(tile).collect(); // trois rangées : trois, trois, une
        assert_eq!(below(&tiles, Id::unique(5)), Some(Id::unique(6)));
        assert_eq!([3, 2, 6].map(|n| below(&tiles, Id::unique(n))), [None; 3]);
    }
}
