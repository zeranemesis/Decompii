//! Le profil d'un joueur, le sien ou celui d'un ami : sa carte décorée avec le pass, ses derniers jeux, ses derniers succès.
//! Les moteurs n'annoncent qu'un total : le détail vient de RetroAchievements, lu avec la clé du joueur et partagé aux amis.
use crate::{
    App, Event,
    friends::{EndpointId, Friend, Status, plain},
    pass::{card, frame, title},
    screens::{record, scroll},
    ui::{self, AMBER, GREEN, Kind, gradient, text},
};
use eframe::egui::{Align2, Color32, Id, OpenUrl, Painter, Rect, Ui, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, sync::Arc};

pub const MOST: usize = 30;

#[derive(Serialize, Deserialize, Clone, PartialEq, Hash, Debug, Default)]
pub struct Trophy {
    pub title: String,
    pub about: String,
    pub game: String,
    /// Le numéro de son image chez RetroAchievements.
    pub badge: String,
    pub points: u32,
    pub at: i64,
}

/// Vaut dans les deux sens, comme `Status::tidy` : un ami n'envoie ni texte sans fin ni adresse de son choix.
pub fn tidy(mut list: Vec<Trophy>) -> Vec<Trophy> {
    list.truncate(MOST);
    for t in &mut list {
        (t.title, t.about, t.game) = (plain(&t.title, 60), plain(&t.about, 140), plain(&t.game, 60));
        if t.badge.len() > 10 || !t.badge.bytes().all(|b| b.is_ascii_digit()) {
            t.badge.clear();
        }
    }
    list
}

/// Le compte RetroAchievements relié. La clé ne sait que lire ; elle ne part que vers RetroAchievements.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Retro {
    pub user: String,
    key: String,
    pub trophies: Arc<Vec<Trophy>>,
}

/// Du plus récent au plus ancien ; un succès repris en mode « hardcore » ne compte qu'une fois.
fn read(body: &[u8]) -> Option<Vec<Trophy>> {
    let Value::Array(all) = serde_json::from_slice(body).ok()? else { return None };
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let date = |v: &Value| chrono::NaiveDateTime::parse_from_str(v.as_str()?, "%Y-%m-%d %H:%M:%S").ok();
    let mut list: Vec<(u64, Trophy)> = all
        .iter()
        .map(|a| {
            let at = date(&a["Date"]).map_or(0, |d| d.and_utc().timestamp());
            let points = a["Points"].as_u64().unwrap_or(0) as u32;
            (a["AchievementID"].as_u64().unwrap_or(0), Trophy { title: word(&a["Title"]), about: word(&a["Description"]), game: word(&a["GameTitle"]), badge: word(&a["BadgeName"]), points, at })
        })
        .collect();
    list.sort_by_key(|(_, t)| std::cmp::Reverse(t.at));
    let mut seen = HashSet::new();
    list.retain(|(id, _)| seen.insert(*id));
    Some(tidy(list.into_iter().map(|(_, t)| t).collect()))
}

/// Ceux gagnés depuis la dernière liste connue. Sans liste connue, aucun : on n'annonce pas toute une année d'un coup.
pub fn fresh<'a>(known: &[Trophy], list: &'a [Trophy]) -> Vec<&'a Trophy> {
    let Some(last) = known.iter().map(|t| t.at).max() else { return vec![] };
    list.iter().filter(|t| t.at > last).collect()
}

/// Les succès rangés par jeu, celui du dernier succès d'abord.
fn by_game(list: &[Trophy]) -> Vec<(&str, Vec<&Trophy>)> {
    let mut games: Vec<(&str, Vec<&Trophy>)> = vec![];
    for t in list {
        match games.iter_mut().find(|(game, _)| *game == t.game) {
            Some((_, won)) => won.push(t),
            None => games.push((&t.game, vec![t])),
        }
    }
    games
}

