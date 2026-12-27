//! La compilation en cours, en bas à droite de tous les écrans : quel jeu, où elle en est, et combien de temps il reste.
use crate::{
    App,
    engines::Progress,
    ui::{gradient, text},
};
use eframe::egui::{Align2, Color32, Id, Mesh, Rect, Ui, Vec2, pos2, vec2};
use std::time::Instant;

/// Le chantier qu'on chronomètre.
pub struct Clock {
    key: String,
    since: Instant,
    /// L'étape en cours, son début, et où elle en était alors.
    label: String,
    step: Instant,
    from: f32,
    /// Le code a été compilé pour de bon : la durée servira d'exemple.
    compiled: bool,
}

/// Secondes restantes. L'avancement mesuré d'abord ; avant lui, la durée habituelle de ce moteur sur ce PC.
fn left(share: Option<f32>, from: f32, step: f32, spent: f32, usual: Option<f32>) -> Option<f32> {
    match share {
        Some(s) if s - from >= 0.03 && step >= 3.0 => Some(step * (1.0 - s) / (s - from)),
        // Plus long que d'habitude : mieux vaut se taire que promettre « bientôt ».
        _ => usual.map(|u| u - spent).filter(|l| *l > 0.0),
    }
}

fn spoken(secs: f32) -> String {
    match (secs / 60.0).round() as u32 {
        _ if secs < 50.0 => tr!("moins d'une minute").into(),
        m => tr!("environ {0} min", m.max(1)),
    }
}

impl App {
    /// Le jeu qui se prépare : celui qu'on a lancé, sinon celui compilé d'avance.
    pub fn work(&self) -> Option<(&str, &Progress)> {
        if let Some(r) = &self.running {
            return (!r.progress.playing).then_some((r.key.as_str(), &r.progress));
        }
        if let Some(p) = &self.packing {
            return Some((&p.key, &p.progress));
        }
        #[cfg(not(target_os = "android"))]
        return self.prep.current();
        #[cfg(target_os = "android")]
        None
    }

    /// À chaque image, fenêtre cachée comprise.
    pub fn follow_work(&mut self) {
        let Some((key, p)) = self.work().map(|(k, p)| (k.to_string(), p.clone())) else { return };
        let now = Instant::now();
        let clock = self.clock.get_or_insert_with(|| Clock { key: String::new(), since: now, label: String::new(), step: now, from: 0.0, compiled: false });
        if clock.key != key {
            *clock = Clock { key, since: now, label: String::new(), step: now, from: 0.0, compiled: false };
        }
        let share = p.share.unwrap_or(0.0);
        if clock.label != p.label || share < clock.from {
            (clock.label, clock.step, clock.from) = (p.label, now, share);
        }
        clock.compiled |= p.todo > 0 || p.share.is_some_and(|s| s > 0.5);
    }

    /// Ce jeu vient d'être compilé : le prochain aura une estimation dès son début.
    pub fn note_pace(&mut self, key: &str, engine: &str, sure: bool) {
        let Some(clock) = self.clock.take_if(|c| c.key == key) else { return };
        let secs = clock.since.elapsed().as_secs_f32();
        if secs >= 5.0 && (sure || clock.compiled) {
            let usual = self.cfg.build_secs.entry(engine.into()).or_insert(secs);
            *usual = (*usual + secs) / 2.0;
            self.save();
        }
    }

    /// « environ 4 min » ; `None` : ce n'est pas lui qui se compile, ou rien ne permet encore de le dire.
    pub fn remaining(&self, key: &str) -> Option<String> {
        let ((_, p), clock) = (self.work().filter(|w| w.0 == key)?, self.clock.as_ref().filter(|c| c.key == key)?);
        let game = self.games.iter().find(|g| g.key == key)?;
        // Cette durée est celle d'une compilation.
        let usual = self.cfg.build_secs.get(game.engine.id).copied().filter(|_| !game.packed && self.packing.is_none());
        left(p.share, clock.from, clock.step.elapsed().as_secs_f32(), clock.since.elapsed().as_secs_f32(), usual).map(spoken)
    }

