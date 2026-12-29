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
use std::{collections::{HashMap, HashSet}, sync::Arc};

/// Le lecteur à faire taire quand Decompii quitte l'écran, et à relancer à son retour.
#[cfg(target_os = "android")]
pub static FOLLOW: std::sync::Mutex<Option<Arc<Player>>> = std::sync::Mutex::new(None);

/// Les musiques de chaque jeu ; `None` pour une copie compressée, illisible avant sa conversion.
pub type Albums = HashMap<String, Option<Vec<Track>>>;

/// La musique de menu apportée par le joueur, à la place d'une clé de jeu ; son fichier est dans l'accueil (voir `perso.rs`).
pub const OWN: &str = "fichier";

/// L'air d'un thème d'univers (voir `airs.rs`), à la place d'une clé de jeu.
const AIR: &str = "univers";

/// Ce qui dit qu'un jeu est de la série de chaque univers, dans son titre en minuscules.
const SERIES: [&[&str]; crate::univers::COUNT as usize] = [
    &["mario"],
    &["zelda"],
    &["sonic"],
    &["metal gear", "snake"],
    &["alundra"],
    &["ocarina", "zelda"],
    &["final fantasy"],
    &["chrono"],
    &["metroid"],
    &["castlevania"],
    &["pokemon", "pokémon"],
    &["kirby"],
    &["donkey kong", "diddy kong"],
    &["silent hill"],
    &["pac-man", "pacman", "pac man"],
    &["minecraft"],
];
/// Ses jeux que l'on lit, et la durée d'un vrai morceau, en secondes : plus court, c'est un jingle.
const FEW: usize = 3;
const SONG: u32 = 40;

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
    player: Option<Arc<Player>>,
    /// Le morceau en cours vient des musiques de menu, et non d'un choix dans cette page.
    pub menu: bool,
    /// Un jeu l'a fait taire : elle reprend après lui.
    held: bool,
    /// Les musiques des seuls jeux qui en donnent aux menus, en attendant `albums`.
    chosen: Albums,
    asked: bool,
    /// Elles sont lues.
    found: bool,
    /// L'univers du thème porté, au dernier morceau lancé, et ses morceaux illisibles.
    universe: Option<usize>,
    spoiled: HashSet<Place>,
    level: f32,
    /// Le curseur est sur un jeu : son air passe avant les musiques de menu.
    pub on_game: bool,
    /// Ce qui a mis la musique en pause.
    quiet: bool,
    /// Les familles de morceaux dépliées : jeu et premier morceau.
    unfolded: HashSet<Place>,
}

/// Une ligne de l'album : un morceau, ou une famille (premier, nombre, dépliée).
enum Row {
    Song(usize),
    Family(usize, usize, bool),
}

