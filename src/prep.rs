//! Les jeux compilés d'avance, un à la fois et en basse priorité, dès qu'ils sont dans la bibliothèque. Lancer un jeu
//! arrête tout ; la suite reprend quand il se ferme.
use crate::engines::{self, ENGINES, Engine, Progress};
use crate::library::{Config, Game};
use crate::{App, Event, Running, storage, window};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant, SystemTime};

/// En dessous, on ne compile plus d'office : un disque converti et son jeu compilé prennent deux gigaoctets.
const ROOM: u64 = 10 << 30;
/// Au-delà, le moteur est bloqué : au jeu suivant.
const LONGEST: Duration = Duration::from_secs(2 * 3600);

/// Le moteur lancé, et tous les compilateurs qu'il a lancés.
struct Job {
    since: SystemTime,
    /// 0 : pas encore lancé.
    pid: AtomicU32,
    stopped: AtomicBool,
}

impl Job {
    fn new() -> Job {
        Job { since: SystemTime::now(), pid: AtomicU32::new(0), stopped: AtomicBool::new(false) }
    }

    /// Lancé juste après `stop`, il est arrêté aussitôt.
    fn take(&self, pid: u32) {
        self.pid.store(pid, SeqCst);
        if self.stopped.load(SeqCst) {
            self.stop();
        }
    }

    fn stop(&self) {
        self.stopped.store(true, SeqCst);
        let pid = self.pid.load(SeqCst);
        if pid != 0 {
            window::end_family(pid, self.since);
        }
    }
}

/// Le jeu en train d'être compilé.
struct Now {
    id: u64,
    key: String,
    title: String,
    progress: Progress,
    since: Instant,
    job: Arc<Job>,
    /// Le joueur l'a lancé : il s'ouvre dès qu'il est prêt.
    awaited: bool,
}

#[derive(Default)]
pub struct Prep {
    pub queue: VecDeque<String>,
    now: Option<Now>,
    started: u64,
    /// Pourquoi rien ne se compile alors qu'il reste des jeux, et quand y revoir.
    waiting: Option<(&'static str, Instant)>,
}

impl Prep {
    pub fn current(&self) -> Option<(&str, &Progress)> {
        self.now.as_ref().map(|n| (n.key.as_str(), &n.progress))
    }

    /// Les jeux qui attendent derrière lui.
    pub fn left(&self) -> usize {
        self.queue.len()
    }
}

/// Reste-t-il à compiler ce jeu d'office ?
fn needed(cfg: &Config, game: &Game) -> bool {
    let Some(engine) = cfg.engines.get(game.engine.id) else { return false };
    if game.encrypted || game.packed || game.code.is_empty() || cfg.prepared.get(&game.key).is_some_and(|v| v.is_empty() || *v == engine.version) {
        return false;
    }
    if game.engine.is_n64() {
        // Le menu d'ultranative tient la même liste.
        return !game.engine.home().join("jeux").join(&game.code).join("etat.txt").is_file();
    }
    cfg.built.get(&game.key).map_or_else(|| !game.engine.is_built(game), |v| *v != engine.version)
}

/// Le disque où ce moteur range ses jeux est-il presque plein ? Une cartouche N64 n'y prend presque rien.
fn short(engine: &Engine) -> bool {
    let home = engine.home();
    !engine.is_n64() && ["games", "discs"].iter().filter_map(|d| storage::space(&home.join(d)).or_else(|| storage::space(&home))).any(|(free, _)| free < ROOM)
}

/// Les favoris, puis les derniers joués, puis les autres dans l'ordre de la bibliothèque.
fn order(cfg: &Config, games: &[Game]) -> VecDeque<String> {
    let mut left: Vec<&Game> = games.iter().filter(|g| needed(cfg, g)).collect();
    left.sort_by_key(|g| std::cmp::Reverse((cfg.favourites.contains(&g.key), cfg.stats.get(&g.key).map_or(0, |s| s.last))));
    left.into_iter().map(|g| g.key.clone()).collect()
}

/// dolnative copie son programme à la fin : arrêté à ce moment-là, il en laisserait un incomplet, pris ensuite pour un jeu prêt.
fn clean(game: &Game, log: &std::path::Path, since: SystemTime) {
    if game.engine.id != "dolnative" || fs::read(log).is_ok_and(|b| String::from_utf8_lossy(&b).lines().any(|l| l.starts_with("ready: "))) {
        return;
    }
    let prefix = format!("{}-", game.code);
    for dir in fs::read_dir(game.engine.home().join("games")).into_iter().flatten().flatten() {
        let exe = dir.path().join("dolnative.exe");
        if dir.file_name().to_string_lossy().starts_with(&prefix) && fs::metadata(&exe).and_then(|m| m.modified()).is_ok_and(|t| t >= since) {
            let _ = fs::remove_file(exe);
        }
    }
}

impl App {
    /// Refait la liste : des jeux ou un moteur sont arrivés.
    pub fn plan_builds(&self) {
        let (mut cfg, games) = (self.cfg.clone(), self.games.clone());
        // Sans ses outils, un moteur échouerait à chaque jeu.
        cfg.engines.retain(|id, _| self.missing.get(id.as_str()).is_some_and(Vec::is_empty));
        self.background(async move { tokio::task::spawn_blocking(move || Event::ToBuild(order(&cfg, &games))).await.ok() });
    }

