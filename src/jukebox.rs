//! Le juke-box : la liste des musiques d'un jeu, la lecture et son bandeau.
use crate::{
    App, Event, Tab, Wall,
    library::Game,
    music::{self, Sound, Track},
    screens::scroll,
    ui::{self, Kind, gradient, text},
};
use eframe::egui::{Align2, Id, Rect, Ui, pos2, vec2};
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, buffer::SamplesBuffer};
use std::collections::HashMap;

/// Les musiques de chaque jeu ; `None` pour une copie compressée, illisible avant sa conversion.
pub type Albums = HashMap<String, Option<Vec<Track>>>;

/// Un morceau : la clé de son jeu et son rang dedans.
pub type Place = (String, usize);

#[derive(Default)]
pub struct Jukebox {
    pub albums: Option<Albums>,
    searching: bool,
    /// Jeu dont on regarde les musiques.
    pub open: Option<String>,
    now: Option<Place>,
    past: Vec<Place>,
    shuffle: bool,
    /// La sortie audio n'est ouverte qu'au premier morceau. Le lecteur est absent pendant le décodage.
    out: Option<MixerDeviceSink>,
    player: Option<Player>,
}

/// Le morceau suivant dans l'ordre de la bibliothèque, ou n'importe quel autre.
fn after(all: &[Place], now: Option<&Place>, shuffle: Option<usize>) -> Option<Place> {
    let at = now.and_then(|n| all.iter().position(|p| p == n));
    let next = match (at, shuffle) {
        (Some(at), Some(dice)) if all.len() > 1 => at + 1 + dice % (all.len() - 1),
        (Some(at), _) => at + 1,
        (None, dice) => dice.unwrap_or(0),
    };
    all.get(next % all.len().max(1)).cloned()
}

/// L'oreille entend à peine la différence entre 100 et 50 % d'amplitude : le carré rend les crans plus égaux.
fn loudness(percent: u8) -> f32 {
    (percent.min(100) as f32 / 100.0).powi(2)
}

fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

impl App {
    /// Cherche les musiques de tous les jeux : seulement quand on ouvre le juke-box.
    pub fn find_music(&mut self) {
        if !std::mem::replace(&mut self.jukebox.searching, true) {
            let games = self.games.clone();
            self.background(async move {
                let work = move || games.iter().filter(|g| !g.engine.is_steam()).map(|g| (g.key.clone(), music::tracks(g))).collect();
                Some(Event::Albums(tokio::task::spawn_blocking(work).await.unwrap_or_default()))
            });
        }
    }

    pub fn music_found(&mut self, albums: Albums) {
        self.jukebox.searching = false;
        // Le curseur attendait sur le dock, faute de mieux.
        if self.jukebox.albums.replace(albums).is_none() && self.tab == Tab::Music {
            let first = self.games.iter().find(|g| !self.songs(&g.key).is_empty());
            self.ux.refocus = first.map(|g| Id::unique(("jeu", &g.key)));
        }
    }

    pub fn songs(&self, key: &str) -> &[Track] {
        self.jukebox.albums.as_ref().and_then(|a| a.get(key)?.as_deref()).unwrap_or_default()
    }

    fn song(&self, (key, i): &Place) -> Option<&Track> {
        self.songs(key).get(*i)
    }

    fn play(&mut self, place: Place) {
        let Some(track) = self.song(&place).cloned() else { return };
        self.jukebox.player = None;
        self.jukebox.now = Some(place.clone());
        self.background(async move {
            let sound = tokio::task::spawn_blocking(move || music::decode(&track)).await.ok()?;
            Some(Event::Decoded(place, sound))
        });
    }

    pub fn decoded(&mut self, place: Place, sound: Option<Sound>) {
        if self.jukebox.now.as_ref() != Some(&place) {
            return; // on a déjà changé de morceau
        }
        let started = self.start(sound);
        if let Err(e) = started {
            self.jukebox.now = None;
            self.toast(e);
        }
    }