/// Les succès de l'année. L'adresse contient la clé : aucune erreur ne la répète.
async fn fetch(http: &reqwest::Client, user: &str, key: &str) -> Result<Vec<Trophy>, String> {
    let refused = || tr!("RetroAchievements refuse ce nom ou cette clé").to_string();
    let silent = || tr!("RetroAchievements ne répond pas").to_string();
    let fine = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !fine(user) || !fine(key) {
        return Err(refused());
    }
    let url = format!("https://retroachievements.org/API/API_GetUserRecentAchievements.php?u={user}&y={key}&m=525600");
    let resp = http.get(url).send().await.map_err(|_| silent())?;
    if resp.status().is_client_error() && resp.status().as_u16() != 429 {
        return Err(refused());
    }
    let body = resp.error_for_status().map_err(|_| silent())?.bytes().await.map_err(|_| silent())?;
    read(&body).ok_or_else(silent)
}

impl App {
    pub fn open_profile(&mut self, id: EndpointId) {
        self.profile = Some(id);
        self.ux.refocus = Some(Id::unique("retour profil"));
        if id == self.social.id() {
            self.refresh_trophies();
        }
    }

    pub fn close_profile(&mut self) -> bool {
        let Some(id) = self.profile.take() else { return false };
        self.ux.refocus = Some(Id::unique(("profil", &id)));
        true
    }

    pub fn refresh_trophies(&self) {
        let Retro { user, key, .. } = self.cfg.retro.clone();
        if !user.is_empty() {
            self.ask_trophies(user, key, false);
        }
    }

    /// `linking` : le joueur vient de donner ce compte, et attend une réponse.
    fn ask_trophies(&self, user: String, key: String, linking: bool) {
        let http = self.http.clone();
        self.background(async move {
            let found = fetch(&http, &user, &key).await;
            Some(Event::Trophies { user, key, linking, found })
        });
    }

    pub fn got_trophies(&mut self, user: String, key: String, linking: bool, found: Result<Vec<Trophy>, String>) {
        match found {
            // Délié, ou relié à un autre compte entre-temps : cette réponse ne vaut plus rien.
            Ok(list) if linking || self.cfg.retro.user == user => {
                if linking {
                    self.toast(tr!("Compte RetroAchievements relié"));
                    self.retro_draft = Default::default();
                }
                self.cfg.retro = Retro { user, key, trophies: Arc::new(list) };
                self.save();
                self.tell_friends();
            }
            Err(e) if linking => self.toast(e),
            _ => {}
        }
    }

