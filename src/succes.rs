//! La page des succès : tous les jeux qui en ont, ceux à portée de main, et la liste entière de chacun. RetroAchievements
//! reconnaît une copie à son empreinte, calculée ici comme la sienne (voir `print`), ou à défaut, illisible ici, à son titre.
use crate::{
    App, Event, Tab,
    chat::when,
    friends::plain,
    library::{self, Game, Stat, write_atomic},
    profile::{self, Retro, Trophy},
    screens::scroll,
    sheet::Flow,
    sounds::Cue,
    ui::{self, AMBER, GREEN, Icon, Kind, gradient, paragraph, text},
    widgets::gauge,
};
use eframe::egui::{Align2, Color32, Id, Painter, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs,
    sync::Arc,
    time::Duration,
};

const DAY: i64 = 86_400;
/// Les jeux commencés dont la liste se lit d'office, pour montrer ce qui est à portée.
const NEAR: usize = 4;

/// Un jeu de la bibliothèque, chez RetroAchievements.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub struct Link {
    /// Zéro : le site ne le connaît pas ; on le redemande au bout d'une semaine.
    pub id: u32,
    pub total: u32,
    day: i64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Feat {
    pub id: u32,
    pub title: String,
    pub about: String,
    pub badge: String,
    pub points: u32,
    /// Sur cent joueurs, ceux qui l'ont.
    pub share: f32,
    /// Passé un endroit du jeu, il ne se gagne plus.
    pub missable: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Which {
    #[default]
    All,
    Left,
    Won,
}

pub struct Page {
    /// Le jeu ouvert ; sans lui, tous les jeux.
    game: Option<String>,
    which: Which,
    /// D'où l'on vient : la fiche de ce jeu, ou un menu.
    sheet: bool,
    tab: Tab,
}

impl Feats {
    /// Tout peut se redemander : la page s'ouvre, ou le compte vient d'être relié.
    pub fn again(&mut self) {
        self.asked.clear();
        self.silent.clear();
    }

    /// Le site ne répond pas, tout court : c'est le jeu zéro.
    pub fn quiet(&mut self, yes: bool) {
        if yes { self.silent.insert(0) } else { self.silent.remove(&0) };
    }
}

#[derive(Default)]
pub struct Feats {
    pub page: Option<Page>,
    lists: HashMap<u32, Arc<Vec<Feat>>>,
    asked: HashSet<u32>,
    silent: HashSet<u32>,
}

/// Ce que le site sait d'une console : ses copies par empreinte, et ses jeux par titre.
#[derive(Default)]
pub struct Site {
    prints: HashMap<String, u32>,
    titles: HashMap<String, u32>,
}

/// Un titre sans casse, accents, ponctuation ni article.
fn bare(title: &str) -> String {
    let title: String = library::fold(title).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    title.split_whitespace().filter(|w| *w != "the").collect()
}

impl Site {
    pub fn learn(&mut self, prints: &Value, titles: &Value) {
        let number = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        self.prints.extend(prints["MD5List"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.to_lowercase(), number(v)?))));
        for (id, title) in titles["Response"].as_object().into_iter().flatten() {
            let (Ok(id), Some(title)) = (id.parse(), title.as_str()) else { continue };
            // Ni les jeux d'amateurs (« ~Hack~ »), ni les listes à part d'un jeu.
            if title.starts_with('~') || title.contains("[Subset") {
                continue;
            }
            title.split(" | ").for_each(|t| _ = self.titles.entry(bare(t)).or_insert(id));
        }
    }

    pub fn find(&self, game: &Game) -> u32 {
        let named = || [&game.title, &game.english].into_iter().map(|t| bare(t)).filter(|t| !t.is_empty()).find_map(|t| self.titles.get(&t));
        // Une empreinte inconnue du site l'est aussi du moteur : sur cette copie, rien ne se débloquerait.
        print(game).map_or_else(named, |p| self.prints.get(&p)).copied().unwrap_or(0)
    }
}

