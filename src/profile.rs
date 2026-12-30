//! Le profil d'un joueur, le sien ou celui d'un ami : sa carte décorée avec le pass, ses derniers jeux, ses derniers succès.
//! Les moteurs n'annoncent qu'un total : le détail vient de RetroAchievements, lu avec le compte du joueur et partagé aux amis.
use crate::{
    App, Event,
    friends::{EndpointId, Friend, Status, plain},
    library::Game,
    pass::{card, dress, title},
    screens::{record, scroll},
    succes::{self, Link},
    ui::{self, AMBER, GREEN, Kind, gradient, text},
};
use eframe::egui::{Align2, Color32, Id, Key, Painter, Rect, Ui, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc, time::{Duration, Instant}};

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

/// Le compte RetroAchievements relié. Le mot de passe ne sert qu'à obtenir ce jeton, et n'est jamais gardé.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Retro {
    pub user: String,
    #[serde(with = "hidden")]
    token: String,
    pub trophies: Arc<Vec<Trophy>>,
    known: Known,
    /// Les jeux de la bibliothèque reconnus par le site (voir `succes.rs`).
    pub games: BTreeMap<String, Link>,
}

impl Retro {
    pub fn linked(&self) -> bool {
        !self.token.is_empty()
    }

    /// Combien de succès dans ce jeu.
    pub fn count(&self, id: u32) -> u32 {
        self.known.get(&id).map_or(0, |k| k.0)
    }

    /// Lesquels ; `None` : le site ne l'a pas encore dit.
    pub fn won(&self, id: u32) -> Option<Vec<u32>> {
        self.known.get(&id).map_or(Some(vec![]), |k| k.1.clone())
    }

    /// Ce que d'autres réponses ont appris pendant que `fetch` travaillait.
    fn keep(&mut self, old: &Retro) {
        for (id, (_, won)) in &old.known {
            won.iter().for_each(|won| self.learn(*id, won.clone()));
        }
        old.games.iter().for_each(|(key, link)| _ = self.games.entry(key.clone()).or_insert(*link));
    }

    /// Une liste déjà connue ne change qu'avec `fetch`, qui annonce les nouveaux.
    pub fn learn(&mut self, id: u32, won: Vec<u32>) {
        if let Some((_, slot @ None)) = self.known.get_mut(&id) {
            *slot = Some(won);
        }
    }

    pub async fn ask(&self, http: &reqwest::Client, what: &str, more: &[(&str, &str)]) -> Option<Value> {
        ask(http, what, &self.user, &[&[("t", self.token.as_str())], more].concat()).await.ok()
    }
}

/// Les consoles d'un moteur qui débloque des succès ; aucune pour les autres.
pub fn consoles(engine: &str) -> &'static [u32] {
    EARNING.iter().find(|(id, _)| *id == engine).map_or(&[], |(_, c)| c)
}

pub fn earns(engine: &str) -> bool {
    !consoles(engine).is_empty()
}

/// Sous Windows, le jeton est chiffré pour cette session : le fichier copié ailleurs ne sert à rien. Ailleurs, le fichier n'est
/// lisible que par son propriétaire (voir `write_atomic`).
pub mod hidden {
    use serde::{Deserialize, Deserializer, Serializer};

    #[cfg(windows)]
    const MARK: &str = "dpapi:";

