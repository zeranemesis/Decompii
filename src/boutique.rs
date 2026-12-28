//! La boutique du pass : des thèmes de consoles, d'univers de jeux contre des points, et des mondes de Decompii, deux de chaque sorte par semaine. Jouer donne les points ;
//! rien ne s'achète avec de l'argent, et ce qui est acheté l'est pour toujours.
use crate::style::{self, Theme};
use crate::ui::{self, Icon, Kind, text};
use crate::{App, Tab, consoles, decors, pass};
use eframe::egui::{Align2, Color32, Id, Mesh, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

/// Combien de chaque famille par semaine.
const SHOWN: usize = 2;

/// Ce que coûte un thème.
const PRICE: u32 = 100;
const GOLD: Color32 = Color32::from_rgb(244, 200, 84);

/// Un rang au hasard, mais le même toute la semaine sur tous les appareils.
pub fn mix(week: i32, name: &str) -> u64 {
    let mut x = name.bytes().fold(week as u64 ^ 0xCBF2_9CE4_8422_2325, |x, b| (x ^ b as u64).wrapping_mul(0x0100_0000_01B3));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 27)
}

/// Les thèmes de la semaine : tous passent en rayon avant qu'un ordre neuf commence.
fn rack(week: i32, names: &[&str]) -> Vec<usize> {
    let turns = names.len().div_ceil(SHOWN).max(1) as i32;
    let mut all: Vec<usize> = (0..names.len()).collect();
    all.sort_by_key(|i| mix(week.div_euclid(turns), names[*i]));
    all.into_iter().skip(week.rem_euclid(turns) as usize * SHOWN).take(SHOWN).collect()
}

impl App {
    /// En haut du pass : lui, ou la boutique, et les points. Rend la place qui reste.
    pub fn pass_tabs(&mut self, ui: &Ui, area: Rect) -> Rect {
        let wide = ((area.width() - 200.0) / 4.0).min(172.0);
        let at = |i: f32| Rect::from_min_size(area.min + vec2(i * wide, 0.0), vec2(wide - 10.0, 40.0));
        for (i, name) in [tr!("Pass"), tr!("Boutique"), tr!("Badges"), tr!("Inventaire")].into_iter().enumerate() {
            if self.ux.button(ui, at(i as f32), Id::unique(("page du pass", i)), name, if self.shop == i { Kind::Primary } else { Kind::Plain }) {
                (self.shop, self.confirm) = (i, None);
            }
        }
        let (p, pal) = (ui.painter(), self.ux.pal);
        let r = Rect::from_min_max(pos2(area.right() - 190.0, area.top()), pos2(area.right(), area.top() + 40.0));
        self.ux.glass(p, r, 20.0);
        pass::star(p, r.left_center() + vec2(24.0, 0.0), 10.0, 0.0, Color32::from_rgb(244, 190, 60));
        text(p, r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, &tr!("{0} points", self.cfg.pass.points()), 15.0, true, pal.text, 136.0);
        area.with_min_y(area.top() + 52.0)
    }

