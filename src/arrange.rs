//! Le rangement : prendre une tuile, la poser ailleurs, monter ou descendre une rubrique de l'accueil.
use crate::{
    App, Tab,
    library::{Game, Sort},
    screens::Cell,
};
use eframe::egui::{Id, Pos2, Rect, Ui, Vec2, vec2};
use std::{collections::HashMap, time::Duration};

/// Les rubriques de l'accueil, dans leur ordre d'origine.
pub const PARTS: [&str; 4] = ["partie:tuiles", "partie:recents", "partie:favoris", "partie:widgets"];

/// Le mode rangement est ouvert.
#[derive(Default)]
pub struct Arranging {
    pub held: Option<Held>,
    /// La tuile tenue vient de changer de place : la vue la suit.
    pub follow: bool,
    /// Pris d'un appui long : poser suffit à finir, sans passer par le mode édition.
    pub brief: bool,
    /// Où le doigt ou la souris a pris la tuile, et s'il a bougé depuis.
    from: Option<Pos2>,
    pub moved: bool,
    /// Sur la rangée qui défile : le chemin parcouru depuis le dernier échange.
    pull: f32,
    /// Où était le doigt à l'image d'avant.
    last: Option<Pos2>,
}

pub struct Held {
    pub key: String,
    pub id: Id,
    /// Prise en glissant : elle se pose en relâchant le bouton.
    pub dragged: bool,
    /// L'ordre d'avant, pour annuler.
    before: (Vec<String>, Sort),
}

/// Une tuile déplaçable, telle qu'elle vient d'être dessinée. On n'échange qu'à l'intérieur d'un groupe.
pub struct Seen {
    pub group: u8,
    pub key: String,
    pub rect: Rect,
    pub id: Id,
    pub clicked: bool,
    pub focus: bool,
}

impl Cell {
    pub fn spot(&self, games: &[Game], tab: Tab) -> Option<(u8, String)> {
        Some(match self {
            Cell::Resume(_) | Cell::Welcome => (0, "reprendre".into()),
            Cell::Console(e, _) => (0, format!("console:{}", e.id)),
            Cell::Update(e, _) => (0, format!("maj:{}", e.id)),
            Cell::AddFolder => (0, "dossier".into()),
            Cell::Album => (0, "album".into()),
            Cell::Feats => (0, "succes".into()),
            Cell::BigPicture => (0, "big".into()),
            Cell::Customize => (0, "perso".into()),
            Cell::Liked(i) => (1, format!("jeu:{}", games[*i].key)),
            Cell::Widget(id) => (3, format!("widget:{id}")),
            // Chaque rubrique du joueur range ses jeux à part : le même jeu peut être ailleurs à une autre place.
            Cell::Pinned(i, n, part) => (10u8.saturating_add(*n), format!("{part}|jeu:{}", games[*i].key)),
            Cell::Game(i) if tab == Tab::Games => (2, format!("jeu:{}", games[*i].key)),
            _ => return None,
        })
    }
}

/// La place de chacun ; ce qui n'a jamais été rangé vient après, dans son ordre habituel.
pub fn ranks(order: &[String]) -> impl Fn(&str) -> usize {
    let places: HashMap<&str, usize> = order.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    move |key| places.get(key).copied().unwrap_or(usize::MAX)
}

/// Donne cet ordre aux éléments de `group`, sans bouger les autres.
fn rearrange(order: &mut Vec<String>, group: &[String]) {
    let new: Vec<_> = group.iter().filter(|k| !order.contains(k)).cloned().collect();
    order.extend(new);
    let mut next = group.iter();
    for slot in order.iter_mut().filter(|k| group.contains(k)) {
        if let Some(key) = next.next() {
            slot.clone_from(key);
        }
    }
}

/// Retire `from` de la suite et le remet à la place de `to`.
fn shift(group: &mut Vec<String>, from: &str, to: &str) {
    let at = |key: &str| group.iter().position(|k| k == key);
    if let (Some(a), Some(b)) = (at(from), at(to)) {
        let key = group.remove(a);
        group.insert(b, key);
    }
}

/// Échangée avec `other`, la tuile `mine` se retrouve-t-elle sous le doigt ? Sinon une étroite et une large s'échangeraient
/// sans fin.
fn passes(mine: Rect, other: Rect, p: Pos2) -> bool {
    if (mine.top() - other.top()).abs() > 1.0 {
        return true;
    }
    if mine.left() < other.left() { p.x >= other.right() - mine.width() } else { p.x <= other.left() + mine.width() }
}

impl App {
    pub fn can_arrange(&self) -> bool {
        matches!(self.tab, Tab::Home | Tab::Games) && self.feats.page.is_none() && !self.displaying && self.links.is_none() && self.sheet.is_none() && self.mods.is_none() && self.home_editing.is_none() && self.trial.is_none()
    }

