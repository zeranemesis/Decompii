//! iiDB, la banque d'images d'iiSU : des icônes et des jaquettes faites par ses joueurs, à choisir une par une pour un jeu.
//! En option : chacun y met sa propre clé. Leur règle (iisu.network/terms, 8) : l'API seulement, jamais de copie en masse,
//! et un lien vers iiDB. L'image choisie est copiée chez le joueur, son adresse ne va chez aucun ami.
use crate::{
    App, Event, Tab,
    covers,
    library::Game,
    ui::{Kind, paragraph, text},
};
use eframe::egui::{Align2, Id, Key, OpenUrl, Rect, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

pub const SITE: &str = "https://iidb.iisu.network";
/// Plus long ne peut pas être une clé.
const KEY_LIMIT: usize = 200;

/// La clé du joueur, gardée comme le jeton RetroAchievements.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Account {
    #[serde(with = "crate::profile::hidden")]
    key: String,
}

impl Account {
    pub fn linked(&self) -> bool {
        !self.key.is_empty()
    }
}

/// Une image d'iiDB : son aperçu et l'original.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    small: String,
    url: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pictures {
    icons: Vec<Picture>,
    boxes: Vec<Picture>,
}

/// Les jeux d'iiDB qui portent ce nom, et les images de celui qui est montré.
pub struct Found {
    games: Vec<(u64, String)>,
    at: usize,
    pictures: Pictures,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refusal {
    Key,
    Busy,
    Silent,
}

impl Refusal {
    fn say(self) -> &'static str {
        match self {
            Refusal::Key => tr!("iiDB refuse cette clé"),
            Refusal::Busy => tr!("iiDB demande d'attendre un peu"),
            Refusal::Silent => tr!("iiDB ne répond pas"),
        }
    }
}

/// Ce qu'iiDB a répondu, ou l'image choisie, arrivée.
pub enum Said {
    Checked(String, Result<(), Refusal>),
    Found(String, Result<Found, Refusal>),
    Icon(String, Option<std::path::PathBuf>),
    Box(String, Option<std::path::PathBuf>),
}

/// Ce que l'interface en garde, le temps d'une partie de Decompii.
#[derive(Default)]
pub struct Desk {
    http: Option<reqwest::Client>,
    /// La clé en cours de saisie ; son champ est ouvert.
    draft: String,
    pub adding: bool,
    checking: bool,
    /// Par jeu ; `None` : la réponse est en route.
    found: HashMap<String, Option<Result<Found, Refusal>>>,
    /// L'icône ou la jaquette prise pour un jeu, encadrée tant que Decompii reste ouvert.
    taken: HashMap<(String, bool), String>,
}

impl Desk {
    pub fn new(http: reqwest::Client) -> Desk {
        Desk { http: Some(http), ..Desk::default() }
    }
}

/// `DECOMPII_IIDB` : un faux site sur ce PC, pour les essais ; jamais une autre machine, à qui partirait la clé.
fn fake() -> Option<String> {
    std::env::var("DECOMPII_IIDB").ok().filter(|s| s.starts_with("http://127.0.0.1:"))
}

/// Une question à iiDB. La clé part dans son en-tête, jamais dans l'adresse, et aucune erreur ne la répète.
async fn ask(http: &reqwest::Client, key: &str, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Result<Value, Refusal> {
    let base = fake().unwrap_or_else(|| "https://iidb-api.iisu.network".into());
    let mut url = reqwest::Url::parse(&format!("{base}/api/v1/{path}")).map_err(|_| Refusal::Silent)?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    let mut secret = reqwest::header::HeaderValue::from_str(key).map_err(|_| Refusal::Key)?;
    secret.set_sensitive(true);
    for again in [true, false] {
        let ask = match &body {
            Some(b) => http.post(url.clone()).header("Content-Type", "application/json").body(b.to_string()),
            None => http.get(url.clone()),
        };
        let mut resp = ask.header("X-API-Key", secret.clone()).header("Accept", "application/json").send().await.map_err(|_| Refusal::Silent)?;
        match resp.status().as_u16() {
            200 => {
                let mut bytes = vec![];
                while let Some(chunk) = resp.chunk().await.map_err(|_| Refusal::Silent)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > 4 << 20 {
                        return Err(Refusal::Silent);
                    }
                }
                return serde_json::from_slice(&bytes).map_err(|_| Refusal::Silent);
            }
            401 | 403 => return Err(Refusal::Key),
            // Trop vite pour cette clé : une seule autre chance.
            429 if again => tokio::time::sleep(Duration::from_millis(1500)).await,
            429 => return Err(Refusal::Busy),
            _ => return Err(Refusal::Silent),
        }
    }
    Err(Refusal::Busy)
}

