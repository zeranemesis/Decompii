//! Manette : chaque bouton devient une touche, egui s'occupe du reste (focus, clic, champs).
use eframe::egui::{Event, Key, Modifiers, RawInput};
#[cfg(not(target_os = "android"))]
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs, PowerInfo};
use std::{collections::BTreeMap, time::{Duration, Instant}};

const DELAY: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(95);
const BRISK: Duration = Duration::from_millis(40);

pub struct Pad {
    #[cfg(not(target_os = "android"))]
    gilrs: Option<Gilrs>,
    #[cfg(target_os = "android")]
    hands: crate::android::Hands,
    /// Vrai si la dernière action venait de la manette : change les touches affichées.
    pub used: bool,
    /// `DECOMPII_MANETTE` : le clavier passe pour une manette, pour les essais.
    played: bool,
    held: Option<(Key, Instant)>,
    /// Le curseur est sur ce qui se déplace : Valider attend de savoir si l'appui est long. `took` : il vient de l'être.
    pub patient: bool,
    pub took: bool,
    press: Option<Press>,
    /// Le bouton de chaque action, dans l'ordre de `ACTIONS`.
    map: [&'static str; ACTIONS.len()],
    /// L'action qui attend son nouveau bouton, puis le bouton reçu.
    pub waiting: Option<usize>,
    pub caught: Option<(usize, &'static str)>,
    /// Le test des boutons : ils ne font plus rien, sauf Start + Select ensemble, qui le finit.
    pub testing: bool,
    /// Sur une toile, la direction tenue avance plus vite.
    pub brisk: bool,
    /// La dernière manette touchée : c'est elle que le test montre.
    #[cfg(not(target_os = "android"))]
    last: Option<GamepadId>,
    /// La prise de l'adaptateur GameCube, si la dernière touchée y est branchée.
    #[cfg(not(target_os = "android"))]
    cube: Option<usize>,
    /// Depuis quand Decompii est derrière, sans manette ; gilrs a été fermé pour cela (voir `rest`).
    #[cfg(not(target_os = "android"))]
    idle: Option<Instant>,
    #[cfg(not(target_os = "android"))]
    closed: bool,
}

/// La famille de la manette, pour la dessiner avec ses boutons à elle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brand {
    Xbox,
    PlayStation,
    Nintendo,
    GameCube,
    Other,
}

/// D'après le fabricant USB, sinon le nom que donne le pilote.
pub fn brand(vendor: Option<u16>, name: &str) -> Brand {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match vendor {
        Some(0x045e) => Brand::Xbox,
        Some(0x054c) => Brand::PlayStation,
        Some(0x057e) => Brand::Nintendo,
        _ if has(&["xbox", "xinput", "x-box"]) => Brand::Xbox,
        _ if has(&["playstation", "dualsense", "dualshock", "ps3", "ps4", "ps5", "sony"]) => Brand::PlayStation,
        _ if has(&["nintendo", "switch", "pro controller", "joy-con", "joycon"]) => Brand::Nintendo,
        _ => Brand::Other,
    }
}

/// Ce que la manette fait à l'instant : boutons tenus (noms Xbox, plus la croix et Home), sticks et gâchettes.
#[derive(Default)]
pub struct Live {
    pub name: String,
    pub brand: Option<Brand>,
    pub pressed: Vec<&'static str>,
    /// Gauche x, y puis droit x, y ; y vers le haut.
    pub sticks: [f32; 4],
    pub triggers: [f32; 2],
}

/// Ce que fait chaque bouton, dans l'ordre des réglages : son nom, la touche qu'il imite et son bouton d'origine.
pub const ACTIONS: [(&str, Key, &str); 10] = [
    (later!("Valider"), Key::Enter, "A"),
    (later!("Retour"), Key::Escape, "B"),
    (later!("Favori"), Key::F, "X"),
    (later!("Ranger"), Key::R, "Y"),
    (later!("Onglet précédent"), Key::PageUp, "LB"),
    (later!("Onglet suivant"), Key::PageDown, "RB"),
    (later!("Saut en arrière"), Key::Home, "LT"),
    (later!("Saut en avant"), Key::End, "RT"),
    (later!("Big Picture"), Key::F11, "Select"),
    (later!("Répondre"), Key::T, "Start"),
];

/// Les boutons, sous leur nom de manette Xbox. La croix et le stick restent au déplacement, Home à Windows.
#[cfg(not(target_os = "android"))]
const BUTTONS: [(Button, &str); 17] = [
    (Button::South, "A"),
    (Button::East, "B"),
    (Button::West, "X"),
    (Button::North, "Y"),
    (Button::LeftTrigger, "LB"),
    (Button::RightTrigger, "RB"),
    (Button::LeftTrigger2, "LT"),
    (Button::RightTrigger2, "RT"),
    (Button::Select, "Select"),
    (Button::Start, "Start"),
    (Button::LeftThumb, "L3"),
    (Button::RightThumb, "R3"),
    (Button::DPadUp, later!("Haut")),
    (Button::DPadDown, later!("Bas")),
    (Button::DPadLeft, later!("Gauche")),
    (Button::DPadRight, later!("Droite")),
    (Button::Mode, "Home"),
];

/// Les boutons choisis par le joueur, sur ceux d'origine. Deux actions ne partagent jamais un bouton : la dernière choisie le
/// prend, l'autre récupère celui qu'elle laissait.
pub fn mapped(chosen: &BTreeMap<String, String>) -> [&'static str; ACTIONS.len()] {
    let mut map = ACTIONS.map(|a| a.2);
    for (i, (name, ..)) in ACTIONS.iter().enumerate() {
        let Some(button) = chosen.get(*name).and_then(|b| ACTIONS.iter().map(|a| a.2).chain(["L3", "R3"]).find(|n| n == b)) else { continue };
        if let Some(other) = map.iter().position(|b| *b == button) {
            map[other] = map[i];
        }
        map[i] = button;
    }
    map
}

#[cfg(not(target_os = "android"))]
fn name(button: Button) -> Option<&'static str> {
    BUTTONS.iter().find(|b| b.0 == button).map(|b| b.1)
}

