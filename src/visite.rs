//! Visiter l'accueil d'un ami : on frappe, sa porte s'ouvre, et Decompii porte son thème, ses cases et ses jeux jusqu'au
//! départ. Il arrive droit de chez lui, sans serveur, et seulement s'il a ouvert sa porte.
use crate::{
    App, Event, Tab,
    engines::{ENGINES, STEAM},
    gacha::Badge,
    essai::{BAND, ease},
    friends::{EndpointId, clean},
    library::{Game, Stat},
    perso::{self, Kept, VISIT},
    sounds::Cue,
    ui::{self, Kind, text},
};
use eframe::egui::{Align2, Color32, Context, Id, Key, Order, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

/// Ce qu'un accueil envoie d'images au plus ; les dernières restent chez lui.
const ROOM: u64 = 24 << 20;
/// Bien plus de jeux que n'en a un joueur.
const MANY: usize = 5000;

/// Ce que la porte ouverte laisse voir ; l'archive n'est faite que si quelqu'un vient.
pub struct Door {
    home: PathBuf,
    kept: Kept,
    games: Arc<Vec<Game>>,
    stats: BTreeMap<String, Stat>,
    liked: BTreeSet<String>,
    badges: BTreeMap<usize, Badge>,
}

/// Un jeu tel qu'un ami le voit : ni son fichier, ni son dossier.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Shown {
    key: String,
    title: String,
    engine: String,
    code: String,
    cover: String,
    liked: bool,
    stat: Option<Stat>,
}

/// Ce qui accompagne l'accueil dans l'archive : ses jeux, et les badges posés dessus.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Luggage {
    games: Vec<Shown>,
    badges: BTreeMap<usize, Badge>,
}

/// Un accueil reçu, ses images déjà rangées dans leur dossier.
pub struct Arrival {
    kept: Kept,
    pub games: Vec<Game>,
    stats: BTreeMap<String, Stat>,
    liked: BTreeSet<String>,
    badges: BTreeMap<usize, Badge>,
}

impl Door {
    /// Vide si l'archive ne se fait pas : l'ami trouve alors porte close.
    pub fn pack(&self) -> Vec<u8> {
        let hidden = |g: &&Game| !self.kept.style.hidden.iter().any(|k| k.strip_prefix("jeu:") == Some(&g.key));
        let games = self.games.iter().filter(hidden).take(MANY).map(|g| Shown {
            key: g.key.clone(),
            title: g.title.clone(),
            engine: g.engine.id.into(),
            code: g.code.clone(),
            // Celle d'un jeu Steam est parfois un fichier d'ici : l'ami la retrouve par le numéro du jeu.
            cover: if g.engine.is_steam() { String::new() } else { g.cover.clone() },
            liked: self.liked.contains(&g.key),
            stat: self.stats.get(&g.key).copied(),
        }).collect();
        let stuck = |n: &usize| self.kept.style.pieces.iter().any(|p| p.what == perso::What::Badge && p.text.parse() == Ok(*n));
        let luggage = Luggage { games, badges: self.badges.iter().filter(|(n, _)| stuck(n)).map(|(n, b)| (*n, *b)).collect() };
        let pack = || perso::pack_home(Cursor::new(vec![]), &self.home, &self.kept, Some(&serde_json::to_vec(&luggage).ok()?), ROOM).ok();
        pack().map(Cursor::into_inner).unwrap_or_default()
    }
}