/// Le nom à chercher : sans région ni version entre parenthèses.
fn term(game: &Game) -> String {
    let name = if game.english.is_empty() { &game.title } else { &game.english };
    name.split(['(', '[']).next().unwrap_or(name).trim().chars().take(120).collect()
}

/// Les jeux trouvés, le plus sûr d'abord : le nom exact, puis la même console.
fn games(answer: &Value, console: &str) -> Vec<(u64, String)> {
    let console = console.to_lowercase();
    let mut all: Vec<&Value> = answer["results"].as_array().into_iter().flatten().filter(|g| g["asset_count"].as_u64() != Some(0)).collect();
    let here = |g: &Value| ["platform_list", "primary_platform"].iter().any(|k| g[k].as_str().is_some_and(|p| p.to_lowercase().contains(&console)));
    all.sort_by_key(|g| (g["is_exact_match"] != true, !here(g)));
    all.iter().filter_map(|g| Some((g["parent_id"].as_u64()?, g["name"].as_str()?.chars().take(120).collect()))).collect()
}

/// Une adresse d'image donnée par l'API : seulement chez iiSU, jamais un fichier de ce PC.
fn image(url: &Value) -> Option<String> {
    let parsed = reqwest::Url::parse(url.as_str()?).ok().filter(|u| u.scheme() == "https" && u.username().is_empty())?;
    let host = parsed.host_str()?;
    (host.ends_with(".iisu.network") || fake().is_some()).then(|| parsed.to_string())
}

fn pictures(answer: &Value) -> Pictures {
    let of = |kind: &str| {
        let items = answer["groups"][kind]["items"].as_array().into_iter().flatten();
        items.filter_map(|i| image(&i["url"]).map(|url| Picture { small: image(&i["thumbnail_url"]).unwrap_or_else(|| url.clone()), url })).take(24).collect::<Vec<_>>()
    };
    Pictures { icons: [of("iisu_boxart"), of("icon")].concat(), boxes: of("boxart") }
}

async fn show(http: &reqwest::Client, key: &str, id: u64) -> Result<Pictures, Refusal> {
    let pages: Vec<Value> = ["iisu_boxart", "icon", "boxart"].iter().map(|k| json!({"asset_type": k, "limit": 12})).collect();
    let body = json!({"pages": pages, "preferred_region": "Europe", "animated": false});
    Ok(pictures(&ask(http, key, &format!("assets/parents/{id}/gallery"), &[], Some(body)).await?))
}

async fn look(http: &reqwest::Client, key: &str, name: &str, console: &str) -> Result<Found, Refusal> {
    let games = games(&ask(http, key, "search/parents", &[("q", name), ("limit", "10"), ("assets_only", "true")], None).await?, console);
    let pictures = match games.first() {
        Some((id, _)) => show(http, key, *id).await?,
        None => Pictures::default(),
    };
    Ok(Found { games, at: 0, pictures })
}

impl App {
    /// La ligne des réglages : mettre sa clé, ou la retirer.
    pub fn iidb_setting(&mut self, ui: &mut Ui, at: &mut Rect) {
        let title = tr!("Banque d'images d'iiSU (iiDB)");
        if self.cfg.iidb.linked() {
            let note = tr!("Dans Modifier, la page d'un jeu montre ses icônes et ses jaquettes d'iiDB. Son nom est envoyé à iiDB avec ta clé.");
            if self.action(ui, at, (title, note), "retirer clé iidb", tr!("Retirer la clé"), Kind::Plain) {
                self.cfg.iidb = Account::default();
                self.iidb.found.clear();
                self.save();
            }
            return;
        }
        let note = tr!("Des icônes et des jaquettes faites par des joueurs. Il faut ta clé personnelle, à copier depuis ton profil sur leur site.");
        if self.action(ui, at, (title, note), "ajouter clé iidb", if self.iidb.adding { tr!("Annuler") } else { tr!("Ajouter ma clé") }, Kind::Plain) {
            self.iidb.adding ^= true;
            self.iidb.draft.clear();
            self.ux.refocus = self.iidb.adding.then(|| Id::unique("clé iidb"));
        }
        if !self.iidb.adding {
            return;
        }
        let r = Rect::from_min_size(at.min, vec2(at.width(), 44.0));
        at.min.y = r.bottom() + 14.0;
        let wide = 170.0;
        let field = r.with_max_x(r.right() - 2.0 * (wide + 12.0));
        let left = self.ux.secret(ui, field, Id::unique("clé iidb"), &mut self.iidb.draft, tr!("Ta clé iiDB"), KEY_LIMIT);
        let entered = left && ui.input(|i| i.key_pressed(Key::Enter));
        let slot = |n: f32| Rect::from_min_size(pos2(field.right() + 12.0 + n * (wide + 12.0), r.top()), vec2(wide, 44.0));
        let label = if self.iidb.checking { tr!("Connexion...") } else { tr!("Valider") };
        if (self.ux.button(ui, slot(0.0), Id::unique("valider clé iidb"), label, Kind::Primary) || entered) && !self.iidb.checking {
            self.ux.refocus = Some(Id::unique("valider clé iidb"));
            let key = self.iidb.draft.trim().to_string();
            if key.is_empty() {
                self.toast(tr!("Colle d'abord ta clé iiDB"));
            } else if let Some(http) = self.iidb.http.clone() {
                self.iidb.checking = true;
                self.background(async move {
                    let said = ask(&http, &key, "me/access", &[], None).await.map(drop);
                    Some(Event::Iidb(Said::Checked(key, said)))
                });
            }
        }
        if self.ux.button(ui, slot(1.0), Id::unique("site iidb"), tr!("Ouvrir iiDB"), Kind::Plain) {
            self.ctx.open_url(OpenUrl::new_tab(SITE));
        }
    }

