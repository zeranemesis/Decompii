//! Les notes de version, dans le programme : montrées au premier lancement d'une nouvelle version, et par « Nouveautés ».
//! Chaque version ajoute sa ligne en tête ; les textes se traduisent comme les autres (voir `langues`).
use crate::{App, ui, updating};
use eframe::egui::{Align2, Context, Id, OpenUrl, Rect, pos2, vec2};

pub const NOTES: &[(&str, &[&str])] = &[
    (
        "0.5.1",
        &[
            later!("Android : Decompii se met à jour tout seul depuis GitHub, dès qu'aucun jeu n'est ouvert ; Android demande ton accord la première fois"),
            later!("Test des boutons dans Réglages → Manette : ta manette dessinée selon sa marque, chaque bouton, stick et gâchette s'allume"),
        ],
    ),
    (
    "0.5.0",
    &[
        later!("Installation sur le PC : menu Démarrer, raccourci, désinstallation par Windows, et lancement au démarrage si tu le veux"),
        later!("Deco te fait visiter Decompii au premier démarrage, en bulles et avec sa petite voix"),
        later!("Widgets pour l'accueil : horloge, batteries, musique, temps de jeu, succès, amis et stockage, à choisir dans Personnaliser"),
        later!("Batterie du PC et des manettes près de l'heure, avec le numéro de chaque joueur et une alerte quand elle faiblit"),
        later!("Manette : chaque bouton se règle dans Réglages"),
        later!("Jaquettes tirées du jeu lui-même quand il n'y en a pas en ligne"),
        later!("Bien plus de musiques : Pokémon X et Y, Kirby Battle Royale, les Pokémon Rumble et d'autres, avec l'écho des séquences"),
        later!("Longues listes : saut d'une lettre à l'autre, et morceaux presque identiques regroupés"),
        later!("Textes qui dépassaient corrigés dans les 12 langues"),
    ],
    ),
];

/// Les nouveautés de cette version-ci.
fn current() -> &'static [&'static str] {
    NOTES.iter().find(|(v, _)| *v == updating::VERSION).map_or(&[], |(_, n)| n)
}

impl App {
    /// Au démarrage : une version encore jamais lancée montre ses nouveautés, sauf à la toute première installation.
    pub fn greet_version(&mut self) {
        if self.cfg.seen_version != updating::VERSION {
            self.notes_open = self.cfg.welcomed && !current().is_empty();
            self.cfg.seen_version = updating::VERSION.into();
            self.save();
        }
    }

    pub fn close_notes(&mut self) -> bool {
        std::mem::take(&mut self.notes_open)
    }

    pub fn show_notes(&mut self, ctx: &Context) {
        if !self.notes_open {
            return;
        }
        (self.ux.first, self.ux.last) = (None, None);
        let notes = current();
        let size = vec2(680.0, (190.0 + notes.len() as f32 * 44.0).min(620.0));
        let beside = ui::popup(ctx, "nouveautés", size, 150, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let title = ui::text(&p, rect.min + vec2(32.0, 26.0), Align2::LEFT_TOP, &tr!("Nouveautés de Decompii {0}", updating::VERSION), 26.0, true, pal.text, rect.width() - 64.0);
            let mut y = title.bottom() + 16.0;
            let width = rect.width() - 90.0;
            for note in notes {
                p.circle_filled(pos2(rect.left() + 40.0, y + 10.0), 4.5, pal.accent);
                y = ui::paragraph(&p, pos2(rect.left() + 56.0, y), crate::langue::t(note), 15.5, false, pal.text, width, 3).bottom() + 10.0;
            }
            self.ux.spoken = tr!("Nouveautés de Decompii {0}", updating::VERSION);
            let slot = |i: f32| Rect::from_min_size(pos2(rect.left() + 32.0 + i * 254.0, rect.bottom() - 70.0), vec2(238.0, 44.0));
            if self.ux.button(ui, slot(0.0), Id::unique("nouveautés vues"), tr!("Super !"), ui::Kind::Primary) {
                self.notes_open = false;
            }
            if self.ux.button(ui, slot(1.0), Id::unique("toutes les versions"), tr!("Toutes les versions"), ui::Kind::Plain) {
                ctx.open_url(OpenUrl::new_tab(format!("https://github.com/{}/releases", updating::REPO)));
            }
        });
        if beside {
            self.notes_open = false;
        } else if self.notes_open && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_version_has_its_notes() {
        assert!(!current().is_empty(), "ajouter les nouveautés de {} dans notes.rs", updating::VERSION);
        assert_eq!(NOTES[0].0, updating::VERSION, "la version la plus récente en tête");
    }
}