/// Lit l'accueil d'un ami dans `home`, vidé d'abord. Tout vient d'une autre machine : rien n'est cru sur parole.
pub fn unpack(bytes: Vec<u8>, home: &Path) -> Result<Arrival, String> {
    let _ = fs::remove_dir_all(home);
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let (kept, luggage) = perso::unpack_home(Cursor::new(bytes), home)?;
    let Luggage { games: shown, badges } = serde_json::from_slice(&luggage).map_err(|e| e.to_string())?;
    let (mut games, mut stats, mut liked) = (vec![], BTreeMap::new(), BTreeSet::new());
    for s in shown.into_iter().take(MANY) {
        let Some(engine) = ENGINES.iter().chain([&STEAM]).find(|e| e.id == s.engine) else { continue };
        if s.key.is_empty() || s.key.len() > 300 {
            continue;
        }
        let cover = match s.key.strip_prefix("steam:") {
            Some(n) if engine.is_steam() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{n}/library_600x900.jpg"),
            _ if engine.is_steam() || s.cover.len() > 300 => String::new(),
            _ => s.cover,
        };
        let code = Some(s.code).filter(|c| c.len() < 40 && c.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or_default();
        let title = clean(&s.title, 80);
        stats.extend(s.stat.map(|stat| (s.key.clone(), stat)));
        if s.liked {
            liked.insert(s.key.clone());
        }
        games.push(Game { key: s.key, english: title.clone(), title, engine, rom: PathBuf::new(), inner: String::new(), code, cover, encrypted: false, packed: false });
    }
    Ok(Arrival { kept, games, stats, liked, badges })
}

/// Chez qui l'on est. Ses jeux ne prennent la place des nôtres que le temps de dessiner l'accueil.
pub struct Host {
    id: EndpointId,
    name: String,
    look: Option<String>,
    games: Arc<Vec<Game>>,
    stats: BTreeMap<String, Stat>,
    liked: BTreeSet<String>,
    badges: BTreeMap<usize, Badge>,
    inside: bool,
}

impl Host {
    pub fn id(&self) -> EndpointId {
        self.id
    }
}

/// Devant sa porte : fermée tant que l'accueil n'est pas là, puis elle s'ouvre.
pub struct Threshold {
    id: EndpointId,
    name: String,
    look: Option<String>,
    /// Les couleurs de la porte : celles du visiteur quand il a frappé.
    pal: ui::Pal,
    at: Instant,
    opened: Option<Instant>,
    guest: Option<Box<Arrival>>,
}

impl Threshold {
    pub fn open(&self) -> bool {
        self.opened.is_some()
    }
}

/// On frappe trois coups avant d'entrer ; puis la porte tourne, et l'on passe.
const KNOCKS: [f32; 3] = [0.30, 0.52, 0.74];
const PATIENT: f32 = 1.25;
const THROUGH: f32 = 1.5;

impl App {
    pub fn visiting(&self) -> bool {
        self.trial.as_ref().is_some_and(|t| t.host.is_some())
    }

    /// Met à jour ce que la porte laisse voir. À appeler quand le joueur a son propre accueil.
    pub fn hang_door(&self) {
        let door = self.cfg.door.then(|| {
            let mut kept = self.kept();
            perso::tame(&mut kept.style);
            let stats = if self.cfg.share { self.cfg.stats.clone() } else { BTreeMap::new() };
            Door { home: self.look_dir(), kept, games: self.games.clone(), stats, liked: self.cfg.favourites.clone(), badges: self.cfg.pass.badges.clone() }
        });
        self.social.hang(door);
    }

    pub fn toggle_door(&mut self) {
        self.cfg.door = !self.cfg.door;
        self.save();
        self.tell_friends();
        self.sound(Cue::Door(self.cfg.door));
        self.toast(if self.cfg.door { tr!("Ta porte est ouverte : tes amis voient ton accueil, ses images et les titres de tes jeux") } else { tr!("Ta porte est fermée") });
    }

    /// Depuis l'annonce de celui qui a frappé : la porte s'ouvre, et il l'apprend.
    pub fn open_door(&mut self, id: EndpointId) {
        if !self.cfg.door {
            self.toggle_door();
        }
        self.reply(id, tr!("Ma porte est ouverte, entre !"));
    }

    /// Frappe chez un ami ; la réponse revient par `visited`.
    pub fn knock(&mut self, id: EndpointId) {
        if self.door.is_some() {
            return;
        }
        let Some((_, f)) = self.social.friends().into_iter().find(|(i, _)| *i == id) else { return };
        self.sound(Cue::Door(false));
        self.door = Some(Threshold { id, name: f.name, look: f.mii, pal: self.ux.pal, at: Instant::now(), opened: None, guest: None });
        let (asked, home) = (self.social.visit(id), perso::home_dir(&self.dir, VISIT));
        self.background(async move {
            let got = match asked.await {
                None => Err(None),
                Some(bytes) if bytes.is_empty() => Err(Some(String::new())),
                Some(bytes) => tokio::task::spawn_blocking(move || unpack(bytes, &home)).await.map_err(|e| e.to_string()).flatten().map_err(Some),
            };
            Some(Event::Visited(id, got.map(Box::new)))
        });
    }

    /// `Err(None)` : il n'est pas joignable ; vide : sa porte est fermée.
    pub fn visited(&mut self, id: EndpointId, got: Result<Box<Arrival>, Option<String>>) {
        let Some(door) = self.door.as_mut().filter(|d| d.id == id) else { return }; // reparti entre-temps
        let name = door.name.clone();
        match got {
            Ok(guest) => door.guest = Some(guest),
            Err(why) => {
                self.door = None;
                self.ux.refocus = Some(Id::unique(("visiter", &id)));
                self.toast(match why {
                    None => tr!("{0} n'est pas joignable", name),
                    Some(e) if e.is_empty() => tr!("La porte de {0} est fermée : ta visite est annoncée", name),
                    Some(e) => tr!("Accueil illisible : {0}", e),
                });
            }
        }
    }

    fn enter(&mut self, id: EndpointId, name: String, look: Option<String>, guest: Arrival) {
        self.drop_trial();
        let Arrival { kept, games, stats, liked, badges } = guest;
        // Un jeu que l'on a aussi garde sa copie d'ici : son icône et sa jaquette sont déjà là.
        let games = games.into_iter().map(|g| self.games.iter().find(|m| m.key == g.key).cloned().unwrap_or(g)).collect();
        let (mut style, mine) = (kept.style, &self.cfg.style);
        // Le confort reste celui du visiteur.
        (style.sounds, style.loud, style.music, style.still, style.size, style.follow) = (mine.sounds, mine.loud, mine.music, mine.still, mine.size, false);
        let host = Host { id, name, look, games: Arc::new(games), stats, liked, badges, inside: false };
        self.wear_trial(crate::essai::Trial::home(style, kept.dark, host));
        self.settle_home();
        self.switch(Tab::Home);
        self.arrival = 0.0;
    }

    /// Les jeux de l'ami prennent la place des nôtres, ou l'inverse.
    pub fn swap_host(&mut self) {
        if let Some(h) = self.trial.as_mut().and_then(|t| t.host.as_mut()) {
            std::mem::swap(&mut h.games, &mut self.games);
            std::mem::swap(&mut h.stats, &mut self.cfg.stats);
            std::mem::swap(&mut h.liked, &mut self.cfg.favourites);
            std::mem::swap(&mut h.badges, &mut self.cfg.pass.badges);
            h.inside = !h.inside;
        }
    }

    pub fn inside(&self) -> bool {
        self.trial.as_ref().and_then(|t| t.host.as_ref()).is_some_and(|h| h.inside)
    }

    /// Son accueil s'ajoute aux miens, sans ses jeux ni ce qui s'achète.
    fn keep_visit(&mut self, name: String) {
        let kept = Kept { name: clean(&tr!("Chez {0}", name), 24), dark: self.cfg.dark, style: self.cfg.style.clone(), songs: vec![] };
        self.drop_trial();
        let id = self.next_home();
        let (from, to) = (perso::home_dir(&self.dir, VISIT), perso::home_dir(&self.dir, id));
        let moved = fs::create_dir_all(to.parent().unwrap_or(&self.dir)).and_then(|()| fs::rename(&from, &to)).map_err(|e| e.to_string());
        self.home_read(id, moved.map(|()| Box::new(kept)));
        self.switch(Tab::Home);
        self.arrival = 0.0;
    }

    /// La bande d'une visite : chez qui l'on est, reprendre son accueil, repartir.
    pub fn visit_band(&mut self, ui: &Ui, screen: Rect) {
        let Some((id, name, look)) = self.trial.as_ref().and_then(|t| t.host.as_ref()).map(|h| (h.id, h.name.clone(), h.look.clone())) else { return };
        let (p, pal) = (ui.painter().clone(), self.ux.pal);
        let band = screen.with_max_y(screen.top() + BAND - 4.0);
        p.rect_filled(band, 0.0, Color32::from_rgb(13, 12, 20));
        ui::gradient(&p, band.with_min_y(band.bottom() - 3.0), 0.0, [pal.accent, pal.second]);
        let y = band.center().y - 1.0;
        self.portrait(&p, pos2(band.left() + 40.0, y), 22.0, id.as_bytes(), look.as_deref(), false);
        let wide = ((band.width() - 40.0) * 0.27).min(270.0);
        let button = |right: f32| Rect::from_min_max(pos2(right - wide, y - 20.0), pos2(right, y + 20.0));
        let one = button(band.right() - 20.0);
        let keep = self.ux.button(ui, one, Id::unique("reprendre l'accueil"), tr!("Reprendre cet accueil"), Kind::Primary);
        let leave = self.ux.button(ui, button(one.left() - 12.0), Id::unique("quitter l'accueil"), tr!("Repartir"), Kind::Plain);
        let room = one.left() - wide - 12.0 - band.left() - 90.0;
        text(&p, pos2(band.left() + 74.0, y - 10.0), Align2::LEFT_CENTER, &tr!("Chez {0}", name), 18.0, true, Color32::WHITE, room);
        text(&p, pos2(band.left() + 74.0, y + 13.0), Align2::LEFT_CENTER, tr!("Promène-toi : rien ne change, ni ici ni chez toi"), 13.0, false, pal.muted.lerp_to_gamma(Color32::WHITE, 0.6), room);
        if self.door.is_some() {
        } else if keep {
            self.keep_visit(name);
        } else if leave {
            self.leave_trial();
        }
    }

    /// La porte : elle tremble sous les coups, attend, puis s'ouvre, et l'on avance à travers.
    pub fn draw_door(&mut self, ctx: &Context, screen: Rect) {
        let Some(door) = &mut self.door else { return };
        ctx.request_repaint();
        let t = door.at.elapsed().as_secs_f32();
        if door.opened.is_none() && t > PATIENT
            && let Some(guest) = door.guest.take()
        {
            let (id, name, look) = (door.id, door.name.clone(), door.look.clone());
            door.opened = Some(Instant::now());
            self.sound(Cue::Door(true));
            self.enter(id, name, look, *guest);
        }
        let Some(door) = &self.door else { return };
        // Le premier dessin de l'accueil prend un instant : la porte ne part qu'après lui.
        let open = door.opened.map_or(0.0, |at| (at.elapsed().as_secs_f32() - 0.12).max(0.0));
        if open > THROUGH || door.opened.is_some() && self.cfg.style.still {
            self.door = None;
            return;
        }
        let (id, name, look, pal) = (door.id, door.name.clone(), door.look.clone(), door.pal);
        let give_up = format!("{} {}", if self.pad.used { self.pad.label(Key::Escape) } else { tr!("Échap") }, tr!("Annuler"));
        let (turn, walk) = (ease(open / 0.85), ease((open - 0.35) / (THROUGH - 0.35)));
        let shake: f32 = KNOCKS.iter().filter(|k| t > **k).map(|k| (-(t - k) * 22.0).exp() * ((t - k) * 90.0).sin()).sum::<f32>() * 5.0;
        eframe::egui::Area::new(Id::unique("porte")).order(Order::Foreground).fixed_pos(screen.min).constrain(false).fade_in(false).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            ui.allocate_rect(screen, Sense::click_and_drag()); // rien de ce qu'il y a derrière ne se touche
            let p = ui.painter().clone();
            let tall = screen.height() * 0.62;
            let frame = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - screen.height() * 0.1 - tall / 2.0), vec2(tall * 0.5, tall));
            // On avance : tout grandit autour du milieu de la porte, qui vient au milieu de l'écran.
            let zoom = 1.0 + 7.0 * walk * walk;
            let to = frame.center().lerp(screen.center(), walk);
            let at = |q: eframe::egui::Pos2| to + (q - frame.center()) * zoom;
            let grown = |r: Rect| Rect::from_min_max(at(r.min), at(r.max));
            let hole = grown(frame);
            let dark = |c: Color32, k: f32| c.lerp_to_gamma(Color32::BLACK, k);
            let (wall, ground) = (dark(pal.accent, 0.72), dark(pal.accent, 0.84));
            let all = screen.expand(2.0);
            for r in [all.with_max_x(hole.left()), all.with_min_x(hole.right()), all.with_max_y(hole.top()), all.with_min_y(hole.bottom())] {
                if r.is_positive() {
                    p.rect_filled(r, 0.0, wall);
                }
            }
            if hole.bottom() < all.bottom() {
                p.rect_filled(all.with_min_y(hole.bottom()), 0.0, ground);
            }
            // La lumière de chez lui, qui sort à mesure que la porte s'ouvre.
            if turn < 1.0 {
                p.rect_filled(hole, 0.0, Color32::from_rgb(255, 244, 214).gamma_multiply(1.0 - turn));
            }
            // Le chambranle, puis la porte, tenue à gauche ; elle tourne vers l'intérieur.
            let edge = 14.0 * zoom;
            p.rect_stroke(hole, 4.0, Stroke::new(edge, dark(pal.second, 0.35)), StrokeKind::Outside);
            let (sin, cos) = (turn * 1.45_f32).sin_cos();
            let leaf = |u: f32, v: f32| {
                let far = 1.0 / (1.0 + 0.55 * u * sin);
                at(pos2(frame.left() + frame.width() * u * cos * far + shake, frame.center().y + frame.height() * (v - 0.5) * far))
            };
            let plate = |r: [f32; 4], c: Color32| p.add(Shape::convex_polygon(vec![leaf(r[0], r[1]), leaf(r[2], r[1]), leaf(r[2], r[3]), leaf(r[0], r[3])], c, Stroke::NONE));
            let wood = dark(pal.accent, 0.12 + 0.4 * turn);
            plate([0.0, 0.0, 1.0, 1.0], wood);
            for r in [[0.14, 0.07, 0.86, 0.44], [0.14, 0.52, 0.86, 0.93]] {
                plate(r, dark(wood, 0.28));
                plate([r[0] + 0.03, r[1] + 0.015, r[2], r[3]], dark(wood, 0.1));
            }
            p.circle_filled(leaf(0.92, 0.5) + vec2(0.0, 3.0 * zoom), 10.0 * zoom, Color32::from_black_alpha(70));
            p.circle_filled(leaf(0.92, 0.5), 10.0 * zoom, Color32::from_rgb(244, 200, 84));
            // Son visage et son nom, au-dessus de la porte, s'effacent quand on passe.
            let seen = 1.0 - ease(open / 0.4);
            if seen > 0.0 {
                let c = pos2(frame.center().x, frame.top() - screen.height() * 0.13);
                let mut sign = p.clone();
                sign.set_opacity(seen);
                self.portrait(&sign, at(c), 46.0, id.as_bytes(), look.as_deref(), false);
                text(&sign, at(c + vec2(0.0, 66.0)), Align2::CENTER_CENTER, &tr!("Chez {0}", name), 24.0, true, Color32::WHITE, screen.width() * 0.8);
                if t > PATIENT && self.door.as_ref().is_some_and(|d| d.opened.is_none()) {
                    let dots = ".".repeat(1 + (t * 2.0) as usize % 3);
                    text(&sign, pos2(screen.center().x, screen.bottom() - screen.height() * 0.045), Align2::CENTER_CENTER, &format!("{}{dots:3}   ·   {give_up}", tr!("On vient t'ouvrir")), 17.0, true, Color32::from_white_alpha(210), screen.width() * 0.8);
                }
            }
        });
    }
}