    pub fn serialize<S: Serializer>(token: &str, to: S) -> Result<S::Ok, S::Error> {
        #[cfg(windows)]
        if !token.is_empty() {
            // Jamais en clair : au pire, Decompii redemande de se connecter.
            let sealed = turn(token.as_bytes(), true).map(|b| b.iter().map(|b| format!("{b:02x}")).collect::<String>());
            return to.serialize_str(&sealed.map_or(String::new(), |s| format!("{MARK}{s}")));
        }
        to.serialize_str(token)
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<String, D::Error> {
        let text = String::deserialize(from)?;
        #[cfg(windows)]
        if let Some(hex) = text.strip_prefix(MARK) {
            let bytes: Option<Vec<u8>> = hex.as_bytes().chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect();
            return Ok(bytes.and_then(|b| turn(&b, false)).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default());
        }
        Ok(text) // d'avant la 0.6.5 : en clair, chiffré au prochain enregistrement
    }

    #[cfg(windows)]
    fn turn(bytes: &[u8], seal: bool) -> Option<Vec<u8>> {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
        let from = CRYPT_INTEGER_BLOB { cbData: bytes.len().try_into().ok()?, pbData: bytes.as_ptr().cast_mut() };
        let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: `from` n'est que lu ; Windows alloue `to`, copié puis rendu.
        unsafe {
            let done = if seal {
                CryptProtectData(&from, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
            } else {
                CryptUnprotectData(&from, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
            };
            if done == 0 {
                return None;
            }
            let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
            LocalFree(to.pbData.cast());
            Some(out)
        }
    }
}

/// Par jeu : combien de succès, et lesquels si on les a déjà demandés.
type Known = BTreeMap<u32, (u32, Option<Vec<u32>>)>;

/// Ce que le site vient de répondre.
pub struct News {
    account: Retro,
    won: Vec<Trophy>,
}

pub enum Refusal {
    Account,
    Silent,
}

/// Les consoles des moteurs, telles que RetroAchievements les numérote.
const CONSOLES: [u32; 10] = [1, 2, 3, 4, 5, 6, 7, 11, 16, 62];
/// Les moteurs qui débloquent des succès.
const EARNING: [(&str, &[u32]); 6] = [("dolnative", &[16]), ("gb-recomp", &[4, 5, 6]), ("mk-1601native", &[1]), ("nes-recomp", &[7]), ("segamark3native", &[11]), ("snes-recomp", &[3])];
/// Au-delà commencent les faux succès dont le site se sert pour avertir.
pub const FAKE: u32 = 101_000_000;
/// Au premier lien, les jeux dont on demande la liste : les autres attendent d'y rejouer.
const FIRST: usize = 40;

/// Ceux gagnés depuis la dernière liste connue. Sans liste connue, aucun : on n'annonce pas toute une année d'un coup.
pub fn fresh<'a>(known: &[Trophy], list: &'a [Trophy]) -> Vec<&'a Trophy> {
    let Some(last) = known.iter().map(|t| t.at).max() else { return vec![] };
    list.iter().filter(|t| t.at > last).collect()
}

/// Les succès rangés par jeu, celui du dernier succès d'abord.
pub fn by_game(list: &[Trophy]) -> Vec<(&str, Vec<&Trophy>)> {
    let mut games: Vec<(&str, Vec<&Trophy>)> = vec![];
    for t in list {
        match games.iter_mut().find(|(game, _)| *game == t.game) {
            Some((_, won)) => won.push(t),
            None => games.push((&t.game, vec![t])),
        }
    }
    games
}

/// `DECOMPII_RETRO` : un faux site sur ce PC, pour les essais ; jamais une autre machine, à qui partirait le jeton.
fn site() -> String {
    let fake = std::env::var("DECOMPII_RETRO").ok().filter(|s| s.starts_with("http://127.0.0.1:"));
    fake.unwrap_or_else(|| "https://retroachievements.org/dorequest.php".into())
}

/// Une question au site. Le mot de passe et le jeton partent dans le corps, jamais dans l'adresse, et aucune erreur ne les répète.
async fn ask(http: &reqwest::Client, what: &str, user: &str, more: &[(&str, &str)]) -> Result<Value, Refusal> {
    let mut form = reqwest::Url::parse(&site()).map_err(|_| Refusal::Silent)?;
    let url = form.clone();
    form.query_pairs_mut().append_pair("r", what).append_pair("u", user).extend_pairs(more);
    let resp = http
        .post(url)
        .header("User-Agent", concat!("Decompii/", env!("CARGO_PKG_VERSION")))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form.query().unwrap_or_default().to_string())
        .send()
        .await
        .map_err(|_| Refusal::Silent)?;
    if resp.status().as_u16() == 401 {
        return Err(Refusal::Account);
    }
    let body = crate::engines::body(resp.error_for_status().map_err(|_| Refusal::Silent)?, crate::engines::ANSWER).await.ok_or(Refusal::Silent)?;
    serde_json::from_slice::<Value>(&body).ok().filter(|v| v["Success"] == true).ok_or(Refusal::Silent)
}

/// Le nombre de succès à gagner dans chaque jeu.
fn totals(answer: &Value) -> impl Iterator<Item = (u32, u32)> {
    let games = answer["Response"].as_object().into_iter().flatten();
    games.filter_map(|(id, g)| Some((id.parse().ok()?, g["Achievements"].as_u64()? as u32)))
}

/// Le nombre de succès de chaque jeu commencé.
fn counts(answer: &Value) -> Vec<(u32, u32)> {
    let games = answer["Response"].as_object().into_iter().flatten();
    games.filter_map(|(id, g)| Some((id.parse().ok()?, g["Unlocked"].as_u64().filter(|n| *n > 0)? as u32))).collect()
}

