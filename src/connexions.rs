//! Wi-Fi, Bluetooth, son et luminosité, sans quitter Decompii ni lâcher la manette. Un fil à part parle au système, qui met
//! parfois plusieurs secondes à répondre ; chaque système a son fichier.
use crate::{
    App,
    ui::{self, GREEN, Icon, Kind, text},
};
use eframe::egui::{Align2, Color32, Context, Id, Key, Painter, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[cfg_attr(windows, path = "connexions/windows.rs")]
#[cfg_attr(target_os = "android", path = "connexions/android.rs")]
#[cfg_attr(all(unix, not(target_os = "android")), path = "connexions/linux.rs")]
mod os;

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    /// De 0 à 4.
    pub bars: u8,
    pub locked: bool,
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub live: bool,
}

/// Ce que le système en dit ; `None` : l'appareil n'a pas cette fonction.
#[derive(Clone, Default)]
pub struct Seen {
    pub wifi: Option<bool>,
    pub networks: Vec<Network>,
    /// Le système refuse de montrer les réseaux autour.
    pub hidden: bool,
    pub bluetooth: Option<bool>,
    pub devices: Vec<Device>,
    pub volume: Option<u8>,
    pub light: Option<u8>,
}

#[derive(Clone, Default)]
struct State {
    seen: Seen,
    read: bool,
    /// Trouvés par la dernière recherche, pas encore associés.
    found: Vec<Device>,
    /// Une demande est en cours ; `note` la dit, puis dit comment elle a fini.
    busy: bool,
    note: String,
    /// Le réseau qui attend son mot de passe.
    ask: Option<String>,
}

pub enum Order {
    Wifi(bool),
    Bluetooth(bool),
    Join(String, Option<String>),
    Find,
    Pair(String, String),
    /// Relier (Linux) ou oublier un appareil déjà associé.
    Link(String, String),
    Forget(String),
    Volume(bool),
    Light(bool),
}

pub enum Refusal {
    Password,
    Said(String),
}

impl From<&str> for Refusal {
    fn from(text: &str) -> Refusal {
        Refusal::Said(text.into())
    }
}

/// Ouvert avec le panneau : le fermer lâche `send`, et le fil s'arrête.
pub struct Links {
    state: Arc<Mutex<State>>,
    send: mpsc::Sender<Order>,
    draft: String,
    /// Deuxième appui attendu avant de couper ou d'oublier.
    sure: Option<Id>,
    /// L'interrupteur touché bouge tout de suite, sans attendre que le système ait fini.
    wish: Option<(Id, bool, Instant)>,
    /// Tout ce que le curseur peut atteindre à cette image.
    spots: Vec<(Id, Rect)>,
}

/// Les réseaux viennent des appareils du voisinage : un nom peut contenir n'importe quoi.
pub fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(64).collect::<String>().trim().to_string()
}

/// Un réseau par nom, celui qu'on utilise d'abord, puis les mieux reçus.
pub fn sorted(all: Vec<Network>) -> Vec<Network> {
    let mut kept: Vec<Network> = Vec::new();
    for n in all.into_iter().filter(|n| !n.name.is_empty()) {
        match kept.iter_mut().find(|k| k.name == n.name) {
            Some(k) => (k.bars, k.joined) = (k.bars.max(n.bars), k.joined | n.joined),
            None => kept.push(n),
        }
    }
    kept.sort_by(|a, b| (b.joined, b.bars, &a.name).cmp(&(a.joined, a.bars, &b.name)));
    kept
}