/// L'empreinte de cette copie, celle que calculent les moteurs : la cartouche sans l'en-tête de son copieur, ou le début du
/// disque et le programme qu'il contient.
fn print(game: &Game) -> Option<String> {
    let mut hash = Md5::new();
    if game.engine.id == "dolnative" {
        if !game.inner.is_empty() {
            return None; // dans un zip, le programme est loin : le titre suffit
        }
        disc(&mut *library::open_disc(&game.rom)?, &mut hash)?;
    } else {
        let rom = crate::cartridge::cartridge(game).ok()?;
        hash.update(if rom.starts_with(b"NES\x1a") || rom.starts_with(b"FDS\x1a") { rom.get(16..)? } else { &rom });
    }
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn disc(read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>, hash: &mut Md5) -> Option<()> {
    let be = |b: &[u8], at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
    if read(0x1C, 4)? != [0xC2, 0x33, 0x9F, 0x3D] {
        return None;
    }
    let sizes = read(0x2454, 8)?;
    let head = (0x2460 + u64::from(be(&sizes, 0)) + u64::from(be(&sizes, 4))).min(1 << 20);
    let head = read(0, head as usize)?;
    hash.update(&head);
    let parts = read(be(&head, 0x420).into(), 0xD8)?;
    for i in 0..18 {
        // Le site compte ces places depuis le début du disque, et non du programme : les empreintes de sa liste sont ainsi.
        let (mut at, size) = (u64::from(be(&parts, i * 4)), be(&parts, 0x90 + i * 4));
        // Un programme de GameCube tient dans ses 24 Mo de mémoire.
        if size > 24 << 20 {
            return None;
        }
        let mut left = size as usize;
        while left > 0 {
            let some = read(at, left.min(1 << 20))?;
            hash.update(&some);
            (at, left) = (at + some.len() as u64, left.checked_sub(some.len()).filter(|_| !some.is_empty())?);
        }
    }
    Some(())
}

/// La liste d'un jeu, telle que le site la donne.
fn list(answer: &Value) -> Vec<Feat> {
    let word = |v: &Value, most| plain(v.as_str().unwrap_or_default(), most);
    let all = answer["PatchData"]["Achievements"].as_array().into_iter().flatten();
    // 3 : la liste officielle ; les autres sont à l'essai.
    let feats = all.filter(|a| a["Flags"].as_u64().unwrap_or(3) == 3).filter_map(|a| {
        Some(Feat {
            id: a["ID"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n < profile::FAKE)?,
            title: word(&a["Title"], 80),
            about: word(&a["Description"], 300),
            badge: word(&a["BadgeName"], 10).chars().filter(char::is_ascii_digit).collect(),
            points: a["Points"].as_u64().unwrap_or(0) as u32,
            share: a["Rarity"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0) as f32,
            missable: a["Type"] == "missable",
        })
    });
    feats.collect()
}

/// Note le compte d'un jeu ; rend combien sont neufs. Au premier compte, aucun : ceux gagnés ailleurs avant ne valent rien.
pub fn note(stat: &mut Stat, done: u32, total: u32) -> u32 {
    let fresh = if stat.total > 0 { done.saturating_sub(stat.done) } else { 0 };
    // Le moteur et le site comptent chacun de leur côté : le plus en retard n'efface pas l'autre.
    (stat.done, stat.total) = (stat.done.max(done).min(total), total);
    fresh
}

/// Ceux qui restent, les plus courants d'abord.
fn left<'a>(feats: &'a [Feat], won: &[u32]) -> Vec<&'a Feat> {
    let mut left: Vec<&Feat> = feats.iter().filter(|f| !won.contains(&f.id)).collect();
    left.sort_by(|a, b| b.share.total_cmp(&a.share));
    left
}

fn share(of: f32) -> String {
    let n = if of < 1.0 { "< 1".to_string() } else { format!("{of:.0}") };
    tr!("{0} % des joueurs", n)
}

fn bar(p: &Painter, r: Rect, part: f32, color: Color32, track: Color32) {
    let round = r.height() / 2.0;
    p.rect_filled(r, round, track);
    if part > 0.0 {
        p.rect_filled(r.with_max_x(r.left() + (r.width() * part.min(1.0)).max(r.height())), round, color);
    }
}

fn tick(p: &Painter, c: Pos2) {
    p.circle_filled(c, 9.0, GREEN);
    p.line(vec![c + vec2(-4.0, 0.5), c + vec2(-1.0, 3.5), c + vec2(4.0, -3.0)], Stroke::new(2.0, Color32::WHITE));
}

/// Une ligne de la page : le jeu, son numéro chez RetroAchievements, et son compte.
struct Row<'a> {
    game: &'a Game,
    id: u32,
    done: u32,
    total: u32,
    last: i64,
}

impl App {
    /// `game` : sa liste, depuis sa fiche. Sinon tous les jeux.
    pub fn open_feats(&mut self, game: Option<&Game>) {
        let tab = self.tab;
        if tab != Tab::Games {
            self.switch(Tab::Games);
        }
        self.sheet = None;
        self.feats.again();
        self.feats.page = Some(Page { game: game.map(|g| g.key.clone()), which: Which::default(), sheet: game.is_some(), tab });
        self.ux.refocus = Some(Id::unique("retour succès"));
        self.refresh_trophies(None);
    }