    fn start(&mut self, sound: Option<Sound>) -> Result<(), String> {
        let sound = sound.and_then(|s| Some(SamplesBuffer::new(s.channels.try_into().ok()?, s.rate.try_into().ok()?, s.samples)));
        let sound = sound.ok_or("Cette musique est illisible")?;
        if self.jukebox.out.is_none() {
            let mut out = DeviceSinkBuilder::open_default_sink().map_err(|e| format!("Aucune sortie audio : {e}"))?;
            out.log_on_drop(false);
            self.jukebox.out = Some(out);
        }
        if let Some(out) = &self.jukebox.out {
            let player = Player::connect_new(out.mixer());
            player.set_volume(loudness(self.cfg.volume));
            player.append(sound);
            self.jukebox.player = Some(player);
        }
        Ok(())
    }

    /// Enchaîne à la fin d'un morceau, même fenêtre réduite.
    pub fn keep_playing(&mut self) {
        if self.jukebox.player.as_ref().is_some_and(Player::empty) {
            self.next_song();
        }
    }

    fn next_song(&mut self) {
        let all: Vec<Place> = self.games.iter().flat_map(|g| (0..self.songs(&g.key).len()).map(|i| (g.key.clone(), i))).collect();
        // L'horloge Windows avance par pas de 100 ns.
        let dice = self.jukebox.shuffle.then(|| chrono::Utc::now().timestamp_subsec_nanos() as usize / 100);
        let next = after(&all, self.jukebox.now.as_ref(), dice);
        self.jukebox.past.extend(self.jukebox.now.clone());
        if let Some(next) = next {
            self.play(next);
        }
    }

    pub fn pause_music(&mut self) {
        match &self.jukebox.player {
            Some(player) => player.pause(),
            None => self.jukebox.now = None, // encore en décodage : il ne doit pas démarrer sur le jeu
        }
    }

    /// Le morceau en cours, pour le coin de l'écran.
    pub fn now_playing(&self) -> Option<String> {
        let place = self.jukebox.now.as_ref()?;
        let game = self.games.iter().find(|g| g.key == place.0)?;
        Some(format!("{}  ·  {}", self.song(place)?.name, game.title))
    }

    pub fn jukebox_screen(&mut self, ui: &mut Ui, area: Rect) {
        let games = self.games.clone();
        let bar = area.with_min_y(area.bottom() - 92.0);
        let list = if self.jukebox.now.is_some() { area.with_max_y(bar.top()) } else { area };
        match self.jukebox.open.clone().and_then(|key| games.iter().find(|g| g.key == key)) {
            Some(game) => self.album(ui, list, game),
            None => {
                let cells = self.jukebox_cells(&games);
                self.grid(ui, list, "jukebox", &games, cells);
            }
        }
        self.player_bar(ui, bar, &games);
    }

    pub fn music_note(&self, games: &[Game]) -> Vec<String> {
        let Some(albums) = &self.jukebox.albums else { return vec!["Je cherche les musiques dans tes jeux…".into()] };
        let count: usize = albums.values().flatten().map(Vec::len).sum();
        let mut notes = vec![format!("{count} musiques dans tes jeux")];
        let packed = albums.values().filter(|a| a.is_none()).count();
        if packed > 0 {
            notes.push(format!("{packed} en copie compressée : musiques disponibles après un premier lancement du jeu"));
        }
        let silent: Vec<&str> = games.iter().filter(|g| matches!(albums.get(&g.key), Some(Some(a)) if a.is_empty())).map(|g| g.title.as_str()).collect();
        if !silent.is_empty() {
            notes.push(format!("Sans musique que je sache lire : {}", silent.join(", ")));
        }
        notes
    }