fn work(orders: mpsc::Receiver<Order>, state: Arc<Mutex<State>>, ctx: Context) {
    let tell = |change: &dyn Fn(&mut State)| {
        change(&mut state.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        ctx.request_repaint();
    };
    let trial = std::env::var_os("DECOMPII_CONNEXIONS").is_some();
    let mut pretend = trial.then(trial_state);
    let read = |scan: bool, pretend: &Option<Seen>| {
        let seen = pretend.clone().unwrap_or_else(|| os::read(scan));
        tell(&|s| {
            s.found.retain(|f| !seen.devices.iter().any(|d| d.id == f.id));
            (s.seen, s.read) = (seen.clone(), true);
        });
    };
    // Tout de suite ce qui est déjà connu, puis ce que trouve une vraie recherche.
    read(false, &pretend);
    read(true, &pretend);
    let mut turn = 0;
    loop {
        let order = match orders.recv_timeout(Duration::from_secs(5)) {
            Ok(order) => order,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                turn += 1;
                read(turn % 4 == 0, &pretend);
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        // Un cran de son ou de lumière ne relit pas tout le reste.
        if let Order::Volume(up) | Order::Light(up) = order {
            let sound = matches!(order, Order::Volume(_));
            let level = match &mut pretend {
                Some(p) => {
                    let at = if sound { &mut p.volume } else { &mut p.light };
                    *at = at.map(|v| if up { (v + 5).min(100) } else { v.saturating_sub(5) });
                    *at
                }
                None if sound => os::volume(up),
                None => os::light(up),
            };
            tell(&|s| *(if sound { &mut s.seen.volume } else { &mut s.seen.light }) = level);
            continue;
        }
        let doing = match &order {
            Order::Join(name, _) | Order::Link(_, name) => tr!("Connexion à {0}…", name),
            Order::Find => tr!("Recherche… Mets ta manette ou ton casque en mode association.").into(),
            Order::Pair(_, name) => tr!("Association de {0}…", name),
            _ => String::new(),
        };
        tell(&|s| (s.busy, s.note, s.ask) = (true, doing.clone(), None));
        let say = |note: String| tell(&|s| s.note = note.clone());
        let done = match &mut pretend {
            Some(p) => trial_act(p, &order),
            None => os::act(&order, &say),
        };
        if let (Order::Find, Ok(found)) = (&order, &done) {
            let note = if found.is_empty() { tr!("Aucun nouvel appareil trouvé") } else { tr!("Choisis l'appareil à associer") };
            tell(&|s| (s.found, s.note) = (found.clone(), note.into()));
        } else {
            tell(&|s| match &done {
                Ok(_) => s.note = match &order {
                    Order::Join(name, _) | Order::Link(_, name) => tr!("Relié à {0}", name),
                    Order::Pair(_, name) => tr!("{0} est associé", name),
                    _ => String::new(),
                },
                Err(Refusal::Said(why)) => s.note.clone_from(why),
                Err(Refusal::Password) => {
                    if let Order::Join(name, tried) = &order {
                        s.note = if tried.is_some() { tr!("Mot de passe refusé").into() } else { String::new() };
                        s.ask = Some(name.clone());
                    }
                }
            });
        }
        read(false, &pretend);
        tell(&|s| s.busy = false);
    }
}

/// Une page de réglages du système ; un essai n'ouvre rien sur le vrai appareil.
fn settings(page: &str) {
    if std::env::var_os("DECOMPII_CONNEXIONS").is_none() {
        os::settings(page);
    }
}

/// `DECOMPII_CONNEXIONS` : de faux réseaux et de faux appareils, pour essayer sans rien couper.
fn trial_state() -> Seen {
    let network = |name: &str, bars, locked, joined| Network { name: name.into(), bars, locked, joined };
    let device = |id: &str, name: &str, live| Device { id: id.into(), name: name.into(), paired: true, live };
    Seen {
        wifi: Some(true),
        networks: vec![network("Maison", 4, true, true), network("Maison-5G", 3, true, false), network("Voisin du dessus", 2, true, false), network("Café", 1, false, false)],
        hidden: std::env::var("DECOMPII_CONNEXIONS").is_ok_and(|v| v == "caches"),
        bluetooth: Some(true),
        devices: vec![device("a", "Xbox Wireless Controller", true), device("b", "Casque du salon", false)],
        volume: Some(45),
        light: Some(70),
    }
}

fn trial_act(p: &mut Seen, order: &Order) -> Result<Vec<Device>, Refusal> {
    std::thread::sleep(Duration::from_millis(900));
    match order {
        Order::Wifi(on) => p.wifi = Some(*on),
        Order::Bluetooth(on) => p.bluetooth = Some(*on),
        Order::Join(name, word) => {
            let locked = p.networks.iter().any(|n| n.name == *name && n.locked);
            if locked && word.as_deref() != Some("azerty") {
                return Err(Refusal::Password);
            }
            p.networks.iter_mut().for_each(|n| n.joined = n.name == *name);
            p.networks = sorted(std::mem::take(&mut p.networks));
        }
        Order::Find => return Ok(vec![Device { id: "c".into(), name: "8BitDo Pro 2".into(), paired: false, live: false }]),
        Order::Pair(id, name) => p.devices.push(Device { id: id.clone(), name: name.clone(), paired: true, live: true }),
        Order::Link(id, _) => p.devices.iter_mut().filter(|d| d.id == *id).for_each(|d| d.live = true),
        Order::Forget(id) => p.devices.retain(|d| d.id != *id),
        Order::Volume(_) | Order::Light(_) => {}
    }
    Ok(Vec::new())
}

/// Les quatre barres d'un réseau.
fn bars(p: &Painter, right: Pos2, level: u8, ink: Color32) {
    for i in 0..4u8 {
        let (x, tall) = (right.x - 22.0 + f32::from(i) * 6.0, 5.0 + f32::from(i) * 3.5);
        let r = Rect::from_min_max(pos2(x, right.y + 8.0 - tall), pos2(x + 4.0, right.y + 8.0));
        p.rect_filled(r, 1.5, if i < level { ink } else { ink.gamma_multiply(0.25) });
    }
}

fn padlock(p: &Painter, c: Pos2, ink: Color32) {
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 3.0), vec2(11.0, 9.0)), 2.0, ink);
    p.line((0..=10).map(|i| c + vec2(0.0, -1.5) - 3.7 * Vec2::angled(i as f32 / 10.0 * std::f32::consts::PI)).collect(), Stroke::new(1.7, ink));
}

