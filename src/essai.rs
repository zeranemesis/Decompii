//! Essayer un thème de la boutique avant de l'acheter : tout Decompii le porte, rien n'est enregistré, et « Retour » remet le
//! sien. Et les points dépensés, qui s'envolent.
use crate::ui::{self, Kind, text};
use crate::{
    App, Tab,
    boutique::{PRICE, free},
    decors, pass,
    sounds::Cue,
    style::{self, Style, Theme},
    visite::Host,
};
use eframe::egui::{Align2, Color32, Context, Id, Key, LayerId, Order, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::time::Instant;

/// Le thème porté pour voir, et ce que le joueur avait : l'un prend la place de l'autre (voir `App::swap_trial`).
pub struct Trial {
    pub theme: Theme,
    style: Style,
    dark: bool,
    songs: Vec<(String, usize)>,
    home: u32,
    /// L'accueil d'un ami (voir `visite.rs`), au lieu d'un thème à l'essai.
    pub host: Option<Host>,
}

impl Trial {
    pub fn home(style: Style, dark: bool, host: Host) -> Trial {
        Trial { theme: Theme::default(), style, dark, songs: vec![], home: crate::perso::VISIT, host: Some(host) }
    }
}

/// Un thème vient d'être payé : ses points volent jusqu'à lui.
pub struct Spending {
    at: Instant,
    theme: Theme,
    from: u32,
    /// Combien d'étoiles sont arrivées : chacune fait un petit bruit.
    landed: usize,
}

/// La bande de l'essai, en haut de l'écran.
pub const BAND: f32 = 62.0;
const STARS: usize = 12;
/// Le vol, puis le thème s'allume, puis il se met.
const FLIGHT: f32 = 1.5;
const LONG: f32 = 2.4;
const GOLD: Color32 = Color32::from_rgb(244, 200, 84);

pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Quand l'étoile `n` part et arrive.
fn trip(n: usize) -> (f32, f32) {
    let from = 0.25 + n as f32 / STARS as f32 * 0.75;
    (from, from + FLIGHT - 1.0)
}

/// Le compteur de la machine à capsules, `t` secondes après l'appui : il descend de `price`, et des étoiles en tombent.
pub fn spent(p: &Painter, c: eframe::egui::Pos2, t: f32, from: u32, price: u32) {
    let fade = ease(t / 0.15) * (1.0 - ease((t - 1.5) / 0.4));
    if fade <= 0.0 {
        return;
    }
    let shown = from - (price as f32 * ease((t - 0.2) / 0.8)).round() as u32;
    pass::star(p, c, 17.0, t * 2.0, GOLD.gamma_multiply(fade));
    text(p, c + vec2(28.0, 0.0), Align2::LEFT_CENTER, &tr!("{0} points", shown), 26.0, true, Color32::WHITE.gamma_multiply(fade), 260.0);
    text(p, c + vec2(28.0, 30.0 + 14.0 * t), Align2::LEFT_CENTER, &format!("−{price}"), 22.0, true, GOLD.gamma_multiply(fade * ease((t - 0.2) / 0.2)), 120.0);
    for n in 0..10 {
        let x = t - 0.2 - n as f32 * 0.06;
        if x > 0.0 && x < 0.9 {
            let side = decors::luck(n, 1.0) * 2.0 - 1.0;
            pass::star(p, c + vec2(side * 70.0 * x, 260.0 * x * x - 90.0 * x), 9.0 * (1.0 - x / 0.9), x * 8.0, GOLD.gamma_multiply(fade));
        }
    }
}

impl App {
    /// Échange le thème à l'essai et celui du joueur ; deux fois de suite, rien n'a changé.
    pub fn swap_trial(&mut self) {
        if let Some(t) = &mut self.trial {
            std::mem::swap(&mut t.style, &mut self.cfg.style);
            std::mem::swap(&mut t.dark, &mut self.cfg.dark);
            std::mem::swap(&mut t.songs, &mut self.cfg.menu_songs);
            std::mem::swap(&mut t.home, &mut self.cfg.home);
        }
    }

    pub fn wear_trial(&mut self, t: Trial) {
        self.trial = Some(t);
        self.swap_trial();
    }

    pub fn try_theme(&mut self, t: &Theme) {
        self.drop_trial();
        self.trial = Some(Trial { theme: t.clone(), style: self.cfg.style.clone(), dark: self.cfg.dark, songs: self.cfg.menu_songs.clone(), home: self.cfg.home, host: None });
        let pack = self.cfg.style.pack;
        self.leave_pack();
        self.put_on(t);
        self.cfg.style.back = t.back;
        if pack != 0 {
            self.reload_pack();
        }
        self.restyle();
        self.sound(Cue::Arrive);
        self.switch(Tab::Home);
    }

    /// Remet le thème du joueur, s'il en essayait un autre. Rend celui qu'il essayait.
    pub fn drop_trial(&mut self) -> Option<Theme> {
        self.swap_trial();
        let tried = self.trial.take()?;
        self.confirm = None;
        if tried.host.is_some() {
            self.settle_home();
            return None;
        }
        if self.cfg.style.pack != 0 {
            self.reload_pack();
        }
        self.load_backdrop();
        self.restyle();
        Some(tried.theme)
    }

    /// Retour à la boutique, sur l'affiche de ce thème ; ou à la liste d'amis, après une visite.
    pub fn leave_trial(&mut self) {
        if let Some(id) = self.trial.as_ref().and_then(|t| t.host.as_ref()).map(Host::id) {
            self.drop_trial();
            self.switch(Tab::Friends);
            self.ux.refocus = Some(Id::unique(("visiter", &id)));
            return;
        }
        if let Some(t) = self.drop_trial() {
            self.open_shop();
            self.ux.refocus = Some(Id::unique(("boutique", &t.name)));
        }
    }

    /// La place de l'interface pendant un essai : sous la bande.
    pub fn trial_room(&self, screen: Rect) -> Rect {
        if self.trial.is_some() { screen.with_min_y(screen.top() + BAND) } else { screen }
    }

    /// Pendant l'essai, rien de l'interface ne réagit, sauf la barre du bas et cette bande.
    pub fn trial_band(&mut self, ui: &Ui, screen: Rect) {
        if self.visiting() {
            return self.visit_band(ui, screen);
        }
        let Some(t) = self.trial.as_ref().map(|t| t.theme.clone()) else { return };
        let under = self.trial_room(screen);
        if ui.interact(under, Id::unique("sous l'essai"), Sense::click()).clicked()
            && let Some(at) = ui.input(|i| i.pointer.interact_pos())
            && let Some(tab) = crate::tabs().iter().map(|t| t.0).find(|tab| self.dock_cell(under, *tab).is_some_and(|c| c.contains(at)))
        {
            self.switch(tab);
        }
        let [buy, leave] = ["acheter l'essai", "quitter l'essai"].map(Id::unique);
        self.ux.first = Some(buy);
        if ui.memory(|m| m.focused()).is_none_or(|f| f != buy && f != leave) {
            self.ux.refocus = Some(buy);
        }
        let (p, look, pal) = (ui.painter().clone(), t.pal(), self.ux.pal);
        let band = screen.with_max_y(under.top() - 4.0);
        p.rect_filled(band, 0.0, Color32::from_rgb(13, 12, 20));
        ui::gradient(&p, band.with_min_y(band.bottom() - 3.0), 0.0, [look.accent, look.second]);
        let y = band.center().y - 1.0;
        let wide = ((band.width() - 40.0) * 0.27).min(270.0);
        let button = |right: f32| Rect::from_min_max(pos2(right - wide, y - 20.0), pos2(right, y + 20.0));
        let (points, ours) = (self.cfg.pass.points(), free(&t) || self.cfg.pass.bought(&t.name));
        let asked = self.confirm.as_deref() == Some("achat");
        let label = match () {
            _ if ours => tr!("Mettre ce thème").to_string(),
            _ if points < PRICE => tr!("Il te manque {0} points", PRICE - points),
            _ if asked => tr!("Appuie encore pour acheter").to_string(),
            _ => tr!("Acheter  ·  {0} points", PRICE),
        };
        let one = button(band.right() - 20.0);
        let pressed = self.ux.button(ui, one, buy, &label, if ours || points >= PRICE { Kind::Primary } else { Kind::Plain });
        let back = self.ux.button(ui, button(one.left() - 12.0), leave, tr!("Revenir à la boutique"), Kind::Plain);
        let room = one.left() - wide - 12.0 - band.left() - 44.0;
        let keys = if self.pad.used { [self.pad.label(Key::PageUp), self.pad.label(Key::PageDown)] } else { ["PgUp", "PgDn"] };
        text(&p, pos2(band.left() + 22.0, y - 10.0), Align2::LEFT_CENTER, &tr!("Tu essaies : {0}", style::called(&t.name)), 18.0, true, Color32::WHITE, room);
        text(&p, pos2(band.left() + 22.0, y + 13.0), Align2::LEFT_CENTER, &tr!("{0} / {1} : voir les autres menus", keys[0], keys[1]), 13.0, false, pal.muted.lerp_to_gamma(Color32::WHITE, 0.6), room);
        if self.spending.is_some() {
            return;
        }
        if back {
            self.leave_trial();
        } else if pressed && ours {
            self.drop_trial();
            self.wear_theme(t);
        } else if pressed && points < PRICE {
            self.toast(tr!("Il te manque {0} points", PRICE - points));
        } else if pressed && !asked {
            self.confirm = Some("achat".into());
        } else if pressed {
            self.pay_theme(t);
        }
    }

    /// Payé et enregistré tout de suite ; l'animation ne fait que le montrer.
    fn pay_theme(&mut self, theme: Theme) {
        let from = self.cfg.pass.points();
        if !self.cfg.pass.buy(&theme.name, PRICE) {
            return;
        }
        self.confirm = None;
        self.save();
        self.spending = Some(Spending { at: Instant::now(), theme, from, landed: 0 });
        if self.cfg.style.still {
            self.end_spending();
        }
    }

    fn end_spending(&mut self) {
        let Some(s) = self.spending.take() else { return };
        self.drop_trial();
        self.switch(Tab::Home);
        self.wear_theme(s.theme);
    }

    /// Les étoiles quittent le compteur, une à une, et allument l'affiche du thème.
    pub fn draw_spending(&mut self, ctx: &Context, screen: Rect) {
        let Some(s) = &mut self.spending else { return };
        let t = s.at.elapsed().as_secs_f32();
        if t > LONG {
            return self.end_spending();
        }
        // La bande aussi s'assombrit ; à deux écrans, elle est sur l'autre.
        let screen = if self.trial.is_some() && !self.dual { screen.with_min_y(screen.top() - BAND) } else { screen };
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("points dépensés")));
        let landed = (0..STARS).filter(|n| t >= trip(*n).1).count();
        let new = std::mem::replace(&mut s.landed, landed) != landed;
        let (look, scene, from) = (s.theme.pal(), s.theme.form.as_ref().map_or(0, |f| f.scene), s.from);
        let name = style::called(&s.theme.name).to_string();
        let (paid, lit) = (landed as f32 / STARS as f32, ease((t - FLIGHT) / 0.3));
        p.rect_filled(screen, 0.0, Color32::from_black_alpha((225.0 * ease(t / 0.25)) as u8));
        decors::glow(&p, screen.center(), screen.width() * 0.45, look.accent.gamma_multiply(0.5 * lit));

        // L'affiche, sombre, s'éclaire à mesure qu'elle est payée, et bondit quand elle l'est.
        let jump = 1.0 + 0.09 * (ease((t - FLIGHT) / 0.14) - ease((t - FLIGHT - 0.14) / 0.3)) + if new { 0.012 } else { 0.0 };
        let size = vec2(16.0, 9.0) * (screen.width() / 40.0).min(screen.height() / 24.0) * jump * (0.9 + 0.1 * ease(t / 0.25));
        let card = Rect::from_center_size(screen.center() + vec2(0.0, screen.height() * 0.09), size);
        p.rect_filled(card.expand(7.0), 18.0, Color32::from_rgb(60, 58, 72).lerp_to_gamma(look.accent, paid));
        decors::scene(&p.with_clip_rect(card), card, 12.0, &look, scene);
        p.rect_filled(card, 0.0, Color32::from_black_alpha((190.0 * (1.0 - paid)) as u8));
        p.rect_filled(card, 0.0, Color32::from_white_alpha((200.0 * lit * (1.0 - ease((t - FLIGHT - 0.1) / 0.4))) as u8));
        p.rect_stroke(card, 12.0, Stroke::new(7.0, Color32::from_rgb(60, 58, 72).lerp_to_gamma(look.accent, paid)), StrokeKind::Outside);
        text(&p, pos2(card.center().x, card.bottom() + 36.0), Align2::CENTER_CENTER, &name, 26.0, true, Color32::WHITE.gamma_multiply(ease(t / 0.3)), screen.width() * 0.8);
        text(&p, pos2(card.center().x, card.bottom() + 66.0), Align2::CENTER_CENTER, tr!("Il est à toi !"), 17.0, true, GOLD.gamma_multiply(lit), screen.width() * 0.8);

        // Le compteur, au-dessus : il descend d'une part à chaque étoile qui part.
        let purse = pos2(screen.center().x, screen.top() + screen.height() * 0.15);
        let gone = (0..STARS).map(|n| ((t - trip(n).0) / 0.12).clamp(0.0, 1.0)).sum::<f32>() / STARS as f32;
        let left = (from as f32 - PRICE as f32 * gone).round() as u32;
        pass::star(&p, purse - vec2(78.0, 0.0), 22.0, t * 0.6, GOLD);
        text(&p, purse - vec2(44.0, 0.0), Align2::LEFT_CENTER, &tr!("{0} points", left), 30.0, true, Color32::WHITE, 300.0);
        for n in 0..STARS {
            let (start, end) = trip(n);
            let along = (t - start) / (end - start);
            if !(0.0..1.0).contains(&along) {
                continue;
            }
            let (a, b) = (purse - vec2(78.0, 0.0), card.min + vec2(0.15 + 0.7 * decors::luck(n, 1.0), 0.2 + 0.6 * decors::luck(n, 2.0)) * card.size());
            let side = (decors::luck(n, 3.0) * 2.0 - 1.0) * screen.width() * 0.22;
            // Une courbe, et sa traîne.
            for step in 0..5 {
                let x = (along - step as f32 * 0.035).max(0.0).powf(1.5);
                let mid = a.lerp(b, 0.35) + vec2(side, 0.0);
                let c = a.lerp(mid, x).lerp(mid.lerp(b, x), x);
                pass::star(&p, c, (13.0 - 2.2 * step as f32) * (1.1 - 0.3 * x), t * 7.0 + n as f32, GOLD.gamma_multiply(1.0 - step as f32 * 0.2));
            }
        }
        // Payé : les étoiles jaillissent tout autour.
        let after = t - FLIGHT;
        if after > 0.0 {
            for n in 0..28 {
                let dir = eframe::egui::Vec2::angled(std::f32::consts::TAU * (n as f32 + decors::luck(n, 4.0)) / 28.0);
                let far = card.size() * 0.5 * dir + dir * after.sqrt() * (90.0 + 160.0 * decors::luck(n, 5.0));
                pass::star(&p, card.center() + far, 19.0 * (1.0 - after / (LONG - FLIGHT)).max(0.0), after * 6.0, if n % 2 == 0 { GOLD } else { look.accent });
            }
        }
        if new {
            self.sound(if landed == STARS { Cue::Trophy } else { Cue::Move });
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_star_lands_before_the_theme_lights_up() {
        assert!((0..STARS).all(|n| trip(n).0 < trip(n).1 && trip(n).1 <= FLIGHT) && FLIGHT < LONG);
    }
}