    pub fn shop_screen(&mut self, ui: &mut Ui, space: Rect) {
        let day = Self::pass_day();
        let themes = style::shop_themes();
        let names: Vec<&str> = themes.iter().map(|t| &*t.name).collect();
        // Les mondes de Decompii d'abord, puis les univers et les consoles.
        let (consoles, games) = (crate::consoles::COUNT as usize, crate::univers::COUNT as usize);
        let week: Vec<usize> = [consoles + games..names.len(), consoles..consoles + games, 0..consoles].into_iter().flat_map(|part| rack((day - 1) / 7, &names[part.clone()]).into_iter().map(move |i| i + part.start)).collect();
        let pal = self.ux.pal;
        let id = |i: usize| Id::unique(("boutique", &themes[week[i]].name));
        // Le curseur arrive sur le premier thème, pas sur les boutons du haut.
        self.ux.first = (!week.is_empty()).then(|| id(0));
        // La vitrine montre le thème visé, à la manette comme à la souris ; elle garde le dernier, et depuis quand.
        let (kept, now) = (Id::unique("vitrine"), ui.input(|i| i.time));
        let (was, since): (usize, f64) = ui.data(|d| d.get_temp(kept)).unwrap_or((0, 0.0));
        let shown = (0..week.len()).find(|i| ui.memory(|m| m.has_focus(id(*i)))).unwrap_or(was).min(week.len().saturating_sub(1));
        let since = if shown == was { since } else { now };
        ui.data_mut(|d| d.insert_temp(kept, (shown, since)));

        let stage = Rect::from_min_size(space.min + vec2(4.0, 4.0), vec2(space.width() - 8.0, (space.height() - 40.0).max(330.0)));
        let left = 7 - (day - 1) % 7;
        let when = if left == 1 { tr!("De nouveaux thèmes demain").to_string() } else { tr!("De nouveaux thèmes dans {0} jours", left) };
        if let Some(i) = week.get(shown) {
            self.showcase(ui, stage, &themes[*i], *i >= consoles + games, &when, ((now - since) * 4.0).min(1.0) as f32);
        }
        let (gap, tall) = (12.0, 148.0);
        let wide = (stage.width() - 40.0 - gap * 5.0) / 6.0;
        let mut chosen = None;
        self.ux.whole = Some(stage);
        for (n, i) in week.iter().enumerate() {
            let t = &themes[*i];
            let up = 12.0 * ui.ctx().animate_bool(id(n).with("levée"), n == shown);
            let r = Rect::from_min_size(pos2(stage.left() + 20.0 + n as f32 * (wide + gap), stage.bottom() - 18.0 - tall - up), vec2(wide, tall));
            let note = match () {
                _ if self.worn_theme(t) => (tr!("Porté").to_string(), ui::GREEN),
                _ if self.cfg.pass.bought(&t.name) => (tr!("Acheté").to_string(), ui::GREEN),
                _ => (PRICE.to_string(), GOLD),
            };
            if self.poster(ui, r, id(n), t, n == shown, &note) {
                chosen = Some(*i);
            }
        }
        self.ux.whole = None;
        let y = stage.bottom() + 12.0;
        ui::paragraph(ui.painter(), pos2(space.left() + 6.0, y), tr!("Un point par minute de jeu, dix par défi du jour et par succès, quarante par défi de la semaine. Rien ne s'achète avec de l'argent, et ce que tu as reste à toi."), 12.5, false, pal.muted, space.width() - 12.0, 2);
        let mut y = y + 34.0;
        self.game_shelf(ui, space, &mut y);
        ui.allocate_space(vec2(1.0, y - space.top()));
        if let Some(i) = chosen {
            self.shop_press(&themes[i]);
        }
    }

    /// Un thème en affiche : son décor, son nom, et ce qu'il coûte ou s'il est déjà à soi.
    pub fn poster(&mut self, ui: &Ui, r: Rect, id: Id, t: &Theme, on: bool, (note, tint): &(String, Color32)) -> bool {
        let name = style::called(&t.name);
        let resp = self.ux.hit(ui, r, id, name);
        if !ui.is_rect_visible(r) {
            return resp.clicked();
        }
        let (look, scene) = (t.pal(), t.form.as_ref().map_or(0, |f| f.scene));
        let frame = if on { look.accent } else { Color32::from_rgb(22, 21, 30) };
        self.ux.shadow(ui.painter(), r, 16.0, 14);
        ui.painter().rect_filled(r, 16.0, frame);
        let art = r.shrink(5.0);
        let p = ui.painter().with_clip_rect(art.intersect(ui.clip_rect()));
        // Le décor garde la forme d'un écran : l'affiche en cadre le plus beau morceau.
        let wide = (art.height() * 16.0 / 9.0).max(art.width());
        let whole = Rect::from_min_size(art.min - vec2((wide - art.width()) * decors::focus(scene), 0.0), vec2(wide, art.height()));
        // Seule l'affiche visée bouge : six décors animés à la fois pèseraient sur une petite puce.
        let time = if on && !self.light() && !self.cfg.style.still { ui.input(|i| i.time as f32) } else { 12.0 };
        decors::scene(&p, whole, time, &look, scene);
        ui::gradient(&p, art.with_min_y(art.bottom() - 74.0), 0.0, [Color32::TRANSPARENT, Color32::from_black_alpha(225)]);
        // Un trait épais arrondit les coins du décor.
        p.rect_stroke(art, 11.0, Stroke::new(5.0, frame), StrokeKind::Outside);
        text(&p, art.left_bottom() + vec2(12.0, -34.0), Align2::LEFT_CENTER, name, 14.5, true, Color32::WHITE, art.width() - 22.0);
        pass::star(&p, art.left_bottom() + vec2(19.0, -15.0), 6.5, 0.0, *tint);
        text(&p, art.left_bottom() + vec2(31.0, -15.0), Align2::LEFT_CENTER, note, 12.5, true, *tint, art.width() - 42.0);
        if resp.has_focus() {
            self.ux.ring(ui, r, 16.0);
        }
        resp.clicked()
    }