pub fn unlocks(answer: &Value) -> Vec<u32> {
    answer["UserUnlocks"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).map(|n| n as u32).filter(|n| *n < FAKE).collect()
}

/// Ceux que ce jeu vient de gagner. Un jeu dont on n'avait que le compte n'annonce rien : on ne sait pas lesquels sont neufs.
fn gained(before: Option<&(u32, Option<Vec<u32>>)>, now: &[u32]) -> Vec<u32> {
    match before {
        None => now.to_vec(),
        Some((_, None)) => vec![],
        Some((_, Some(old))) => now.iter().copied().filter(|id| !old.contains(id)).collect(),
    }
}

fn describe(answer: &Value, ids: &[u32], at: i64) -> Vec<Trophy> {
    let data = &answer["PatchData"];
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let all = data["Achievements"].as_array().into_iter().flatten();
    all.filter(|a| a["ID"].as_u64().is_some_and(|id| ids.iter().any(|i| u64::from(*i) == id)))
        .map(|a| Trophy { title: word(&a["Title"]), about: word(&a["Description"]), game: word(&data["Title"]), badge: word(&a["BadgeName"]), points: a["Points"].as_u64().unwrap_or(0) as u32, at })
        .collect()
}

/// `password` : au moment de relier ; ensuite, le jeton suffit. Le site ne donne pas les dates : un succès porte celle où on le découvre.
async fn fetch(http: &reqwest::Client, mut account: Retro, password: Option<String>, consoles: &[u32], games: Vec<Game>) -> Result<News, Refusal> {
    if let Some(password) = password {
        let answer = ask(http, "login2", &account.user, &[("p", &password)]).await?;
        account.token = answer["Token"].as_str().ok_or(Refusal::Silent)?.into();
        account.user = answer["User"].as_str().map_or(account.user, |u| plain(u, 40));
    }
    let Retro { user, token, known, .. } = &mut account;
    let first = known.is_empty();
    let (mut changed, mut all) = (vec![], BTreeMap::new());
    for console in consoles {
        let answer = ask(http, "allprogress", user, &[("t", token), ("c", &console.to_string())]).await?;
        all.extend(totals(&answer));
        changed.extend(counts(&answer).into_iter().filter(|(id, n)| known.get(id).is_none_or(|(old, _)| old != n)));
    }
    changed.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let mut won = vec![];
    for (i, (game, count)) in changed.into_iter().enumerate() {
        if first && i >= FIRST {
            known.insert(game, (count, None));
            continue;
        }
        let id = game.to_string();
        let now = unlocks(&ask(http, "unlocks", user, &[("t", token), ("g", &id), ("h", "0")]).await?);
        // Relier : quelques succès de quelques jeux suffisent à garnir la page.
        let wanted = if first { if i < 6 { now.iter().rev().take(5).copied().collect() } else { vec![] } } else { gained(known.get(&game), &now) };
        if !wanted.is_empty() {
            let patch = ask(http, "patch", user, &[("t", token), ("g", &id)]).await?;
            won.extend(describe(&patch, &wanted, if first { 0 } else { chrono::Utc::now().timestamp() }));
        }
        known.insert(game, (count, Some(now)));
    }
    // Sans réponse, la bibliothèque attend la prochaine fois : les succès, eux, sont là.
    account.games.extend(succes::recognise(http, &account, games, consoles).await.unwrap_or_default());
    for link in account.games.values_mut() {
        link.total = all.get(&link.id).copied().unwrap_or(link.total);
    }
    Ok(News { account, won })
}

impl App {
    pub fn open_profile(&mut self, id: EndpointId) {
        self.profile = Some(id);
        self.ux.refocus = Some(Id::unique("retour profil"));
        if id == self.social.id() {
            self.refresh_trophies(None);
        }
    }

    pub fn close_profile(&mut self) -> bool {
        let Some(id) = self.profile.take() else { return false };
        self.ux.refocus = Some(Id::unique(("profil", &id)));
        true
    }

    /// `engine` : le jeu en cours ou qu'on vient de quitter ; sinon tout le compte, de loin en loin.
    pub fn refresh_trophies(&mut self, engine: Option<&str>) {
        let consoles = match engine {
            Some(engine) => Some(consoles(engine)).filter(|c| !c.is_empty()),
            None => {
                let unknown = self.games.iter().any(|g| earns(g.engine.id) && !self.cfg.retro.games.contains_key(&g.key));
                (unknown || self.asked_trophies.is_none_or(|at| at.elapsed() > Duration::from_secs(300))).then_some(&CONSOLES[..])
            }
        };
        let Some(consoles) = consoles.filter(|_| !self.cfg.retro.token.is_empty()) else { return };
        self.asked_trophies = Some(Instant::now());
        self.ask_trophies(self.cfg.retro.clone(), None, consoles);
    }