    /// `friend` absent : c'est le sien, avec de quoi le décorer.
    pub fn profile_screen(&mut self, ui: &mut Ui, area: Rect, id: EndpointId, friend: Option<&Friend>) {
        let pal = self.ux.pal;
        let status = friend.map_or_else(|| self.social.me(), |f| f.status().cloned().unwrap_or_default());
        scroll(ui, area, &format!("profil {id}"), |ui, space| {
            self.banner_card(ui, space.with_max_y(space.top() + 148.0), id, friend, &status);
            let mut at = pos2(space.left(), space.top() + 172.0);
            let heading = |ui: &Ui, at: &mut eframe::egui::Pos2, words: &str| {
                text(ui.painter(), *at + vec2(4.0, 0.0), Align2::LEFT_TOP, words, 18.0, true, pal.text, space.width());
                at.y += 34.0;
            };
            if friend.is_none() {
                heading(ui, &mut at, tr!("Ma carte"));
                let note = tr!("Tout se gagne dans le pass de combat, et tes amis voient ta carte.");
                text(ui.painter(), at + vec2(4.0, -8.0), Align2::LEFT_TOP, note, 13.0, false, pal.muted, space.width());
                at.y += 20.0;
                self.decorate(ui, &mut at, space.width());
            }
            if !status.games.is_empty() {
                heading(ui, &mut at, tr!("Derniers jeux"));
                for g in &status.games {
                    let r = Rect::from_min_size(at, vec2(space.width(), 46.0));
                    at.y += 54.0;
                    let p = ui.painter();
                    gradient(p, r, 16.0, pal.plate);
                    text(p, r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, &g.title, 15.0, true, pal.text, r.width() * 0.5);
                    let end = if g.total > 0 { 180.0 } else { 18.0 };
                    text(p, r.right_center() - vec2(end, 0.0), Align2::RIGHT_CENTER, &record(g.secs, g.done, g.total), 13.0, false, pal.muted, r.width() * 0.45 - end + 18.0);
                    if g.total > 0 {
                        let bar = Rect::from_center_size(pos2(r.right() - 93.0, r.center().y), vec2(150.0, 8.0));
                        p.rect_filled(bar, 4.0, pal.text.gamma_multiply(0.12));
                        let part = (g.done as f32 / g.total as f32).min(1.0);
                        if part > 0.0 {
                            p.rect_filled(bar.with_max_x(bar.left() + (bar.width() * part).max(8.0)), 4.0, if part >= 1.0 { GREEN } else { pal.accent });
                        }
                    }
                }
                at.y += 14.0;
            }
            heading(ui, &mut at, tr!("Derniers succès"));
            let list = friend.map_or_else(|| self.cfg.retro.trophies.clone(), |f| f.trophies.clone());
            if friend.is_none() {
                self.retro_link(ui, &mut at, space.width());
            }
            if list.is_empty() && (friend.is_some() || !self.cfg.retro.user.is_empty()) {
                let words = if friend.is_some() { tr!("Pas encore de succès partagés") } else { tr!("Aucun succès depuis un an") };
                text(ui.painter(), at + vec2(4.0, 0.0), Align2::LEFT_TOP, words, 14.0, false, pal.muted, space.width());
                at.y += 30.0;
            }
            let mut i = 0;
            for (game, won) in by_game(&list) {
                let line = pos2(at.x + 4.0, at.y + 12.0);
                let points: u32 = won.iter().map(|t| t.points).fold(0, u32::saturating_add);
                let p = ui.painter();
                text(p, line, Align2::LEFT_CENTER, game, 15.0, true, pal.ink(pal.second), space.width() - 190.0);
                let count = text(p, pos2(space.right() - 18.0, line.y), Align2::RIGHT_CENTER, &format!("{}  ·  {}", won.len(), tr!("{0} pts", points)), 13.0, true, pal.muted, 140.0);
                ui::icon(p, pos2(count.left() - 14.0, line.y), 7.0, ui::Icon::Star, AMBER);
                at.y += 32.0;
                for t in won {
                    self.trophy(ui, Rect::from_min_size(at, vec2(space.width(), 62.0)), i, t);
                    at.y += 70.0;
                    i += 1;
                }
                at.y += 12.0;
            }
            ui.allocate_space(vec2(1.0, at.y - space.top() + 8.0));
        });
    }

