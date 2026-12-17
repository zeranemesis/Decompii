//! Manette : chaque bouton devient une touche, egui s'occupe du reste (focus, clic, champs).
use eframe::egui::{Event, Key, Modifiers, RawInput};
#[cfg(not(target_os = "android"))]
use gilrs::{Axis, Button, EventType, Gilrs};
use std::time::{Duration, Instant};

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
}

#[cfg(not(target_os = "android"))]
fn key(button: Button) -> Option<Key> {
    Some(match button {
        Button::South => Key::Enter,
        Button::East => Key::Escape,
        Button::West => Key::F,
        Button::North => Key::R,
        Button::LeftTrigger => Key::PageUp,
        Button::RightTrigger => Key::PageDown,
        Button::Select => Key::F11,
        Button::Start => Key::T,
        _ => return None,
    })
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
        }
    }

    /// Les boutons tout juste appuyés, et la direction tenue.
    #[cfg(not(target_os = "android"))]
    fn read(&mut self) -> Option<(Vec<Key>, Option<Key>)> {
        let gilrs = self.gilrs.as_mut()?;
        let mut keys = vec![];
        while let Some(event) = gilrs.next_event() {
            if let EventType::ButtonPressed(button, _) = event.event {
                keys.extend(key(button));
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
        let now = Instant::now();
        match (direction, self.held) {
            (Some(k), Some((old, due))) if k == old => {
                if now >= due {
                    keys.push(k);
                    self.held = Some((k, now + REPEAT));
                }
            }
            (Some(k), _) => {
                keys.push(k);
                self.held = Some((k, now + DELAY));
            }
            (None, _) => self.held = None,
        }
        self.used |= !keys.is_empty();
        for key in keys {
            for pressed in [true, false] {
                raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            }
        }
    }
}
