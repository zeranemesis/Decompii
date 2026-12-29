//! L'album : les captures prises pendant les parties, celles des moteurs et de Steam comprises.
//! On y dessine dessus pour ses amis, comme sur Miiverse.
use crate::{
    App, Event, chat,
    dessin::{self, Photo},
    engines::ENGINES,
    friends::{EndpointId, State},
    library::{Game, write_atomic},
    perso, photo, screens,
    sheet::{Flow, open_folder},
    sounds::Cue,
    steam, style,
    ui::{self, Kind, paragraph, text},
    window,
};
use eframe::egui::{Align2, Color32, ColorImage, Id, Key, Rect, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use image::{DynamicImage, imageops::FilterType};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Une vignette, et la plus grande image montrée en entier.
const SMALL: [u32; 2] = [384, 216];
const WHOLE: [u32; 2] = [1920, 1080];
/// Les vignettes gardées en mémoire vidéo : quelques écrans de défilement.
const KEPT: usize = 80;
/// Un nom de dossier plus long gênerait Windows.
const TITLE: usize = 80;

pub struct Shot {
    pub path: PathBuf,
    /// Le jeu, tel qu'écrit au-dessus de ses captures.
    title: String,
    at: i64,
    /// Prise par Decompii : lui seul efface les siennes.
    own: bool,
}

#[derive(Default)]
pub struct Album {
    /// Un seul jeu, ouvert depuis sa fiche.
    only: Option<String>,
    /// `None` : les dossiers se lisent encore.
    shots: Option<Vec<Shot>>,
    /// La capture en grand, et celle déjà lue.
    open: Option<PathBuf>,
    whole: Option<(PathBuf, TextureHandle)>,
    small: HashMap<PathBuf, Option<TextureHandle>>,
    reading: HashSet<PathBuf>,
    /// On choisit celle qui ira sous le dessin en cours.
    pub pick: bool,
    /// « Pour qui ? » est posée.
    asking: bool,
    /// Où le curseur revient.
    from: Option<Id>,
}

/// Le titre, sans ce que Windows refuse dans un nom de dossier.
fn folder(title: &str) -> String {
    let name: String = title.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).take(TITLE).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "Decompii".into() } else { name.into() }
}

/// Le jeu d'une capture faite par un moteur : « Titre 1735400000000 » ou « Titre 2026-12-29 14h05-33 ».
fn titled(stem: &str) -> &str {
    let dated = |w: &str| w.len() >= 8 && w.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'h'));
    let mut left = stem.trim();
    while let Some((before, last)) = left.rsplit_once(' ').filter(|(_, last)| dated(last)) {
        (left, _) = (before.trim(), last);
    }
    left
}

/// Les images d'un dossier. `name` : leur jeu, ou celui que dit leur propre nom.
fn gather(dir: &Path, name: Option<&str>, own: bool, out: &mut Vec<Shot>) {
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = file.path();
        let picture = path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|k| e.eq_ignore_ascii_case(k)));
        let Some(at) = file.metadata().ok().filter(|m| picture && m.is_file()).and_then(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok()) else { continue };
        let title = name.map(String::from).or_else(|| Some(titled(path.file_stem()?.to_str()?).to_string())).unwrap_or_default();
        out.push(Shot { path, title, at: at.as_secs() as i64, own });
    }
}

/// Le jeu de la dernière capture d'abord, et la plus récente en tête de chacun.
fn sorted(mut shots: Vec<Shot>) -> Vec<Shot> {
    let mut last: HashMap<String, i64> = HashMap::new();
    for s in &shots {
        let at = last.entry(s.title.to_lowercase()).or_default();
        *at = s.at.max(*at);
    }
    shots.sort_by_cached_key(|s| {
        let title = s.title.to_lowercase();
        (std::cmp::Reverse(last[&title]), title, std::cmp::Reverse(s.at), s.path.clone())
    });
    shots
}