/// Les morceaux à la suite qui ne diffèrent que par leur dernier mot, à la même durée (des variantes, des langues) :
/// premier et nombre, à partir de trois.
fn families(songs: &[(&str, u32)]) -> Vec<(usize, usize)> {
    // « Morceau 1, Morceau 2 » ne sont pas des variantes : il faut un mot, pas un numéro seul.
    let stem = |name: &str| name.rsplit_once(' ').filter(|s| !s.1.chars().all(|c| c.is_ascii_digit())).map(|s| s.0.to_string());
    let (mut out, mut i) = (vec![], 0);
    while i < songs.len() {
        let mut n = 1;
        if let Some(s) = stem(songs[i].0) {
            while songs.get(i + n).is_some_and(|t| stem(t.0).as_ref() == Some(&s) && t.1.abs_diff(songs[i].1) <= 1) {
                n += 1;
            }
        }
        if n >= 3 {
            out.push((i, n));
        }
        i += n;
    }
    out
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
        // Seulement les nouveaux, et les copies compressées qu'un lancement a pu ouvrir depuis.
        let known = self.jukebox.albums.clone().unwrap_or_default();
        let wanted = |g: &&Game| !g.engine.is_steam() && known.get(&g.key).is_none_or(Option::is_none);
        let games: Vec<Game> = self.games.iter().filter(wanted).cloned().collect();
        if self.jukebox.albums.is_some() && games.is_empty() {
            return;
        }
        if !std::mem::replace(&mut self.jukebox.searching, true) {
            let send = self.remote();
            self.background(async move {
                let work = move || {
                    let (n64, others): (Vec<&Game>, Vec<&Game>) = games.iter().partition(|g| g.engine.is_n64());
                    let album = |g: &&Game| (g.key.clone(), music::tracks(g));
                    let mut albums: Albums = others.iter().map(album).collect();
                    // La première fois, chaque cartouche N64 est lue en entier : le reste n'attend pas.
                    if !n64.is_empty() {
                        send(Event::Albums(std::mem::take(&mut albums), false));
                        albums.extend(n64.iter().map(album));
                    }
                    albums
                };
                Some(Event::Albums(tokio::task::spawn_blocking(work).await.unwrap_or_default(), true))
            });
        }
    }

    /// `done` : la recherche est finie. Un jeu arrivé pendant ce temps en demande une autre.
    pub fn music_found(&mut self, albums: Albums, done: bool) {
        self.jukebox.searching = !done;
        let silent = self.jukebox.albums.iter().flat_map(|a| a.values().flatten()).all(Vec::is_empty);
        self.jukebox.albums.get_or_insert_default().extend(albums);
        if done && self.games.iter().any(|g| !g.engine.is_steam() && !self.jukebox.albums.as_ref().is_some_and(|a| a.contains_key(&g.key))) {
            self.find_music();
        }
        // Le curseur attendait sur le dock, faute de mieux.
        if silent && self.tab == Tab::Music && let Some(g) = self.games.iter().find(|g| !self.songs(&g.key).is_empty()) {
            self.ux.refocus = Some(Id::unique(("jeu", &g.key)));
        }
    }

    /// La bibliothèque a changé : les musiques des nouveaux jeux arrivent toutes seules, celles d'un fichier déplacé sont relues.
    pub fn refresh_music(&mut self, before: &[Game]) {
        let games = self.games.clone();
        if let Some(albums) = &mut self.jukebox.albums {
            albums.retain(|key, _| games.iter().find(|g| g.key == *key).is_some_and(|g| before.iter().any(|b| b.key == *key && b.rom == g.rom && b.packed == g.packed)));
        }
        // Sur une console portable, seulement si la page a déjà servi : lire tous les jeux coûte de la batterie.
        if self.running.is_none() && (self.jukebox.albums.is_some() || cfg!(not(target_os = "android"))) {
            self.find_music();
        }
    }

    pub fn songs(&self, key: &str) -> &[Track] {
        self.jukebox.albums.as_ref().unwrap_or(&self.jukebox.chosen).get(key).and_then(|a| a.as_deref()).unwrap_or_default()
    }

    fn song(&self, (key, i): &Place) -> Option<&Track> {
        self.songs(key).get(*i)
    }

    /// L'accueil a changé, ou ses musiques : celle des menus recommence avec les siennes.
    pub fn restart_menu_music(&mut self) {
        (self.jukebox.asked, self.jukebox.found) = (false, false);
        if self.jukebox.menu {
            (self.jukebox.now, self.jukebox.player) = (None, None);
        }
    }

    /// L'univers du thème porté, si sa musique est voulue.
    pub fn universe(&self) -> Option<usize> {
        let style = &self.cfg.style;
        let which = (style.back == crate::style::Back::Colors && style.air).then(|| style.scene.checked_sub(crate::univers::FIRST))??;
        let which = which as usize;
        // Sans sortie audio, l'air reviendrait sans fin.
        (which < crate::airs::COUNT && !self.jukebox.spoiled.iter().any(|p| p.0 == AIR && p.1 == which)).then_some(which)
    }

    /// Les jeux de cet univers que le joueur a, et que le juke-box sait lire.
    fn series(&self, universe: usize) -> Vec<Game> {
        let of = |g: &&Game| !g.engine.by_name() && [&g.title, &g.english].iter().any(|t| SERIES.get(universe).is_some_and(|s| s.iter().any(|word| t.to_lowercase().contains(word))));
        self.games.iter().filter(of).take(FEW).cloned().collect()
    }

    /// Leurs morceaux ; sinon l'air de Decompii.
    fn universe_songs(&self, universe: usize) -> Vec<Place> {
        let long = |g: &Game| self.songs(&g.key).iter().enumerate().filter(|(_, s)| s.secs >= SONG).map(|(i, _)| (g.key.clone(), i)).collect::<Vec<_>>();
        let mut all: Vec<Place> = self.series(universe).iter().flat_map(long).filter(|p| !self.jukebox.spoiled.contains(p)).collect();
        if all.is_empty() {
            all.push((AIR.into(), universe));
        }
        all
    }

    /// Le fichier du joueur est lu au fil de l'eau : décodé d'un coup, un long morceau prendrait cent mégaoctets.
    fn play_own(&mut self, place: Place) {
        let source = std::fs::File::open(self.source(crate::perso::SONG).join(crate::perso::SONG)).ok().and_then(|f| rodio::Decoder::try_from(f).ok());
        self.jukebox.now = Some(place.clone());
        if let Err(e) = source.ok_or(tr!("Cette musique est illisible").to_string()).and_then(|s| self.start(s)) {
            self.jukebox.now = None;
            self.cfg.menu_songs.retain(|p| *p != place);
            self.toast(e);
        }
    }

    fn play(&mut self, place: Place) {
        if place.0 == OWN {
            return self.play_own(place);
        }
        if place.0 == AIR {
            self.jukebox.player = None;
            self.jukebox.now = Some(place.clone());
            return self.background(async move { tokio::task::spawn_blocking(move || Event::Decoded(place.clone(), crate::airs::air(place.1))).await.ok() });
        }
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
        let sound = sound.and_then(|s| Some(SamplesBuffer::new(s.channels.try_into().ok()?, s.rate.try_into().ok()?, s.samples)));
        let turning = place.0 == AIR;
        let started = sound.ok_or(tr!("Cette musique est illisible").to_string()).and_then(|s| if turning { self.start(rodio::Source::repeat_infinite(s)) } else { self.start(s) });
        if let Err(e) = started {
            self.jukebox.now = None;
            self.jukebox.spoiled.insert(place.clone());
            // Sinon elle reviendrait sans fin.
            self.cfg.menu_songs.retain(|p| *p != place);
            self.toast(e);
        }
    }

    fn start(&mut self, sound: impl rodio::Source + Send + 'static) -> Result<(), String> {
        if self.jukebox.out.is_none() {
            let mut out = DeviceSinkBuilder::open_default_sink().map_err(|e| tr!("Aucune sortie audio : {0}", e))?;
            out.log_on_drop(false);
            self.jukebox.out = Some(out);
        }
        if let Some(out) = &self.jukebox.out {
            let player = Arc::new(Player::connect_new(out.mixer()));
            self.jukebox.level = self.wanted_level();
            player.set_volume(self.jukebox.level);
            player.append(sound);
            self.jukebox.player = Some(player);
            self.jukebox.quiet = false;
            self.follow_player(true);
        }
        Ok(())
    }

    /// Enchaîne à la fin d'un morceau, même fenêtre réduite.
    pub fn keep_playing(&mut self) {
        if self.jukebox.player.as_ref().is_some_and(|p| p.empty()) {
            self.next_song();
        }
        self.menu_music();
        let gap = self.wanted_level() - self.jukebox.level;
        if gap.abs() > 0.001 {
            // En un quart de seconde : d'un coup, cela s'entendrait comme une coupure.
            let dt = self.ctx.input(|i| i.stable_dt);
            self.jukebox.level += gap * (dt * 12.0).min(1.0);
            if let Some(player) = &self.jukebox.player {
                player.set_volume(self.jukebox.level);
            }
        }
        // Éteinte, elle attend où elle en est.
        let hush = self.jukebox.menu && self.jukebox.on_game;
        if hush != self.jukebox.quiet && let Some(player) = &self.jukebox.player
            && (!hush || self.jukebox.level < 0.005 && !player.is_paused())
        {
            if hush { player.pause() } else { player.play() }
            self.jukebox.quiet = hush;
            self.follow_player(!hush);
        }
    }

    /// Une musique de menu reste derrière les sons de l'interface, et se tait quand un jeu est choisi.
    fn wanted_level(&self) -> f32 {
        let share = match (self.jukebox.menu, self.jukebox.on_game) {
            (true, true) => 0.0,
            (true, false) => 0.6,
            _ => 1.0,
        };
        loudness(self.cfg.volume) * share
    }

    fn follow_player(&self, _on: bool) {
        #[cfg(target_os = "android")]
        {
            *FOLLOW.lock().unwrap_or_else(|e| e.into_inner()) = self.jukebox.player.clone().filter(|_| _on);
        }
    }

    fn menu_music(&mut self) {
        let universe = self.universe();
        if universe != self.jukebox.universe {
            self.jukebox.universe = universe;
            self.restart_menu_music();
        }
        let wanted = self.cfg.style.music && (universe.is_some() || !self.cfg.menu_songs.is_empty());
        if !wanted {
            if std::mem::take(&mut self.jukebox.menu) {
                (self.jukebox.now, self.jukebox.player) = (None, None);
                self.follow_player(false);
            }
            return;
        }
        if self.running.is_some() || self.boarding.is_some() || self.games.is_empty() {
            return;
        }
        if !std::mem::replace(&mut self.jukebox.asked, true) {
            let mine = || self.games.iter().filter(|g| self.cfg.menu_songs.iter().any(|(key, _)| *key == g.key)).cloned().collect();
            let games: Vec<Game> = universe.map_or_else(mine, |u| self.series(u));
            self.jukebox.found = games.is_empty();
            self.background(async move {
                let work = move || games.iter().map(|g| (g.key.clone(), music::tracks(g))).collect();
                Some(Event::MenuSongs(tokio::task::spawn_blocking(work).await.unwrap_or_default()))
            });
        }
        if std::mem::take(&mut self.jukebox.held) && let Some(player) = &self.jukebox.player {
            player.play();
        }
        // Les morceaux de ses jeux arrivent : pas d'air pour deux secondes.
        if self.jukebox.now.is_none() && (universe.is_none() || self.jukebox.found) {
            self.jukebox.menu = true;
            self.next_song();
        }
    }

    pub fn menu_songs_found(&mut self, albums: Albums) {
        (self.jukebox.chosen, self.jukebox.found) = (albums, true);
    }

    /// Ajoute cette musique à celles des menus, ou l'en retire.
    fn toggle_menu_song(&mut self, place: Place) {
        let before = self.cfg.menu_songs.len();
        self.cfg.menu_songs.retain(|p| *p != place);
        if self.cfg.menu_songs.len() == before {
            self.cfg.menu_songs.push(place);
            self.cfg.style.music = true;
        } else if self.jukebox.menu && self.jukebox.now.as_ref() == Some(&place) {
            (self.jukebox.now, self.jukebox.player) = (None, None);
        }
        self.save();
    }

    fn next_song(&mut self) {
        let menu = self.jukebox.menu;
        let all: Vec<Place> = if let Some(universe) = self.universe().filter(|_| menu) {
            self.universe_songs(universe)
        } else if menu {
            self.cfg.menu_songs.iter().filter(|p| p.0 == OWN || self.song(p).is_some()).cloned().collect()
        } else {
            self.games.iter().flat_map(|g| (0..self.songs(&g.key).len()).map(|i| (g.key.clone(), i))).collect()
        };
        // L'horloge Windows avance par pas de 100 ns.
        let dice = (menu || self.jukebox.shuffle).then(|| chrono::Utc::now().timestamp_subsec_nanos() as usize / 100);
        let next = after(&all, self.jukebox.now.as_ref(), dice);
        self.jukebox.past.extend(self.jukebox.now.clone());
        if let Some(next) = next {
            self.play(next);
        }
    }

    pub fn pause_music(&mut self) {
        match &self.jukebox.player {
            Some(player) => {
                player.pause();
                self.jukebox.held = self.jukebox.menu;
            }
            None => self.jukebox.now = None, // encore en décodage : il ne doit pas démarrer sur le jeu
        }
    }

    /// Pause, ou reprise, du morceau en cours.
    pub fn toggle_music(&mut self) {
        let Some(player) = &self.jukebox.player else { return };
        let paused = player.is_paused();
        if paused { player.play() } else { player.pause() }
        self.follow_player(paused);
    }

    pub fn music_paused(&self) -> bool {
        self.jukebox.player.as_ref().is_some_and(|p| p.is_paused())
    }

    /// Le nom du morceau en cours, et la clé de son jeu.
    pub fn playing(&self) -> Option<(String, String)> {
        let place = self.jukebox.now.as_ref()?;
        Some((self.song(place)?.name.to_string(), place.0.clone()))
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
            // Tout est lu, et rien n'attend dans une copie compressée.
            None if self.jukebox.albums.as_ref().is_some_and(|a| a.values().all(|a| a.as_ref().is_some_and(|songs| songs.is_empty()))) => {
                // Des jeux sont là, mais muets : la vraie raison, plutôt qu'un conseil déjà suivi.
                let looking = self.jukebox.searching.then(|| tr!("Je cherche les musiques dans tes jeux…").to_string());
                let why = looking.or_else(|| self.music_note(&games).into_iter().skip(1).last());
                let hint = why.as_deref().unwrap_or(tr!("Les musiques viennent de tes jeux Nintendo 3DS, GameCube et Nintendo 64 : ajoute leur dossier."));
                if self.nothing(ui, list, ui::Icon::Note, tr!("Pas encore de musique"), hint, tr!("Ajouter un dossier de jeux")) {
                    self.pick(crate::Pick::Games(""));
                }
            }
            None => {
                let cells = self.jukebox_cells(&games);
                self.grid(ui, list, "jukebox", &games, cells);
            }
        }
        self.player_bar(ui, bar, &games);
    }

    pub fn music_note(&self, games: &[Game]) -> Vec<String> {
        let Some(albums) = &self.jukebox.albums else { return vec![tr!("Je cherche les musiques dans tes jeux…").into()] };
        let count: usize = albums.values().flatten().map(Vec::len).sum();
        let mut notes = vec![tr!("{0} musiques dans tes jeux", count)];
        if self.jukebox.searching {
            notes.push(tr!("Je cherche les musiques dans tes jeux…").into());
        }
        let packed = albums.values().filter(|a| a.is_none()).count();
        if packed > 0 {
            notes.push(tr!("{0} en copie compressée : musiques disponibles après un premier lancement du jeu", packed));
        }
        let silent = games.iter().filter(|g| matches!(albums.get(&g.key), Some(Some(a)) if a.is_empty()));
        // Sur cartouche, ils sont trop nombreux pour être nommés.
        let (carts, silent): (Vec<&Game>, Vec<&Game>) = silent.partition(|g| g.engine.is_program());
        if !silent.is_empty() {
            notes.push(tr!("Sans musique que je sache lire : {0}", silent.iter().map(|g| g.title.as_str()).collect::<Vec<_>>().join(", ")));
        }
        if !carts.is_empty() {
            notes.push(tr!("Jeux sur cartouche dont je ne sais pas encore lire la musique : {0}", carts.len()));
        }
        notes
    }

    fn album(&mut self, ui: &mut Ui, area: Rect, game: &Game) {
        let pal = self.ux.pal;
        let songs = self.songs(&game.key).to_vec();
        let families = families(&songs.iter().map(|s| (s.name.as_str(), s.secs)).collect::<Vec<_>>());
        let mut rows = vec![];
        let mut i = 0;
        while i < songs.len() {
            match families.iter().find(|f| f.0 == i) {
                Some(&(first, n)) => {
                    let open = self.jukebox.unfolded.contains(&(game.key.clone(), first));
                    rows.push(Row::Family(first, n, open));
                    rows.extend((first..first + n).filter(|_| open).map(Row::Song));
                    i += n;
                }
                None => {
                    rows.push(Row::Song(i));
                    i += 1;
                }
            }
        }
        let (mut chosen, mut folded, mut focused, mut ids) = (None, None, None, vec![]);
        scroll(ui, area, &format!("musiques {}", game.key), |ui, space| {
            let title = tr!("{0}  ·  {1} musique{2}", game.title, songs.len(), if songs.len() > 1 { "s" } else { "" });
            text(ui.painter(), space.min + vec2(0.0, 4.0), Align2::LEFT_TOP, &title, 22.0, true, pal.text, space.width() - 180.0);
            let back = Rect::from_min_size(space.right_top() - vec2(160.0, 0.0), vec2(160.0, 42.0));
            text(ui.painter(), space.min + vec2(0.0, 38.0), Align2::LEFT_TOP, tr!("La maison fait tourner un morceau dans les menus, l'autre bouton le joue à l'allumage de la console"), 13.0, false, pal.muted, space.width() - 180.0);
            let width = (space.width() - 12.0) / 2.0;
            for (k, row) in rows.iter().enumerate() {
                let at = space.min + vec2((k % 2) as f32 * (width + 12.0), 66.0 + (k / 2) as f32 * 54.0);
                let whole = Rect::from_min_size(at, vec2(width, 46.0));
                let &Row::Song(i) = row else {
                    let &Row::Family(first, n, open) = row else { unreachable!() };
                    let stem = songs[first].name.rsplit_once(' ').map_or("", |s| s.0);
                    let id = Id::unique(("famille", &game.key, first));
                    let count = tr!("{0} variantes", n);
                    let resp = self.ux.hit(ui, whole, id, &format!("{stem}, {count}"));
                    if ui.is_rect_visible(whole) {
                        let p = ui.painter();
                        gradient(p, whole, 16.0, pal.plate);
                        let current = self.jukebox.now.as_ref().is_some_and(|(key, i)| *key == game.key && (first..first + n).contains(i));
                        let ink = if current { pal.ink(pal.second) } else { pal.text };
                        ui::icon(p, whole.left_center() + vec2(26.0, 0.0), 8.5, ui::Icon::Note, if current { ink } else { pal.muted });
                        text(p, whole.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, stem, 15.0, true, ink, whole.width() - 220.0);
                        let sign = if open { "−" } else { "+" };
                        text(p, whole.right_center() - vec2(18.0, 0.0), Align2::RIGHT_CENTER, &format!("{count}  {sign}"), 14.0, false, pal.muted, 150.0);
                    }
                    if resp.has_focus() {
                        self.ux.ring(ui, whole, 16.0);
                        focused = Some(k);
                    }
                    if resp.clicked() {
                        folded = Some(first);
                    }
                    ids.push(id);
                    continue;
                };
                let song = &songs[i];
                let side = |n: f32| Rect::from_min_size(pos2(whole.right() - 46.0 - 54.0 * n, whole.top()), vec2(46.0, whole.height()));
                let r = whole.with_max_x(whole.right() - 108.0);
                let place = (game.key.clone(), i);
                let current = self.jukebox.now.as_ref() == Some(&place);
                let id = Id::unique(("musique", &game.key, i));
                let resp = self.ux.hit(ui, r, id, &song.name);
                if ui.is_rect_visible(r) {
                    let p = ui.painter();
                    gradient(p, r, 16.0, pal.plate);
                    let ink = if current { pal.ink(pal.second) } else { pal.text };
                    ui::icon(p, r.left_center() + vec2(26.0, 0.0), 8.5, ui::Icon::Note, if current { pal.ink(pal.second) } else { pal.muted });
                    text(p, r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, &song.name, 15.0, true, ink, r.width() - 130.0);
                    text(p, r.right_center() - vec2(18.0, 0.0), Align2::RIGHT_CENTER, &clock(song.secs.into()), 14.0, false, pal.muted, 60.0);
                }
                if resp.has_focus() {
                    self.ux.ring(ui, r, 16.0);
                    focused = Some(k);
                }
                if resp.clicked() {
                    self.jukebox.past.extend(self.jukebox.now.clone());
                    self.jukebox.menu = false;
                    self.play(place.clone());
                }
                ids.push(id);
                let menu = self.cfg.menu_songs.contains(&place);
                let boot = self.cfg.boot_songs.get(game.engine.short) == Some(&place);
                let buttons = [
                    (side(1.0), "musique de menu", ui::Icon::Home, menu, if menu { tr!("Retirer des menus") } else { tr!("Mettre dans les menus") }),
                    (side(0.0), "musique d'allumage", ui::Icon::Power, boot, if boot { tr!("Retirer de l'allumage de la console") } else { tr!("Jouer à l'allumage de la console") }),
                ];
                for (r, name, icon, on, label) in buttons {
                    let resp = self.ux.hit(ui, r, Id::unique((name, &game.key, i)), label);
                    if ui.is_rect_visible(r) {
                        gradient(ui.painter(), r, 16.0, pal.plate);
                        if on {
                            ui.painter().rect_filled(r, 16.0, pal.second.gamma_multiply(0.22));
                        }
                        ui::icon(ui.painter(), r.center(), 10.0, icon, if on { pal.ink(pal.second) } else { pal.muted });
                    }
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 16.0);
                    }
                    if resp.clicked() {
                        chosen = Some((icon == ui::Icon::Power, place.clone()));
                    }
                }
            }
            // Dessiné après la liste : le curseur arrive sur la première musique.
            if self.ux.button(ui, back, Id::unique("retour musiques"), tr!("Retour"), Kind::Plain) {
                self.back();
            }
            ui.allocate_space(vec2(1.0, 66.0 + rows.len().div_ceil(2) as f32 * 54.0 + 16.0));
        });
        match chosen {
            Some((true, place)) => self.toggle_boot_song(game.engine.short, place),
            Some((false, place)) => self.toggle_menu_song(place),
            None => {}
        }
        if let Some(first) = folded {
            let family = (game.key.clone(), first);
            if !self.jukebox.unfolded.remove(&family) {
                self.jukebox.unfolded.insert(family);
            }
        }
        // Un saut : six rangées plus loin.
        if let (Some(k), step @ (-1 | 1)) = (focused, ui::jump(ui)) {
            let to = (k as i32 + step * 12).clamp(0, ids.len() as i32 - 1) as usize;
            self.ux.refocus = Some(ids[to]);
        }
        if let Some(Some(c)) = self.covers.get(&game.key) {
            self.next_wall = Some(Wall { blur: Some(c.blur.id()), accent: c.accent });
        }
    }

    /// Ce morceau pour l'allumage de cette console, à la place du précédent, ou plus aucun.
    fn toggle_boot_song(&mut self, short: &'static str, place: Place) {
        let on = self.cfg.boot_songs.remove(short).is_some_and(|p| p == place);
        if on {
            let _ = std::fs::remove_file(self.boot_song_file(short));
        } else if let Some(track) = self.song(&place).cloned() {
            self.cfg.boot_songs.insert(short.into(), place.clone());
            self.background(async move {
                let cut = tokio::task::spawn_blocking(move || crate::sounds::excerpt(&music::decode(&track)?)).await.ok().flatten();
                Some(Event::BootSong(short, place, cut))
            });
        }
        self.save();
    }

    fn boot_song_file(&self, short: &str) -> std::path::PathBuf {
        self.boot_sounds().join(format!("{}-musique.wav", short.to_lowercase()))
    }

    /// Garde l'extrait et le fait entendre.
    pub fn boot_song_cut(&mut self, short: &'static str, place: Place, cut: Option<crate::banner::Sound>) {
        if self.cfg.boot_songs.get(short) != Some(&place) {
            return; // on a changé d'avis pendant le décodage
        }
        let file = self.boot_song_file(short);
        let kept = cut.ok_or(tr!("Cette musique est illisible").to_string()).and_then(|cut| {
            let made = std::fs::create_dir_all(self.boot_sounds()).and_then(|()| crate::library::write_atomic(&file, &crate::sounds::wav(&cut)));
            made.map(|()| cut).map_err(|e| e.to_string())
        });
        match kept {
            Ok(cut) => {
                self.pause_music();
                self.sound(crate::sounds::Cue::Tune(cut.into()));
            }
            Err(e) => {
                self.cfg.boot_songs.remove(short);
                let _ = std::fs::remove_file(file);
                self.save();
                self.toast(e);
            }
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

        let labels = [tr!("Précédent"), if paused { tr!("Reprendre") } else { tr!("Pause") }, tr!("Suivant"), if self.jukebox.shuffle { tr!("Au hasard") } else { tr!("Dans l'ordre") }];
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
        let time = at.map_or(tr!("Lecture…").into(), |at| format!("{} / {}", clock(at as u64), clock(song.secs.into())));
        text(p, pos2(x + width, line.center().y), Align2::RIGHT_CENTER, &time, 13.0, false, pal.muted, 92.0);

        let volume = self.cfg.volume.min(100);
        text(p, pos2((knob(0.0).right() + knob(1.0).left()) / 2.0, r.center().y), Align2::CENTER_CENTER, &format!("{volume} %"), 13.0, true, pal.text, 56.0);
        let less = self.ux.sign(ui, knob(0.0), Id::unique("moins fort"), tr!("Baisser le volume"), "−", Kind::Plain);
        let more = self.ux.sign(ui, knob(1.0), Id::unique("plus fort"), tr!("Monter le volume"), "+", Kind::Plain);
        if less || more {
            self.cfg.volume = if more { (volume + 10).min(100) } else { volume.saturating_sub(10) };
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
        if pressed[1] {
            self.toggle_music();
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
            self.on_plate(ui, 28.0, |p| {
                ui::icon(p, at, 8.0, ui::Icon::Note, self.ux.pal.ink(self.ux.pal.accent));
                text(p, at + vec2(18.0, 0.0), Align2::LEFT_CENTER, &now, 13.0, true, self.ux.pal.text, (screen.width() / 2.0 - 340.0).min(290.0))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_are_gathered() {
        let songs = [("Go A Male01", 32), ("Go A Male02", 32), ("Go A Female01", 33), ("Go Random", 240), ("Morceau 1", 60), ("Morceau 2", 60), ("Morceau 3", 60), ("X De", 5), ("X En", 5)];
        assert_eq!(families(&songs), [(0, 3)]);
    }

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