    /// Le thème visé, en grand : son décor qui bouge, ce qu'il contient et son prix. `fresh` va de 0 à 1 quand il vient de changer.
    fn showcase(&mut self, ui: &Ui, r: Rect, t: &Theme, ours: bool, when: &str, fresh: f32) {
        let (look, scene) = (t.pal(), t.form.as_ref().map_or(0, |f| f.scene));
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let time = if self.light() || self.cfg.style.still { 12.0 } else { ui.input(|i| i.time as f32) };
        let night = Color32::from_rgb(13, 12, 20);
        let view = r.with_max_y(r.bottom() - 70.0);
        p.rect_filled(r, 0.0, night);
        // Il arrive en s'approchant un peu.
        decors::scene(&p, view.expand2(view.size() * 0.03 * (1.0 - fresh)), time, &look, scene);
        ui::gradient(&p, view.with_min_y(view.bottom() - 190.0), 0.0, [Color32::TRANSPARENT, night]);
        let mut shade = Mesh::default();
        let mid = r.left() + r.width() * 0.6;
        consoles::quad(&mut shade, [view.left_top(), pos2(mid, view.top()), pos2(mid, view.bottom()), view.left_bottom()], Color32::from_black_alpha(190));
        for i in [1, 2] {
            shade.vertices[i].color = Color32::TRANSPARENT;
        }
        p.add(Shape::mesh(shade));
        if fresh < 1.0 {
            p.rect_filled(r, 0.0, night.gamma_multiply(0.8 * (1.0 - fresh)));
            ui.ctx().request_repaint();
        }

        let (x, wide) = (r.left() + 30.0, r.width() * 0.56);
        let kind = if ours { tr!("Monde de Decompii") } else { tr!("Thème de la semaine") };
        text(&p, pos2(x, r.top() + 34.0), Align2::LEFT_CENTER, kind, 14.0, true, look.accent.lerp_to_gamma(Color32::WHITE, 0.35), wide);
        text(&p, pos2(x - 2.0, r.top() + 72.0), Align2::LEFT_CENTER, style::called(&t.name), 42.0, true, Color32::WHITE, wide);
        let mut at = pos2(x, r.top() + 106.0);
        for what in style::contents(t) {
            let long = (ui::breadth(&what) * 8.2 + 26.0).min(wide);
            if at.x + long > x + wide {
                at = pos2(x, at.y + 34.0);
            }
            let chip = Rect::from_min_size(at, vec2(long, 28.0));
            p.rect(chip, 14.0, Color32::from_black_alpha(110), Stroke::new(1.0, Color32::from_white_alpha(70)), StrokeKind::Inside);
            text(&p, chip.center(), Align2::CENTER_CENTER, &what, 13.0, true, Color32::WHITE, long - 14.0);
            at.x += long + 8.0;
        }
        let points = self.cfg.pass.points();
        let asked = self.confirm.as_deref() == Some(&*format!("achat:{}", t.name));
        let (note, back) = match () {
            _ if self.worn_theme(t) => (tr!("Porté").to_string(), ui::GREEN),
            _ if self.cfg.pass.bought(&t.name) => (tr!("Mettre ce thème").to_string(), ui::GREEN),
            _ if asked => (tr!("Appuie encore pour acheter").to_string(), look.accent),
            _ if points < PRICE => (tr!("Il te manque {0} points", PRICE - points), Color32::from_gray(170)),
            _ => (tr!("Acheter  ·  {0} points", PRICE), GOLD),
        };
        let tag = Rect::from_min_size(pos2(x, at.y + 42.0), vec2((ui::breadth(&note) * 9.4 + 48.0).min(wide), 38.0));
        self.ux.shadow(&p, tag, 19.0, 10);
        p.rect_filled(tag, 19.0, back);
        text(&p, tag.center(), Align2::CENTER_CENTER, &note, 15.5, true, ui::INK, tag.width() - 18.0);

        let long = ui::breadth(when) * 7.6 + 30.0;
        let clock = Rect::from_min_size(pos2(r.right() - 20.0 - long, r.top() + 20.0), vec2(long, 28.0));
        p.rect_filled(clock, 14.0, Color32::from_black_alpha(140));
        text(&p, clock.center(), Align2::CENTER_CENTER, when, 13.0, true, Color32::WHITE, long - 14.0);
        // Un cadre épais arrondit les coins du décor.
        ui.painter().rect_stroke(r, 18.0, Stroke::new(8.0, Color32::from_rgb(22, 21, 30)), StrokeKind::Outside);
    }

