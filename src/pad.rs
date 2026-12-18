//! Manette : chaque bouton devient une touche, egui s'occupe du reste (focus, clic, champs).
use eframe::egui::{Event, Key, Modifiers, RawInput};
#[cfg(not(target_os = "android"))]
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs, PowerInfo};
use std::{collections::BTreeMap, time::{Duration, Instant}};

const DELAY: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(95);

pub struct Pad {
    #[cfg(not(target_os = "android"))]
    gilrs: Option<Gilrs>,
    #[cfg(target_os = "android")]
    hands: crate::android::Hands,
    /// Vrai si la dernière action venait de la manette : change les touches affichées.
    pub used: bool,
    held: Option<(Key, Instant)>,
    /// Le bouton de chaque action, dans l'ordre de `ACTIONS`.
    map: [&'static str; ACTIONS.len()],
    /// L'action qui attend son nouveau bouton, puis le bouton reçu.
    pub waiting: Option<usize>,
    pub caught: Option<(usize, &'static str)>,
    /// Les manettes déjà signalées presque vides, et ce qu'il reste à annoncer.
    #[cfg(not(target_os = "android"))]
    warned: std::collections::HashSet<GamepadId>,
    pub alerts: Vec<String>,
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

/// Les boutons qu'on peut attribuer, sous leur nom de manette Xbox ; la croix et le stick restent au déplacement.
#[cfg(not(target_os = "android"))]
const BUTTONS: [(Button, &str); 12] = [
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
];

/// En dessous, la manette le signale.
#[cfg(not(target_os = "android"))]
const LOW: u8 = 15;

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

#[cfg(not(target_os = "android"))]
fn key(button: Button, map: &[&str; ACTIONS.len()]) -> Option<Key> {
    Some(match button {
        Button::DPadUp => Key::ArrowUp,
        Button::DPadDown => Key::ArrowDown,
        Button::DPadLeft => Key::ArrowLeft,
        Button::DPadRight => Key::ArrowRight,
        b => ACTIONS[map.iter().position(|m| Some(*m) == name(b))?].1,
    })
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

impl Pad {
    pub fn new() -> Pad {
        // Sans pilote de manette, le clavier et la souris suffisent.
        Pad {
            #[cfg(not(target_os = "android"))]
            gilrs: Gilrs::new().ok(),
            #[cfg(target_os = "android")]
            hands: Default::default(),
            used: cfg!(target_os = "android"),
            held: None,
            map: ACTIONS.map(|a| a.2),
            waiting: None,
            caught: None,
            #[cfg(not(target_os = "android"))]
            warned: Default::default(),
            alerts: vec![],
        }
    }

    pub fn remap(&mut self, chosen: &BTreeMap<String, String>) {
        self.map = mapped(chosen);
    }

    /// Le bouton qui fait cette action, à afficher dans les aides.
    pub fn label(&self, key: Key) -> &'static str {
        ACTIONS.iter().position(|a| a.1 == key).map_or("", |i| self.map[i])
    }

    /// Les manettes branchées : nom, et batterie en pour cent quand elle se décharge.
    #[cfg(not(target_os = "android"))]
    pub fn pads(&self) -> Vec<(String, Option<u8>)> {
        let Some(gilrs) = &self.gilrs else { return vec![] };
        gilrs.gamepads().map(|(_, g)| (g.name().to_string(), match g.power_info() { PowerInfo::Discharging(p) => Some(p), _ => None })).collect()
    }

    /// Une manette qui passe sous le seuil est annoncée une fois ; rechargée au-dessus, elle pourra l'être de nouveau.
    #[cfg(not(target_os = "android"))]
    fn watch_batteries(&mut self) {
        let Some(gilrs) = &self.gilrs else { return };
        for (id, g) in gilrs.gamepads() {
            match g.power_info() {
                PowerInfo::Discharging(p) if p <= LOW => {
                    if self.warned.insert(id) {
                        self.alerts.push(tr!("Batterie faible : {0} ({1} %)", g.name(), p));
                    }
                }
                PowerInfo::Discharging(p) if p <= LOW + 5 => {}
                _ => _ = self.warned.remove(&id),
            }
        }
    }

    /// Les boutons tout juste appuyés, et la direction tenue.
    #[cfg(not(target_os = "android"))]
    fn read(&mut self) -> Option<(Vec<Key>, Option<Key>)> {
        self.watch_batteries();
        let gilrs = self.gilrs.as_mut()?;
        let mut keys = vec![];
        while let Some(event) = gilrs.next_event() {
            if let EventType::ButtonPressed(button, _) = event.event {
                // Le prochain bouton va à l'action qui l'attend, sans rien faire d'autre.
                if let (Some(i), Some(name)) = (self.waiting, name(button)) {
                    (self.waiting, self.caught) = (None, Some((i, name)));
                    continue;
                }
                keys.extend(key(button, &self.map));
            }
        }
        let direction = gilrs.gamepads().find_map(|(_, g)| {
            let (x, y) = (g.value(Axis::LeftStickX), g.value(Axis::LeftStickY));
            let tilt = |v: f32, other: f32| v > 0.55 && v >= other.abs();
            [
                (Button::DPadUp, tilt(y, x), Key::ArrowUp),
                (Button::DPadDown, tilt(-y, x), Key::ArrowDown),
                (Button::DPadLeft, tilt(-x, y), Key::ArrowLeft),
                (Button::DPadRight, tilt(x, y), Key::ArrowRight),
            ]
            .into_iter()
            .find_map(|(b, stick, k)| (stick || g.is_pressed(b)).then_some(k))
        });
        Some((keys, direction))
    }

    /// `scale` : pixels par point.
    #[cfg_attr(not(target_os = "android"), allow(unused_variables))]
    pub fn feed(&mut self, raw: &mut RawInput, scale: f32) {
        #[cfg(target_os = "android")]
        let found = Some(self.hands.read(raw, scale));
        #[cfg(not(target_os = "android"))]
        let found = self.read();
        let typed = raw.events.iter().any(|e| matches!(e, Event::Key { .. } | Event::PointerMoved(_)));
        // Sur la console, la manette est toujours là, même après un toucher.
        self.used &= !typed || cfg!(target_os = "android");
        let Some((mut keys, direction)) = found else { return };
        // Le jeu au premier plan garde la manette pour lui.
        if !raw.focused {
            self.held = None;
            return;
        }
        repeat(&mut keys, direction, &mut self.held, Instant::now());
        self.used |= !keys.is_empty();
        for key in keys {
            for pressed in [true, false] {
                raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