    fn album(&mut self, ui: &mut Ui, area: Rect, game: &Game) {
        let pal = self.ux.pal;
        let songs = self.songs(&game.key).to_vec();
        scroll(ui, area, &format!("musiques {}", game.key), |ui, space| {
            let title = format!("{}  ·  {} musique{}", game.title, songs.len(), if songs.len() > 1 { "s" } else { "" });
            text(ui.painter(), space.min + vec2(0.0, 8.0), Align2::LEFT_TOP, &title, 22.0, true, pal.text, space.width() - 180.0);
            let back = Rect::from_min_size(space.right_top() - vec2(160.0, 0.0), vec2(160.0, 42.0));
            let width = (space.width() - 12.0) / 2.0;
            for (i, song) in songs.iter().enumerate() {
                let at = space.min + vec2((i % 2) as f32 * (width + 12.0), 60.0 + (i / 2) as f32 * 54.0);
                let r = Rect::from_min_size(at, vec2(width, 46.0));
                let place = (game.key.clone(), i);
                let current = self.jukebox.now.as_ref() == Some(&place);
                let resp = self.ux.hit(ui, r, Id::unique(("musique", &game.key, i)), &song.name);
                if ui.is_rect_visible(r) {
                    let p = ui.painter();
                    gradient(p, r, 16.0, pal.plate);
                    let ink = if current { pal.ink(pal.second) } else { pal.text };
                    ui::icon(p, r.left_center() + vec2(26.0, 0.0), 8.5, ui::Icon::Note, if current { pal.ink(pal.second) } else { pal.muted });
                    text(p, r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, &song.name, 15.0, true, ink, width - 130.0);
                    text(p, r.right_center() - vec2(18.0, 0.0), Align2::RIGHT_CENTER, &clock(song.secs.into()), 14.0, false, pal.muted, 60.0);
                }
                if resp.has_focus() {
                    self.ux.ring(ui, r, 16.0);
                }
                if resp.clicked() {
                    self.jukebox.past.extend(self.jukebox.now.clone());
                    self.play(place);
                }
            }
            // Dessiné après la liste : le curseur arrive sur la première musique.
            if self.ux.button(ui, back, Id::unique("retour musiques"), "Retour", Kind::Plain) {
                self.back();
            }
            ui.allocate_space(vec2(1.0, 60.0 + songs.len().div_ceil(2) as f32 * 54.0 + 16.0));
        });
        if let Some(Some(c)) = self.covers.get(&game.key) {
            self.next_wall = Some(Wall { blur: Some(c.blur.id()), accent: c.accent });
        }
    }