    pub fn builds_planned(&mut self, queue: VecDeque<String>) {
        self.prep.queue = queue;
        if let Some(now) = &self.prep.now {
            self.prep.queue.retain(|k| *k != now.key);
        }
    }

    /// À chaque image : arrête, ou passe au jeu suivant.
    pub fn keep_building(&mut self) {
        let blocked = !self.cfg.prepare || self.running.is_some() || self.boarding.is_some() || self.busy() || self.packing.is_some() || !self.installs.is_empty() || self.quit;
        if let Some(now) = &self.prep.now {
            if blocked && !now.awaited {
                self.stop_building();
            } else if !now.awaited && now.since.elapsed() > LONGEST {
                let key = now.key.clone();
                self.never_build(&key);
            }
            return;
        }
        if blocked || self.prep.queue.is_empty() || self.prep.waiting.is_some_and(|(_, until)| Instant::now() < until) {
            return;
        }
        let games = self.games.clone();
        let find = |key: &String| games.iter().find(|g| g.key == *key);
        let full: Vec<&str> = ENGINES.iter().filter(|e| short(e)).map(|e| e.id).collect();
        let next = self.prep.queue.iter().position(|k| find(k).is_none_or(|g| !full.contains(&g.engine.id)));
        let why = if crate::battery::device().is_some_and(|c| !c.charging) {
            Some(tr!("En pause : le PC est sur batterie."))
        } else {
            next.is_none().then(|| tr!("En pause : il reste moins de 10 Go sur le disque."))
        };
        self.prep.waiting = why.map(|w| (w, Instant::now() + Duration::from_secs(30)));
        if let (None, Some(at)) = (why, next)
            && let Some(game) = self.prep.queue.remove(at).as_ref().and_then(find).filter(|g| needed(&self.cfg, g))
        {
            self.start_building(game.clone());
        }
    }

