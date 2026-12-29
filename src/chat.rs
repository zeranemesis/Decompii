//! La conversation avec un ami : messages, coucou, et retrait de l'ami.
use crate::{
    App,
    friends::{EndpointId, Friend, MAX_TEXT},
    profile::Trophy,
    ui::{AMBER, CORAL, GREEN, Kind, gradient, text},
};
use chrono::{DateTime, Local};
use eframe::egui::{Align2, Color32, FontId, Id, Key, Rect, ScrollArea, Ui, UiBuilder, pos2, vec2};

pub const WAVE: &str = later!("Coucou ! 👋");
/// Les réponses toutes faites à une invitation.
pub const COMING: &str = later!("J'arrive !");
pub const BRAVO: &str = later!("Bravo !");
pub const LATER: &str = later!("Pas maintenant");

pub fn when(at: i64) -> String {
    let Some(at) = DateTime::from_timestamp(at, 0).map(|d| d.with_timezone(&Local)) else { return String::new() };
    let today = at.date_naive() == Local::now().date_naive();
    at.format(if today { "%H:%M" } else { "%d/%m  %H:%M" }).to_string()
}

impl App {
    pub fn open_chat(&mut self, id: EndpointId) {
        self.chat = Some(id);
        self.draft.clear();
        self.letters.clear();
        // À la manette, un champ de texte retiendrait le curseur pour rien.
        self.ux.refocus = Some(Id::unique(if self.pad.used { "coucou" } else { "message" }));
    }

    pub fn close_chat(&mut self) -> bool {
        let Some(id) = self.chat.take() else { return false };
        self.confirm = None;
        self.ux.refocus = Some(Id::unique(("discuter", &id)));
        true
    }

    pub fn say(&mut self, id: EndpointId, words: &str) {
        self.social.say(id, words, self.rt.handle());
    }

    pub fn chat_screen(&mut self, ui: &mut Ui, area: Rect, id: EndpointId, friend: &Friend) {
        let pal = self.ux.pal;
        let area = area.shrink(20.0);
        let asking = self.confirm.as_ref() == Some(&id.to_string());

        let head = area.with_max_y(area.top() + 52.0);
        let p = &ui.painter().clone();
        self.portrait(p, head.left_center() + vec2(26.0, 0.0), 25.0, id.as_bytes(), friend.mii.as_deref(), !friend.online());
        let (frame, hat) = friend.status().map_or((0, 0), |s| (s.frame, s.hat));
        crate::pass::dress(p, head.left_center() + vec2(26.0, 0.0), 23.0, frame, hat);
        let slot = |n: f32| Rect::from_min_size(pos2(head.right() - n * 118.0 + 8.0, head.center().y - 20.0), vec2(110.0, 40.0));
        let room = slot(3.0).left() - head.left() - 76.0;
        let name = text(p, head.left_top() + vec2(64.0, 3.0), Align2::LEFT_TOP, &friend.name, 19.0, true, pal.text, room);
        let playing = friend.status().and_then(|s| s.playing.as_ref());
        let (status, ink) = match playing {
            _ if asking => (tr!("Le retirer et effacer la conversation ?").to_string(), pal.ink(CORAL)),
            Some(title) => (tr!("Joue à {0}", title), pal.ink(pal.second)),
            None if friend.online() => (tr!("En ligne").into(), if self.cfg.dark { GREEN } else { pal.muted }),
            None => (tr!("Hors ligne").into(), pal.muted),
        };
        text(p, name.left_bottom() + vec2(0.0, 2.0), Align2::LEFT_TOP, &status, 13.0, asking, ink, room);
        if asking {
            self.ux.spoken = tr!("Retirer {0} et effacer la conversation ?", friend.name);
            if self.ux.button(ui, slot(2.0), Id::unique("retirer ami"), tr!("Annuler"), Kind::Plain) {
                self.confirm = None;
            }
            if self.ux.button(ui, slot(1.0), Id::unique("retour amis"), tr!("Retirer"), Kind::Primary) {
                self.social.remove(id);
                (self.chat, self.confirm) = (None, None);
                return;
            }
        } else {
            if self.ux.button(ui, slot(3.0), Id::unique("coucou"), tr!("Coucou"), Kind::Plain) {
                self.say(id, crate::langue::t(WAVE));
            }
            if self.ux.button(ui, slot(2.0), Id::unique("retirer ami"), tr!("Retirer"), Kind::Plain) {
                self.confirm = Some(id.to_string());
            }
            if self.ux.button(ui, slot(1.0), Id::unique("retour amis"), tr!("Retour"), Kind::Plain) {
                self.back();
                return;
            }
        }

        let foot = area.with_min_y(area.bottom() - 44.0);
        let list = Rect::from_min_max(pos2(area.left(), head.bottom() + 12.0), pos2(area.right(), foot.top() - 12.0));
        self.notes(ui, list, id, friend);

        let field = foot.with_max_x(foot.right() - 260.0);
        if self.ux.button(ui, Rect::from_min_size(pos2(field.right() + 12.0, foot.top()), vec2(118.0, foot.height())), Id::unique("dessiner ami"), tr!("Dessiner"), Kind::Plain) {
            self.open_letter(id, None);
        }
        let done = self.ux.field(ui, field, Id::unique("message"), &mut self.draft, tr!("Écrire un message"), MAX_TEXT);
        let entered = done && ui.input(|i| i.key_pressed(Key::Enter));
        if self.ux.button(ui, foot.with_min_x(foot.right() - 118.0), Id::unique("envoyer"), tr!("Envoyer"), Kind::Primary) || entered {
            let draft = std::mem::take(&mut self.draft);
            self.say(id, &draft);
            self.ux.refocus = Some(Id::unique("message"));
        }
    }