    pub fn close_feats(&mut self) -> bool {
        let Some(page) = &mut self.feats.page else { return false };
        if page.sheet {
            let key = page.game.take();
            self.feats.page = None;
            if let Some(game) = self.games.clone().iter().find(|g| Some(&g.key) == key.as_ref()) {
                self.open_sheet(game);
            }
        } else if let Some(key) = page.game.take() {
            self.ux.refocus = Some(Id::unique(("succès de", key)));
        } else {
            let tab = page.tab;
            self.feats.page = None;
            if tab != Tab::Games {
                self.switch(tab);
                if tab == Tab::Friends {
                    self.open_profile(self.social.id());
                    self.ux.refocus = Some(Id::unique("tous mes succès"));
                }
            } else {
                self.ux.refocus = Some(Id::unique(("action", tr!("Succès"))));
            }
        }
        true
    }

    fn want_feats(&mut self, id: u32) {
        if id == 0 || !self.feats.asked.insert(id) {
            return;
        }
        let (http, account, send) = (self.http.clone(), self.cfg.retro.clone(), self.remote());
        let file = self.dir.join("succes").join(format!("{id}.json"));
        self.rt.spawn(async move {
            let kept = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Vec<Feat>>(&b).ok());
            let young = fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(7 * DAY as u64)));
            let enough = kept.is_some() && young;
            if kept.is_some() {
                send(Event::Feats { user: account.user.clone(), id, list: kept, won: None });
            }
            if !account.linked() {
                return;
            }
            let game = id.to_string();
            let won = if account.won(id).is_none() { account.ask(&http, "unlocks", &[("g", &game), ("h", "0")]).await.map(|a| profile::unlocks(&a)) } else { None };
            let list = if enough { None } else { account.ask(&http, "patch", &[("g", &game)]).await.map(|a| list(&a)) };
            if let Some(bytes) = list.as_ref().and_then(|l| serde_json::to_vec(l).ok()) {
                // Sans cette copie, la liste sera redemandée : rien n'est perdu.
                let _ = fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|()| write_atomic(&file, &bytes));
            }
            send(Event::Feats { user: account.user, id, list, won });
        });
    }

    pub fn feats_read(&mut self, user: &str, id: u32, list: Option<Vec<Feat>>, won: Option<Vec<u32>>) {
        if user != self.cfg.retro.user {
            return; // relié à un autre compte entre-temps
        }
        match list {
            Some(list) => _ = self.feats.lists.insert(id, Arc::new(list)),
            None if !self.feats.lists.contains_key(&id) || (won.is_none() && self.cfg.retro.won(id).is_none()) => _ = self.feats.silent.insert(id),
            None => {}
        }
        if let Some(won) = won {
            self.cfg.retro.learn(id, won);
            self.save();
        }
    }

    /// Le compte de chaque jeu, d'après le site ; les neufs valent leur XP, comme ceux qu'annonce un moteur.
    pub fn count_feats(&mut self) {
        // Deux copies du même jeu comptent ensemble, une fois : celle que le moteur a déjà comptée l'emporte.
        let mut fresh = HashMap::<u32, u32>::new();
        let mut seen = HashSet::new();
        for game in self.games.iter().filter(|g| seen.insert(&g.key)) {
            if let Some(link) = self.cfg.retro.games.get(&game.key).filter(|l| l.total > 0) {
                let done = self.cfg.retro.count(link.id);
                let new = note(self.cfg.stats.entry(game.key.clone()).or_default(), done, link.total);
                fresh.entry(link.id).and_modify(|n| *n = new.min(*n)).or_insert(new);
            }
        }
        let fresh = fresh.values().sum();
        if fresh > 0 {
            self.pass_success(fresh);
        }
    }

    /// Ses propres succès, tout juste gagnés : leur image, et un jeu fini le dit.
    pub fn rejoice(&mut self, won: &[Trophy]) {
        // Pendant la partie, le jeu fait déjà sa fête : ici, l'annonce attend en silence.
        if !won.is_empty() && self.running.is_none() {
            self.sound(Cue::Trophy);
        }
        for (game, won) in profile::by_game(won) {
            let words = match won[..] {
                [t] => format!("{}\n{game}  ·  {}", tr!("Succès débloqué : {0}", t.title), tr!("{0} pts", t.points)),
                _ => tr!("{0} succès débloqués dans {1}", won.len(), game),
            };
            self.toast(words);
            if let (Some(notice), Some(t)) = (self.toasts.last_mut(), won.first()) {
                notice.badge = Some(t.badge.clone());
            }
        }
    }

    fn feat_rows<'a>(&self, games: &'a [Game]) -> Vec<Row<'a>> {
        let mut seen = HashSet::new();
        let rows = games.iter().filter(|g| profile::earns(g.engine.id) && seen.insert(&g.key)).map(|game| {
            let (link, stat) = (self.cfg.retro.games.get(&game.key).copied().unwrap_or_default(), self.cfg.stats.get(&game.key).copied().unwrap_or_default());
            let total = if link.total > 0 { link.total } else { stat.total };
            Row { game, id: link.id, done: stat.done.min(total), total, last: stat.last }
        });
        let mut rows: Vec<Row> = rows.filter(|r| r.total > 0).collect();
        rows.sort_by_key(|r| Reverse((r.last, r.done)));
        rows
    }

    pub fn feats_screen(&mut self, ui: &mut Ui, area: Rect) {
        let games = self.games.clone();
        self.ux.first.get_or_insert(Id::unique("retour succès"));
        let open = self.feats.page.as_ref().and_then(|p| p.game.clone());
        match open.and_then(|key| games.iter().find(|g| g.key == key)) {
            Some(game) => self.feats_of(ui, area, game),
            None => self.feats_all(ui, area, &games),
        }
    }

    fn feats_back(&mut self, ui: &Ui, area: Rect) {
        let r = Rect::from_min_size(pos2(area.right() - 146.0, area.top() + 22.0), vec2(118.0, 42.0));
        if self.ux.button(ui, r, Id::unique("retour succès"), tr!("Retour"), Kind::Plain) {
            self.back();
        }
    }

    fn feats_all(&mut self, ui: &mut Ui, area: Rect, games: &[Game]) {
        let pal = self.ux.pal;
        text(ui.painter(), area.min + vec2(28.0, 26.0), Align2::LEFT_TOP, tr!("Succès"), 26.0, true, pal.text, area.width() - 200.0);
        self.feats_back(ui, area);
        let rows = self.feat_rows(games);
        let begun = || rows.iter().filter(|r| r.done > 0);
        // Une liste après l'autre s'il en manque : le site n'est pas à nous.
        let near: Vec<&Row> = begun().filter(|r| r.done < r.total && r.id > 0).take(NEAR).collect();
        near.iter().for_each(|r| self.want_feats(r.id));
        let mut open = None;
        scroll(ui, area.with_min_y(area.top() + 70.0), "succès", |ui, space| {
            let mut at = space.min;
            let heading = |ui: &Ui, at: &mut Pos2, words: &str, note: &str| {
                let r = text(ui.painter(), *at + vec2(4.0, 0.0), Align2::LEFT_TOP, words, 18.0, true, pal.text, space.width() * 0.5);
                text(ui.painter(), pos2(r.right() + 14.0, r.center().y), Align2::LEFT_CENTER, note, 13.0, false, pal.muted, space.right() - r.right() - 18.0);
                at.y += 34.0;
            };
            if !self.cfg.retro.linked() {
                self.retro_link(ui, &mut at, space.width());
                at.y += 6.0;
            }
            if !rows.is_empty() {
                let (won, all) = rows.iter().fold((0, 0), |(d, t), r| (d + r.done, t + r.total));
                let full = rows.iter().filter(|r| r.done >= r.total).count();
                let figures = [
                    (won.to_string(), tr!("succès débloqués sur {0}", all), AMBER),
                    (begun().count().to_string(), tr!("jeux commencés sur {0}", rows.len()), pal.second),
                    (full.to_string(), tr!("jeux finis à 100 %").to_string(), GREEN),
                ];
                let w = (space.width() - 24.0) / 3.0;
                for (i, (big, small, color)) in figures.iter().enumerate() {
                    let r = Rect::from_min_size(at + vec2(i as f32 * (w + 12.0), 0.0), vec2(w, 78.0));
                    let p = ui.painter();
                    gradient(p, r, 18.0, [pal.plate[0].lerp_to_gamma(*color, 0.2), pal.plate[1].lerp_to_gamma(*color, 0.05)]);
                    text(p, r.left_center() + vec2(20.0, -12.0), Align2::LEFT_CENTER, big, 28.0, true, pal.text, w - 40.0);
                    text(p, r.left_center() + vec2(20.0, 20.0), Align2::LEFT_CENTER, small, 13.0, false, pal.muted, w - 30.0);
                }
                at.y += 98.0;
            }
            // Le plus courant de ceux qui restent, dans chacun des derniers jeux.
            let easy: Vec<(&Row, Feat)> = near.iter().filter_map(|r| {
                let (feats, won) = (self.feats.lists.get(&r.id)?, self.cfg.retro.won(r.id)?);
                Some((*r, (*left(feats, &won).first()?).clone()))
            }).collect();
            if !easy.is_empty() {
                heading(ui, &mut at, tr!("À ta portée"), tr!("celui que le plus de joueurs ont déjà, dans tes derniers jeux"));
                for (row, feat) in &easy {
                    let r = Rect::from_min_size(at, vec2(space.width(), 66.0));
                    if self.feat_row(ui, r, Id::unique(("à portée", &row.game.key)), feat, false, Some(&row.game.title), None) {
                        open = Some(row.game.key.clone());
                    }
                    at.y += 74.0;
                }
                at.y += 14.0;
            }
            let part = |keep: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| keep(r)).collect::<Vec<_>>();
            let parts = [(tr!("Commencés"), part(&|r| r.done > 0 && r.done < r.total)), (tr!("Finis à 100 %"), part(&|r| r.done >= r.total)), (tr!("À commencer"), part(&|r| r.done == 0))];
            let across = if space.width() > 820.0 { 2 } else { 1 };
            let w = (space.width() - 12.0 * (across - 1) as f32) / across as f32;
            for (name, part) in parts.iter().filter(|(_, part)| !part.is_empty()) {
                heading(ui, &mut at, name, &part.len().to_string());
                for (i, row) in part.iter().enumerate() {
                    let r = Rect::from_min_size(at + vec2((i % across) as f32 * (w + 12.0), (i / across) as f32 * 86.0), vec2(w, 74.0));
                    if self.feat_game(ui, r, row) {
                        open = Some(row.game.key.clone());
                    }
                }
                at.y += part.len().div_ceil(across) as f32 * 86.0 + 14.0;
            }
            let earning: HashSet<&str> = games.iter().filter(|g| profile::earns(g.engine.id)).map(|g| g.key.as_str()).collect();
            let without = earning.iter().filter(|key| self.cfg.retro.games.get(**key).is_some_and(|l| l.total == 0)).count();
            let waiting = earning.iter().any(|key| !self.cfg.retro.games.contains_key(*key));
            let words = match (self.cfg.retro.linked(), earning.len()) {
                (_, 0) => tr!("Les succès existent pour les jeux GameCube, Super Nintendo, NES, Game Boy, Master System et Mega Drive. Ajoute un de ces jeux à ta bibliothèque.").into(),
                (true, _) if waiting && self.feats.silent.contains(&0) => tr!("RetroAchievements ne répond pas").into(),
                (true, _) if waiting => tr!("Recherche de tes jeux sur RetroAchievements…").into(),
                (true, _) if without > 0 => tr!("{0} de tes jeux n'ont pas de succès sur RetroAchievements, ou pas dans cette version : le site connaît surtout les versions américaines.", without),
                _ => String::new(),
            };
            if !words.is_empty() {
                at.y = paragraph(ui.painter(), at + vec2(4.0, 0.0), &words, 14.0, false, pal.muted, space.width() - 8.0, 3).bottom() + 10.0;
            }
            ui.allocate_space(vec2(1.0, at.y - space.top() + 8.0));
        });
        if let Some(key) = open {
            if let Some(page) = &mut self.feats.page {
                (page.game, page.which) = (Some(key), Which::default());
            }
            self.ux.refocus = Some(Id::unique("retour succès"));
        }
    }

    /// Un jeu et son avancement.
    fn feat_game(&mut self, ui: &Ui, r: Rect, row: &Row) -> bool {
        let pal = self.ux.pal;
        let resp = self.ux.hit(ui, r, Id::unique(("succès de", &row.game.key)), &format!("{}  ·  {}/{}", row.game.title, row.done, row.total));
        if ui.is_rect_visible(r.expand(120.0)) {
            let p = ui.painter().clone();
            gradient(&p, r, 18.0, pal.plate);
            let art = Rect::from_center_size(r.left_center() + vec2(43.0, 0.0), Vec2::splat(56.0));
            self.artwork(&p, art, 10.0, row.game);
            let (part, full) = (row.done as f32 / row.total as f32, row.done >= row.total);
            let (left, room) = (art.right() + 16.0, r.right() - art.right() - 36.0);
            text(&p, pos2(left, r.center().y - 14.0), Align2::LEFT_CENTER, &row.game.title, 15.0, true, pal.text, room - 96.0);
            let count = text(&p, pos2(r.right() - 20.0, r.center().y - 14.0), Align2::RIGHT_CENTER, &format!("{} / {}", row.done, row.total), 14.0, true, if full { pal.ink(GREEN) } else { pal.muted }, 90.0);
            if full {
                ui::icon(&p, pos2(count.left() - 14.0, count.center().y), 8.0, Icon::Star, AMBER);
            }
            bar(&p, Rect::from_min_size(pos2(left, r.center().y + 10.0), vec2(room, 9.0)), part, if full { GREEN } else { pal.accent }, pal.text.gamma_multiply(0.12));
        }
        if resp.has_focus() {
            self.ux.ring(ui, r, 18.0);
        }
        resp.clicked()
    }

    fn feats_of(&mut self, ui: &mut Ui, area: Rect, game: &Game) {
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let (link, stat) = (self.cfg.retro.games.get(&game.key).copied().unwrap_or_default(), self.cfg.stats.get(&game.key).copied().unwrap_or_default());
        self.want_feats(link.id);
        let won = self.cfg.retro.won(link.id);
        let feats = self.feats.lists.get(&link.id).cloned().filter(|_| self.cfg.retro.linked() && link.id > 0 && won.is_some());
        let won = won.unwrap_or_default();
        let (done, total) = match &feats {
            Some(f) => (f.iter().filter(|f| won.contains(&f.id)).count() as u32, f.len() as u32),
            None => (stat.done, stat.total),
        };

        let art = Rect::from_min_size(area.min + vec2(26.0, 20.0), Vec2::splat(76.0));
        self.artwork(&p, art, 12.0, game);
        let (x, room) = (art.right() + 18.0, area.width() - 400.0);
        text(&p, pos2(x, art.top() + 20.0), Align2::LEFT_CENTER, &game.title, 23.0, true, pal.text, room);
        if total > 0 {
            let points = |all: bool| feats.iter().flat_map(|f| f.iter()).filter(|f| all || won.contains(&f.id)).map(|f| f.points).fold(0, u32::saturating_add);
            let mut line = tr!("{0}/{1} succès", done, total);
            if feats.is_some() {
                line += &format!("  ·  {}", tr!("{0} pts", format!("{}/{}", points(false), points(true))));
            }
            text(&p, pos2(x, art.top() + 52.0), Align2::LEFT_CENTER, &line, 15.0, false, pal.muted, room);
            let (c, part) = (pos2(area.right() - 212.0, art.center().y), done as f32 / total as f32);
            gauge(&p, c, 31.0, part, 7.0, if done >= total { GREEN } else { pal.accent }, pal.text.gamma_multiply(0.12));
            // Jamais 100 % tant qu'il en manque un.
            text(&p, c, Align2::CENTER_CENTER, &format!("{} %", (part * 100.0).floor()), 14.0, true, pal.text, 56.0);
        }
        self.feats_back(ui, area);

        let body = area.with_min_y(art.bottom() + 8.0);
        let Some(feats) = feats.filter(|f| !f.is_empty()) else {
            let mut at = body.min + vec2(28.0, 18.0);
            if !self.cfg.retro.linked() {
                return self.retro_link(ui, &mut at, body.width() - 56.0);
            }
            let known = self.cfg.retro.games.contains_key(&game.key);
            let words = if known && link.total == 0 {
                tr!("RetroAchievements n'a pas de succès pour ce jeu, ou ne reconnaît pas cette version.")
            } else if self.feats.silent.contains(&link.id) {
                tr!("RetroAchievements ne répond pas")
            } else {
                "…"
            };
            paragraph(&p, at, words, 15.0, false, pal.muted, body.width() - 56.0, 4);
            return;
        };

        let which = self.feats.page.as_ref().map_or(Which::All, |p| p.which);
        let mut flow = Flow { at: body.min + vec2(26.0, 10.0), left: body.left() + 26.0, width: body.width() - 52.0 };
        for (n, (w, name, count)) in [(Which::All, tr!("Tous"), total), (Which::Left, tr!("À débloquer"), total - done), (Which::Won, tr!("Débloqués"), done)].into_iter().enumerate() {
            let kind = if w == which { Kind::Primary } else { Kind::Plain };
            if flow.button(self, ui, Id::unique(("succès montrés", n)), &format!("{name}  {count}"), kind)
                && let Some(page) = &mut self.feats.page
            {
                page.which = w;
            }
        }
        let shown: Vec<&Feat> = match which {
            Which::All => feats.iter().collect(),
            Which::Left => left(&feats, &won),
            Which::Won => feats.iter().filter(|f| won.contains(&f.id)).collect(),
        };
        if which == Which::Left {
            text(&p, pos2(body.right() - 28.0, flow.at.y + 21.0), Align2::RIGHT_CENTER, tr!("Les plus courants d'abord"), 13.0, false, pal.muted, (body.right() - flow.at.x - 40.0).max(0.0));
        }
        let trophies = self.cfg.retro.trophies.clone();
        scroll(ui, body.with_min_y(flow.at.y + 46.0), &format!("succès {} {}", game.key, which as u8), |ui, space| {
            if shown.is_empty() {
                let words = if which == Which::Left { tr!("Tu les as tous. Bravo !") } else { tr!("Aucun succès pour l'instant") };
                text(ui.painter(), space.center_top() + vec2(0.0, 60.0), Align2::CENTER_CENTER, words, 18.0, true, pal.text, space.width());
            }
            for (i, feat) in shown.iter().enumerate() {
                let r = Rect::from_min_size(space.min + vec2(0.0, i as f32 * 74.0), vec2(space.width(), 66.0));
                let got = won.contains(&feat.id);
                // Le site ne donne pas les dates : seules celles que Decompii a vues sont connues.
                let day = trophies.iter().find(|t| got && t.at > 0 && t.badge == feat.badge && t.title == feat.title).map(|t| t.at);
                self.feat_row(ui, r, Id::unique(("succès", feat.id)), feat, got, None, day);
            }
            ui.allocate_space(vec2(1.0, shown.len() as f32 * 74.0 + 8.0));
        });
    }

    /// Un succès, gagné ou non ; `of` : son jeu, quand la liste en mêle plusieurs.
    fn feat_row(&mut self, ui: &Ui, r: Rect, id: Id, feat: &Feat, won: bool, of: Option<&str>, day: Option<i64>) -> bool {
        // Atteignable au curseur : à la manette, c'est ainsi qu'on descend la liste.
        let resp = self.ux.hit(ui, r, id, &feat.title);
        // Loin sous l'écran, son image attend qu'on y arrive.
        if !ui.is_rect_visible(r.expand(200.0)) {
            return resp.clicked();
        }
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        gradient(&p, r, 18.0, if won { [pal.plate[0].lerp_to_gamma(GREEN, 0.14), pal.plate[1].lerp_to_gamma(GREEN, 0.04)] } else { pal.plate });
        let art = Rect::from_center_size(r.left_center() + vec2(42.0, 0.0), Vec2::splat(48.0));
        self.draw_badge(&p, art, &if won { feat.badge.clone() } else { format!("{}_lock", feat.badge) });
        if won {
            tick(&p, art.right_bottom() - vec2(3.0, 3.0));
        }
        let (left, room) = (art.right() + 16.0, r.width() - 84.0 - 170.0);
        let tag = tr!("peut se rater");
        let name = text(&p, pos2(left, r.center().y - 12.0), Align2::LEFT_CENTER, &feat.title, 15.0, true, pal.text, if feat.missable { room - 110.0 } else { room });
        if feat.missable && !won {
            text(&p, pos2(name.right() + 10.0, name.center().y), Align2::LEFT_CENTER, tag, 12.0, true, pal.ink(AMBER), 104.0);
        }
        let about = of.map_or_else(|| feat.about.clone(), |game| format!("{game}  ·  {}", feat.about));
        text(&p, pos2(left, r.center().y + 12.0), Align2::LEFT_CENTER, &about, 13.0, false, pal.muted, room);
        text(&p, r.right_center() + vec2(-18.0, -12.0), Align2::RIGHT_CENTER, &tr!("{0} pts", feat.points), 15.0, true, pal.ink(pal.accent), 140.0);
        let side = day.map_or_else(|| if feat.share > 0.0 { share(feat.share) } else { String::new() }, when);
        text(&p, r.right_center() + vec2(-18.0, 12.0), Align2::RIGHT_CENTER, &side, 12.5, false, if day.is_none() && feat.share <= 5.0 { pal.ink(AMBER) } else { pal.muted }, 150.0);
        if resp.has_focus() {
            self.ux.ring(ui, r, 18.0);
        }
        resp.clicked()
    }
}

