//! L'accueil en croix : les catégories sur une ligne, leurs jeux dans une colonne qui la traverse, le jeu choisi en grand à
//! droite. Il montre les mêmes jeux, dossiers et programmes que la grille ; « Modifier » ouvre celle-ci pour les ranger.
use crate::{
    App,
    engines::Engine,
    library::Game,
    perso::What,
    screens::{Cell, consoles, record, rgb},
    ui::{self, Icon, text},
};
use eframe::egui::{Align2, Color32, EventFilter, Id, Key, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::{HashMap, HashSet};

/// La catégorie ouverte, et dans chacune la dernière ligne choisie.
pub type Place = (String, HashMap<String, String>);

enum Sign {
    Clock,
    Heart,
    Icon(Icon),
    Logo(&'static Engine),
}

struct Category {
    id: String,
    name: String,
    color: Color32,
    sign: Sign,
    /// Les clés de rangement : « jeu:… », ou « case:… » pour un programme.
    items: Vec<String>,
}

/// Où se place la ligne à `d` rangs de la choisie : la colonne saute la ligne des catégories.
fn height(d: f32) -> f32 {
    const LINE: f32 = 64.0;
    match d {
        d if d <= -1.0 => -98.0 + (d + 1.0) * LINE,
        d if d <= 0.0 => 112.0 + d * 210.0,
        d if d <= 1.0 => 112.0 + d * 84.0,
        d => 196.0 + (d - 1.0) * LINE,
    }
}

fn clock(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let line = Stroke::new(s * 0.18, color);
    p.circle_stroke(c, s * 0.9, line);
    p.line_segment([c, c - vec2(0.0, s * 0.55)], line);
    p.line_segment([c, c + vec2(s * 0.42, s * 0.2)], line);
}

impl App {
    fn categories(&self, games: &[Game]) -> Vec<Category> {
        let style = &self.cfg.style;
        let hidden: HashSet<&str> = style.hidden.iter().map(String::as_str).collect();
        let keys = |list: Vec<String>| -> Vec<String> { list.into_iter().map(|k| format!("jeu:{k}")).filter(|k| !hidden.contains(k.as_str())).collect() };
        let stat = |g: &Game| self.cfg.stats.get(&g.key).map_or(0, |s| s.last);
        let mut played: Vec<&Game> = games.iter().filter(|g| stat(g) > 0).collect();
        played.sort_by_key(|g| std::cmp::Reverse(stat(g)));
        let of = |list: Vec<&Game>| keys(list.into_iter().map(|g| g.key.clone()).collect());
        let mut all = vec![
            Category { id: "recents".into(), name: tr!("Joués récemment").into(), color: ui::IRIS, sign: Sign::Clock, items: of(played.into_iter().take(24).collect()) },
            Category { id: "tous".into(), name: tr!("Tous mes jeux").into(), color: self.ux.pal.accent, sign: Sign::Icon(Icon::Pad), items: of(games.iter().collect()) },
            Category { id: "favoris".into(), name: tr!("Favoris").into(), color: ui::CORAL, sign: Sign::Heart, items: of(games.iter().filter(|g| self.cfg.favourites.contains(&g.key)).collect()) },
        ];
        for cell in consoles(games) {
            if let Cell::Console(e, _) = cell {
                all.push(Category { id: format!("console:{}", e.id), name: e.console.into(), color: rgb(e.color), sign: Sign::Logo(e), items: of(games.iter().filter(|g| g.engine.id == e.id).collect()) });
            }
        }
        for s in &style.sections {
            all.push(Category { id: s.id.clone(), name: self.part_name(&s.id), color: self.folder_tint(&s.id), sign: Sign::Icon(Icon::Folder), items: keys(s.games.clone()) });
        }
        let programs = style.pieces.iter().filter(|p| p.what == What::Program).map(|p| p.key()).collect();
        all.push(Category { id: "programmes".into(), name: tr!("Programmes").into(), color: ui::TEAL, sign: Sign::Icon(Icon::Screen), items: programs });
        all.retain(|c| !c.items.is_empty() || c.id == "tous");
        all
    }

    pub fn cross(&mut self, ui: &mut Ui, area: Rect, games: &[Game]) {
        let list = self.categories(games);
        let now = list.iter().position(|c| c.id == self.cross.0).unwrap_or(0);
        let here = &list[now];
        let name = |key: &str| match key.strip_prefix("jeu:") {
            Some(k) => Id::unique(("jeu", k)),
            None => Id::unique(("case à soi", key)),
        };
        let focused = ui.memory(|m| m.focused());
        let seen = here.items.iter().position(|k| Some(name(k)) == focused);
        let at = seen.or_else(|| here.items.iter().position(|k| Some(k) == self.cross.1.get(&here.id))).unwrap_or(0);
        if let Some(key) = here.items.get(at).filter(|k| self.cross.1.get(&here.id) != Some(*k)) {
            self.cross.1.insert(here.id.clone(), key.clone());
        }
        let current = here.items.get(at).map(|k| name(k));

        // Gauche et droite changent de catégorie ; haut et bas restent ceux d'egui, d'une ligne à l'autre.
        let mut turn = 0;
        if let Some(id) = current.filter(|id| Some(*id) == focused) {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, ..Default::default() }));
            turn = ui.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
        }
        let mut open = (now as i32 + turn).clamp(0, list.len() as i32 - 1) as usize;

        let pal = self.ux.pal;
        let (cx, bar) = (area.left() + (area.width() * 0.2).clamp(150.0, 260.0), area.top() + (area.height() * 0.3).clamp(150.0, 210.0));
        let slide = ui.ctx().animate_value_with_time(Id::unique("croix : catégorie"), now as f32, 0.16);
        let shift = ui.ctx().animate_value_with_time(Id::unique(("croix : ligne", &here.id)), at as f32, 0.14);
        let clip = area.shrink(10.0);
        let mut chosen = None;
        let mut rows: Vec<(Rect, String)> = vec![];
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(clip), |ui| {
            ui.set_clip_rect(clip.intersect(ui.clip_rect()));
            let p = ui.painter().clone();
            for (i, c) in list.iter().enumerate() {
                let d = i as f32 - slide;
                let big = 1.0 - d.abs().min(1.0);
                // La choisie a son nom dessous, et un peu plus de place autour.
                let at = pos2(cx + d * 104.0 + d.clamp(-1.0, 1.0) * 22.0, bar);
                if at.x < clip.left() - 60.0 || at.x > clip.right() + 60.0 {
                    continue;
                }
                self.arrive(ui, Rect::from_center_size(at, vec2(80.0, 80.0)), i as f32, |app, ui| {
                    let p = ui.painter().clone();
                    let size = 27.0 + 11.0 * big;
                    let spot = Rect::from_center_size(at, vec2(92.0, 84.0));
                    let resp = ui.interact(spot, Id::unique(("croix", i)), Sense::CLICK);
                    if resp.clicked() {
                        open = i;
                    }
                    let lit = 0.45 + 0.55 * big.max(resp.hovered() as u8 as f32 * 0.6);
                    p.circle_filled(at, size, c.color.gamma_multiply(lit));
                    let ink = Color32::WHITE.gamma_multiply(lit);
                    match &c.sign {
                        Sign::Clock => clock(&p, at, size * 0.5, ink),
                        Sign::Heart => ui::heart(&p, at, size * 0.44, ink),
                        Sign::Icon(icon) => ui::icon(&p, at, size * 0.48, *icon, ink),
                        Sign::Logo(e) => app.logo(&p, Rect::from_center_size(at, vec2(size, size) * 1.25), e),
                    }
                });
                if big > 0.02 {
                    text(&p, at + vec2(0.0, 50.0), Align2::CENTER_CENTER, &c.name, 13.5, true, pal.text.gamma_multiply(big), 180.0);
                }
            }
            let right = clip.right() - if clip.width() > 900.0 { 330.0 } else { 20.0 };
            for (i, key) in here.items.iter().enumerate() {
                let d = i as f32 - shift;
                let y = bar + height(d);
                if y < clip.top() - 60.0 || y > clip.bottom() + 60.0 {
                    continue;
                }
                let big = 1.0 - d.abs().min(1.0);
                let side = 50.0 + 34.0 * big;
                let art = Rect::from_center_size(pos2(cx, y), vec2(side, side));
                let row = Rect::from_min_max(pos2(cx - 44.0, y - side / 2.0), pos2(right, y + side / 2.0));
                rows.push((row, key.clone()));
                self.arrive(ui, row, i as f32 - at as f32 + 3.0, |app, ui| {
                    let p = ui.painter().clone();
                    let game = key.strip_prefix("jeu:").and_then(|k| games.iter().find(|g| g.key == k));
                    let label = app.case_name(key);
                    // La souris ne prend une ligne que d'un clic : la suivre ferait défiler la colonne sous elle.
                    let (focus, clicked) = if app.ux.moved && i != at {
                        (false, ui.interact(row, name(key), Sense::CLICK).clicked())
                    } else {
                        let resp = app.ux.hit(ui, row, name(key), &label);
                        (resp.has_focus(), resp.clicked())
                    };
                    if clicked && i != at {
                        app.ux.refocus = Some(name(key));
                    } else if clicked {
                        chosen = Some(key.clone());
                    }
                    let round = app.round(side);
                    match game {
                        Some(g) => {
                            p.rect_filled(art, round, Color32::from_white_alpha(235));
                            app.emblem(ui, &p, art.shrink(side * 0.05), round * 0.8, g, app.cfg.style.grid_icons);
                        }
                        None => {
                            p.rect_filled(art, round, ui::TEAL);
                            let image = app.piece(key).map_or(0, |x| x.image);
                            match app.own_image(ui, image) {
                                Some(tex) => ui::picture(&p, art, round, tex.id(), crate::style::fill(tex.resolution_vec2(), art.size()), Color32::WHITE),
                                None => ui::icon(&p, art.center(), side * 0.26, Icon::Screen, Color32::WHITE),
                            }
                        }
                    }
                    let (x, wide) = (cx + 64.0, right - cx - 72.0);
                    let ink = if big > 0.5 { pal.text } else { pal.muted };
                    text(&p, pos2(x, y - 11.0 * big), Align2::LEFT_CENTER, &label, 16.5 + 7.5 * big, true, ink, wide);
                    if big > 0.5 {
                        let line = match game {
                            Some(g) => {
                                let played = app.cfg.stats.get(&g.key).filter(|s| s.last > 0).map_or(tr!("Jamais joué").into(), |s| record(s.secs, s.done, s.total));
                                format!("{}  ·  {played}", g.engine.console)
                            }
                            None => tr!("Programme").into(),
                        };
                        text(&p, pos2(x, y + 19.0), Align2::LEFT_CENTER, &line, 14.0, false, pal.muted, wide);
                    }
                    if focus {
                        app.ux.ring(ui, art, round);
                    }
                });
            }
            // Le jeu choisi, en boîte, à droite ; sa jaquette colore le fond.
            if let Some(game) = here.items.get(at).and_then(|k| k.strip_prefix("jeu:")).and_then(|k| games.iter().find(|g| g.key == k)) {
                let r = Rect::from_min_max(pos2(clip.right() - 300.0, bar + 60.0), clip.max - vec2(14.0, 14.0));
                if clip.width() > 900.0 && r.height() > 120.0 {
                    let wall = self.artwork(&p, r, 14.0, game);
                    self.next_wall = Some(wall);
                } else {
                    self.want_cover(game);
                }
            }
        });
        if here.items.is_empty() {
            text(ui.painter(), pos2(cx, bar + 112.0), Align2::LEFT_CENTER, tr!("Aucun jeu ici"), 17.0, true, pal.muted, area.width() / 2.0);
        }

        // La molette passe d'une ligne à l'autre.
        let wheel = ui::wheel(ui, area);
        if wheel != 0
            && let Some(key) = here.items.get((at as i32 + wheel).clamp(0, here.items.len() as i32 - 1) as usize)
        {
            self.ux.refocus = Some(name(key));
        }
        if open != now {
            self.cross.0 = list[open].id.clone();
            self.ux.refocus = list[open].items.iter().find(|k| Some(*k) == self.cross.1.get(&list[open].id)).or(list[open].items.first()).map(|k| name(k));
            self.sound(crate::sounds::Cue::Move);
        }

        // Le curseur arrive sur un jeu, pas sur ce bouton.
        self.ux.first = current;
        if self.trial.is_none() {
            self.home_buttons(ui, Rect::from_min_size(area.min + vec2(0.0, 12.0), vec2(area.width() - 20.0, 42.0)));
        }
        // Un appui long ouvre la grille, l'icône déjà en main : c'est là qu'elle se range.
        if self.liftable(ui) {
            let under = self.lift(ui).and_then(|p| rows.iter().find(|r| r.0.contains(p)));
            let here = current.filter(|id| ui.memory(|m| m.has_focus(*id))).and(here.items.get(at));
            if let Some(key) = under.map(|r| r.1.clone()).or(here.filter(|_| self.pad.took).cloned()) {
                self.pick_up(None, None);
                // La grille n'a peut-être encore jamais été ouverte ; un jeu rangé dans un dossier n'y a pas de case.
                self.cfg.style.grid = self.grid_slots(games).0;
                self.grid_held = self.cfg.style.grid.contains(&key).then(|| key.clone());
                self.grid_return(&key);
            }
            self.pad.patient = here.is_some();
        }
        self.ux.first = current.or(self.ux.first);
        match chosen {
            Some(key) if key.starts_with("jeu:") => {
                if let Some(game) = games.iter().find(|g| g.key == key[4..]) {
                    self.opened_from = current;
                    self.open_sheet(game);
                }
            }
            #[cfg(not(target_os = "android"))]
            Some(key) => {
                if let Some(piece) = self.piece(&key).cloned() {
                    self.open_program(&piece.path);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_column_goes_down_without_jumps() {
        let ys: Vec<f32> = (-40..=40).map(|d| super::height(d as f32 / 10.0)).collect();
        assert!(ys.windows(2).all(|w| w[1] > w[0] && w[1] - w[0] < 25.0));
    }
}