    pub fn iidb_said(&mut self, said: Said) {
        match said {
            Said::Checked(key, answer) => {
                self.iidb.checking = false;
                match answer {
                    Ok(()) => {
                        self.cfg.iidb.key = key;
                        (self.iidb.adding, self.iidb.draft) = (false, String::new());
                        self.iidb.found.clear();
                        self.save();
                        self.ux.refocus = Some(Id::unique("retirer clé iidb"));
                        self.toast(tr!("iiDB est prêt : ouvre la page d'un jeu dans Modifier"));
                    }
                    Err(no) => self.toast(no.say()),
                }
            }
            Said::Found(game, answer) => drop(self.iidb.found.insert(game, Some(answer))),
            Said::Icon(key, Some(file)) => self.take_case_image(key, file),
            Said::Box(key, Some(file)) => self.take_box(key, file),
            Said::Icon(_, None) | Said::Box(_, None) => self.toast(Refusal::Silent.say()),
        }
    }

    /// Cherche ce jeu chez iiDB, ou montre le suivant de la liste déjà reçue.
    fn iidb_ask(&mut self, game: &Game, next: bool) {
        let Some(http) = self.iidb.http.clone() else { return };
        let (key, name, id, console) = (self.cfg.iidb.key.clone(), term(game), game.key.clone(), game.engine.console);
        let before = self.iidb.found.insert(id.clone(), None).flatten().and_then(Result::ok).filter(|f| next && !f.games.is_empty());
        self.background(async move {
            let found = match before {
                Some(f) => {
                    let at = (f.at + 1) % f.games.len();
                    show(&http, &key, f.games[at].0).await.map(|pictures| Found { at, pictures, ..f })
                }
                None => look(&http, &key, &name, console).await,
            };
            Some(Event::Iidb(Said::Found(id, found)))
        });
    }