    fn player_bar(&mut self, ui: &Ui, area: Rect, games: &[Game]) {
        let Some(place) = self.jukebox.now.clone() else { return };
        let (Some(song), Some(game)) = (self.song(&place).cloned(), games.iter().find(|g| g.key == place.0)) else { return };
        let pal = self.ux.pal;
        let r = area.shrink2(vec2(14.0, 6.0));
        let p = ui.painter();
        self.ux.shadow(p, r, 22.0, 10);
        gradient(p, r, 22.0, pal.plate);
        self.artwork(p, Rect::from_min_size(r.min + vec2(10.0, 8.0), vec2(64.0, r.height() - 16.0)), 8.0, game);
        let (paused, at) = self.jukebox.player.as_ref().map_or((false, None), |p| (p.is_paused(), Some(p.get_pos().as_secs_f32())));

        let labels = ["Précédent", if paused { "Reprendre" } else { "Pause" }, "Suivant", if self.jukebox.shuffle { "Au hasard" } else { "Dans l'ordre" }];
        let slot = |i: usize| Rect::from_min_size(pos2(r.right() - 14.0 - (4 - i) as f32 * 126.0 + 8.0, r.center().y - 20.0), vec2(118.0, 40.0));
        let x = r.left() + 88.0;
        let knob = |i: f32| Rect::from_min_size(pos2(slot(0).left() - 148.0 + i * 98.0, r.center().y - 20.0), vec2(40.0, 40.0));
        let width = knob(0.0).left() - 22.0 - x;
        let title = text(p, pos2(x, r.top() + 12.0), Align2::LEFT_TOP, &song.name, 16.0, true, pal.text, width * 0.6);
        text(p, title.right_center() + vec2(12.0, 1.0), Align2::LEFT_CENTER, &game.title, 13.0, false, pal.muted, (x + width - title.right() - 12.0).max(20.0));
        let line = Rect::from_min_size(pos2(x, r.bottom() - 25.0), vec2(width - 100.0, 7.0));
        p.rect_filled(line, 3.5, pal.bg[0]);
        let share = (at.unwrap_or(0.0) / song.secs.max(1) as f32).clamp(0.0, 1.0);
        p.rect_filled(line.with_max_x(line.left() + line.width() * share), 3.5, pal.second);
        let time = at.map_or("Lecture…".into(), |at| format!("{} / {}", clock(at as u64), clock(song.secs.into())));
        text(p, pos2(x + width, line.center().y), Align2::RIGHT_CENTER, &time, 13.0, false, pal.muted, 92.0);

        let volume = self.cfg.volume.min(100);
        text(p, pos2((knob(0.0).right() + knob(1.0).left()) / 2.0, r.center().y), Align2::CENTER_CENTER, &format!("{volume} %"), 13.0, true, pal.text, 56.0);
        let less = self.ux.sign(ui, knob(0.0), Id::unique("moins fort"), "Baisser le volume", "−", Kind::Plain);
        let more = self.ux.sign(ui, knob(1.0), Id::unique("plus fort"), "Monter le volume", "+", Kind::Plain);
        if less || more {
            self.cfg.volume = if more { (volume + 10).min(100) } else { volume.saturating_sub(10) };
            if let Some(player) = &self.jukebox.player {
                player.set_volume(loudness(self.cfg.volume));
            }
            self.save();
        }

        let mut pressed = [false; 4];
        for (i, label) in labels.into_iter().enumerate() {
            let kind = if i == 1 { Kind::Primary } else { Kind::Plain };
            pressed[i] = self.ux.button(ui, slot(i), Id::unique(("lecteur", i)), label, kind);
        }
        if pressed[0] && let Some(last) = self.jukebox.past.pop() {
            self.play(last);
        }
        if pressed[1] && let Some(player) = &self.jukebox.player {
            if paused { player.play() } else { player.pause() }
        }
        if pressed[2] {
            self.next_song();
        }
        if pressed[3] {
            self.jukebox.shuffle = !self.jukebox.shuffle;
        }
    }

    pub fn close_album(&mut self) -> bool {
        let Some(key) = self.jukebox.open.take().filter(|_| self.tab == Tab::Music) else { return false };
        self.ux.refocus = Some(Id::unique(("jeu", &key)));
        true
    }

    pub fn music_corner(&self, ui: &Ui, screen: Rect) {
        if let Some(now) = self.now_playing().filter(|_| self.tab != Tab::Music) {
            let at = screen.left_bottom() + vec2(32.0, -40.0);
            ui::icon(ui.painter(), at, 8.0, ui::Icon::Note, self.ux.pal.ink(self.ux.pal.accent));
            text(ui.painter(), at + vec2(18.0, 0.0), Align2::LEFT_CENTER, &now, 13.0, true, self.ux.pal.text, (screen.width() / 2.0 - 340.0).min(290.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_follow_each_other() {
        let all: Vec<Place> = [("a", 0), ("a", 1), ("b", 0)].map(|(k, i)| (k.to_string(), i)).into();
        assert_eq!(after(&all, Some(&all[1]), None), Some(all[2].clone()));
        assert_eq!(after(&all, Some(&all[2]), None), Some(all[0].clone())); // après la dernière, la première
        assert!((0..10).all(|dice| after(&all, Some(&all[1]), Some(dice)).is_some_and(|p| p != all[1]))); // jamais deux fois la même
        assert_eq!(after(&all[..1], Some(&all[0]), Some(7)), Some(all[0].clone()));
        assert_eq!(after(&[], None, Some(7)), None);
        assert_eq!(clock(125), "2:05");
        assert_eq!([0, 50, 100, 255].map(loudness), [0.0, 0.25, 1.0, 1.0]);
    }
}