/// Reconnaît ces jeux et met les totaux à jour. `None` : le site n'a pas répondu, on redemandera.
pub async fn recognise(http: &reqwest::Client, account: &Retro, games: Vec<Game>, consoles: &[u32]) -> Option<Vec<(String, Link)>> {
    let day = chrono::Utc::now().timestamp() / DAY;
    let unknown: Vec<Game> = games.into_iter().filter(|g| account.games.get(&g.key).is_none_or(|l| l.id == 0 && l.day + 7 <= day)).collect();
    if unknown.is_empty() {
        return Some(vec![]);
    }
    let mut site = Site::default();
    for console in consoles.iter().filter(|c| unknown.iter().any(|g| profile::consoles(g.engine.id).contains(c))) {
        let console = console.to_string();
        let (prints, titles) = (account.ask(http, "hashlibrary", &[("c", &console)]).await?, account.ask(http, "gameslist", &[("c", &console)]).await?);
        site.learn(&prints, &titles);
    }
    tokio::task::spawn_blocking(move || unknown.into_iter().map(|g| (g.key.clone(), Link { id: site.find(&g), total: 0, day })).collect()).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn the_official_list_is_read_and_the_easiest_comes_first() {
        let feats = list(&json(r#"{"PatchData":{"Achievements":[
            {"ID":1,"Title":"Rare","Description":"d","Flags":3,"Points":25,"BadgeName":"00234","Rarity":0.4,"Type":"missable"},
            {"ID":2,"Title":"Courant","Flags":3,"Points":5,"BadgeName":"../x","Rarity":81.5,"Type":"progression"},
            {"ID":3,"Title":"À l'essai","Flags":5},{"ID":101000001,"Title":"Avertissement","Flags":3},{"ID":4,"Title":"Moyen","Rarity":30}]}}"#));
        assert_eq!(feats.iter().map(|f| f.id).collect::<Vec<_>>(), [1, 2, 4]);
        assert!(feats[0].missable && !feats[1].missable && feats[1].badge.is_empty() && feats[0].badge == "00234");
        assert_eq!(left(&feats, &[4]).iter().map(|f| f.id).collect::<Vec<_>>(), [2, 1]);
        assert!(share(0.4).starts_with("< 1 ") && share(81.5).starts_with("82 "));
    }

    #[test]
    fn a_success_counts_once_whoever_tells_it() {
        let mut stat = Stat::default();
        assert_eq!(note(&mut stat, 12, 52), 0, "ceux d'avant ne valent rien");
        assert_eq!((note(&mut stat, 14, 52), note(&mut stat, 13, 52), note(&mut stat, 14, 52)), (2, 0, 0));
        assert_eq!((stat.done, stat.total), (14, 52));
    }

    #[test]
    fn a_copy_is_known_by_its_print_then_by_its_title() {
        let dir = std::env::temp_dir().join(format!("decompii-succes-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Zelda (Europe).nes"), [&b"NES\x1a"[..], &[0; 12], b"abc"].concat()).unwrap();
        let nes = library::identify(&dir.join("Zelda (Europe).nes")).unwrap();
        // « abc », sans l'en-tête : l'exemple de la norme MD5.
        assert_eq!(print(&nes).as_deref(), Some("900150983cd24fb0d6963f7d28e17f72"));
        let mut site = Site::default();
        site.learn(&json(r#"{"MD5List":{"900150983CD24FB0D6963F7D28E17F72":7}}"#), &json(r#"{"Response":{"8":"Zelda","9":"~Hack~ Zelda","10":"Zelda [Subset - Bonus]"}}"#));
        assert_eq!(site.find(&nes), 7);
        site.prints.clear();
        assert_eq!(site.find(&nes), 0, "une autre version : le moteur n'y débloquerait rien");
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(site.find(&nes), 8, "illisible : son titre");
        site.learn(&Value::Null, &json(r#"{"Response":{"11":"Pokémon Emerald | Pocket Monsters: Emerald","12":"The Legend of Zelda: Four Swords"}}"#));
        assert_eq!((site.titles[&bare("Pocket Monsters - Emerald")], site.titles[&bare("Legend of Zelda, The - Four Swords")]), (11, 12));
    }

    #[test]
    fn a_disc_is_known_by_its_start_and_its_program() {
        let mut bytes = vec![0u8; 0x4000];
        bytes[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        let mut put = |at: usize, v: u32| bytes[at..at + 4].copy_from_slice(&v.to_be_bytes());
        // Un chargeur de 0x40 octets ; un programme en 0x3000, dont un seul morceau, de 0x10 octets, en 0x3100.
        [(0x2454, 0x40), (0x420, 0x3000), (0x3000, 0x3100), (0x3090, 0x10)].into_iter().for_each(|(at, v)| put(at, v));
        bytes[0x3100..0x3110].fill(9);
        let print = |bytes: &[u8]| {
            let mut hash = Md5::new();
            disc(&mut |at, n| bytes.get(at as usize..at as usize + n).map(<[u8]>::to_vec), &mut hash).map(|()| hash.finalize())
        };
        assert_eq!(print(&bytes), Some(Md5::digest([&bytes[..0x24A0], &[9; 16]].concat())));
        assert!(print(&[0; 0x4000]).is_none());
    }

    /// `DISQUES="a.rvz;b.iso" LISTE=hashlibrary.json cargo test real_copies -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_copies_are_known_to_the_site() {
        let list = json(&fs::read_to_string(std::env::var("LISTE").unwrap()).unwrap());
        for path in std::env::var("DISQUES").unwrap().split(';') {
            let print = library::identify(path.as_ref()).and_then(|g| print(&g));
            println!("{path}\n   {print:?} {}", print.as_ref().map_or(&Value::Null, |p| &list["MD5List"][p]));
        }
    }
}