    fn start_building(&mut self, game: Game) {
        self.prep.started += 1;
        let (id, job) = (self.prep.started, Arc::new(Job::new()));
        let progress = Progress { label: tr!("Compilation").into(), ..Progress::default() };
        self.prep.now = Some(Now { id, key: game.key.clone(), title: game.title.clone(), progress: progress.clone(), since: Instant::now(), job: job.clone(), awaited: false });
        let (cfg, data, log, send) = (self.cfg.clone(), self.dir.clone(), self.log_of(&game.key), self.remote());
        let work = move || -> Result<(), String> {
            if let Some((repo, dir)) = engines::names_of(&cfg, &game, &data).filter(|(_, dir)| !dir.is_dir()) {
                engines::fetch_names(repo, &dir)?;
            }
            let mut cmd = engines::prepare_command(&cfg, &game, &data)?;
            let out = fs::create_dir_all(data.join("journaux")).and_then(|()| File::create(&log)).map_err(|e| e.to_string())?;
            let err = out.try_clone().map_err(|e| e.to_string())?;
            let child = cmd.stdin(Stdio::null()).stdout(out).stderr(err).spawn().map_err(|e| e.to_string())?;
            job.take(child.id());
            let done = crate::follow(child, &log, progress, |p| send(Event::Building(id, p)));
            clean(&game, &log, job.since);
            match done {
                Event::Exited { error: Some(e), .. } => Err(e),
                _ => Ok(()),
            }
        };
        self.background(async move { Some(Event::Built(id, tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string())))) });
    }

    /// Le jeu interrompu reste le premier de la liste.
    pub fn stop_building(&mut self) {
        if let Some(now) = self.prep.now.take() {
            now.job.stop();
            self.prep.queue.push_front(now.key);
        }
    }

    /// Le joueur l'a arrêté ou supprimé, ou le moteur est bloqué : ce jeu ne se compile plus que lancé.
    pub fn never_build(&mut self, key: &str) {
        if self.prep.now.as_ref().is_some_and(|n| n.key == key) {
            self.stop_building();
        }
        self.prep.queue.retain(|k| k != key);
        self.cfg.prepared.insert(key.into(), String::new());
        self.save();
    }

    /// Le jeu lancé est celui qu'on compile : on finit, puis il s'ouvre. Un jeu N64 démarre aussi vite sans attendre.
    pub fn await_build(&mut self, game: &Game) -> bool {
        let Some(now) = self.prep.now.as_mut().filter(|n| n.key == game.key && !game.engine.is_n64()) else { return false };
        now.awaited = true;
        let progress = Progress { playing: false, ..now.progress.clone() };
        self.running = Some(Running { key: game.key.clone(), title: game.title.clone(), engine: game.engine.id, pid: 0, progress, stopped: None, since: Instant::now(), _wanted: Arc::default() });
        true
    }

    pub fn building(&mut self, id: u64, progress: Progress) {
        let Some(now) = self.prep.now.as_mut().filter(|n| n.id == id) else { return };
        // Entre deux étapes, le moteur n'annonce rien.
        let label = if progress.label.is_empty() { tr!("Compilation").into() } else { progress.label };
        now.progress = Progress { label, playing: false, ..progress };
        if now.awaited && let Some(r) = &mut self.running {
            r.progress = now.progress.clone();
        }
    }

    pub fn build_ended(&mut self, id: u64, done: Result<(), String>) {
        let Some(now) = self.prep.now.take_if(|n| n.id == id) else { return };
        let games = self.games.clone();
        let Some(game) = games.iter().find(|g| g.key == now.key) else { return };
        if let Some(version) = self.cfg.engines.get(game.engine.id).map(|e| e.version.clone()) {
            if done.is_ok() && !game.engine.is_n64() {
                self.cfg.built.insert(now.key.clone(), version.clone());
            }
            if done.is_ok() {
                self.note_pace(&now.key, game.engine.id, true);
                // Trois fois moins de place. S'il est attendu, il démarre d'abord : le bouton de Stockage le fera.
                if !now.awaited {
                    let game = game.clone();
                    self.background(async move {
                        let _ = tokio::task::spawn_blocking(move || storage::squeeze_build(&game)).await;
                        None
                    });
                }
            }
            // Raté aussi : on ne recommence qu'avec une autre version du moteur.
            self.cfg.prepared.insert(now.key.clone(), version);
            self.save();
        }
        if self.sheet.as_ref() == Some(&now.key) {
            self.built = game.engine.is_built(game);
        }
        if now.awaited && self.running.take_if(|r| r.pid == 0 && r.key == now.key).is_some() {
            match done {
                Ok(()) => self.start_game(game),
                Err(e) => self.toast(tr!("{0} s'est arrêté : {1}\nSon journal s'ouvre depuis sa fiche.", now.title, e)),
            }
        }
    }

    /// Où en est ce jeu, s'il se compile en ce moment.
    pub fn build_of(&self, key: &str) -> Option<String> {
        let now = self.prep.now.as_ref().filter(|n| n.key == key)?;
        let done = now.progress.share.map_or_else(|| now.progress.label.clone(), |s| format!("{} {:.0} %", now.progress.label, s * 100.0));
        Some([Some(done), self.remaining(key)].into_iter().flatten().collect::<Vec<_>>().join(", "))
    }

    /// La ligne des réglages.
    pub fn builds_note(&self) -> String {
        match (&self.prep.now, self.prep.waiting) {
            _ if !self.cfg.prepare => tr!("Chaque jeu attend son premier lancement pour être compilé.").into(),
            (Some(now), _) => tr!("{0} : {1}. Jeux à la suite : {2}", now.title, self.build_of(&now.key).unwrap_or_default(), self.prep.queue.len()),
            (None, Some((why, _))) if !self.prep.queue.is_empty() => why.into(),
            _ => tr!("Dès qu'un jeu est trouvé, un à la fois ; tout s'arrête pendant que tu joues.").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_what_is_left_favourites_first() {
        let game = |n: &str| Game {
            key: n.into(),
            title: n.into(),
            engine: &ENGINES[1],
            rom: "absent.iso".into(),
            inner: String::new(),
            code: format!("ESSAI-{n}"),
            cover: String::new(),
            english: String::new(),
            encrypted: n == "chiffré",
            packed: false,
        };
        let games = ["a", "b", "c", "à jour", "ancien", "raté", "jamais", "chiffré"].map(game);
        let mut cfg = Config::default();
        assert!(order(&cfg, &games).is_empty(), "sans moteur, rien à compiler");
        cfg.engines.insert("dolnative".into(), engines::Installed { version: "2".into(), ..Default::default() });
        cfg.built.extend([("à jour".into(), "2".into()), ("ancien".into(), "1".into())]);
        cfg.prepared.extend([("raté".into(), "2".into()), ("jamais".into(), String::new()), ("ancien".into(), "1".into())]);
        cfg.favourites.insert("c".into());
        cfg.stats.entry("b".into()).or_default().last = 5;
        assert_eq!(order(&cfg, &games), ["c", "b", "a", "ancien"]);
    }

    #[cfg(windows)]
    #[test]
    fn stopping_takes_the_children_too() {
        let job = Job::new();
        // cmd lance ping : c'est lui, l'enfant, qui doit s'arrêter aussi.
        let mut child = engines::quiet("cmd").args(["/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
        job.take(child.id());
        std::thread::sleep(Duration::from_millis(500));
        let pings = || String::from_utf8_lossy(&engines::quiet("tasklist").args(["/fi", "imagename eq ping.exe", "/nh"]).output().unwrap().stdout).matches("PING.EXE").count();
        let before = pings();
        job.stop();
        assert!(!child.wait().unwrap().success());
        assert!(before > 0 && pings() < before);
    }
}