    fn ask_trophies(&self, account: Retro, password: Option<String>, consoles: &'static [u32]) {
        let (http, linking, asked) = (self.http.clone(), password.is_some(), account.token.clone());
        let games = self.games.iter().filter(|g| self::consoles(g.engine.id).iter().any(|c| consoles.contains(c))).cloned().collect();
        self.background(async move {
            let found = fetch(&http, account, password, consoles, games).await;
            Some(Event::Trophies { linking, asked, found })
        });
    }

    /// `linking` : le joueur vient de donner ce compte, et attend une réponse. `asked` : le jeton d'alors.
    pub fn got_trophies(&mut self, linking: bool, asked: String, found: Result<News, Refusal>) {
        if linking {
            self.linking = false;
        } else if self.cfg.retro.token != asked {
            return; // délié, ou relié à un autre compte entre-temps
        }
        match found {
            Ok(News { mut account, won }) => {
                if linking {
                    self.toast(tr!("Compte RetroAchievements relié"));
                    self.retro_draft = Default::default();
                    self.feats.again();
                }
                self.feats.quiet(false);
                // Au premier compte, sans heure, ils sont d'avant ; et deux réponses peuvent dire le même.
                let had = self.cfg.retro.trophies.clone();
                let new: Vec<Trophy> = won.iter().filter(|t| t.at > 0 && !had.iter().any(|h| h.title == t.title && h.game == t.game)).cloned().collect();
                self.rejoice(&new);
                if !won.is_empty() {
                    account.trophies = Arc::new(tidy(won.into_iter().chain(self.cfg.retro.trophies.iter().cloned()).collect()));
                }
                if !linking {
                    account.keep(&self.cfg.retro);
                }
                self.cfg.retro = account;
                self.count_feats();
                self.save();
                self.tell_friends();
            }
            Err(Refusal::Account) => {
                self.cfg.retro.token.clear();
                self.save();
                self.toast(if linking { tr!("RetroAchievements refuse cet identifiant ou ce mot de passe") } else { tr!("RetroAchievements demande de te reconnecter") });
            }
            Err(Refusal::Silent) if linking => self.toast(tr!("RetroAchievements ne répond pas")),
            Err(Refusal::Silent) => self.feats.quiet(true),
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
                self.decorate(ui, &mut at, space.width(), false);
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
            if friend.is_none() {
                let r = Rect::from_min_size(pos2(space.right() - 210.0, at.y - 18.0), vec2(210.0, 38.0));
                if self.ux.button(ui, r, Id::unique("tous mes succès"), tr!("Tous mes succès"), Kind::Plain) {
                    self.open_feats(None);
                }
            }
            heading(ui, &mut at, tr!("Derniers succès"));
            let list = friend.map_or_else(|| self.cfg.retro.trophies.clone(), |f| f.trophies.clone());
            if friend.is_none() {
                self.retro_link(ui, &mut at, space.width());
            }
            if list.is_empty() && (friend.is_some() || !self.cfg.retro.token.is_empty()) {
                let words = if friend.is_some() { tr!("Pas encore de succès partagés") } else { tr!("Aucun succès pour l'instant") };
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
        dress(&p, face, 48.0, status.frame, status.hat);
        self.worn_badge(ui, &p, face, 48.0, status.badge);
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
    pub fn retro_link(&mut self, ui: &mut Ui, at: &mut eframe::egui::Pos2, width: f32) {
        let pal = self.ux.pal;
        if !self.cfg.retro.token.is_empty() {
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
        let note = tr!("Connecte-toi à RetroAchievements pour voir tous tes succès, et montrer les derniers à tes amis. Ton mot de passe sert une seule fois et n'est pas enregistré.");
        let note = ui::paragraph(ui.painter(), *at + vec2(4.0, 0.0), note, 14.0, false, pal.muted, width - 8.0, 3);
        at.y = note.bottom() + 12.0;
        let half = Vec2::new((width - 12.0) / 2.0, 44.0);
        let cell = |n: usize| Rect::from_min_size(*at + vec2((n % 2) as f32 * (half.x + 12.0), (n / 2) as f32 * 54.0), half);
        self.ux.field(ui, cell(0), Id::unique("nom retro"), &mut self.retro_draft[0], tr!("Identifiant"), 40);
        let left = self.ux.secret(ui, cell(1), Id::unique("mot de passe retro"), &mut self.retro_draft[1], tr!("Mot de passe"), 128);
        let entered = left && ui.input(|i| i.key_pressed(Key::Enter));
        let label = if self.linking { tr!("Connexion...") } else { tr!("Se connecter") };
        if (self.ux.button(ui, cell(2), Id::unique("relier"), label, Kind::Primary) || entered) && !self.linking {
            // Entrée fait lâcher le champ : sans cela, la page remonterait.
            self.ux.refocus = Some(Id::unique("relier"));
            let user = self.retro_draft[0].trim().to_string();
            let password = std::mem::take(&mut self.retro_draft[1]);
            if user.is_empty() || password.is_empty() {
                self.toast(tr!("Donne ton identifiant et ton mot de passe"));
            } else {
                self.linking = true;
                // Le même compte qu'avant : ce qu'on en savait vaut encore.
                let known = if self.cfg.retro.user.eq_ignore_ascii_case(&user) { self.cfg.retro.clone() } else { Retro::default() };
                self.ask_trophies(Retro { user, ..known }, Some(password), &CONSOLES);
            }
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
            // Sans image : une étoile, éteinte tant que le succès reste à gagner.
            _ => ui::icon(p, art.center(), art.width() * 0.32, ui::Icon::Star, if badge.ends_with("_lock") { self.ux.pal.muted } else { AMBER }),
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
        text(&p, r.right_center() + vec2(-18.0, 12.0), Align2::RIGHT_CENTER, &if t.at > 0 { crate::chat::when(t.at) } else { String::new() }, 12.5, false, pal.muted, 100.0);
        if focus {
            self.ux.ring(ui, r, 18.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sites_answers_are_read() {
        let v = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(counts(&v(r#"{"Success":true,"Response":{"7":{"Achievements":50},"9":{"Achievements":50,"Unlocked":3}}}"#)), [(9, 3)]);
        assert!(counts(&v(r#"{"Success":true,"Response":[]}"#)).is_empty());
        let now = unlocks(&v(r#"{"Success":true,"UserUnlocks":[4,5,101000001]}"#));
        assert_eq!(now, [4, 5], "l'avertissement du site n'est pas un succès");
        assert_eq!(gained(Some(&(1, Some(vec![4]))), &now), [5]);
        assert!(gained(None, &now) == [4, 5] && gained(Some(&(1, None)), &now).is_empty());
        let patch = v(r#"{"PatchData":{"Title":"Tetris","Achievements":[{"ID":4,"Title":"a"},{"ID":5,"Title":"b","Description":"d","Points":5,"BadgeName":"108302"}]}}"#);
        let won = Trophy { title: "b".into(), about: "d".into(), game: "Tetris".into(), badge: "108302".into(), points: 5, at: 9 };
        assert_eq!(describe(&patch, &[5], 9), [won]);
    }

    /// Une seule question au vrai site, avec un compte inventé.
    #[test]
    #[ignore]
    fn the_site_refuses_an_unknown_account() {
        let account = Retro { user: format!("x{:x}", chrono::Utc::now().timestamp_micros()), ..Retro::default() };
        let answer = tokio::runtime::Runtime::new().unwrap().block_on(fetch(&reqwest::Client::new(), account, Some("é & =+".into()), &CONSOLES, vec![]));
        assert!(matches!(answer, Err(Refusal::Account)));
    }

    #[test]
    fn the_token_is_kept_but_not_readable() {
        let old: Retro = serde_json::from_str(r#"{"user":"Lea","token":"secret123"}"#).unwrap();
        assert_eq!(old.token, "secret123", "celui d'avant sert encore");
        let kept = serde_json::to_string(&old).unwrap();
        assert!(cfg!(not(windows)) || !kept.contains("secret123"));
        assert_eq!(serde_json::from_str::<Retro>(&kept).unwrap().token, "secret123");
        #[cfg(windows)]
        assert!(serde_json::from_str::<Retro>(r#"{"token":"dpapi:00zz"}"#).unwrap().token.is_empty());
    }

    #[test]
    fn an_account_linked_by_key_asks_to_log_in_again() {
        let old: Retro = serde_json::from_str(r#"{"user":"Lea","key":"abc","trophies":[]}"#).unwrap();
        assert!(old.token.is_empty() && !serde_json::to_string(&old).unwrap().contains("abc"));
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