    /// Le premier appui demande, le second achète ; un thème déjà à soi se met.
    fn shop_press(&mut self, t: &Theme) {
        let key = format!("achat:{}", t.name);
        if !self.cfg.pass.bought(&t.name) {
            let points = self.cfg.pass.points();
            if points < PRICE {
                return self.toast(tr!("Il te manque {0} points", PRICE - points));
            }
            if self.confirm.as_ref() != Some(&key) {
                self.confirm = Some(key);
                return;
            }
            self.cfg.pass.buy(&t.name, PRICE);
            self.toast(tr!("Thème acheté : {0}", style::called(&t.name)));
        }
        self.confirm = None;
        self.wear_theme(t.clone());
    }

    pub fn wear_theme(&mut self, t: Theme) {
        self.wear_picture(t, None);
    }

    pub fn wear_picture(&mut self, t: Theme, picture: Option<std::path::PathBuf>) {
        let look = t.pal();
        self.unveil = Some((std::time::Instant::now(), style::called(&t.name).into(), [look.accent, look.second]));
        self.apply_theme(t, picture);
        self.sound(crate::sounds::Cue::Arrive);
        self.restyle();
        self.save();
    }

    pub fn open_shop(&mut self) {
        self.styling = false;
        self.switch(Tab::Pass);
        self.shop = 1;
    }

    /// Dans la page des thèmes : ceux achetés, et le chemin de la boutique.
    pub fn bought_themes(&mut self, ui: &mut Ui, space: Rect, y: &mut f32) {
        let r = self.case_row(ui, space, y, tr!("Achetés"), 60.0);
        let door = Rect::from_min_size(pos2(r.left() + 150.0, r.top() + 11.0), vec2(210.0, 38.0));
        let open = self.ux.button(ui, door, Id::unique("ouvrir boutique"), tr!("Boutique"), Kind::Plain);
        ui::icon(ui.painter(), door.left_center() + vec2(26.0, 0.0), 9.0, Icon::Star, self.ux.pal.text);
        let mine: Vec<Theme> = style::shop_themes().into_iter().filter(|t| self.cfg.pass.bought(&t.name)).collect();
        let chosen = self.gallery(space, y, mine.len(), 4, 150.0, |app, r, i| {
            let on = app.worn_theme(&mine[i]);
            let note = if on { tr!("Porté") } else { tr!("Acheté") };
            app.poster(ui, r, Id::unique(("thème de console", i)), &mine[i], on, &(note.into(), ui::GREEN))
        });
        if let Some(i) = chosen {
            self.apply_theme(mine[i].clone(), None);
        }
        if open {
            self.open_shop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_comes_back_and_each_week_differs() {
        let themes = style::shop_themes();
        let names: Vec<&str> = themes.iter().map(|t| &*t.name).take(crate::consoles::COUNT as usize).collect();
        let turns = (names.len() / SHOWN) as i32;
        for start in [0, 300, 105_699].map(|s| s - s % turns) {
            let mut seen: Vec<usize> = (start..start + turns).flat_map(|w| rack(w, &names)).collect();
            seen.sort_unstable();
            assert_eq!(seen, (0..names.len()).collect::<Vec<_>>());
        }
        assert_ne!(rack(0, &names), rack(turns, &names)); // l'ordre change d'un tour à l'autre
        assert!(rack(3, &[]).is_empty());
    }
}
