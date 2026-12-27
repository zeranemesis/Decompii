//! Écrire à la manette : un clavier à l'écran, ouvert par le champ où elle vient de valider. Au clavier et à la souris, le
//! champ reste celui d'egui ; au doigt, celui d'Android.
use crate::{
    App,
    langue::code,
    ui::{self, Kind, Typing, text},
};
use eframe::egui::{Align2, Context, Event, Id, Key, Rect, pos2, vec2};

/// Douze signes par rangée, quatre rangées par page.
type Page = [&'static str; 4];
const WIDE: usize = 12;
const LATIN: Page = ["1234567890.,", "qwertyuiop/:", "asdfghjkl-_@", "zxcvbnm'?!&+"];
const SIGNS: Page = ["()[]{}<>/\\|~", ":;\"#&+=%*$^`", "€£§°¿¡«»…·•—", ".,?!'-_@ßæœø"];
const ACCENTS: Page = ["éèêëàâäáãåçñ", "îïíìôöóòõùûü", "úýÿœæøßąćęłń", "śźżčďěňřšťůž"];

/// Les pages de la langue du joueur : ses lettres, puis les signes, puis les accents des autres.
// shortcut: ni chinois, ni japonais, ni coréen, qui demandent de choisir parmi des mots ; passer par la saisie du système si quelqu'un en a besoin.
fn pages(code: &str) -> Vec<Page> {
    let letters = match code {
        "fr" => ["1234567890.,", "azertyuiopéè", "qsdfghjklmàç", "wxcvbn'-_@?!"],
        "de" => ["1234567890.,", "qwertzuiopüß", "asdfghjklöä-", "yxcvbnm'?!_@"],
        "es" => ["1234567890.,", "qwertyuiopáé", "asdfghjklñíó", "zxcvbnmú?!-@"],
        "ru" => return vec![["1234567890.,", "йцукенгшщзхъ", "фывапролджэё", "ячсмитьбю-?!"], LATIN, SIGNS, ACCENTS],
        _ => LATIN,
    };
    vec![letters, SIGNS, ACCENTS]
}

/// « ß » n'a pas de majuscule d'une seule lettre : il reste tel quel.
fn upper(c: char) -> char {
    let mut all = c.to_uppercase();
    all.next().filter(|_| all.next().is_none()).unwrap_or(c)
}

impl Typing {
    /// L'octet où commence la lettre du curseur.
    fn byte(&self, at: usize) -> usize {
        self.value.char_indices().nth(at).map_or(self.value.len(), |(i, _)| i)
    }

    fn put(&mut self, c: char) {
        if self.value.chars().count() < self.limit {
            self.value.insert(self.byte(self.at), c);
            self.at += 1;
        }
    }

    fn rub(&mut self) {
        if self.at > 0 {
            self.at -= 1;
            self.value.remove(self.byte(self.at));
        }
    }

    fn shift(&mut self, by: isize) {
        self.at = self.at.saturating_add_signed(by).min(self.value.chars().count());
    }
}

impl App {
    pub fn keyboard(&mut self, ctx: &Context) {
        let Some(mut now) = self.ux.typing.take() else { return };
        // Quelqu'un tape au vrai clavier : le champ d'egui reprend la main, avec ce qui est déjà écrit.
        let typed: String = ctx.input(|i| i.events.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None }).collect());
        if !typed.is_empty() && !self.pad.used {
            typed.chars().for_each(|c| now.put(c));
            return self.ux.written = Some((now.id, now.value, false));
        }
        let pressed = |k| self.keys.contains(&k);
        let (mut done, quit) = (pressed(Key::T), pressed(Key::Escape));
        if pressed(Key::F) {
            now.rub();
        }
        if pressed(Key::R) {
            now.put(' ');
        }
        now.shift(pressed(Key::End) as isize - pressed(Key::Home) as isize);
        now.capital ^= pressed(Key::PageUp);
        let pages = pages(code());
        now.page = (now.page + usize::from(pressed(Key::PageDown))) % pages.len();

        // Les écrans du dessous ont pu demander le curseur : il est à cette fenêtre.
        (self.ux.first, self.ux.last, self.ux.refocus) = (None, None, None);
        ui::popup(ctx, "clavier", vec2(860.0, 424.0), 170, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let inside = rect.shrink(28.0);
            text(&p, inside.min, Align2::LEFT_TOP, &now.hint, 15.0, true, pal.muted, inside.width() - 90.0);
            let count = format!("{} / {}", now.value.chars().count(), now.limit);
            text(&p, inside.right_top(), Align2::RIGHT_TOP, &count, 13.0, false, pal.muted, 80.0);

            // Ce qui est écrit, avec son curseur ; trop long, on en voit la fin autour du curseur.
            let line = Rect::from_min_size(inside.min + vec2(0.0, 28.0), vec2(inside.width(), 48.0));
            p.rect_filled(line, 14.0, pal.plate[0]);
            let shown = if now.secret { "•".repeat(now.value.chars().count()) } else { now.value.clone() };
            let until: String = shown.chars().take(now.at).collect();
            let lay = |s: String| p.layout_no_wrap(s, ui::font(18.0, false), pal.text);
            let (all, caret) = (lay(shown), lay(until).size().x);
            let slide = (caret - line.width() + 48.0).max(0.0);
            let from = pos2(line.left() + 16.0 - slide, line.center().y - all.size().y / 2.0);
            let clipped = p.with_clip_rect(line.shrink2(vec2(10.0, 0.0)));
            clipped.galley(from, all, pal.text);
            if ctx.input(|i| i.time).fract() < 0.6 {
                clipped.vline(from.x + caret + 1.0, line.center().y - 12.0..=line.center().y + 12.0, (2.0, pal.ink(pal.accent)));
            }

            let (gap, step) = (6.0, (inside.width() + 6.0) / WIDE as f32);
            let top = line.bottom() + 16.0;
            let cell = |row: usize, col: f32, wide: f32| Rect::from_min_size(pos2(inside.left() + col * step, top + row as f32 * 54.0), vec2(wide * step - gap, 48.0));
            for (row, keys) in pages[now.page].iter().enumerate() {
                for (col, c) in keys.chars().enumerate() {
                    let c = if now.capital { upper(c) } else { c };
                    let r = cell(row, col as f32, 1.0);
                    let resp = self.ux.hit(ui, r, Id::unique(("touche", row, col)), &c.to_string());
                    p.rect_filled(r, 12.0, if resp.has_focus() { pal.accent } else { pal.plate[0] });
                    text(&p, r.center(), Align2::CENTER_CENTER, &c.to_string(), 20.0, true, if resp.has_focus() { ui::INK } else { pal.text }, step);
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 12.0);
                    }
                    if resp.clicked() {
                        now.put(c);
                        now.capital = false; // une seule, comme sur un téléphone
                    }
                }
            }
            // Chaque commande a aussi son bouton, écrit dessous : la manette y va sans quitter les lettres.
            let next = &pages[(now.page + 1) % pages.len()][1];
            let next: String = next.chars().take(3).collect();
            let keys = [
                (1.5, tr!("Maj"), Some(Key::PageUp)),
                (1.5, &*next, Some(Key::PageDown)),
                (1.0, "←", Some(Key::Home)),
                (1.0, "→", Some(Key::End)),
                (2.0, tr!("Espace"), Some(Key::R)),
                (1.5, tr!("Effacer"), Some(Key::F)),
                (1.5, tr!("Annuler"), Some(Key::Escape)),
                (2.0, tr!("Valider"), Some(Key::T)),
            ];
            let (mut col, mut hit) = (0.0, None);
            for (i, (wide, label, key)) in keys.into_iter().enumerate() {
                let r = cell(4, col, wide);
                col += wide;
                let kind = if i == 7 || i == 0 && now.capital { Kind::Primary } else { Kind::Plain };
                if self.ux.button(ui, r, Id::unique(("commande", i)), label, kind) {
                    hit = Some(i);
                }
                if let Some(key) = key.filter(|_| self.pad.used) {
                    text(&p, r.center_bottom() + vec2(0.0, 5.0), Align2::CENTER_TOP, self.pad.label(key), 12.0, true, pal.muted, r.width());
                }
            }
            match hit {
                Some(0) => now.capital ^= true,
                Some(1) => now.page = (now.page + 1) % pages.len(),
                Some(2) => now.shift(-1),
                Some(3) => now.shift(1),
                Some(4) => now.put(' '),
                Some(5) => now.rub(),
                Some(6) => now.cancelled = true,
                Some(_) => done = true,
                None => {}
            }
        });
        if done {
            self.ux.written = Some((now.id, now.value, true));
        } else if quit || now.cancelled {
            self.ux.refocus = Some(now.id);
        } else {
            if self.ux.last.is_none() {
                self.ux.refocus = Some(Id::unique(("touche", 1usize, 0usize)));
            }
            self.ux.typing = Some(now);
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_fills_the_grid() {
        for code in ["fr", "de", "es", "ru", "en", "ja"] {
            for page in pages(code) {
                assert!(page.iter().all(|row| row.chars().count() == WIDE), "{code} {page:?}");
            }
        }
    }

    #[test]
    fn writes_where_the_cursor_is() {
        let mut t = Typing { id: Id::NULL, hint: String::new(), value: "éa".into(), limit: 4, secret: false, at: 1, page: 0, capital: false, cancelled: false };
        t.put('ñ');
        t.put(upper('ç'));
        t.put('z'); // plein
        assert_eq!((t.value.as_str(), t.at), ("éñÇa", 3));
        t.shift(-2);
        t.rub();
        t.rub(); // déjà au début
        assert_eq!((t.value.as_str(), t.at), ("ñÇa", 0));
        t.shift(9);
        t.rub();
        assert_eq!((t.value.as_str(), upper('ß')), ("ñÇ", 'ß'));
    }
}