/// Trois points qui se suivent, tant que le système travaille.
fn busy(p: &Painter, at: Pos2, time: f32, ink: Color32) {
    for i in 0..3 {
        let up = (time * 5.0 - i as f32 * 0.7).sin().max(0.0);
        p.circle_filled(at + vec2(i as f32 * 11.0, -4.0 * up), 3.4, ink.gamma_multiply(0.45 + 0.55 * up));
    }
}

/// Le plus proche dans le sens de cette flèche. S'écarter de la ligne droite coûte plus cher qu'aller loin.
fn beside(from: Rect, spots: &[(Id, Rect)], key: Key) -> Option<Id> {
    let cost = |to: &Rect| {
        let (x, y) = ((to.left() - from.right()).max(from.left() - to.right()).max(0.0), (to.top() - from.bottom()).max(from.top() - to.bottom()).max(0.0));
        let (ahead, aside) = match key {
            Key::ArrowUp => (from.top() - to.bottom(), x),
            Key::ArrowDown => (to.top() - from.bottom(), x),
            Key::ArrowLeft => (from.left() - to.right(), y),
            _ => (to.left() - from.right(), y),
        };
        (ahead >= -4.0).then_some(ahead + 3.0 * aside)
    };
    spots.iter().filter_map(|(id, r)| Some((*id, cost(r)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
}

const ROWS: usize = 5;

impl App {
    pub fn open_links(&mut self) {
        if self.asking() {
            return; // la question d'abord : elle serait cachée dessous
        }
        let (send, orders) = mpsc::channel();
        let state = Arc::<Mutex<State>>::default();
        let (shared, ctx) = (state.clone(), self.ctx.clone());
        std::thread::spawn(move || work(orders, shared, ctx));
        self.links = Some(Links { state, send, draft: String::new(), sure: None, wish: None, spots: Vec::new() });
        (self.displaying, self.ux.refocus) = (false, None);
    }

    /// Retour : d'abord le mot de passe demandé, puis le panneau.
    pub fn close_links(&mut self) -> bool {
        let Some(links) = &mut self.links else { return false };
        links.draft.clear();
        if links.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).ask.take().is_none() {
            self.links = None;
            self.ux.refocus = Some(Id::unique("bouton connexions"));
        }
        true
    }

    pub fn show_links(&mut self, ctx: &Context) {
        let Some(mut links) = self.links.take() else { return };
        let state = links.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        (self.ux.first, self.ux.last) = (None, None);
        let mut close = false;
        // Rien à lister : un petit panneau suffit.
        let bare = state.read && state.seen.wifi.is_none() && state.seen.bluetooth.is_none();
        let size = vec2(900.0, if os::LISTS && !bare { 566.0 } else { 340.0 });
        let beside = ui::popup(ctx, "panneau connexions", size, 150, self.upper, |ui, rect| close = self.links_panel(ui, rect, &mut links, &state));
        self.links = Some(links);
        if close || beside {
            self.links = None;
            self.ux.refocus = Some(Id::unique("bouton connexions"));
        } else if state.read && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            // Le curseur attend la liste : il arrive sur les réseaux, pas sur ce qui était dessiné avant eux.
            self.ux.refocus = self.ux.first;
        }
    }

    fn links_panel(&mut self, ui: &mut Ui, rect: Rect, links: &mut Links, state: &State) -> bool {
        let (pal, p, seen) = (self.ux.pal, ui.painter().clone(), &state.seen);
        self.ux.shadow(&p, rect, 30.0, 24);
        ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
        let space = rect.shrink(28.0);
        links.spots.clear();
        let title = text(&p, space.min, Align2::LEFT_TOP, tr!("Connexions"), 26.0, true, pal.text, 360.0);
        let mut close = false;
        let top = |right: f32, wide: f32| Rect::from_min_size(pos2(space.right() - right - wide, space.top() - 4.0), vec2(wide, 42.0));
        let system = if cfg!(windows) { tr!("Réglages de Windows") } else { tr!("Réglages du système") };
        if os::SETTINGS && self.links_button(ui, top(132.0, 260.0), "connexions système", system, Kind::Plain, links) {
            settings("");
        }
        if self.links_button(ui, top(0.0, 120.0), "fermer connexions", tr!("Fermer"), Kind::Plain, links) {
            close = true;
        }

        // Son et luminosité, côte à côte.
        let half = (space.width() - 24.0) / 2.0;
        let mut y = title.bottom() + 18.0;
        let levels = [(Icon::Sound, tr!("Son"), seen.volume, true), (Icon::Sun, tr!("Luminosité"), seen.light, false)];
        for (i, (icon, label, level, sound)) in levels.into_iter().enumerate() {
            let Some(level) = level else { continue };
            let row = Rect::from_min_size(pos2(space.left() + i as f32 * (half + 24.0), y), vec2(half, 44.0));
            self.ux.skin.icon(&p, row.left_center() + vec2(18.0, 0.0), 10.0, icon, pal.ink(pal.accent));
            text(&p, row.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, label, 16.0, true, pal.text, 92.0);
            let bar = Rect::from_min_max(pos2(row.left() + 138.0, row.center().y - 4.0), pos2(row.right() - 178.0, row.center().y + 4.0));
            let full = ui.ctx().animate_value_with_time(Id::unique((label, "niveau")), f32::from(level) / 100.0, 0.18);
            let knob = pos2(bar.left() + bar.width() * full, bar.center().y);
            p.rect_filled(bar, 4.0, pal.text.gamma_multiply(0.15));
            p.rect_filled(bar.with_max_x(knob.x), 4.0, pal.accent);
            p.circle_filled(knob, 7.5, Color32::WHITE);
            text(&p, pos2(row.right() - 164.0, row.center().y), Align2::LEFT_CENTER, &format!("{level} %"), 15.0, false, pal.text, 48.0);
            for (n, sign) in ["−", "+"].into_iter().enumerate() {
                let (r, id) = (Rect::from_min_size(row.right_top() + vec2(-110.0 + n as f32 * 60.0, 0.0), vec2(50.0, 44.0)), Id::unique((label, sign)));
                links.spots.push((id, r));
                if self.ux.sign(ui, r, id, &format!("{label} {sign}"), sign, Kind::Plain) {
                    let _ = links.send.send(if sound { Order::Volume(n == 1) } else { Order::Light(n == 1) });
                }
            }
        }
        y += 60.0;
        let foot = space.bottom() - 26.0;
        let half_at = |i: f32| Rect::from_min_max(pos2(space.left() + i * (half + 24.0), y), pos2(space.left() + i * (half + 24.0) + half, foot - 8.0));
        if state.read {
            self.links_wifi(ui, half_at(0.0), links, state);
            self.links_bluetooth(ui, half_at(1.0), links, state);
        }
        let note = if state.read { state.note.as_str() } else { tr!("Un instant…") };
        let working = state.busy || !state.read;
        links.wish = links.wish.filter(|w| state.busy || w.2.elapsed() < Duration::from_millis(400));
        if links.wish.is_some() {
            ui.ctx().request_repaint();
        }
        if working {
            busy(&p, pos2(space.left() + 8.0, space.bottom() - 5.0), ui.input(|i| i.time) as f32, pal.accent);
            ui.ctx().request_repaint();
        }
        text(&p, pos2(space.left() + if working { 46.0 } else { 4.0 }, space.bottom() - 6.0), Align2::LEFT_CENTER, note, 15.0, true, pal.text, space.width() - 46.0);
        if !note.is_empty() && self.ux.spoken.is_empty() {
            self.ux.spoken = note.into();
        }
        self.links_steer(ui, &links.spots);
        close
    }

    /// Les flèches vont au plus proche dans leur sens : celles d'egui ne regardent que les centres, et sautaient des boutons.
    fn links_steer(&mut self, ui: &Ui, spots: &[(Id, Rect)]) {
        let Some(here) = ui.memory(|m| m.focused()) else { return };
        let Some((_, from)) = spots.iter().find(|s| s.0 == here) else { return };
        ui.memory_mut(|m| m.set_focus_lock_filter(here, eframe::egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        let pressed = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight].into_iter().find(|k| ui.input(|i| i.key_pressed(*k)));
        if let Some(to) = pressed.and_then(|key| beside(*from, spots, key)) {
            self.ux.refocus = Some(to);
        }
    }

    /// Le titre d'une colonne et son interrupteur ; rend l'état demandé. Couper le Bluetooth se confirme : la manette peut en dépendre.
    #[allow(clippy::too_many_arguments)]
    fn links_head(&mut self, ui: &Ui, r: Rect, (icon, name): (Icon, &str), on: Option<bool>, none: &str, links: &mut Links, careful: bool) -> Option<bool> {
        let (pal, p) = (self.ux.pal, ui.painter());
        p.rect_filled(r, 20.0, pal.plate[0].gamma_multiply(0.7));
        p.rect_stroke(r, 20.0, Stroke::new(1.0, pal.edge), eframe::egui::StrokeKind::Inside);
        let id = Id::unique((icon as u8, "interrupteur"));
        let wish = links.wish.filter(|w| w.0 == id).map(|w| w.1);
        let on = on.map(|on| wish.unwrap_or(on));
        let bar = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(r.width() - 12.0, 50.0));
        let slide = ui.ctx().animate_bool_with_time(id.with("teinte"), on == Some(true), 0.16);
        let ink = pal.muted.lerp_to_gamma(pal.ink(pal.accent), slide);
        let left = if on.is_none() { r.min + vec2(28.0, 32.0) } else { bar.left_center() + vec2(24.0, 0.0) };
        let word = text(p, left + vec2(22.0, 0.0), Align2::LEFT_CENTER, name, 19.0, true, pal.text, 130.0);
        let Some(on) = on else {
            self.ux.skin.icon(p, left, 9.5, icon, ink);
            ui::paragraph(p, r.min + vec2(18.0, 58.0), none, 15.0, false, pal.muted, r.width() - 36.0, 3);
            return None;
        };
        let sure = links.sure == Some(id);
        let state = if sure { tr!("Couper quand même ?") } else if on { tr!("Activé") } else { tr!("Désactivé") };
        let resp = self.ux.hit(ui, bar, id, &format!("{name}  ·  {state}"));
        links.spots.push((id, bar));
        let glow = ui.ctx().animate_bool_with_time(id.with("survol"), resp.hovered() || resp.has_focus(), 0.12);
        p.rect_filled(bar, 15.0, pal.text.gamma_multiply(0.09 * glow));
        self.ux.skin.icon(p, left, 9.5, icon, ink);
        let track = Rect::from_center_size(pos2(bar.right() - 40.0, bar.center().y), vec2(56.0, 30.0));
        ui::switch(ui, track, id, on, &pal);
        text(p, pos2(track.left() - 12.0, bar.center().y), Align2::RIGHT_CENTER, state, 14.0, sure, if sure { pal.ink(pal.accent) } else { pal.muted }, track.left() - 24.0 - word.right());
        if resp.has_focus() {
            self.ux.ring(ui, bar, 15.0);
        }
        if !resp.clicked() || wish.is_some() || on && careful && os::LISTS && links.sure.replace(id) != Some(id) {
            return None;
        }
        links.sure = None;
        links.wish = os::LISTS.then(|| (id, !on, Instant::now()));
        Some(!on)
    }

    /// Une ligne d'une liste, qui arrive à son tour ; rend vrai si elle est choisie.
    fn links_row(&mut self, ui: &mut Ui, (turn, r): (usize, Rect), id: Id, (name, more, wave): (&str, &str, Option<(u8, bool)>), live: bool, links: &mut Links) -> bool {
        let pal = self.ux.pal;
        let resp = self.ux.hit(ui, r, id, name);
        links.spots.push((id, r));
        // La suivante part un peu après : la liste se déroule au lieu de tomber d'un bloc.
        let (wait, lasts) = (0.06 + 0.045 * turn as f32, 0.24);
        let t = ((ui::arriving(ui.ctx(), id, wait + lasts) * (wait + lasts) - wait) / lasts).clamp(0.0, 1.0);
        // Tout juste relié, sous nos yeux : une onde part du point, et cela s'entend.
        let won = if live { ui::arriving(ui.ctx(), id.with("relié"), 0.7) } else { 1.0 };
        if won == 0.0 && t >= 1.0 {
            self.sound(crate::sounds::Cue::Pop);
        }
        ui::rise(ui, r, t, (1.0, 14.0, 0.0), |ui| {
            let p = ui.painter();
            let lit = ui.ctx().animate_bool_with_time(id.with("survol"), resp.hovered() || resp.has_focus(), 0.12);
            p.rect_filled(r, 12.0, if live { GREEN.gamma_multiply(0.13 + 0.08 * lit) } else { pal.text.gamma_multiply(0.05 + 0.08 * lit) });
            if live {
                // Le point d'un appareil relié respire doucement, tant que le panneau s'anime.
                let breath = (ui.input(|i| i.time) as f32 * 2.2).sin() * 0.5 + 0.5;
                p.circle_filled(r.left_center() + vec2(14.0, 0.0), 4.5 + 3.5 * breath, GREEN.gamma_multiply(0.22));
                p.circle_filled(r.left_center() + vec2(14.0, 0.0), 4.5, GREEN);
                if won < 1.0 {
                    p.circle_stroke(r.left_center() + vec2(14.0, 0.0), 5.0 + 20.0 * won, Stroke::new(2.5, GREEN.gamma_multiply(1.0 - won)));
                }
            }
            if let Some((level, locked)) = wave {
                bars(p, r.right_center() + vec2(34.0, 0.0), level, pal.text);
                if locked {
                    padlock(p, r.right_center() - vec2(18.0, 0.0), pal.muted);
                }
            }
            let wide = if more.is_empty() { 0.0 } else { text(p, r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, more, 13.0, false, pal.muted, 150.0).width() + 12.0 };
            text(p, r.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, name, 16.0, true, pal.text, r.width() - 40.0 - wide);
        });
        if resp.has_focus() {
            self.ux.ring(ui, r, 12.0);
        }
        resp.clicked()
    }

    /// Un bouton du panneau, que les flèches savent trouver.
    fn links_button(&mut self, ui: &Ui, r: Rect, name: &str, label: &str, kind: Kind, links: &mut Links) -> bool {
        links.spots.push((Id::unique(name), r));
        self.ux.button(ui, r, Id::unique(name), label, kind)
    }

    fn links_wifi(&mut self, ui: &mut Ui, r: Rect, links: &mut Links, state: &State) {
        let (pal, seen) = (self.ux.pal, &state.seen);
        if let Some(on) = self.links_head(ui, r, (Icon::Links, tr!("Wi-Fi")), seen.wifi, tr!("Pas de carte Wi-Fi sur cet appareil."), links, false) {
            if os::LISTS {
                let _ = links.send.send(Order::Wifi(on));
            } else {
                settings("wifi");
            }
        }
        let line = |i: usize| Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 64.0 + i as f32 * 48.0), vec2(r.width() - 24.0, 42.0));
        if seen.wifi.is_none() {
            return;
        }
        if !os::LISTS {
            self.ux.first = Some(Id::unique((Icon::Links as u8, "interrupteur")));
            text(ui.painter(), r.min + vec2(18.0, 80.0), Align2::LEFT_CENTER, tr!("Réglages du système"), 15.0, false, pal.muted, r.width() - 36.0);
            return;
        }
        if seen.wifi == Some(false) {
            return;
        }
        if let Some(name) = &state.ask {
            text(ui.painter(), line(0).left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, name, 17.0, true, pal.text, r.width() - 40.0);
            let field = Id::unique("mot de passe wifi");
            self.ux.first = Some(field);
            links.spots.push((field, line(1)));
            let left = self.ux.secret(ui, line(1), field, &mut links.draft, tr!("Mot de passe"), 63);
            let entered = left && ui.input(|i| i.key_pressed(Key::Enter));
            let [a, b] = [0.0, 1.0].map(|i| Rect::from_min_size(line(2).min + vec2(i * (line(2).width() + 10.0) / 2.0, 6.0), vec2((line(2).width() - 10.0) / 2.0, 42.0)));
            if (self.links_button(ui, a, "joindre wifi", tr!("Se connecter"), Kind::Primary, links) || entered) && !links.draft.is_empty() && !state.busy {
                let _ = links.send.send(Order::Join(name.clone(), Some(std::mem::take(&mut links.draft))));
            }
            if self.links_button(ui, b, "renoncer wifi", tr!("Annuler"), Kind::Plain, links) {
                links.draft.clear();
                links.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).ask = None;
            }
            return;
        }
        if seen.hidden {
            // Windows 11 range les réseaux autour avec la position : sans cet accord, il ne les montre à aucun programme.
            let why = tr!("Windows ne montre les réseaux autour que si la localisation est permise. Sa propre liste, elle, marche toujours.");
            let end = ui::paragraph(ui.painter(), line(0).min + vec2(6.0, 4.0), why, 15.0, false, pal.muted, r.width() - 36.0, 4);
            self.ux.first = Some(Id::unique("liste wifi"));
            let button = |i: f32| Rect::from_min_size(pos2(line(0).left(), end.bottom() + 12.0 + i * 50.0), vec2(line(0).width(), 42.0));
            if self.links_button(ui, button(0.0), "liste wifi", tr!("Choisir un réseau"), Kind::Primary, links) {
                settings("wifi");
            }
            if self.links_button(ui, button(1.0), "position", tr!("Permettre la localisation"), Kind::Plain, links) {
                settings("position");
            }
            return;
        }
        for (i, n) in seen.networks.iter().take(ROWS).enumerate() {
            let row = line(i);
            let id = Id::unique(("réseau", &n.name));
            if i == 0 {
                self.ux.first = Some(id);
            }
            let word = if n.joined { tr!("Relié") } else if n.locked { "" } else { tr!("Ouvert") };
            if self.links_row(ui, (i, row.with_max_x(row.right() - 40.0)), id, (&n.name, word, Some((n.bars, n.locked && !n.joined))), n.joined, links) && !n.joined && !state.busy {
                let _ = links.send.send(Order::Join(n.name.clone(), None));
            }
        }
        if seen.networks.is_empty() {
            text(ui.painter(), line(0).left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, tr!("Aucun réseau trouvé"), 15.0, false, pal.muted, r.width() - 40.0);
        }
        // shortcut: les cinq mieux reçus, les autres par la liste du système ; faire défiler ici si quelqu'un en a besoin.
        if os::SETTINGS && seen.networks.len() > ROWS && self.links_button(ui, line(ROWS), "autres réseaux", tr!("Autres réseaux"), Kind::Plain, links) {
            settings("wifi");
        }
    }

    fn links_bluetooth(&mut self, ui: &mut Ui, r: Rect, links: &mut Links, state: &State) {
        let (pal, seen) = (self.ux.pal, &state.seen);
        if let Some(on) = self.links_head(ui, r, (Icon::Bluetooth, "Bluetooth"), seen.bluetooth, tr!("Pas de Bluetooth sur cet appareil."), links, true) {
            if os::LISTS {
                let _ = links.send.send(Order::Bluetooth(on));
            } else {
                settings("bluetooth");
            }
        }
        if !os::LISTS {
            text(ui.painter(), r.min + vec2(18.0, 80.0), Align2::LEFT_CENTER, tr!("Réglages du système"), 15.0, false, pal.muted, r.width() - 36.0);
            return;
        }
        if seen.bluetooth != Some(true) {
            return;
        }
        let line = |i: usize| Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 64.0 + i as f32 * 48.0), vec2(r.width() - 24.0, 42.0));
        // Les nouveaux d'abord : c'est eux qu'on vient de chercher.
        for (i, d) in state.found.iter().chain(&seen.devices).take(ROWS).enumerate() {
            let id = Id::unique(("appareil", &d.id));
            let sure = links.sure == Some(id);
            let word = match () {
                _ if sure => tr!("Oublier ?"),
                _ if !d.paired => tr!("Associer"),
                _ if d.live => tr!("Relié"),
                _ if os::LINKS => tr!("Relier"),
                _ => "",
            };
            if !self.links_row(ui, (i, line(i)), id, (&d.name, word, None), d.live, links) || state.busy {
                continue;
            }
            let order = match () {
                _ if !d.paired => Some(Order::Pair(d.id.clone(), d.name.clone())),
                _ if os::LINKS && !d.live => Some(Order::Link(d.id.clone(), d.name.clone())),
                _ if sure => Some(Order::Forget(d.id.clone())),
                _ => None,
            };
            links.sure = order.is_none().then_some(id);
            if let Some(order) = order {
                let _ = links.send.send(order);
            }
        }
        let find = Rect::from_min_size(line(ROWS).min, vec2(line(ROWS).width(), 42.0));
        if self.links_button(ui, find, "chercher bluetooth", tr!("Ajouter une manette ou un casque"), Kind::Plain, links) && !state.busy {
            let _ = links.send.send(Order::Find);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks_are_named_once_and_the_joined_one_comes_first() {
        let n = |name: &str, bars, joined| Network { name: name.into(), bars, locked: true, joined };
        let got = sorted(vec![n("b", 2, false), n("", 4, false), n("a", 1, true), n("b", 4, false), n("c", 3, false)]);
        assert_eq!(got, [n("a", 1, true), n("b", 4, false), n("c", 3, false)]);
        assert_eq!(clean(" Mon\u{7} réseau\n"), "Mon réseau");
    }

    #[test]
    fn the_arrows_go_straight_ahead() {
        let at = |x: f32, y: f32, w: f32| Rect::from_min_size(pos2(x, y), vec2(w, 42.0));
        let ids = ["système", "moins", "wifi", "maison", "manette"].map(Id::unique);
        let spots: Vec<_> = ids.into_iter().zip([at(474.0, 0.0, 210.0), at(350.0, 50.0, 50.0), at(110.0, 110.0, 330.0), at(116.0, 170.0, 280.0), at(460.0, 170.0, 330.0)]).collect();
        let go = |n: usize, key| beside(spots[n].1, &spots, key);
        assert_eq!([go(0, Key::ArrowDown), go(1, Key::ArrowDown), go(3, Key::ArrowRight), go(4, Key::ArrowLeft), go(3, Key::ArrowDown)], [Some(ids[4]), Some(ids[2]), Some(ids[4]), Some(ids[3]), None]);
    }

    #[test]
    fn a_locked_network_asks_for_its_password() {
        let mut p = trial_state();
        assert!(matches!(trial_act(&mut p, &Order::Join("Maison-5G".into(), None)), Err(Refusal::Password)));
        assert!(trial_act(&mut p, &Order::Join("Maison-5G".into(), Some("azerty".into()))).is_ok());
        assert_eq!((p.networks[0].name.as_str(), p.networks.iter().filter(|n| n.joined).count()), ("Maison-5G", 1));
    }
}