/// Un accueil d'essai : une image, un jeu montré et un jeu caché.
#[cfg(test)]
pub fn sample(dir: &Path) -> Door {
    fs::create_dir_all(dir.join("fonds")).unwrap();
    fs::write(dir.join("fonds/img-1"), "image").unwrap();
    let game = |key: &str, title: &str| Game { key: key.into(), title: title.into(), engine: &ENGINES[0], rom: "C:/Users/moi/zelda.3ds".into(), inner: String::new(), code: "0004".into(), cover: "AREP".into(), english: String::new(), encrypted: false, packed: false };
    let mut style = crate::style::Style::default();
    style.hidden.push("jeu:b".into());
    style.pieces.push(perso::Piece { id: 1, what: perso::What::Title, image: 1, ..Default::default() });
    Door { home: dir.into(), kept: Kept { style, ..Default::default() }, games: Arc::new(vec![game("a", "Zelda"), game("b", "Secret")]), stats: BTreeMap::new(), liked: BTreeSet::new(), badges: BTreeMap::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visited_home_brings_nothing_dangerous() {
        let dir = std::env::temp_dir().join(format!("decompii-visite-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let read = |games: serde_json::Value| {
            let zip = perso::pack_home(Cursor::new(vec![]), &dir, &Kept::default(), Some(&serde_json::to_vec(&serde_json::json!({"games": games})).unwrap()), ROOM).unwrap();
            unpack(zip.into_inner(), &dir.join("visite"))
        };
        let there = read(serde_json::json!([
            {"key": "steam:42", "title": "a\u{202e}b", "engine": "steam", "cover": "\\\\ailleurs\\image.jpg", "liked": true},
            {"key": "steam:../x", "title": "x", "engine": "steam", "cover": "https://ailleurs/"},
            {"key": "k", "title": "", "engine": "dolnative", "code": "../../x", "cover": "GM4P01", "stat": {"last": 5, "secs": 60}},
            {"key": "z", "title": "z", "engine": "inconnu"},
        ])).unwrap();
        let seen: Vec<_> = there.games.iter().map(|g| (g.title.as_str(), g.cover.as_str(), g.code.as_str())).collect();
        assert_eq!(seen, [("ab", "https://shared.steamstatic.com/store_item_assets/steam/apps/42/library_600x900.jpg", ""), ("x", "", ""), (tr!("Anonyme"), "GM4P01", "")]);
        assert!(there.liked.contains("steam:42") && there.stats["k"].secs == 60);
        assert!(unpack(b"rien".to_vec(), &dir.join("visite")).is_err() && read(serde_json::json!("rien")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    /// De quoi arrêter Decompii net : des noms coupés au milieu d'une lettre, des images de plusieurs gigaoctets.
    #[test]
    fn a_hostile_home_stops_nothing() {
        for engine in ENGINES.iter().chain([&STEAM]) {
            for cover in ["abcéa", "éé01", "abé", "é", "a/é", "/", "../../..", "..\\\\x\\\\y/z", ""] {
                let game = Game { key: "k".into(), title: "é".into(), engine, rom: PathBuf::new(), inner: String::new(), code: "A".into(), cover: cover.into(), english: "é".into(), encrypted: false, packed: false };
                let all = [crate::covers::urls(&game), crate::covers::choices(&game), crate::covers::disc_urls(&game)].concat();
                assert!(engine.is_steam() || all.iter().all(|u| u.starts_with("https://art.gametdb.com/") || u.starts_with("https://raw.githubusercontent.com/libretro-thumbnails/")), "{all:?}");
            }
        }
        let gif = [b"GIF89a\xff\xff\xff\xff\x80\0\0".as_slice(), &[0; 6], b",\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;"].concat();
        assert!(perso::frames(&gif, false).is_none());
        let mut jpeg = crate::photo::jpeg(&image::DynamicImage::new_rgb8(16, 16), 80).unwrap();
        let file = std::env::temp_dir().join(format!("decompii-geante-{}.jpg", std::process::id()));
        fs::write(&file, &jpeg).unwrap();
        assert!(crate::style::open(&file).is_some());
        let at = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap() + 5;
        jpeg[at..at + 4].copy_from_slice(&[0xFF, 0xF0, 0xFF, 0xF0]);
        fs::write(&file, &jpeg).unwrap();
        assert!(crate::style::open(&file).is_none());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_heavy_picture_stays_at_home() {
        let dir = std::env::temp_dir().join(format!("decompii-lourd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut door = sample(&dir);
        fs::File::create(dir.join("fonds/img-1")).unwrap().set_len(ROOM + 1).unwrap();
        door.kept.style.pieces[0].text = "Salut".into();
        let there = unpack(door.pack(), &dir.join("visite")).unwrap();
        assert!(there.kept.style.pieces[0].text == "Salut" && !dir.join("visite/fonds/img-1").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