    /// En haut : la carte, telle que les amis la voient.
    fn banner_card(&mut self, ui: &Ui, r: Rect, id: EndpointId, friend: Option<&Friend>, status: &Status) {
        let p = ui.painter().clone();
        card(&p, r, 24.0, status.color, status.effect);
        let face = r.left_center() + vec2(78.0, 0.0);
        let look = friend.map_or(status.mii.clone(), |f| f.mii.clone());
        self.portrait(&p, face, 48.0, id.as_bytes(), look.as_deref(), friend.is_some_and(|f| !f.online()));
        frame(&p, face, 48.0, status.frame);
        let left = face.x + 70.0;
        let room = r.right() - 134.0 - left;
        let name = friend.map_or(&self.cfg.name, |f| &f.name);
        let name = text(&p, pos2(left, r.center().y - 26.0), Align2::LEFT_CENTER, name, 25.0, true, Color32::WHITE, room);
        let worn = title(status.title);
        text(&p, pos2(left, name.bottom() + 12.0), Align2::LEFT_CENTER, worn, 15.0, true, Color32::from_rgb(255, 226, 140), room);
        let line = match (&status.playing, friend) {
            (Some(game), _) => tr!("Joue à {0}", game),
            (None, Some(f)) if !f.online() => tr!("Hors ligne").into(),
            (None, None) if !self.cfg.online => tr!("Hors ligne").into(),
            _ => tr!("En ligne").into(),
        };
        text(&p, pos2(left, name.bottom() + 36.0), Align2::LEFT_CENTER, &line, 14.0, false, Color32::from_white_alpha(225), room);
        let slot = |n: f32| Rect::from_min_size(pos2(r.right() - 126.0, r.top() + 14.0 + n * 50.0), vec2(112.0, 40.0));
        if self.ux.button(ui, slot(0.0), Id::unique("retour profil"), tr!("Retour"), Kind::Plain) {
            self.back();
        }
        if friend.is_some() && self.ux.button(ui, slot(1.0), Id::unique("écrire"), tr!("Message"), Kind::Primary) {
            self.profile = None;
            self.open_chat(id);
        }
    }

    /// Relier son compte, ou le délier.
    fn retro_link(&mut self, ui: &mut Ui, at: &mut eframe::egui::Pos2, width: f32) {
        let pal = self.ux.pal;
        if !self.cfg.retro.user.is_empty() {
            let r = Rect::from_min_size(*at, vec2(width, 42.0));
            text(ui.painter(), r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &tr!("Relié à {0}", self.cfg.retro.user), 14.0, false, pal.muted, width - 150.0);
            if self.ux.button(ui, r.with_min_x(r.right() - 130.0), Id::unique("délier"), tr!("Délier"), Kind::Plain) {
                self.cfg.retro = Retro::default();
                self.save();
                self.tell_friends();
            }
            at.y += 54.0;
            return;
        }
        let note = tr!("Relie ton compte RetroAchievements : tes amis verront tes derniers succès. Ta clé d'API web ne sert qu'à lire, et reste sur cet appareil.");
        let note = ui::paragraph(ui.painter(), *at + vec2(4.0, 0.0), note, 14.0, false, pal.muted, width - 8.0, 3);
        at.y = note.bottom() + 12.0;
        let half = Vec2::new((width - 12.0) / 2.0, 44.0);
        let cell = |n: usize| Rect::from_min_size(*at + vec2((n % 2) as f32 * (half.x + 12.0), (n / 2) as f32 * 54.0), half);
        self.ux.field(ui, cell(0), Id::unique("nom retro"), &mut self.retro_draft[0], tr!("Nom RetroAchievements"), 40);
        self.ux.field(ui, cell(1), Id::unique("clé retro"), &mut self.retro_draft[1], tr!("Clé d'API web"), 80);
        if self.ux.button(ui, cell(2), Id::unique("relier"), tr!("Relier"), Kind::Primary) {
            let [user, key] = self.retro_draft.each_ref().map(|s| s.trim().to_string());
            self.ask_trophies(user, key, true);
        }
        if self.ux.button(ui, cell(3), Id::unique("où est la clé"), tr!("Où est ma clé ?"), Kind::Plain) {
            self.ctx.open_url(OpenUrl::new_tab("https://retroachievements.org/settings"));
        }
        at.y += 116.0;
    }

    pub fn draw_badge(&mut self, p: &Painter, art: Rect, badge: &str) {
        let key = format!("succès:{badge}");
        if !badge.is_empty() && !self.covers.contains_key(&key) {
            self.fetch_picture(key.clone(), vec![format!("https://media.retroachievements.org/Badge/{badge}.png")], None, true);
        }
        match self.covers.get(&key) {
            Some(Some(image)) => ui::picture(p, art, 10.0, image.tex.id(), ui::FULL, Color32::WHITE),
            _ => ui::icon(p, art.center(), art.width() * 0.32, ui::Icon::Star, AMBER),
        }
    }