/// Tout ce que ce PC garde comme captures de jeux.
fn all(own: &Path, games: &[Game]) -> Vec<Shot> {
    let mut out = vec![];
    for dir in fs::read_dir(own).into_iter().flatten().flatten().filter(|d| d.path().is_dir()) {
        gather(&dir.path(), dir.file_name().to_str(), true, &mut out);
    }
    for engine in ENGINES.iter().filter(|e| e.by_name()) {
        gather(&engine.home().join("captures"), None, false, &mut out);
    }
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        gather(&Path::new(&home).join("Pictures/nes-recomp"), None, false, &mut out);
    }
    for (id, dir) in steam::shots() {
        let title = games.iter().find(|g| g.key.strip_prefix("steam:") == Some(&id)).map_or("Steam", |g| &g.title);
        gather(&dir, Some(title), false, &mut out);
    }
    sorted(out)
}

/// Une image lue à cette taille au plus.
fn seen(path: &Path, [w, h]: [u32; 2]) -> Option<ColorImage> {
    let img = style::open(path)?;
    let img = if img.width() > w || img.height() > h { img.resize(w, h, FilterType::Triangle) } else { img }.to_rgb8();
    Some(ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img))
}

/// Écrit une capture parmi celles de ce jeu.
fn keep(dir: &Path, img: &DynamicImage) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| tr!("Capture non enregistrée : {0}", e);
    let bytes = photo::jpeg(img, 92).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?;
    let name = chrono::Local::now().format("%Y-%m-%d %Hh%M-%S").to_string();
    // Deux dans la même seconde : la seconde prend un numéro.
    let file = (1..).map(|n| dir.join(if n == 1 { format!("{name}.jpg") } else { format!("{name} ({n}).jpg") })).find(|f| !f.exists()).unwrap_or_default();
    fs::create_dir_all(dir).and_then(|()| write_atomic(&file, &bytes)).map_err(failed)?;
    Ok(file)
}

impl App {
    fn captures_dir(&self) -> PathBuf {
        self.dir.join("captures")
    }

    /// Prend l'image du jeu en cours. `key` : demandée par F12, que Steam et certains moteurs ont déjà pour eux.
    pub fn shoot(&mut self, key: bool) {
        let Some(r) = self.running.as_ref().filter(|r| r.progress.playing && r.pid != 0 && !self.shooting) else { return };
        if key && ENGINES.iter().any(|e| e.id == r.engine && e.shoots()) {
            return;
        }
        let (pid, dir) = (r.pid, self.captures_dir().join(folder(&r.title)));
        self.shooting = true;
        let send = self.remote();
        std::thread::spawn(move || {
            let done = window::shot(pid).ok_or(tr!("La fenêtre du jeu ne se laisse pas capturer").to_string());
            send(Event::Shot(done.and_then(|img| keep(&dir, &img.into()))));
        });
    }

    pub fn shot(&mut self, done: Result<PathBuf, String>) {
        self.shooting = false;
        match done {
            Ok(_) => {
                self.sound(Cue::Shutter);
                self.toast(tr!("Capture ajoutée à ton album"));
                if self.captures.is_some() {
                    self.read_album();
                }
            }
            Err(e) => self.toast(e),
        }
    }

    /// Une capture retouchée va dans l'album, à côté de l'originale.
    pub fn keep_capture(&mut self, from: PathBuf, change: impl FnOnce(DynamicImage) -> DynamicImage + Send + 'static) {
        let title = self.captures.as_ref().and_then(|a| a.shots.as_ref()?.iter().find(|s| s.path == from)).map_or_else(String::new, |s| s.title.clone());
        let (dir, send) = (self.captures_dir().join(folder(&title)), self.remote());
        std::thread::spawn(move || {
            let img = style::open(&from).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP").to_string());
            send(Event::Shot(img.and_then(|img| keep(&dir, &change(img)))));
        });
    }