/// La touche d'un bouton, d'après son nom.
fn key(name: &str, map: &[&str; ACTIONS.len()]) -> Option<Key> {
    Some(match name {
        "Haut" => Key::ArrowUp,
        "Bas" => Key::ArrowDown,
        "Gauche" => Key::ArrowLeft,
        "Droite" => Key::ArrowRight,
        _ => ACTIONS[map.iter().position(|m| *m == name)?].1,
    })
}

/// La direction d'un stick assez penché ; y vers le haut.
#[cfg(not(target_os = "android"))]
fn lean(x: f32, y: f32) -> Option<Key> {
    let tilt = |v: f32, other: f32| v > 0.55 && v >= other.abs();
    [(tilt(y, x), Key::ArrowUp), (tilt(-y, x), Key::ArrowDown), (tilt(-x, y), Key::ArrowLeft), (tilt(x, y), Key::ArrowRight)].into_iter().find_map(|(on, k)| on.then_some(k))
}

/// Ajoute aux boutons appuyés la direction tenue : au premier instant, puis à cadence régulière. Celle de la croix y est déjà,
/// même relâchée depuis : un appui plus court qu'une image compte.
fn repeat(keys: &mut Vec<Key>, direction: Option<Key>, held: &mut Option<(Key, Instant)>, now: Instant) {
    let Some(k) = direction else { return *held = None };
    let wait = match *held {
        _ if keys.contains(&k) => DELAY,
        Some((old, due)) if k == old && now < due => return,
        Some((old, _)) if k == old => REPEAT,
        _ => DELAY,
    };
    if !keys.contains(&k) {
        keys.push(k);
    }
    *held = Some((k, now + wait));
}

