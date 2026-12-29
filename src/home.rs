//! L'accueil à sa façon : le mode édition (déplacer, retirer, agrandir chaque tuile, ajouter des rubriques) et la
//! page de chaque rubrique (nom, fond, titre, ce qu'elle montre).
use crate::{
    App, Event, Pick,
    arrange::PARTS,
    style::{self, Section, TINTS},
    ui::{self, Kind, gradient, text},
};
use eframe::egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Shape, Stroke, StrokeKind, TextureOptions, Ui, epaint::RectShape, layers::ShapeIdx, pos2, vec2};

/// Le nom de la tuile qui ouvre le mode édition, aussi son identifiant (voir `action_tile`).
pub const EDIT: &str = later!("Personnaliser l'accueil");

/// À quoi la grille de jeux d'une page ajoute ou retire.
#[derive(Clone, Copy)]
enum Member {
    Favourites,
    Section(usize),
    /// La grille de l'accueil : un jeu y est tant qu'il n'est pas retiré.
    Home,
}

/// La clé de taille d'une tuile : « jeu:… » ou « widget:… », même dans une rubrique du joueur.
fn size_key(key: &str) -> Option<&str> {
    let k = key.rsplit('|').next()?;
    (k.starts_with("jeu:") || k.starts_with("widget:")).then_some(k)
}

impl App {
    pub fn open_part(&mut self, part: &str) {
        self.home_editing = Some(part.to_string());
        self.unfolded = std::time::Instant::now();
        self.ux.refocus = None;
        self.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }

    pub fn close_home_edit(&mut self) -> bool {
        let Some(part) = self.home_editing.take() else { return false };
        match part.strip_prefix("allure:") {
            Some(key) => self.grid_return(key),
            None => self.ux.refocus = Some(Id::unique(("ajouter", &part))),
        }
        self.save();
        true
    }

    pub fn part_name(&self, part: &str) -> String {
        let [tiles, recents, favourites, widgets] = PARTS;
        match part {
            p if p == tiles => tr!("Consoles et raccourcis").into(),
            p if p == recents => tr!("Joués récemment").into(),
            p if p == favourites => tr!("Favoris").into(),
            p if p == widgets => tr!("Widgets").into(),
            crate::grille::PICK => tr!("Jeux et tuiles de l'accueil").into(),
            _ => match self.cfg.style.sections.iter().find(|s| s.id == part) {
                Some(s) if !s.name.trim().is_empty() => s.name.clone(),
                _ => tr!("Nouvelle rubrique").into(),
            },
        }
    }

    pub fn tile_name(&self, key: &str) -> String {
        match key {
            "reprendre" => tr!("Reprendre").into(),
            "dossier" => tr!("Ajouter un dossier de jeux").into(),
            "big" => tr!("Passer en Big Picture").into(),
            "moteurs" => tr!("Installer les moteurs").into(),
            "perso" => crate::langue::t(EDIT).into(),
            k => k.strip_prefix("console:").and_then(|id| crate::engines::ENGINES.iter().find(|e| e.id == id)).map_or(k.to_string(), |e| e.console.to_string()),
        }
    }

    /// Retire une tuile de l'accueil : d'une rubrique pour un jeu, des widgets choisis, sinon des tuiles montrées.
    pub fn unpin(&mut self, key: &str) {
        let style = &mut self.cfg.style;
        if let Some(id) = key.strip_prefix("widget:") {
            style.widgets.retain(|w| w != id);
        } else if let Some((part, game)) = key.split_once("|jeu:") {
            style.sections.iter_mut().filter(|s| s.id == part).for_each(|s| s.games.retain(|g| g != game));
        } else if let Some(game) = key.strip_prefix("jeu:") {
            self.cfg.favourites.remove(game);
        } else if !style.hidden.iter().any(|k| k == key) {
            style.hidden.push(key.to_string());
        }
        self.ux.refocus = None;
        self.save();
    }

    /// Petit, moyen, grand, puis de nouveau petit.
    pub fn resize(&mut self, key: &str) {
        let Some(k) = size_key(key) else { return };
        let sizes = &mut self.cfg.style.sizes;
        match (sizes.get(k).copied().unwrap_or(1) + 1) % 3 {
            1 => sizes.remove(k),
            n => sizes.insert(k.to_string(), n),
        };
        self.save();
    }