    pub fn open_captures(&mut self, game: Option<&Game>) {
        self.captures = Some(Album { only: game.map(|g| g.title.clone()), from: self.ux.last, ..Album::default() });
        self.confirm = None;
        self.read_album();
    }

    /// Choisir celle qui ira sous le dessin en cours.
    pub fn pick_capture(&mut self) {
        // Le dessin est déjà parti d'une capture : l'album attend derrière lui.
        let album = self.captures.get_or_insert_default();
        (album.pick, album.only, album.open) = (true, None, None);
        self.read_album();
    }

    fn read_album(&self) {
        let (own, games) = (self.captures_dir(), self.games.clone());
        self.background(async move { Some(Event::Album(tokio::task::spawn_blocking(move || all(&own, &games)).await.ok()?)) });
    }

    pub fn album_read(&mut self, shots: Vec<Shot>) {
        let Some(album) = &mut self.captures else { return };
        let only = album.only.as_ref().map(|t| folder(t).to_lowercase());
        let first = album.shots.is_none();
        album.shots = Some(shots.into_iter().filter(|s| only.as_ref().is_none_or(|o| folder(&s.title).to_lowercase() == *o)).collect());
        if first && self.album_on_top() {
            self.ux.refocus = self.captures.as_ref().and_then(|a| Some(Id::unique(("capture", &a.shots.as_ref()?.first()?.path)))).or(Some(Id::unique("fermer album")));
        }
    }

    pub fn glanced(&mut self, path: PathBuf, whole: bool, image: Option<ColorImage>) {
        let Some(album) = &mut self.captures else { return };
        let tex = image.map(|i| self.ctx.load_texture("capture", i, TextureOptions::LINEAR));
        album.reading.remove(&path);
        if !whole {
            album.small.insert(path, tex);
        } else if album.open.as_ref() == Some(&path) {
            album.whole = tex.map(|t| (path, t));
        }
    }

    /// Prépare une capture à porter un dessin.
    fn under(&self, path: PathBuf, to: Option<EndpointId>) {
        self.background(async move {
            tokio::task::spawn_blocking(move || {
                let bytes = style::open(&path).and_then(|i| photo::small(&i));
                Event::Under(path, to, bytes)
            })
            .await
            .ok()
        });
    }