/// Un appui plus long que cela prend une tuile.
pub const HOLD: Duration = Duration::from_millis(450);

/// Valider, appuyé sur une tuile et pas encore relâché.
struct Press {
    since: Instant,
    pad: bool,
    done: bool,
}

fn tap(raw: &mut RawInput, key: Key) {
    for pressed in [true, false] {
        raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
}

/// Retient Valider tant qu'on ignore si l'appui est long : court, il part au relâcher ; long, il rend vrai une fois et ne
/// valide rien. `holding` : le bouton de la manette est encore tenu.
fn weigh(press: &mut Option<Press>, patient: bool, raw: &mut RawInput, keys: &mut Vec<Key>, holding: bool, now: Instant) -> bool {
    let mut freed = false;
    raw.events.retain(|e| match e {
        Event::WindowFocused(false) => {
            *press = None;
            true
        }
        // Tenue, la touche se répète : seul le premier appui compte.
        Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if press.is_some() || patient && modifiers.is_none() => {
            press.get_or_insert(Press { since: now, pad: false, done: false });
            false
        }
        Event::Key { key: Key::Enter, pressed: false, .. } if press.as_ref().is_some_and(|p| !p.pad) => {
            freed = true;
            false
        }
        _ => true,
    });
    if patient && press.is_none() && keys.contains(&Key::Enter) {
        keys.retain(|k| *k != Key::Enter);
        *press = Some(Press { since: now, pad: true, done: false });
    }
    let Some(p) = press else { return false };
    if freed || p.pad && !holding {
        if !p.done {
            tap(raw, Key::Enter);
        }
        *press = None;
        return false;
    }
    let long = !p.done && now - p.since >= HOLD;
    p.done |= long;
    long && patient
}

impl Pad {
    /// Un appui attend : l'image suivante doit venir sans tarder.
    pub fn weighing(&self) -> bool {
        self.press.as_ref().is_some_and(|p| !p.done)
    }

    pub fn new() -> Pad {
        // Sans pilote de manette, le clavier et la souris suffisent.
        Pad {
            #[cfg(not(target_os = "android"))]
            gilrs: Gilrs::new().ok(),
            #[cfg(target_os = "android")]
            hands: Default::default(),
            used: cfg!(target_os = "android"),
            played: std::env::var_os("DECOMPII_MANETTE").is_some(),
            held: None,
            patient: false,
            took: false,
            press: None,
            map: ACTIONS.map(|a| a.2),
            waiting: None,
            caught: None,
            testing: false,
            brisk: false,
            #[cfg(not(target_os = "android"))]
            last: None,
            #[cfg(not(target_os = "android"))]
            cube: None,
            #[cfg(not(target_os = "android"))]
            idle: None,
            #[cfg(not(target_os = "android"))]
            closed: false,
        }
    }

    pub fn remap(&mut self, chosen: &BTreeMap<String, String>) {
        self.map = mapped(chosen);
    }

    /// Le bouton qui fait cette action, à afficher dans les aides.
    pub fn label(&self, key: Key) -> &'static str {
        let name = ACTIONS.iter().position(|a| a.1 == key).map_or("", |i| self.map[i]);
        #[cfg(not(target_os = "android"))]
        if self.cube.is_some() {
            // L et R y sont déjà LB et RB : rien ne fait LT ni RT.
            return if matches!(name, "LT" | "RT") { "–" } else { crate::padview::label(Brand::GameCube, name) };
        }
        name
    }

    /// Le bouton de cette action est tenu : `feed` n'en dit que l'appui.
    pub fn holding(&self, key: Key) -> bool {
        let Some(name) = ACTIONS.iter().position(|a| a.1 == key).map(|i| self.map[i]) else { return false };
        #[cfg(target_os = "android")]
        return self.hands.live.pressed.contains(&name);
        #[cfg(not(target_os = "android"))]
        self.live().is_some_and(|l| l.pressed.contains(&name))
    }

    /// Les manettes branchées : nom, et batterie quand elle en a une.
    #[cfg(not(target_os = "android"))]
    pub fn pads(&self) -> Vec<(String, Option<crate::battery::Charge>)> {
        // Le joueur suit l'ordre de branchement, comme sur une console ; l'adaptateur GameCube vient après.
        self.gilrs
            .iter()
            .flat_map(|g| g.gamepads())
            .enumerate()
            .map(|(i, (_, g))| {
                let name = g.name().to_string();
                let player = (i + 1).min(255) as u8;
                let charge = |percent: u8, charging| Some(crate::battery::Charge { name: name.clone(), player, percent: percent.min(100), charging });
                let battery = match g.power_info() {
                    PowerInfo::Discharging(p) => charge(p, false),
                    PowerInfo::Charging(p) => charge(p, true),
                    PowerInfo::Charged => charge(100, true),
                    PowerInfo::Unknown | PowerInfo::Wired => None,
                };
                (name, battery)
            })
            .chain(crate::gcpad::ports().iter().map(|(i, _)| (tr!("Manette GameCube, port {0}", i + 1), None)))
            .collect()
    }

    /// Sur la console, les jauges du haut montrent déjà les manettes.
    #[cfg(target_os = "android")]
    pub fn pads(&self) -> Vec<(String, Option<crate::battery::Charge>)> {
        vec![]
    }

    /// Ce que font les boutons tout juste appuyés.
    fn act(&mut self, names: Vec<&'static str>) -> Vec<Key> {
        let mut keys = vec![];
        for name in names {
            // Le prochain bouton va à l'action qui l'attend, sans rien faire d'autre.
            match self.waiting {
                Some(i) if !["Haut", "Bas", "Gauche", "Droite", "Home"].contains(&name) => (self.waiting, self.caught) = (None, Some((i, name))),
                _ => keys.extend(key(name, &self.map)),
            }
        }
        keys
    }

    /// Les boutons tout juste appuyés, et la direction tenue.
    #[cfg(not(target_os = "android"))]
    fn read(&mut self) -> (Vec<Key>, Option<Key>) {
        let mut names = vec![];
        while let Some(event) = self.gilrs.as_mut().and_then(Gilrs::next_event) {
            if !matches!(event.event, EventType::Disconnected | EventType::Dropped) {
                (self.last, self.cube) = (Some(event.id), None);
            }
            if let EventType::ButtonPressed(button, _) = event.event {
                names.extend(name(button));
            }
        }
        let cubes = crate::gcpad::ports();
        for (port, name) in crate::gcpad::presses() {
            self.cube = Some(port);
            names.push(name);
        }
        if let Some((port, _)) = cubes.iter().find(|(_, c)| lean(c.sticks[0], c.sticks[1]).is_some()) {
            self.cube = Some(*port);
        }
        // Débranchée, ou rendue à un jeu : les aides et le test reviennent à l'autre manette.
        self.cube = self.cube.filter(|port| cubes.iter().any(|(i, _)| i == port));
        if self.testing {
            let both = self.live().is_some_and(|l| l.pressed.contains(&"Start") && l.pressed.contains(&"Select"));
            self.testing &= !both;
            self.held = None;
            return (vec![], None);
        }
        let keys = self.act(names);
        const PAD: [(Button, Key); 4] = [(Button::DPadUp, Key::ArrowUp), (Button::DPadDown, Key::ArrowDown), (Button::DPadLeft, Key::ArrowLeft), (Button::DPadRight, Key::ArrowRight)];
        let direction = self
            .gilrs
            .iter()
            .flat_map(|g| g.gamepads())
            .find_map(|(_, g)| PAD.iter().find_map(|(b, k)| g.is_pressed(*b).then_some(*k)).or_else(|| lean(g.value(Axis::LeftStickX), g.value(Axis::LeftStickY))))
            .or_else(|| cubes.iter().find_map(|(_, c)| c.pressed.iter().find_map(|n| key(n, &[""; ACTIONS.len()])).or_else(|| lean(c.sticks[0], c.sticks[1]))));
        (keys, direction)
    }

    /// gilrs interroge Windows toutes les 8 ms, même sans manette : derrière un jeu ou caché, sans manette branchée
    /// depuis cinq secondes, il est fermé, puis rouvert au retour au premier plan ou quand le guet en voit une.
    #[cfg(not(target_os = "android"))]
    fn rest(&mut self, focused: bool) {
        let near = PADS_NEAR.load(std::sync::atomic::Ordering::Relaxed);
        let pads = self.gilrs.as_ref().is_some_and(|g| g.gamepads().next().is_some());
        if focused || near || pads {
            self.idle = None;
            if std::mem::take(&mut self.closed) {
                self.gilrs = Gilrs::new().ok();
            }
        } else if self.gilrs.is_some() && self.idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(5) {
            (self.gilrs, self.closed) = (None, true);
        }
    }

    /// La manette à montrer dans le test : la dernière touchée, sinon la première branchée.
    #[cfg(not(target_os = "android"))]
    pub fn live(&self) -> Option<Live> {
        let mut cubes = crate::gcpad::ports().into_iter();
        let pads = self.gilrs.as_ref().is_some_and(|g| g.gamepads().next().is_some());
        let cube = match self.cube {
            Some(port) => cubes.find(|(i, _)| *i == port),
            None if !pads => cubes.next(),
            None => None,
        };
        if let Some((i, c)) = cube {
            return Some(Live { name: tr!("Manette GameCube, port {0}", i + 1), brand: Some(Brand::GameCube), pressed: c.pressed, sticks: c.sticks, triggers: c.triggers });
        }
        let gilrs = self.gilrs.as_ref()?;
        let g = self.last.and_then(|id| gilrs.connected_gamepad(id)).or_else(|| gilrs.gamepads().next().map(|(_, g)| g))?;
        let trigger = |b: Button| g.button_data(b).map_or(0.0, |d| d.value()).max(if g.is_pressed(b) { 1.0 } else { 0.0 });
        Some(Live {
            name: g.name().to_string(),
            brand: Some(brand(g.vendor_id(), g.name())),
            pressed: BUTTONS.iter().filter(|(b, _)| g.is_pressed(*b)).map(|(_, n)| *n).collect(),
            sticks: [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY].map(|a| g.value(a)),
            triggers: [trigger(Button::LeftTrigger2), trigger(Button::RightTrigger2)],
        })
    }

    #[cfg(target_os = "android")]
    pub fn live(&self) -> Option<Live> {
        let l = &self.hands.live;
        // Celle de l'AYN Thor s'appelle « Odin Controller », et a la forme d'une manette Nintendo.
        let brand = if l.name.starts_with("Odin") { Brand::Nintendo } else { brand(None, &l.name) };
        // Android dit la lettre écrite sur le bouton, le dessin attend sa place.
        let place = |n: &&'static str| match *n {
            "A" => "B",
            "B" => "A",
            "X" => "Y",
            "Y" => "X",
            n => n,
        };
        // Certaines gâchettes ne sont que des boutons.
        let trigger = |i: usize, name| if l.pressed.contains(&name) { 1.0 } else { l.triggers[i] };
        let triggers = [trigger(0, "LT"), trigger(1, "RT")];
        let pressed = if brand == Brand::Nintendo { l.pressed.iter().map(place).collect() } else { l.pressed.clone() };
        Some(Live { name: l.name.clone(), brand: Some(brand), pressed, sticks: l.sticks, triggers })
    }

    /// `scale` : pixels par point.
    #[cfg_attr(not(target_os = "android"), allow(unused_variables))]
    pub fn feed(&mut self, raw: &mut RawInput, scale: f32) {
        #[cfg(target_os = "android")]
        let (mut keys, names, mut direction) = self.hands.read(raw, scale);
        #[cfg(target_os = "android")]
        if self.testing {
            self.testing = !["Start", "Select"].iter().all(|n| self.hands.live.pressed.contains(n));
            direction = None;
        } else {
            keys.extend(self.act(names));
        }
        #[cfg(not(target_os = "android"))]
        self.rest(raw.focused);
        #[cfg(not(target_os = "android"))]
        let (mut keys, direction) = self.read();
        let typed = raw.events.iter().any(|e| matches!(e, Event::Key { .. } | Event::PointerMoved(_)));
        // Sur la console, la manette est toujours là, même après un toucher.
        self.used &= !typed || cfg!(target_os = "android");
        self.used |= self.played;
        self.used |= raw.focused && !keys.is_empty();
        let holding = self.press.as_ref().is_none_or(|p| p.pad) && self.holding(Key::Enter);
        self.took = weigh(&mut self.press, self.patient, raw, &mut keys, holding, Instant::now());
        // Le jeu au premier plan garde la manette pour lui.
        if !raw.focused {
            self.held = None;
            return;
        }
        let now = Instant::now();
        if let Some((_, due)) = self.held.as_mut().filter(|(_, due)| self.brisk && *due <= now + REPEAT) {
            *due = (*due).min(now + BRISK);
        }
        repeat(&mut keys, direction, &mut self.held, now);
        self.used |= !keys.is_empty();
        for key in keys {
            tap(raw, key);
        }
    }
}