    /// Dans la page d'un jeu : ses images d'iiDB. Rend le bas de la page.
    pub fn iidb_choices(&mut self, ui: &mut Ui, space: Rect, y: f32, game: &Game) -> f32 {
        if !self.cfg.fetch_covers {
            return y;
        }
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let button = |n: f32, y: f32| Rect::from_min_size(pos2(space.right() - (n + 1.0) * 212.0 + 12.0, y), vec2(200.0, 40.0));
        let head = text(&p, pos2(space.left() + 4.0, y + 8.0), Align2::LEFT_TOP, tr!("Banque d'images d'iiSU (iiDB)"), 20.0, true, pal.text, space.width() - 440.0);
        if self.ux.button(ui, button(0.0, y), Id::unique("source iidb"), tr!("Ouvrir iiDB"), Kind::Plain) {
            self.ctx.open_url(OpenUrl::new_tab(SITE));
        }
        let (top, mut y) = (y, head.bottom() + 18.0);
        let say = |words: &str| paragraph(&p, pos2(space.left() + 4.0, y), words, 14.0, false, pal.muted, space.width() - 8.0, 3).bottom() + 14.0;
        if !self.cfg.iidb.linked() {
            if self.ux.button(ui, button(1.0, top), Id::unique("clé depuis la case"), tr!("Ajouter ma clé"), Kind::Primary) {
                self.iidb.adding = true;
                self.switch(Tab::Settings);
                self.enter_drawer(0);
                self.ux.refocus = Some(Id::unique("clé iidb"));
            }
            return say(tr!("Des icônes et des jaquettes faites par des joueurs. Il faut ta clé personnelle, à copier depuis ton profil sur leur site."));
        }
        // La question ne part que si le joueur est descendu jusqu'ici.
        if !self.iidb.found.contains_key(&game.key) {
            if ui.is_rect_visible(Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 60.0))) {
                self.iidb_ask(game, false);
            }
            return y + 60.0;
        }
        let (name, several, shown) = match &self.iidb.found[&game.key] {
            None => return say(tr!("Recherche sur iiDB…")) + 30.0,
            Some(Err(no)) => {
                let below = say(no.say());
                if self.ux.button(ui, button(1.0, top), Id::unique("redemander iidb"), tr!("Réessayer"), Kind::Primary) {
                    self.iidb_ask(game, false);
                }
                return below;
            }
            Some(Ok(f)) => match f.games.get(f.at) {
                None => return say(tr!("iiDB n'a pas d'image pour ce jeu")),
                Some((_, name)) => (name.clone(), f.games.len() > 1, f.pictures.clone()),
            },
        };
        if several && self.ux.button(ui, button(1.0, top), Id::unique("autre jeu iidb"), tr!("Un autre jeu"), Kind::Plain) {
            self.iidb_ask(game, true);
        }
        let empty = shown == Pictures::default();
        y = say(&if empty { tr!("{0} : iiDB n'a pas encore d'image", name) } else { tr!("{0}. Choisis une icône pour la case, ou une jaquette pour le jeu.", name) });
        for (list, tall, word, icon) in [(&shown.icons, 132.0, tr!("Cette icône"), true), (&shown.boxes, 168.0, tr!("Cette jaquette"), false)] {
            let small: Vec<String> = list.iter().map(|i| i.small.clone()).collect();
            let now = self.iidb.taken.get(&(game.key.clone(), icon)).cloned();
            let (below, taken) = self.picture_rows(ui, space, y, tall, &small, word, now.as_deref());
            y = below;
            if let Some(i) = taken {
                self.iidb.taken.insert((game.key.clone(), icon), small[i].clone());
                let (http, cache, queue, url, key) = (self.http.clone(), self.dir.join("images"), self.slots.clone(), list[i].url.clone(), game.key.clone());
                self.background(async move {
                    let file = covers::original(http, url.clone(), cache.clone(), true, queue).await.map(|_| covers::kept(&cache, &url));
                    Some(Event::Iidb(if icon { Said::Icon(format!("jeu:{key}"), file) } else { Said::Box(key, file) }))
                });
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_game_comes_first() {
        let v = json!({"results": [
            {"parent_id": 1, "name": "Mario Party 5 Fan", "is_exact_match": false, "asset_count": 3},
            {"parent_id": 2, "name": "Mario Party 5", "is_exact_match": true, "asset_count": 0},
            {"parent_id": 3, "name": "Mario Party 5", "is_exact_match": true, "platform_list": "Wii", "asset_count": 1},
            {"parent_id": 4, "name": "Mario Party 5", "is_exact_match": true, "platform_list": "Nintendo GameCube, Wii", "asset_count": 9},
            {"name": "sans numéro"}]});
        assert_eq!(games(&v, "GameCube").iter().map(|g| g.0).collect::<Vec<_>>(), [4, 3, 1]);
        assert!(games(&json!({"results": "?"}), "NES").is_empty());
    }

    #[test]
    fn only_iisu_pictures_are_fetched() {
        for bad in ["C:\\Users\\moi\\secret.png", "file:///etc/passwd", "http://assets.iisu.network/a.png", "https://iisu.network.pirate.net/a.png", "https://notiisu.network/a.png", "https://a@assets.iisu.network/b.png", ""] {
            assert_eq!(image(&json!(bad)), None, "{bad}");
        }
        let ok = "https://assets.iisu.network/a.png";
        let v = json!({"groups": {"icon": {"items": [{"url": ok, "thumbnail_url": null}, {"url": "/x"}]}, "boxart": {"items": [{"url": ok, "thumbnail_url": "https://assets.iisu.network/s.webp"}]}}});
        let found = pictures(&v);
        assert_eq!(found.icons, [Picture { small: ok.into(), url: ok.into() }]);
        assert_eq!(found.boxes[0].small, "https://assets.iisu.network/s.webp");
        assert_eq!(pictures(&json!([])), Pictures::default());
    }

    #[test]
    fn the_key_never_shows_in_the_settings_file() {
        let kept = serde_json::to_string(&Account { key: "clé-secrète".into() }).unwrap();
        #[cfg(windows)]
        assert!(!kept.contains("secr"));
        assert_eq!(serde_json::from_str::<Account>(&kept).unwrap().key, "clé-secrète");
        assert!(!serde_json::from_str::<Account>("{}").unwrap().linked());
    }
}