    pub fn put_under(&mut self, path: PathBuf, to: Option<EndpointId>, bytes: Option<Vec<u8>>) {
        let Some((bytes, tex)) = bytes.and_then(|b| Some((self.photo_tex(&b)?, b))).map(|(t, b)| (b, t)) else {
            return self.toast(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"));
        };
        let photo = Photo { bytes: bytes.into(), from: Some(path), tex };
        let picking = self.captures.as_ref().is_some_and(|a| a.pick);
        if let Some(d) = self.drawing.as_mut().filter(|_| picking) {
            d.photo = Some(photo);
            self.leave_album();
        } else if self.captures.is_some() && self.drawing.is_none() {
            self.draw_on(photo, to);
        }
    }

    /// Le dessin est fini : l'album d'où il est parti revient.
    pub fn back_to_album(&mut self) -> bool {
        let Some(album) = &mut self.captures else { return false };
        album.asking = false;
        self.ux.refocus = Some(Id::unique("dessiner capture"));
        true
    }

    fn leave_album(&mut self) {
        let Some(album) = self.captures.take() else { return };
        self.confirm = None;
        self.ux.refocus = if album.pick { Some(Id::unique(("toile", "capture", 0usize))) } else { album.from };
    }

    pub fn album_keys(&mut self, back: bool, turn: i32) {
        let Some(album) = &mut self.captures else { return };
        if back {
            self.confirm = None;
            if std::mem::take(&mut album.asking) {
                self.ux.refocus = Some(Id::unique("dessiner capture"));
            } else if let Some(path) = album.open.take() {
                album.whole = None;
                self.ux.refocus = Some(Id::unique(("capture", &path)));
            } else {
                self.leave_album();
            }
        } else if turn != 0 && !album.asking {
            let shots = album.shots.as_deref().unwrap_or_default();
            let now = album.open.as_ref().and_then(|p| shots.iter().position(|s| s.path == *p));
            if let Some(next) = now.and_then(|n| shots.get(n.checked_add_signed(turn as isize)?)) {
                let path = next.path.clone();
                self.look_whole(path);
                self.sound(Cue::Move);
            }
        }
    }

    fn look_whole(&mut self, path: PathBuf) {
        let Some(album) = &mut self.captures else { return };
        self.confirm = None;
        (album.open, album.whole, album.asking) = (Some(path.clone()), None, false);
        self.background(async move { tokio::task::spawn_blocking(move || Event::Glance(path.clone(), true, seen(&path, WHOLE))).await.ok() });
    }

    /// La vignette d'une capture ; demandée si elle manque, deux à la fois.
    fn small_tex(&mut self, path: &Path) -> Option<TextureHandle> {
        let album = self.captures.as_mut()?;
        if let Some(tex) = album.small.get(path) {
            return tex.clone();
        }
        if album.reading.len() < 2 && album.reading.insert(path.into()) {
            let path = path.to_path_buf();
            self.background(async move { tokio::task::spawn_blocking(move || Event::Glance(path.clone(), false, seen(&path, SMALL))).await.ok() });
        }
        None
    }

    pub fn album_screen(&mut self, ui: &mut Ui, screen: Rect) {
        let area = screen.shrink2(vec2(44.0, 28.0));
        self.ux.glass(ui.painter(), area, 28.0);
        // Rendu à la fin, sauf si l'album s'est fermé ou a changé entre-temps.
        let Some(shots) = self.captures.as_mut().and_then(|a| a.shots.take()) else {
            text(ui.painter(), area.center(), Align2::CENTER_CENTER, "…", 16.0, false, self.ux.pal.muted, area.width());
            self.album_close(ui, area);
            return;
        };
        let open = self.captures.as_ref().and_then(|a| a.open.clone()).and_then(|p| shots.iter().position(|s| s.path == p));
        match open {
            Some(n) => self.album_page(ui, area, &shots, n),
            None => self.album_grid(ui, area, &shots),
        }
        if let Some(album) = &mut self.captures {
            album.shots.get_or_insert(shots);
        }
    }

    fn album_close(&mut self, ui: &Ui, area: Rect) {
        let r = Rect::from_min_size(pos2(area.right() - 150.0, area.top() + 24.0), vec2(122.0, 42.0));
        if self.ux.button(ui, r, Id::unique("fermer album"), tr!("Retour"), Kind::Plain) {
            self.album_keys(true, 0);
        }
    }

    /// Comment prendre une capture, avec les boutons de la manette en main.
    fn how(&self) -> String {
        let pads = if self.pad.used { format!("{} + {}", self.pad.label(Key::F11), self.pad.label(Key::PageDown)) } else { "Select + R1".into() };
        if cfg!(windows) { tr!("En jeu : {0} ou F12", pads) } else { tr!("En jeu : {0}", pads) }
    }

    fn album_grid(&mut self, ui: &mut Ui, area: Rect, shots: &[Shot]) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let (pick, only) = self.captures.as_ref().map_or((false, None), |a| (a.pick, a.only.clone()));
        let title = if pick { tr!("Choisis une capture").to_string() } else { only.clone().unwrap_or_else(|| tr!("Album de captures").into()) };
        let head = text(&p, area.min + vec2(30.0, 22.0), Align2::LEFT_TOP, &title, 26.0, true, pal.text, area.width() - 220.0);
        text(&p, head.left_bottom() + vec2(0.0, 4.0), Align2::LEFT_TOP, &self.how(), 14.0, false, pal.muted, area.width() - 220.0);
        self.album_close(ui, area);
        let list = area.with_min_y(area.top() + 88.0);
        if shots.is_empty() {
            let c = list.center() - vec2(0.0, 60.0);
            text(&p, c, Align2::CENTER_CENTER, tr!("Pas encore de capture"), 22.0, true, pal.text, list.width() - 60.0);
            let words = tr!("Pendant une partie, prends une capture : elle arrive ici. Tu peux dessiner dessus et l'envoyer à tes amis, en faire ton fond d'écran, ou la poser sur ton accueil.");
            paragraph(&p, pos2(c.x - 290.0, c.y + 26.0), words, 15.0, false, pal.muted, 580.0, 4);
            return;
        }
        let mut chosen = None;
        let mut shown = HashSet::new();
        screens::scroll(ui, list, "album", |ui, space| {
            let gap = 16.0;
            let across = ((space.width() + gap) / (246.0 + gap)).floor().max(2.0);
            let w = (space.width() + gap) / across - gap;
            let mut y = space.top();
            for of_game in shots.chunk_by(|a, b| a.title.to_lowercase() == b.title.to_lowercase()) {
                if only.is_none() {
                    text(ui.painter(), pos2(space.left(), y), Align2::LEFT_TOP, &format!("{}  ·  {}", of_game[0].title, of_game.len()), 16.0, true, pal.text, space.width());
                    y += 32.0;
                }
                for (i, shot) in of_game.iter().enumerate() {
                    let spot = pos2(space.left() + (i as f32 % across) * (w + gap), y + (i as f32 / across).floor() * (w * 9.0 / 16.0 + gap));
                    let r = Rect::from_min_size(spot, vec2(w, w * 9.0 / 16.0));
                    let resp = self.ux.hit(ui, r, Id::unique(("capture", &shot.path)), &format!("{}  ·  {}", shot.title, chat::when(shot.at)));
                    if resp.clicked() {
                        chosen = Some(shot.path.clone());
                    }
                    // Une rangée d'avance de chaque côté : le défilement ne montre pas de trou.
                    if ui.is_rect_visible(r.expand2(vec2(0.0, r.height()))) {
                        shown.insert(shot.path.clone());
                        self.small_shot(ui, r, &shot.path);
                    }
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 14.0);
                    }
                }
                y += (of_game.len() as f32 / across).ceil() * (w * 9.0 / 16.0 + gap) + 14.0;
            }
            ui.allocate_space(vec2(1.0, y - space.top()));
        });
        if let Some(album) = self.captures.as_mut().filter(|a| a.small.len() > KEPT) {
            album.small.retain(|p, _| shown.contains(p));
        }
        match chosen {
            Some(path) if pick => self.under(path, None),
            Some(path) => {
                self.look_whole(path);
                self.ux.refocus = Some(Id::unique("dessiner capture"));
            }
            None => {}
        }
    }

    fn small_shot(&mut self, ui: &Ui, r: Rect, path: &Path) {
        let p = ui.painter();
        p.rect_filled(r, 14.0, if self.ux.pal.dark { Color32::from_black_alpha(110) } else { Color32::from_black_alpha(30) });
        if let Some(tex) = self.small_tex(path) {
            let to = dessin::within(r, tex.resolution_vec2());
            if to.width() < r.width() - 2.0 {
                p.rect_filled(r, 14.0, Color32::BLACK);
            }
            ui::picture(p, to, if to.width() < r.width() - 2.0 { 0.0 } else { 14.0 }, tex.id(), ui::FULL, Color32::WHITE);
        }
        p.rect_stroke(r, 14.0, Stroke::new(1.0, self.ux.pal.edge), StrokeKind::Inside);
    }

    fn album_page(&mut self, ui: &mut Ui, area: Rect, shots: &[Shot], n: usize) {
        let (pal, p, shot) = (self.ux.pal, ui.painter().clone(), &shots[n]);
        let asking = self.captures.as_ref().is_some_and(|a| a.asking);
        let head = text(&p, area.min + vec2(30.0, 20.0), Align2::LEFT_TOP, &shot.title, 24.0, true, pal.text, area.width() - 220.0);
        text(&p, head.left_bottom() + vec2(0.0, 3.0), Align2::LEFT_TOP, &format!("{}  ·  {} / {}", chat::when(shot.at), n + 1, shots.len()), 14.0, false, pal.muted, area.width() - 220.0);
        self.album_close(ui, area);

        let foot = Rect::from_min_max(pos2(area.left() + 30.0, area.bottom() - 116.0), area.max - vec2(30.0, 18.0));
        let room = Rect::from_min_max(pos2(area.left() + 84.0, area.top() + 88.0), pos2(area.right() - 84.0, foot.top() - 14.0));
        let ready = self.captures.as_ref().and_then(|a| a.whole.as_ref()).filter(|w| w.0 == shot.path).map(|w| w.1.clone());
        if let Some(tex) = ready.or_else(|| self.small_tex(&shot.path)) {
            let r = dessin::within(room, tex.resolution_vec2());
            self.ux.shadow(&p, r, 14.0, 14);
            ui::picture(&p, r, 14.0, tex.id(), ui::FULL, Color32::WHITE);
        }
        for (side, turn, sign, name) in [(area.left() + 46.0, -1, "‹", tr!("Capture précédente")), (area.right() - 46.0, 1, "›", tr!("Capture suivante"))] {
            let r = Rect::from_center_size(pos2(side, room.center().y), vec2(46.0, 46.0));
            let there = n.checked_add_signed(turn).is_some_and(|k| k < shots.len());
            if there && !asking && self.ux.sign(ui, r, Id::unique(("tourner album", turn)), name, sign, Kind::Plain) {
                // La liste est sortie de l'album le temps de le peindre : le voisin se prend ici.
                self.look_whole(shots[n.wrapping_add_signed(turn)].path.clone());
                return;
            }
        }

        let mut flow = Flow { at: foot.min, left: foot.left(), width: foot.width() };
        if asking {
            return self.ask_whom(ui, foot, &mut flow, &shot.path);
        }
        let mut button = |app: &mut App, id: &str, label: &str, kind| flow.button(app, ui, Id::unique(id), label, kind);
        if button(self, "dessiner capture", tr!("Dessiner et envoyer"), Kind::Primary) {
            if let Some(album) = &mut self.captures {
                album.asking = true;
            }
            self.confirm = None;
            self.ux.refocus = Some(Id::unique(("pour", 0usize)));
        }
        if button(self, "capture en fond", tr!("Fond d'écran"), Kind::Plain) {
            self.take_backdrop(shot.path.clone());
            self.toast(tr!("Cette capture est ton nouveau fond d'écran"));
        }
        // Les tuiles à soi ne vivent que sur la grille.
        if self.plan() == style::Plan::Grid && button(self, "capture sur l'accueil", tr!("Poser sur l'accueil"), Kind::Plain) {
            self.captures = None;
            self.switch(crate::Tab::Home);
            let key = self.add_piece(perso::What::Picture, "", [3, 2]);
            return self.take_case_image(key, shot.path.clone());
        }
        if button(self, "dossier capture", tr!("Ouvrir le dossier"), Kind::Plain)
            && let Some(Err(e)) = shot.path.parent().map(open_folder)
        {
            self.toast(tr!("Dossier inaccessible : {0}", e));
        }
        if shot.own {
            let sure = self.confirm.as_deref() == Some("capture");
            if button(self, "effacer capture", if sure { tr!("Vraiment ?") } else { tr!("Supprimer") }, Kind::Plain) {
                self.confirm = if sure { None } else { Some("capture".into()) };
                if sure {
                    self.erase_capture(shots, n);
                }
            }
        }
    }

    fn erase_capture(&mut self, shots: &[Shot], n: usize) {
        if let Err(e) = fs::remove_file(&shots[n].path) {
            return self.toast(tr!("Capture non supprimée : {0}", e));
        }
        self.sound(Cue::Back);
        // La voisine la remplace ; sans voisine, la grille revient.
        match shots.get(n + 1).or(n.checked_sub(1).map(|k| &shots[k])) {
            Some(next) => {
                self.look_whole(next.path.clone());
                self.ux.refocus = Some(Id::unique("effacer capture"));
            }
            None => {
                if let Some(album) = &mut self.captures {
                    album.open = None;
                }
                self.ux.refocus = Some(Id::unique("fermer album"));
            }
        }
        self.read_album();
    }

    /// À qui ira le dessin : l'album, ou un ami.
    fn ask_whom(&mut self, ui: &Ui, foot: Rect, flow: &mut Flow, path: &Path) {
        let pal = self.ux.pal;
        // shortcut: les amis qui tiennent sur la rangée ; passer à une liste si quelqu'un en a davantage.
        let friends: Vec<_> = self.social.friends().into_iter().filter(|(_, f)| f.state == State::Friend).collect();
        let words = if friends.is_empty() { tr!("Ajoute un ami dans l'onglet Amis pour lui envoyer tes captures.") } else { tr!("Dessiner pour qui ?") };
        text(ui.painter(), foot.min, Align2::LEFT_TOP, words, 16.0, true, pal.text, foot.width());
        flow.at.y += 30.0;
        for (i, (id, friend)) in friends.iter().take(8).enumerate() {
            if flow.at.y + 42.0 <= foot.bottom() && flow.button(self, ui, Id::unique(("pour", i)), &friend.name, Kind::Primary) {
                self.under(path.into(), Some(*id));
            }
        }
        if flow.button(self, ui, Id::unique(("pour", if friends.is_empty() { 0 } else { 99 })), tr!("Mon album"), if friends.is_empty() { Kind::Primary } else { Kind::Plain }) {
            self.under(path.into(), None);
        }
        if flow.button(self, ui, Id::unique("pour personne"), tr!("Annuler"), Kind::Plain) {
            self.album_keys(true, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_finds_its_game_again() {
        assert_eq!(titled("Sonic 3 1735400000000"), "Sonic 3");
        assert_eq!(titled("Streets of Rage 2 2026-12-29 14h05-33"), "Streets of Rage 2");
        assert_eq!(titled("1942"), "1942");
        assert_eq!(folder("Ratchet & Clank: Rift?  Apart."), "Ratchet & Clank Rift Apart");
        assert_eq!((folder("..").as_str(), folder("a/../b").as_str()), ("Decompii", "a .. b"));
    }

    #[test]
    fn the_album_puts_the_last_game_first() {
        let shot = |title: &str, at| Shot { path: format!("{title}{at}.jpg").into(), title: title.into(), at, own: true };
        let order: Vec<_> = sorted(vec![shot("Mario", 1), shot("Zelda", 5), shot("mario", 9), shot("Zelda", 7)]).into_iter().map(|s| s.at).collect();
        assert_eq!(order, [9, 1, 7, 5]);
    }

    #[test]
    fn two_captures_in_a_second_are_both_kept() {
        let dir = std::env::temp_dir().join(format!("decompii-captures-{}", std::process::id()));
        let img = photo::tests::noisy(64, 36);
        let (a, b) = (keep(&dir.join("Zelda"), &img).unwrap(), keep(&dir.join("Zelda"), &img).unwrap());
        fs::write(dir.join("Zelda/notes.txt"), "x").unwrap();
        let mut found = vec![];
        gather(&dir.join("Zelda"), Some("Zelda"), true, &mut found);
        fs::remove_dir_all(&dir).unwrap();
        assert!(a != b && found.len() == 2);
    }
}