    pub fn trophy(&mut self, ui: &Ui, r: Rect, i: usize, t: &Trophy) {
        // Loin sous l'écran, son image attend qu'on y arrive.
        if !ui.is_rect_visible(r.expand(200.0)) {
            self.ux.hit(ui, r, Id::unique(("succès", i)), &t.title);
            return;
        }
        let pal = self.ux.pal;
        // Atteignable au curseur : à la manette, c'est ainsi qu'on descend la liste.
        let focus = self.ux.hit(ui, r, Id::unique(("succès", i)), &t.title).has_focus();
        let p = ui.painter().clone();
        gradient(&p, r, 18.0, pal.plate);
        let art = Rect::from_center_size(r.left_center() + vec2(42.0, 0.0), Vec2::splat(46.0));
        self.draw_badge(&p, art, &t.badge);
        let (left, room) = (art.right() + 16.0, r.width() - 84.0 - 130.0);
        text(&p, pos2(left, r.center().y - 11.0), Align2::LEFT_CENTER, &t.title, 15.0, true, pal.text, room);
        text(&p, pos2(left, r.center().y + 12.0), Align2::LEFT_CENTER, &t.about, 13.0, false, pal.muted, room);
        text(&p, r.right_center() + vec2(-18.0, -11.0), Align2::RIGHT_CENTER, &tr!("{0} pts", t.points), 15.0, true, pal.ink(pal.accent), 100.0);
        text(&p, r.right_center() + vec2(-18.0, 12.0), Align2::RIGHT_CENTER, &crate::chat::when(t.at), 12.5, false, pal.muted, 100.0);
        if focus {
            self.ux.ring(ui, r, 18.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocks_are_read_sorted_and_counted_once() {
        let one = |id: u32, date: &str| format!(r#"{{"Date":"{date}","HardcoreMode":1,"AchievementID":{id},"Title":"T{id}","Description":"d","BadgeName":"108302","Points":5,"Type":null,"GameTitle":"Tetris"}}"#);
        let body = format!("[{},{},{}]", one(1, "2026-12-01 10:00:00"), one(2, "2026-12-27 16:04:50"), one(1, "2026-12-02 10:00:00"));
        let list = read(body.as_bytes()).unwrap();
        assert_eq!(list.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["T2", "T1"]);
        assert_eq!((list[0].at, list[0].points, list[0].badge.as_str()), (1_798_387_490, 5, "108302"));
        assert!(read(b"[]").unwrap().is_empty() && read(br#"{"message":"Unauthenticated."}"#).is_none());
    }

    #[test]
    fn unlocks_are_grouped_by_game_the_latest_first() {
        let won = |game: &str, title: &str| Trophy { game: game.into(), title: title.into(), ..Trophy::default() };
        let list = [won("Tetris", "c"), won("Zelda", "b"), won("Tetris", "a")];
        let dated = |at: i64| Trophy { at, ..Trophy::default() };
        assert_eq!(fresh(&[dated(5), dated(3)], &[dated(7), dated(5), dated(3)]), [&dated(7)]);
        assert!(fresh(&[], &[dated(7)]).is_empty(), "la première liste ne s'annonce pas");
        let games: Vec<(&str, Vec<&str>)> = by_game(&list).into_iter().map(|(g, w)| (g, w.iter().map(|t| t.title.as_str()).collect())).collect();
        assert_eq!(games, [("Tetris", vec!["c", "a"]), ("Zelda", vec!["b"])]);
    }

    #[test]
    fn a_friend_sends_neither_an_address_nor_an_endless_list() {
        let bad = Trophy { title: "\u{202e}x".repeat(99), badge: "../../etc".into(), ..Trophy::default() };
        let list = tidy(vec![bad; 99]);
        assert!(list.len() == MOST && list[0].badge.is_empty() && list[0].title == "x".repeat(60));
    }
}