    pub fn remove_part(&mut self, part: &str) {
        let [_, recents, favourites, widgets] = PARTS;
        let style = &mut self.cfg.style;
        match part {
            p if p == recents => style.recent = false,
            p if p == favourites => style.favourites = false,
            p if p == widgets => style.widgets.clear(),
            _ => {
                let name = self.part_name(part);
                let style = &mut self.cfg.style;
                style.sections.retain(|s| s.id != part);
                style.looks.remove(part);
                let _ = std::fs::remove_file(style::art_file(&self.look_dir(), part));
                self.part_art.remove(part);
                self.toast(tr!("Rubrique « {0} » supprimée", name));
            }
        }
        self.save();
    }

    fn new_part(&mut self) {
        let style = &mut self.cfg.style;
        let n = style.sections.iter().filter_map(|s| s.id.strip_prefix("rubrique:")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        let id = format!("rubrique:{n}");
        style.sections.push(Section { id: id.clone(), ..Default::default() });
        self.save();
        self.open_part(&id);
    }

    /// Le fond d'une rubrique, sous ses tuiles : sa couleur, ou son image voilée pour que tout reste lisible.
    pub fn paint_band(&self, ui: &Ui, idx: ShapeIdx, part: &str, rect: Rect) {
        let Some(look) = self.cfg.style.looks.get(part) else { return };
        let r = rect.expand(8.0);
        let radius = CornerRadius::from(22.0);
        let mut shapes: Vec<Shape> = vec![];
        if let Some(tex) = self.part_art.get(part).filter(|_| look.picture) {
            shapes.push(RectShape::filled(r, radius, Color32::WHITE).with_texture(tex.id(), style::fill(tex.resolution_vec2(), r.size())).into());
            let veil = if self.cfg.dark { Color32::from_black_alpha(120) } else { Color32::from_white_alpha(130) };
            shapes.push(RectShape::filled(r, radius, veil).into());
        } else if let Some(c) = style::tint(look.tint) {
            shapes.push(RectShape::filled(r, radius, c.gamma_multiply(0.2)).into());
            shapes.push(RectShape::stroke(r, radius, Stroke::new(1.5, c.gamma_multiply(0.5)), StrokeKind::Inside).into());
        }
        ui.painter().set(idx, Shape::Vec(shapes));
    }

    /// En mode édition, une pastille ronde sur le coin d'une tuile : la croix, ou trois points. Vrai si elle est touchée.
    pub fn badge(&self, ui: &Ui, at: eframe::egui::Pos2, id: (&str, &str), dots: Option<()>) -> bool {
        let p = ui.painter();
        let resp = ui.interact(Rect::from_center_size(at, vec2(30.0, 30.0)), Id::unique(id), Sense::CLICK);
        let hover = if dots.is_some() { self.ux.pal.accent } else { ui::CORAL };
        p.circle_filled(at, 13.0, if resp.hovered() { hover } else { Color32::from_rgb(70, 66, 84) });
        if dots.is_some() {
            (-1..=1).for_each(|i| _ = p.circle_filled(at + vec2(i as f32 * 5.5, 0.0), 2.0, Color32::WHITE));
        } else {
            for (a, b) in [(vec2(-4.5, -4.5), vec2(4.5, 4.5)), (vec2(-4.5, 4.5), vec2(4.5, -4.5))] {
                p.line_segment([at + a, at + b], Stroke::new(2.4, Color32::WHITE));
            }
        }
        resp.clicked()
    }

    /// En mode édition, sur une tuile : la croix qui la retire et, pour un jeu ou un widget, sa taille.
    pub fn badges(&mut self, ui: &Ui, rect: Rect, key: &str, sizable: bool) {
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        if self.badge(ui, rect.left_top() + vec2(8.0, 8.0), ("retirer", key), None) {
            return self.unpin(key);
        }
        let Some(k) = size_key(key).filter(|_| sizable) else { return };
        let now = self.cfg.style.sizes.get(k).copied().unwrap_or(1).min(2);
        let grow = Rect::from_center_size(rect.right_top() + vec2(-8.0, 8.0), vec2(30.0, 30.0));
        let resp = ui.interact(grow, Id::unique(("taille", key)), Sense::CLICK);
        p.circle_filled(grow.center(), 13.0, if resp.hovered() { pal.accent } else { Color32::from_rgb(70, 66, 84) });
        // Trois barres de plus en plus hautes ; celles jusqu'à la taille choisie sont pleines.
        for i in 0..3u8 {
            let h = 4.0 + 3.0 * i as f32;
            let bar = Rect::from_min_size(grow.center() + vec2(-6.5 + i as f32 * 5.0, 5.0 - h), vec2(3.0, h));
            p.rect_filled(bar, 1.0, if i <= now { Color32::WHITE } else { Color32::from_white_alpha(70) });
        }
        if resp.clicked() {
            self.resize(key);
        }
    }

    /// En mode édition, au bout d'une rubrique.
    pub fn fill_tile(&mut self, ui: &Ui, rect: Rect, part: &str) {
        let label = tr!("Ajouter");
        let (r, clicked, focus) = self.tile(ui, rect, Id::unique(("ajouter", part)), label);
        let (p, pal) = (ui.painter(), self.ux.pal);
        p.rect_filled(r, 18.0, pal.text.gamma_multiply(0.05));
        p.rect_stroke(r, 18.0, Stroke::new(2.0, pal.text.gamma_multiply(0.25)), StrokeKind::Inside);
        let c = r.center() - vec2(0.0, 14.0);
        p.circle_filled(c, 21.0, ui::TEAL);
        text(p, c, Align2::CENTER_CENTER, "+", 26.0, true, Color32::from_rgb(24, 22, 34), 40.0);
        text(p, c + vec2(0.0, 36.0), Align2::CENTER_CENTER, label, 14.0, true, pal.text, r.width() - 12.0);
        if focus {
            self.ux.ring(ui, r, 18.0);
        }
        if clicked {
            self.open_part(part);
        }
    }

    /// Titre d'une rubrique ; en mode édition, de quoi la monter, la modifier ou la retirer.
    pub fn part_title(&mut self, ui: &Ui, rect: Rect, part: &str, title: &str, parts: &[String]) {
        let free = self.arranging.as_ref().is_some_and(|mode| mode.held.is_none());
        let room = if free { rect.width() - 450.0 } else { rect.width() };
        text(ui.painter(), rect.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, title, 17.0, true, self.ux.pal.text, room);
        if !free {
            return;
        }
        // Le curseur arrive sur une tuile, pas sur ces boutons.
        let first = self.ux.first;
        let slot = |i: f32| Rect::from_min_size(rect.right_center() - vec2(146.0 * (i + 1.0) - 6.0, 15.0), vec2(140.0, 30.0));
        let [tiles, recents, ..] = PARTS;
        if part != tiles && self.ux.button(ui, slot(0.0), Id::unique(("retirer rubrique", part)), tr!("Retirer"), Kind::Plain) {
            self.remove_part(part);
        }
        let edit = if part == recents { tr!("Fond") } else { tr!("Modifier") };
        if self.ux.button(ui, slot(1.0), Id::unique(("modifier rubrique", part)), edit, Kind::Plain) {
            self.open_part(part);
        }
        if parts.len() > 1 && self.ux.button(ui, slot(2.0), Id::unique(("monter", part)), if parts[0] == part { tr!("Descendre") } else { tr!("Monter") }, Kind::Plain) {
            self.raise(part, parts);
        }
        self.ux.first = first;
    }

    /// À droite, en haut de l'accueil : changer sa disposition, ou ranger ce qu'il montre.
    pub fn home_buttons(&mut self, ui: &Ui, rect: Rect) {
        let first = self.ux.first;
        let edit = rect.with_min_x(rect.right() - 140.0);
        let label = if self.arranging.is_some() { tr!("Terminer") } else { tr!("Modifier") };
        if self.ux.button(ui, edit, Id::unique(("grille", "modifier")), label, Kind::Plain) {
            self.toggle_arranging();
        }
        self.ux.first = first;
        if self.arranging.is_none() {
            self.display_button(ui, edit.translate(vec2(-160.0, 0.0)).with_min_x(edit.left() - 170.0));
        }
    }

    /// En haut de l'accueil, en mode édition.
    pub fn edit_bar(&mut self, ui: &Ui, rect: Rect) {
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        gradient(&p, rect, 20.0, pal.plate);
        let mut x = rect.right() - 12.0;
        let mut button = |app: &mut App, id: &str, label: &str, kind: Kind, width: f32| {
            x -= width;
            let r = Rect::from_min_size(pos2(x, rect.center().y - 20.0), vec2(width, 40.0));
            x -= 10.0;
            app.ux.button(ui, r, Id::unique(("barre édition", id)), label, kind)
        };
        if button(self, "terminer", tr!("Terminer"), Kind::Primary, 150.0) {
            self.toggle_arranging();
        }
        if button(self, "nouvelle", tr!("Nouvelle rubrique"), Kind::Plain, 200.0) {
            self.new_part();
        }
        if !self.cfg.style.favourites && button(self, "favoris", &format!("+ {}", tr!("Favoris")), Kind::Plain, 130.0) {
            self.cfg.style.favourites = true;
            self.save();
        }
        if !self.cfg.style.recent && button(self, "récents", &format!("+ {}", tr!("Récents")), Kind::Plain, 130.0) {
            self.cfg.style.recent = true;
            self.save();
        }
        if button(self, "affichage", tr!("Affichage"), Kind::Plain, 160.0) {
            self.toggle_arranging();
            self.displaying = true;
        }
        let width = x - rect.left() - 30.0;
        text(&p, rect.left_center() + vec2(20.0, -10.0), Align2::LEFT_CENTER, tr!("Mode édition"), 19.0, true, pal.text, width);
        let hint = tr!("Prends une tuile pour la déplacer ; la croix la retire, les barres changent sa taille.");
        text(&p, rect.left_center() + vec2(20.0, 13.0), Align2::LEFT_CENTER, hint, 13.0, false, pal.muted, width);
    }

    /// Les images de fond des rubriques, lues au démarrage.
    pub fn load_part_art(&self) {
        for (part, _) in self.cfg.style.looks.iter().filter(|(_, l)| l.picture) {
            let (part, file) = (part.clone(), style::art_file(&self.look_dir(), part));
            self.background(async move {
                let image = tokio::task::spawn_blocking(move || style::read_art(&file).ok_or_else(|| tr!("Image de fond de rubrique introuvable").to_string())).await.ok()?;
                Some(Event::PartArt(part, image))
            });
        }
    }

    pub fn take_part_art(&mut self, path: std::path::PathBuf) {
        let Some(part) = self.art_for.take() else { return };
        if part == "dessin" {
            return self.trace_picked(path);
        }
        if let Some(game) = part.strip_prefix("boite:") {
            return self.take_box(game.to_string(), path);
        }
        if let Some(key) = part.strip_prefix("allure:") {
            return self.take_case_image(key.to_string(), path);
        }
        let dest = style::art_file(&self.look_dir(), &part);
        self.background(async move { tokio::task::spawn_blocking(move || Event::PartArt(part, style::import_art(&path, &dest))).await.ok() });
    }

    pub fn part_art_ready(&mut self, part: String, image: Result<eframe::egui::ColorImage, String>) {
        match image {
            Ok(image) => {
                let tex = self.ctx.load_texture(format!("fond {part}"), image, TextureOptions::LINEAR);
                self.part_art.insert(part.clone(), tex);
                self.cfg.style.looks.entry(part).or_default().picture = true;
                self.save();
            }
            Err(e) => self.toast(e),
        }
    }

    /// La page d'une rubrique : son nom, son fond, son titre, puis ce qu'elle montre.
    pub fn part_editor(&mut self, ui: &mut Ui, space: Rect) {
        let Some(part) = self.home_editing.clone() else { return };
        if part == crate::grille::ADD {
            return self.add_page(ui, space);
        }
        if let Some(key) = part.strip_prefix("allure:") {
            return self.case_page(ui, space, key);
        }
        let (pal, before) = (self.ux.pal, (self.cfg.style.clone(), self.cfg.favourites.clone()));
        let p = ui.painter().clone();
        let [tiles, recents, favourites, widgets] = PARTS;
        let custom = self.cfg.style.sections.iter().position(|s| s.id == part);
        let title = text(&p, space.min + vec2(4.0, 4.0), Align2::LEFT_TOP, &self.part_name(&part), 28.0, true, pal.text, space.width());
        let hint = tr!("Choisis son fond, son titre et ce qu'elle montre. Échap pour revenir à l'accueil.");
        let mut y = text(&p, title.left_bottom() + vec2(0.0, 6.0), Align2::LEFT_TOP, hint, 15.0, false, pal.muted, space.width()).bottom() + 18.0;
        let kind = |on| if on { Kind::Primary } else { Kind::Plain };
        let step = ((space.width() - 150.0) / 5.0).min(170.0);
        let mut row = |ui: &Ui, label: &str| {
            let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 60.0));
            y += 70.0;
            gradient(ui.painter(), r, 20.0, pal.plate);
            text(ui.painter(), r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, label, 16.0, true, pal.text, 130.0);
            (r, move |i: usize| Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * step, r.center().y - 19.0), vec2(step - 10.0, 38.0)))
        };

        if let Some(n) = custom {
            let (_, slot) = row(ui, tr!("Nom"));
            let field = slot(0).union(slot(2));
            let mut name = self.cfg.style.sections[n].name.clone();
            self.ux.field(ui, field, Id::unique(("nom rubrique", &part)), &mut name, tr!("Nom de la rubrique"), 40);
            self.cfg.style.sections[n].name = name;
            if self.ux.button(ui, slot(4), Id::unique(("supprimer rubrique", &part)), tr!("Supprimer"), Kind::Plain) {
                self.remove_part(&part);
                self.home_editing = None;
                return;
            }
        }

        let look = self.cfg.style.looks.get(&part).cloned().unwrap_or_default();
        if part == crate::grille::PICK {
            let hidden: Vec<String> = self.cfg.style.hidden.iter().filter(|k| !k.starts_with("jeu:")).cloned().collect();
            for (line, chunk) in hidden.chunks(5).enumerate() {
                let (_, slot) = row(ui, if line == 0 { tr!("Retirées") } else { "" });
                for (i, key) in chunk.iter().enumerate() {
                    if self.ux.button(ui, slot(i), Id::unique(("remettre", key)), &format!("+ {}", self.tile_name(key)), Kind::Plain) {
                        self.cfg.style.hidden.retain(|k| k != key);
                    }
                }
            }
            let (_, slot) = row(ui, tr!("Disposition"));
            if self.ux.button(ui, slot(0).union(slot(1)), Id::unique("disposition d'origine"), tr!("Disposition d'origine"), Kind::Plain) {
                let style = &mut self.cfg.style;
                (style.grid, style.spans, style.hidden) = (vec![], Default::default(), vec![]);
                self.toast(tr!("Tout est de nouveau à sa place."));
            }
            y = self.games_picker(ui, space, y, &part, Member::Home);
            ui.allocate_space(vec2(1.0, y + 20.0 - space.top()));
            if before != (self.cfg.style.clone(), self.cfg.favourites.clone()) {
                self.save();
            }
            return;
        }
        let (r, slot) = row(ui, tr!("Fond"));
        // Sans fond, puis les couleurs des thèmes en pastilles.
        for i in 0..=TINTS {
            let c = pos2(r.left() + 170.0 + i as f32 * 44.0, r.center().y);
            let spot = Rect::from_center_size(c, vec2(38.0, 38.0));
            let label = if i == 0 { tr!("Sans fond").to_string() } else { tr!("Couleur {0}", i) };
            let resp = self.ux.hit(ui, spot, Id::unique(("teinte", &part, i)), &label);
            match style::tint(i) {
                Some(color) => _ = p.circle_filled(c, 15.0, color),
                None => {
                    p.circle_stroke(c, 14.0, Stroke::new(2.0, pal.muted));
                    p.line_segment([c + vec2(-9.0, 9.0), c + vec2(9.0, -9.0)], Stroke::new(2.0, pal.muted));
                }
            }
            if look.tint == i && !look.picture {
                p.circle_stroke(c, 19.0, Stroke::new(2.5, pal.text));
            }
            if resp.has_focus() {
                self.ux.ring(ui, spot, 19.0);
            }
            if resp.clicked() {
                let l = self.cfg.style.looks.entry(part.clone()).or_default();
                (l.tint, l.picture) = (i, false);
            }
        }
        let has_art = look.picture && self.part_art.contains_key(&part);
        if self.ux.button(ui, slot(4), Id::unique(("image rubrique", &part)), if has_art { tr!("Retirer l'image") } else { tr!("Image…") }, kind(has_art)) {
            if has_art {
                self.cfg.style.looks.entry(part.clone()).or_default().picture = false;
                self.part_art.remove(&part);
                let _ = std::fs::remove_file(style::art_file(&self.look_dir(), &part));
            } else {
                self.art_for = Some(part.clone());
                self.pick(Pick::PartArt);
            }
        }

        let (_, slot) = row(ui, tr!("Titre"));
        for (i, (name, hidden)) in [(tr!("Affiché"), false), (tr!("Masqué"), true)].into_iter().enumerate() {
            if self.ux.button(ui, slot(i), Id::unique(("titre rubrique", &part, i)), name, kind(look.untitled == hidden)) {
                self.cfg.style.looks.entry(part.clone()).or_default().untitled = hidden;
            }
        }

        if part == widgets {
            for (line, chunk) in crate::widgets::WIDGETS.chunks(5).enumerate() {
                let (_, slot) = row(ui, if line == 0 { tr!("Widgets") } else { "" });
                for (i, (id, name)) in chunk.iter().enumerate() {
                    let on = self.cfg.style.widgets.iter().any(|w| w == id);
                    if self.ux.button(ui, slot(i), Id::unique(("accueil widget", *id)), crate::langue::t(name), kind(on)) {
                        if on { self.cfg.style.widgets.retain(|w| w != id) } else { self.cfg.style.widgets.push(id.to_string()) }
                    }
                }
            }
        } else if part == tiles {
            let (_, slot) = row(ui, tr!("Montrer"));
            let style = &mut self.cfg.style;
            for (i, (name, on)) in [(tr!("Consoles"), &mut style.consoles), ("Big Picture", &mut style.big_picture)].into_iter().enumerate() {
                *on ^= self.ux.button(ui, slot(i), Id::unique(("tuiles montrées", i)), name, kind(*on));
            }
            let hidden = self.cfg.style.hidden.clone();
            for (line, chunk) in hidden.chunks(5).enumerate() {
                let (_, slot) = row(ui, if line == 0 { tr!("Retirées") } else { "" });
                for (i, key) in chunk.iter().enumerate() {
                    if self.ux.button(ui, slot(i), Id::unique(("remettre", key)), &format!("+ {}", self.tile_name(key)), Kind::Plain) {
                        self.cfg.style.hidden.retain(|k| k != key);
                    }
                }
            }
        } else if part == favourites || custom.is_some() {
            y = self.games_picker(ui, space, y, &part, custom.map_or(Member::Favourites, Member::Section));
        } else if part == recents {
            text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, tr!("Les derniers jeux lancés viennent ici d'eux-mêmes."), 15.0, false, pal.muted, space.width());
            y += 30.0;
        }
        ui.allocate_space(vec2(1.0, y + 20.0 - space.top()));
        if before != (self.cfg.style.clone(), self.cfg.favourites.clone()) {
            self.save();
        }
    }

    /// Les jeux, un appui pour les mettre dans la rubrique ou les en retirer. Rend le bas de la grille.
    fn games_picker(&mut self, ui: &Ui, space: Rect, mut y: f32, part: &str, member: Member) -> f32 {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let games = self.games.clone();
        let has = |app: &App, key: &String| match member {
            Member::Section(n) => app.cfg.style.sections[n].games.contains(key),
            Member::Favourites => app.cfg.favourites.contains(key),
            Member::Home => !app.cfg.style.hidden.contains(&format!("jeu:{key}")),
        };
        let chosen = games.iter().filter(|g| has(self, &g.key)).count();
        y += 8.0;
        let head = text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, &tr!("Jeux de la rubrique  ·  {0} sur {1}", chosen, games.len()), 20.0, true, pal.text, space.width());
        y = head.bottom() + 4.0;
        y = text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, tr!("Appuie sur un jeu pour l'ajouter ; encore une fois pour le retirer."), 14.0, false, pal.muted, space.width()).bottom() + 14.0;
        if games.is_empty() {
            return text(&p, pos2(space.left() + 4.0, y), Align2::LEFT_TOP, tr!("Aucun jeu trouvé pour l'instant"), 15.0, false, pal.muted, space.width()).bottom() + 10.0;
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
            let on = has(self, &game.key);
            let resp = self.ux.hit(ui, r, Id::unique(("choix rubrique", part, &game.key)), &self.called(game));
            if resp.clicked() {
                match member {
                    Member::Section(n) => {
                        let list = &mut self.cfg.style.sections[n].games;
                        if on { list.retain(|k| *k != game.key) } else { list.push(game.key.clone()) }
                    }
                    Member::Favourites => self.toggle_favourite(&game.key),
                    Member::Home => {
                        let key = format!("jeu:{}", game.key);
                        let hidden = &mut self.cfg.style.hidden;
                        if on { hidden.push(key) } else { hidden.retain(|k| *k != key) }
                    }
                }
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
        y + tall + 40.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_follow_the_game_even_in_a_section() {
        assert_eq!(super::size_key("rubrique:2|jeu:abc"), Some("jeu:abc"));
        assert_eq!(super::size_key("widget:horloge"), Some("widget:horloge"));
        assert_eq!(super::size_key("console:ctrnative"), None);
    }
}