    fn notes(&mut self, ui: &mut Ui, list: Rect, id: EndpointId, friend: &Friend) {
        let pal = self.ux.pal;
        let notes = self.social.notes(&id);
        let mut again = None;
        if notes.is_empty() {
            let hint = tr!("Rien encore. Dis bonjour à {0} !", friend.name);
            text(ui.painter(), list.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, &hint, 16.0, true, pal.text, list.width());
            let how = tr!("Si vous n'êtes pas en ligne en même temps, le message attend ici.");
            text(ui.painter(), list.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, how, 13.0, false, pal.muted, list.width());
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ScrollArea::vertical().id_salt(("messages", id)).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                let start = ui.cursor().min;
                let mut y = start.y + 6.0;
                for (i, note) in notes.iter().enumerate() {
                    if let Some(t) = &note.trophy {
                        // Son succès, avec son image ; le jeu à la place de l'explication, que son profil donne.
                        let r = Rect::from_min_size(pos2(start.x + 6.0, y), vec2((list.width() * 0.8).min(520.0), 62.0));
                        self.trophy(ui, r, i, &Trophy { about: t.game.clone(), ..t.clone() });
                        y = r.bottom() + 16.0;
                        continue;
                    }
                    let (time, color) = if note.sent { (when(note.at), pal.muted) } else { (tr!("{0}  ·  en attente", when(note.at)), if self.cfg.dark { AMBER } else { pal.text }) };
                    if let Some(drawing) = &note.drawing {
                        let size = crate::dessin::fit(ui, (list.width() * 0.66).min(420.0), crate::dessin::SHEET);
                        let x = if note.mine { list.right() - size.x - 20.0 } else { start.x + 12.0 };
                        let r = Rect::from_min_size(pos2(x, y + 5.0), size);
                        y = r.bottom() + 31.0;
                        let (who, name) = if note.mine { (self.social.id(), self.cfg.name.clone()) } else { (id, friend.name.clone()) };
                        let resp = self.ux.hit(ui, r, Id::unique(("note", &id, i)), &tr!("Dessin de {0}. Ouvre-le pour continuer dessus", name));
                        // Hors de l'écran, il ne se prépare même pas.
                        if ui.is_rect_visible(r) && let Some(tex) = self.letter_tex((note.mine, note.number), drawing) {
                            crate::dessin::sheet(ui.painter(), r, &tex, &who, &name);
                        }
                        let (at, side) = if note.mine { (r.right_bottom() + vec2(-2.0, 8.0), Align2::RIGHT_TOP) } else { (r.left_bottom() + vec2(2.0, 8.0), Align2::LEFT_TOP) };
                        text(ui.painter(), at, side, &time, 11.5, false, color, 200.0);
                        if resp.has_focus() {
                            self.ux.ring(ui, r.expand(5.0), 10.0);
                        }
                        if resp.clicked() {
                            again = Some(drawing.clone());
                        }
                        continue;
                    }
                    let ink = if note.mine { Color32::from_rgb(28, 22, 46) } else { pal.text };
                    let words = ui.painter().layout(note.text.clone(), FontId::proportional(15.0), ink, list.width() * 0.66);
                    let size = words.size() + vec2(28.0, 18.0);
                    let x = if note.mine { list.right() - size.x - 14.0 } else { start.x + 6.0 };
                    let r = Rect::from_min_size(pos2(x, y), size);
                    // Atteignable au curseur : à la manette, c'est ainsi qu'on remonte la conversation.
                    let resp = self.ux.hit(ui, r, Id::unique(("note", &id, i)), &note.text);
                    let p = ui.painter();
                    gradient(p, r, 16.0, if note.mine { [pal.accent.lerp_to_gamma(Color32::WHITE, 0.3), pal.accent.lerp_to_gamma(Color32::WHITE, 0.14)] } else { pal.plate });
                    p.galley(r.min + vec2(14.0, 9.0), words, ink);
                    let (at, side) = if note.mine { (r.right_bottom() + vec2(-6.0, 3.0), Align2::RIGHT_TOP) } else { (r.left_bottom() + vec2(6.0, 3.0), Align2::LEFT_TOP) };
                    text(p, at, side, &time, 11.5, false, color, 200.0);
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 16.0);
                    }
                    y = r.bottom() + 26.0;
                }
                ui.allocate_space(vec2(1.0, y - start.y));
            });
        });
        // Reprendre un dessin de la conversation, comme sur PictoChat.
        if let Some(drawing) = again {
            self.open_letter(id, Some(&*drawing));
        }
    }
}