    /// La carte, au-dessus des rappels de touches. Vrai si elle est là.
    pub fn work_card(&mut self, ui: &Ui, right: Rect) -> bool {
        let Some((key, p)) = self.work().map(|(k, p)| (k.to_string(), p.clone())) else { return false };
        let games = self.games.clone();
        let Some(game) = games.iter().find(|g| g.key == key) else { return false };
        let pal = self.ux.pal;
        let wide = right.width().min(330.0);
        let r = Rect::from_min_size(pos2(right.right() - wide, right.top()), vec2(wide, 66.0));
        let time = self.remaining(&key);
        let state = p.share.map_or_else(|| format!("{}…", p.label), |s| format!("{}  {:.0} %", p.label, s * 100.0));
        #[cfg(not(target_os = "android"))]
        let more = if self.running.is_none() && self.packing.is_none() { self.prep.left() } else { 0 };
        #[cfg(target_os = "android")]
        let more = 0;
        let id = Id::unique("compilation");
        let spoken = [Some(game.title.clone()), Some(state.clone()), time.clone()].into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
        let resp = self.ux.hit(ui, r, id, &spoken);

        let painter = &ui.painter().clone();
        self.ux.shadow(painter, r, 18.0, 14);
        gradient(painter, r, 18.0, pal.plate);
        painter.rect_stroke(r, 18.0, (1.5, pal.edge), eframe::egui::StrokeKind::Inside);
        // Trop étroit, l'image s'efface devant les mots.
        let mut x = r.left() + 14.0;
        if wide >= 190.0 {
            let art = Rect::from_min_size(r.min + vec2(9.0, 8.0), vec2(46.0, 50.0));
            self.artwork(painter, art, 6.0, game);
            x = art.right() + 10.0;
        }
        let width = (r.right() - 14.0 - x).max(1.0);
        let queue = if more > 0 && width > 150.0 { text(painter, pos2(x + width, r.top() + 17.0), Align2::RIGHT_CENTER, &format!("+{more}"), 12.0, true, pal.muted, 44.0).width() + 8.0 } else { 0.0 };
        text(painter, pos2(x, r.top() + 17.0), Align2::LEFT_CENTER, &game.title, 14.0, true, pal.text, width - queue);
        // Le temps restant d'abord : c'est ce qu'on vient lire. L'étape prend la place qui reste.
        let share = p.share.map(|s| format!("{:.0} %", s * 100.0)).unwrap_or_default();
        let shown = text(painter, pos2(x + width, r.top() + 36.0), Align2::RIGHT_CENTER, &share, 12.0, true, pal.ink(pal.second), 44.0).width();
        let line = time.unwrap_or_else(|| if p.label.is_empty() { tr!("Démarrage").into() } else { format!("{}…", p.label) });
        text(painter, pos2(x, r.top() + 36.0), Align2::LEFT_CENTER, &line, 12.0, false, pal.muted, width - shown - 8.0);

        let bar = Rect::from_min_size(pos2(x, r.bottom() - 15.0), vec2(width, 6.0));
        painter.rect_filled(bar, 3.0, pal.bg[0].lerp_to_gamma(pal.text, 0.14));
        let now = ui.input(|i| i.time) as f32;
        let full = match p.share {
            Some(s) => {
                // Elle glisse vers sa valeur au lieu d'y sauter.
                let s = ui.ctx().animate_value_with_time(Id::unique(("barre", &key)), s, 0.6);
                bar.with_max_x(bar.left() + (width * s).max(6.0))
            }
            None => Rect::from_min_size(bar.min + vec2(((now * 1.4).sin() * 0.5 + 0.5) * width * 0.7, 0.0), vec2(width * 0.3, 6.0)),
        };
        painter.rect_filled(full, 3.0, pal.accent);
        // Un reflet qui passe : le travail avance même quand le nombre ne bouge pas.
        let shine = full.left() + (now * 0.45).fract() * (full.width() + 60.0) - 30.0;
        let mut mesh = Mesh::default();
        for (dx, alpha) in [(-28.0, 0), (0.0, 150), (28.0, 0)] {
            let x = (shine + dx).clamp(full.left(), full.right());
            [full.top(), full.bottom()].iter().for_each(|&y| mesh.colored_vertex(pos2(x, y), Color32::from_white_alpha(alpha)));
        }
        (0..2u32).for_each(|i| (mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2), mesh.add_triangle(2 * i + 1, 2 * i + 3, 2 * i + 2)).0);
        painter.with_clip_rect(full.shrink2(Vec2::new(1.0, 0.0))).add(mesh);
        if resp.has_focus() {
            self.ux.ring(ui, r, 18.0);
        }
        if resp.clicked() {
            self.open_sheet(game);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::left;

    #[test]
    fn time_left_follows_what_was_measured() {
        // Un quart fait en une minute : encore trois.
        assert_eq!(left(Some(0.25), 0.0, 60.0, 90.0, Some(1000.0)), Some(180.0));
        // Reprise à moitié : seul ce qui a été fait depuis compte.
        assert_eq!(left(Some(0.75), 0.5, 60.0, 60.0, None), Some(60.0));
        // Rien de mesuré : la durée habituelle, tant qu'elle n'est pas dépassée.
        assert_eq!(left(None, 0.0, 10.0, 40.0, Some(100.0)), Some(60.0));
        assert_eq!(left(Some(0.01), 0.0, 10.0, 140.0, Some(100.0)), None);
        assert_eq!(left(None, 0.0, 10.0, 40.0, None), None);
    }
}