    /// Le mode édition, avec ses boutons ; pas le simple déplacement d'un appui long.
    pub fn editing(&self) -> bool {
        self.arranging.as_ref().is_some_and(|m| !m.brief)
    }

    /// Peut-on prendre d'un appui long ce qui est à l'écran ?
    pub fn liftable(&self, ui: &Ui) -> bool {
        self.can_arrange() && self.arranging.is_none() && !self.ux.fenced && !self.ux.inert && ui.memory(|m| m.top_modal_layer().is_none())
    }

    /// Le doigt ou la souris, tenu sans bouger assez longtemps : où.
    pub fn lift(&self, ui: &Ui) -> Option<Pos2> {
        let (at, since, now, still) = ui.input(|i| (i.pointer.press_origin(), i.pointer.press_start_time(), i.time, i.pointer.primary_down() && i.pointer.could_any_button_be_click()));
        let at = at.filter(|p| still && ui.clip_rect().contains(*p))?;
        let left = crate::pad::HOLD.as_secs_f64() - (now - since?);
        if left > 0.0 {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(left + 0.005));
            return None;
        }
        Some(at)
    }

    /// Commence un déplacement ; `from` : sous le doigt ou la souris, sinon au curseur.
    pub fn pick_up(&mut self, held: Option<Held>, from: Option<Pos2>) {
        self.arranging = Some(Arranging { held, brief: true, from, ..Default::default() });
        self.sound(crate::sounds::Cue::Pop);
    }

    /// Le doigt a-t-il emporté la tuile, ou seulement appuyé dessus ?
    pub fn drift(&mut self, at: Option<Pos2>) {
        if let Some(mode) = &mut self.arranging
            && let (Some(from), Some(at)) = (mode.from, at)
        {
            mode.moved |= from.distance(at) > 14.0;
        }
    }

    /// La tuile est posée. Un appui long relâché sans bouger laisse le mode édition ouvert.
    pub fn finish_move(&mut self) {
        let Some(mode) = self.arranging.as_mut().filter(|m| m.brief) else { return };
        if mode.from.is_some() && !mode.moved {
            mode.brief = false;
        } else {
            self.arranging = None;
            self.save();
        }
    }

    /// Un appui long prend la tuile qui est dessous, ou celle du curseur.
    pub fn catch(&mut self, ui: &Ui, seen: &[Seen]) {
        if !self.liftable(ui) {
            return;
        }
        let at = self.lift(ui);
        let here = seen.iter().find(|s| ui.memory(|m| m.has_focus(s.id)));
        if let Some(s) = at.and_then(|p| seen.iter().find(|s| s.rect.contains(p))).or(here.filter(|_| self.pad.took)) {
            let held = Held { key: s.key.clone(), id: s.id, dragged: at.is_some(), before: (self.cfg.style.order.clone(), self.cfg.sort) };
            self.ux.refocus = Some(s.id);
            self.pick_up(Some(held), at);
        } else {
            self.pad.patient = here.is_some();
        }
    }

    pub fn toggle_arranging(&mut self) {
        if self.arranging.take().is_some() {
            self.grid_held = None;
            self.save();
        } else {
            self.arranging = Some(Arranging::default());
        }
    }

    /// Échap : repose la tuile là où elle était ; sans tuile en main, termine.
    pub fn leave_arranging(&mut self) {
        // Dans la grille : Échap repose d'abord l'icône tenue.
        if self.grid_held.take().is_some() {
            return self.finish_move();
        }
        match self.arranging.as_mut().and_then(|m| m.held.take()) {
            Some(held) => {
                (self.cfg.style.order, self.cfg.sort) = held.before;
                self.ux.refocus = Some(held.id);
                self.finish_move();
            }
            None => {
                self.toggle_arranging();
                self.ux.refocus = self.ux.last; // egui lâche le curseur sur Échap
            }
        }
    }

    /// Le curseur, ou la souris qui glisse, désigne où va la tuile tenue.
    /// `rail` : sur la rangée qui défile, la tuile tenue reste en place et ce sont les autres qui passent.
    pub fn arrange(&mut self, ui: &Ui, seen: &[Seen], rail: bool) {
        self.drift(ui.input(|i| i.pointer.interact_pos()));
        let Some(mode) = &mut self.arranging else { return };
        let (at, origin, dragging, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.press_origin(), i.pointer.is_decidedly_dragging(), i.pointer.any_down()));
        let under = |p: Option<eframe::egui::Pos2>| p.and_then(|p| seen.iter().find(|s| s.rect.contains(p)));
        let clicked = seen.iter().find(|s| s.clicked);
        let Some(held) = &mode.held else {
            let grabbed = clicked.map(|s| (s, false)).or_else(|| Some((under(origin.filter(|_| dragging))?, true)));
            if let Some((s, dragged)) = grabbed {
                mode.held = Some(Held { key: s.key.clone(), id: s.id, dragged, before: (self.cfg.style.order.clone(), self.cfg.sort) });
                self.ux.refocus = Some(s.id);
            }
            return;
        };
        if clicked.is_some() || held.dragged && !down {
            self.ux.refocus = Some(held.id);
            mode.held = None;
            mode.last = None;
            self.save();
            return self.finish_move();
        }
        // La souris près d'un bord fait défiler ; arrêtée ailleurs, elle ne change rien : deux tuiles inégales s'échangeraient sans fin.
        let view = ui.clip_rect();
        let edge = at.filter(|_| held.dragged).map_or(0.0, |p| if p.y < view.top() + 40.0 { 10.0 } else if p.y > view.bottom() - 40.0 { -10.0 } else { 0.0 });
        if edge != 0.0 {
            ui.scroll_with_delta(vec2(0.0, edge));
        }
        let last = mode.last;
        mode.last = at.or(last);
        let delta = at.zip(last).map_or(Vec2::ZERO, |(p, l)| p - l);
        let still = edge == 0.0 && delta == Vec2::ZERO;
        let target = if held.dragged && rail {
            mode.pull += delta.x;
            let step = if mode.pull.abs() > 130.0 { mode.pull.signum() } else { 0.0 };
            mode.pull -= step * 130.0;
            seen.iter().position(|s| s.key == held.key).and_then(|i| seen.get(i.checked_add_signed(step as isize)?))
        } else if held.dragged { under(at.filter(|_| !still)) } else { seen.iter().find(|s| s.focus).filter(|_| !rail || !self.ux.moved) };
        // Le curseur reste avec la tuile tenue.
        if target.is_none_or(|t| t.id != held.id) {
            self.ux.refocus = Some(held.id);
        }
        let Some(mine) = seen.iter().find(|s| s.key == held.key) else { return };
        let Some(target) = target.filter(|t| t.group == mine.group && t.key != mine.key) else { return };
        if held.dragged && !rail && at.is_some_and(|p| !passes(mine.rect, target.rect, p)) {
            return;
        }
        let mut group: Vec<String> = seen.iter().filter(|s| s.group == mine.group).map(|s| s.key.clone()).collect();
        shift(&mut group, &mine.key, &target.key);
        mode.follow = !self.ux.moved;
        rearrange(&mut self.cfg.style.order, &group);
        if mine.group == 2 {
            self.cfg.sort = Sort::Mine;
        }
    }

    /// Échange une rubrique avec celle du dessus ; la première, avec celle du dessous.
    pub fn raise(&mut self, part: &str, shown: &[String]) {
        let at = shown.iter().position(|p| p == part).unwrap_or(0);
        let mut parts: Vec<String> = shown.to_vec();
        if parts.len() > 1 {
            parts.swap(at, if at == 0 { 1 } else { at - 1 });
            rearrange(&mut self.cfg.style.order, &parts);
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn a_narrow_tile_does_not_flicker_beside_a_wide_one() {
        let at = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, 0.0), vec2(w, 10.0));
        let (narrow, wide) = (at(0.0, 10.0), at(12.0, 40.0));
        assert!(!passes(narrow, wide, Pos2::new(15.0, 5.0)) && passes(narrow, wide, Pos2::new(45.0, 5.0)));
        // Échangées : le même doigt est sur l'étroite, il n'y a plus rien à échanger ; revenir demande de repasser.
        let (wide, narrow) = (at(0.0, 40.0), at(42.0, 10.0));
        assert!(narrow.contains(Pos2::new(45.0, 5.0)) && !passes(narrow, wide, Pos2::new(30.0, 5.0)) && passes(narrow, wide, Pos2::new(8.0, 5.0)));
    }

    #[test]
    fn moves_one_tile_and_leaves_the_others() {
        let mut group = list("a b c d");
        shift(&mut group, "a", "c");
        assert_eq!(group, list("b c a d"));
        shift(&mut group, "d", "b");
        assert_eq!(group, list("d b c a"));
        // Les favoris rangés entre eux ne dérangent ni les consoles ni les autres jeux.
        let mut order = list("x b y a z");
        rearrange(&mut order, &list("a c b"));
        assert_eq!(order, list("x a y c z b"));
        let rank = ranks(&order);
        assert!(rank("a") < rank("c") && rank("c") < rank("b") && rank("jamais rangé") == usize::MAX);
    }
}