/// Select et Start tenus ensemble ce temps-là : Decompii revient.
#[cfg_attr(not(windows), allow(dead_code))]
const CHORD: Duration = Duration::from_millis(700);
/// Select et R1, bien plus court : ce qu'on veut photographier ne dure pas. Juste assez pour écarter un frôlement.
#[cfg_attr(target_os = "android", allow(dead_code))]
const SNAP: Duration = Duration::from_millis(100);

/// Ce qui se demande en pleine partie.
#[cfg(not(target_os = "android"))]
pub enum Call {
    Menu,
    Capture,
    /// F12 : certains moteurs l'ont déjà pour eux.
    #[cfg(windows)]
    CaptureKey,
}

/// Vrai une seule fois par appui tenu assez longtemps : relâcher réarme.
#[cfg_attr(not(windows), allow(dead_code))]
fn chord(both: bool, long: Duration, since: &mut Option<Instant>, fired: &mut bool, now: Instant) -> bool {
    if !both {
        (*since, *fired) = (None, false);
        return false;
    }
    let start = *since.get_or_insert(now);
    let now_fired = !*fired && now - start >= long;
    *fired |= now_fired;
    now_fired
}

/// Une manette est branchée, d'après le guet ci-dessous : l'interface rouvre alors gilrs (voir `Pad::rest`).
pub static PADS_NEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Select + Start tenus : Decompii revient, même derrière un jeu qui a la manette. Lu à part, dans son fil, car la
/// boucle de l'interface ne tourne presque plus quand un jeu est devant : XInput pour les manettes Xbox, HID pour
/// PlayStation et Switch (voir `hidpads`). Sur GameCube, c'est Start + Z, dans Decompii seulement (voir `gcpad`). Pas de gilrs ici : chaque copie interroge Windows toutes les 8 ms.
#[cfg(windows)]
pub fn watch_chord(wake: impl Fn(Call) + Send + 'static) {
    use windows_sys::Win32::UI::Input::{
        KeyboardAndMouse::{GetAsyncKeyState, VK_F12},
        XboxController::{XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_START, XINPUT_STATE, XInputGetState},
    };
    crate::hidpads::watch();
    crate::gcpad::watch();
    std::thread::spawn(move || {
        let (mut since, mut fired) = (None, false);
        let (mut snap, mut snapped, mut key) = (None, false, false);
        let mut plugged = [false; 4];
        let mut tick = 0u32;
        loop {
            // Demander une place vide coûte cher à XInput : seulement toutes les deux secondes.
            let probe = tick.is_multiple_of(20);
            tick = tick.wrapping_add(1);
            let [mut both, mut shot] = [false; 2];
            for (slot, plugged) in plugged.iter_mut().enumerate() {
                if !*plugged && !probe {
                    continue;
                }
                let mut state = XINPUT_STATE::default();
                // SAFETY: `state` est une structure à remplir, de la taille attendue.
                *plugged = unsafe { XInputGetState(slot as u32, &mut state) } == 0;
                let holds = |mask: u16| state.Gamepad.wButtons & mask == mask;
                both |= *plugged && holds(XINPUT_GAMEPAD_BACK | XINPUT_GAMEPAD_START);
                shot |= *plugged && holds(XINPUT_GAMEPAD_BACK | XINPUT_GAMEPAD_RIGHT_SHOULDER);
            }
            let (hid, [hid_both, hid_shot]) = crate::hidpads::state();
            let any = hid || plugged.contains(&true);
            PADS_NEAR.store(any, std::sync::atomic::Ordering::Relaxed);
            if chord(both || hid_both || crate::gcpad::both(), CHORD, &mut since, &mut fired, Instant::now()) {
                wake(Call::Menu);
            }
            if chord(shot || hid_shot, SNAP, &mut snap, &mut snapped, Instant::now()) {
                wake(Call::Capture);
            }
            // SAFETY: une simple question sur une touche ; le bit de poids faible retient un appui plus bref que ce tour.
            let down = unsafe { GetAsyncKeyState(VK_F12 as i32) } != 0;
            if down && !std::mem::replace(&mut key, down) {
                wake(Call::CaptureKey);
            }
            key = down;
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Linux donne les boutons même derrière un jeu : un second gilrs suffit, qui dort entre deux évènements.
#[cfg(target_os = "linux")]
pub fn watch_chord(wake: impl Fn(Call) + Send + 'static) {
    crate::gcpad::watch();
    std::thread::spawn(move || {
        let Ok(mut gilrs) = Gilrs::new() else { return };
        let (mut since, mut fired) = (None, false);
        let (mut snap, mut snapped) = (None, false);
        loop {
            gilrs.next_event_blocking(Some(Duration::from_millis(100)));
            while gilrs.next_event().is_some() {}
            let with = |other| gilrs.gamepads().any(|(_, g)| g.is_pressed(gilrs::Button::Select) && g.is_pressed(other));
            let (both, shot) = (with(gilrs::Button::Start), with(gilrs::Button::RightTrigger));
            PADS_NEAR.store(gilrs.gamepads().next().is_some(), std::sync::atomic::Ordering::Relaxed);
            if chord(both || crate::gcpad::both(), CHORD, &mut since, &mut fired, Instant::now()) {
                wake(Call::Menu);
            }
            if chord(shot, SNAP, &mut snap, &mut snapped, Instant::now()) {
                wake(Call::Capture);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_short_press_confirms_and_a_long_one_only_lifts() {
        let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        let at = Instant::now();
        let later = |ms| at + Duration::from_millis(ms);
        let raw = |events| RawInput { events, ..Default::default() };
        let (mut press, mut none) = (None, vec![]);
        // Au clavier, court : rien à l'appui, la touche entière au relâcher.
        let mut r = raw(vec![enter(true)]);
        assert!(!weigh(&mut press, true, &mut r, &mut none, false, at) && r.events.is_empty());
        let mut r = raw(vec![enter(false)]);
        assert!(!weigh(&mut press, true, &mut r, &mut none, false, later(90)) && r.events == [enter(true), enter(false)]);
        // Tenu à la manette : pris une seule fois, et relâcher ne valide pas.
        let (mut r, mut keys) = (raw(vec![]), vec![Key::Enter]);
        assert!(!weigh(&mut press, true, &mut r, &mut keys, true, at) && keys.is_empty());
        assert!(weigh(&mut press, true, &mut r, &mut keys, true, later(500)));
        assert!(!weigh(&mut press, true, &mut r, &mut keys, true, later(600)));
        assert!(!weigh(&mut press, false, &mut r, &mut keys, false, later(700)) && r.events.is_empty() && press.is_none());
        // Ailleurs que sur une tuile, l'appui compte tout de suite.
        let mut r = raw(vec![enter(true)]);
        assert!(!weigh(&mut press, false, &mut r, &mut none, false, at) && r.events.len() == 1);
    }

    #[test]
    fn the_chord_fires_once_when_held() {
        let (t, mut since, mut fired) = (std::time::Instant::now(), None, false);
        let ms = |n| t + std::time::Duration::from_millis(n);
        let mut at = |both, n| super::chord(both, super::CHORD, &mut since, &mut fired, ms(n));
        assert_eq!([at(true, 0), at(true, 600), at(true, 700), at(true, 900)], [false, false, true, false]);
        assert_eq!([at(false, 1000), at(true, 1100), at(true, 1850)], [false, false, true]);
    }

    use super::*;

    #[test]
    fn knows_the_brand() {
        assert_eq!(brand(Some(0x054c), "Wireless Controller"), Brand::PlayStation);
        assert_eq!(brand(None, "Xbox Series X Controller"), Brand::Xbox);
        assert_eq!(brand(None, "Nintendo Switch Pro Controller"), Brand::Nintendo);
        assert_eq!(brand(Some(0x2dc8), "8BitDo SN30 Pro"), Brand::Other);
    }

    #[test]
    fn a_leaning_stick_gives_one_direction() {
        assert_eq!([lean(0.0, 1.0), lean(0.2, -0.8), lean(-0.9, 0.3), lean(0.7, 0.6), lean(0.3, 0.4)], [Some(Key::ArrowUp), Some(Key::ArrowDown), Some(Key::ArrowLeft), Some(Key::ArrowRight), None]);
        assert_eq!([key("Haut", &mapped(&BTreeMap::new())), key("Select", &mapped(&BTreeMap::new())), key("L3", &mapped(&BTreeMap::new()))], [Some(Key::ArrowUp), Some(Key::F11), None]);
    }

    #[test]
    fn a_button_has_one_action() {
        let mut chosen = BTreeMap::new();
        assert_eq!(mapped(&chosen), ACTIONS.map(|a| a.2));
        // Valider sur B : Retour reprend A.
        chosen.insert("Valider".to_string(), "B".to_string());
        chosen.insert("Big Picture".to_string(), "L3".to_string());
        chosen.insert("Favori".to_string(), "nimporte".to_string());
        let map = mapped(&chosen);
        assert_eq!(&map[..3], ["B", "A", "X"]);
        assert_eq!(map[8], "L3");
    }

    #[test]
    fn every_press_counts_once() {
        let (start, mut held) = (Instant::now(), None);
        let mut at = |ms: u64, pressed: &[Key], direction| {
            let mut keys = pressed.to_vec();
            repeat(&mut keys, direction, &mut held, start + Duration::from_millis(ms));
            keys.len()
        };
        let down = Key::ArrowDown;
        assert_eq!(at(0, &[down], None), 1); // appuyée et relâchée dans la même image
        assert_eq!([at(8, &[down], Some(down)), at(16, &[], Some(down)), at(24, &[down], Some(down))], [1, 0, 1]);
        assert_eq!([at(300, &[], Some(down)), at(410, &[], Some(down)), at(420, &[], Some(down)), at(510, &[], Some(down))], [0, 1, 0, 1]);
        assert_eq!([at(520, &[], None), at(530, &[], Some(down))], [0, 1]); // le stick n'annonce pas ses appuis
    }
}
