//! Decompii près de l'horloge : fermer la fenêtre le cache, et le relancer rouvre celui qui tourne déjà.
#[cfg(target_os = "linux")]
#[path = "tray/linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use win::{Tray, covered, only_one, wait_for, wait_for_others};

/// Android n'a pas d'icône près de l'horloge.
#[cfg(target_os = "android")]
pub struct Tray;
#[cfg(target_os = "android")]
impl Tray {
    pub fn new(_: &std::path::Path, _: impl Fn(crate::Event) + Send + Sync + 'static) -> Option<Tray> {
        None
    }
    pub fn stays(&self) -> bool {
        false
    }
    pub fn tell(&self, _: &str) {}
    pub fn notify(&self, _: &str, _: crate::friends::Caller, _: Option<&std::path::Path>) {}
    pub fn balloon(&self, _: &str) {}
    pub fn clear(&self) {}
}

#[cfg(target_os = "android")]
pub fn covered(_: [i32; 4]) -> bool {
    true
}

/// Une pastille corail et turquoise avec les deux « i » de Decompii, pour la fenêtre et pour l'horloge.
pub fn logo(side: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(side * side * 4);
    for i in 0..side * side {
        let at = |v: usize| (v as f32 + 0.5) / side as f32 * 2.0 - 1.0;
        let (x, y) = (at(i % side), at(i / side));
        // Carré très arrondi ; le bord est lissé sur un pixel.
        let edge = ((1.0 - (x.powi(4) + y.powi(4)).powf(0.25)) * side as f32 / 2.0).clamp(0.0, 1.0);
        let t = (x + y + 2.0) / 4.0;
        // Distance au plus proche « i » : un point, et un trait aux bouts ronds.
        let from = |top: f32, low: f32| (x.abs() - 0.29).hypot(y - y.clamp(top, low));
        let far = (from(-0.42, -0.42) - 0.165).min(from(0.02, 0.43) - 0.14);
        let letter = (0.5 - far * side as f32 / 2.0).clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| (a + (b - a) * t + (255.0 - a - (b - a) * t) * letter) as u8;
        rgba.extend([mix(242.0, 70.0), mix(118.0, 208.0), mix(148.0, 190.0), (edge * 255.0) as u8]);
    }
    rgba
}

#[cfg(windows)]
mod win {
    use crate::{Event, friends::Caller, notice::{self, Notices}};
    use std::{os::windows::ffi::OsStrExt, path::Path};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };
    use windows_sys::Win32::{
        Foundation::{POINT, CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM},
        Security::{InitializeSecurityDescriptor, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl},
        System::Threading::{CreateEventW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, SetEvent, WaitForSingleObject},
        UI::{
            Shell::{DefSubclassProc, NIF_INFO, NIIF_NOSOUND, NIIF_USER, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, SetWindowSubclass, Shell_NotifyIconW},
            WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint},
        },
    };

    pub struct Tray(TrayIcon, Notices);

    type Act = Box<dyn Fn(Event)>;

    /// tray-icon ne transmet pas le clic sur une notification : on l'écoute avant lui.
    unsafe extern "system" fn listen(window: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, act: usize) -> LRESULT {
        // 6002 : le message que tray-icon a donné à Windows pour son icône.
        if msg == 6002 && l as u32 == NIN_BALLOONUSERCLICK {
            // SAFETY: `act` est la fermeture de `Tray::new`, jamais libérée.
            unsafe { (*(act as *const Act))(Event::Answer(None)) };
        }
        // SAFETY: les arguments reçus de Windows, inchangés.
        unsafe { DefSubclassProc(window, msg, w, l) }
    }

    /// Plus rien de la fenêtre ne se voit. `[gauche, haut, droite, bas]`, en pixels de l'écran.
    // shortcut: cinq points regardés, pas toute la surface ; calculer la région visible si un bord qui dépasse saccade.
    pub fn covered([left, top, right, bottom]: [i32; 4]) -> bool {
        let spots = [(left + 12, top + 12), (right - 12, top + 12), (left + 12, bottom - 12), (right - 12, bottom - 12), ((left + right) / 2, (top + bottom) / 2)];
        !spots.into_iter().any(|(x, y)| {
            let mut owner = 0;
            // SAFETY: une fenêtre absente ou déjà fermée laisse `owner` à zéro.
            unsafe { GetWindowThreadProcessId(WindowFromPoint(POINT { x, y }), &mut owner) };
            owner == std::process::id()
        })
    }

    /// Texte fini par zéro, coupé entre deux caractères s'il ne tient pas.
    pub fn wide<const N: usize>(text: &str) -> [u16; N] {
        let mut out = [0; N];
        let mut at = 0;
        for c in text.chars() {
            if at + c.len_utf16() >= N {
                break;
            }
            at += c.encode_utf16(&mut out[at..]).len();
        }
        out
    }

    impl Tray {
        pub fn new(dir: &Path, act: impl Fn(Event) + Send + Sync + 'static) -> Option<Tray> {
            let (open, quit) = (MenuItem::new(tr!("Ouvrir Decompii"), true, None), MenuItem::new(tr!("Quitter Decompii"), true, None));
            let menu = Menu::with_items(&[&open, &PredefinedMenuItem::separator(), &quit]).ok()?;
            let icon = Icon::from_rgba(super::logo(32), 32, 32).ok()?;
            let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Decompii").with_icon(icon).build().ok()?;
            let act = std::sync::Arc::new(act);
            let notices = Notices::new(dir, act.clone());
            let answer = act.clone();
            let answer: Act = Box::new(move |e| answer(e));
            // SAFETY: la fenêtre vient d'être créée par ce fil ; la fermeture vit jusqu'à la fin du programme.
            unsafe { SetWindowSubclass(tray.window_handle(), Some(listen), 1, Box::into_raw(Box::new(answer)) as usize) };
            let click = act.clone();
            TrayIconEvent::set_event_handler(Some(move |e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    click(Event::Open);
                }
            }));
            let (open, quit) = (open.id().clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                if e.id == open || e.id == quit {
                    act(if e.id == open { Event::Open } else { Event::Quit });
                }
            })));
            Some(Tray(tray, notices))
        }

        /// L'icône est là : la fenêtre peut se fermer sans quitter.
        pub fn stays(&self) -> bool {
            true
        }

        pub fn tell(&self, text: &str) {
            let _ = self.0.set_tooltip(Some(text));
        }

        pub fn notify(&self, text: &str, caller: Caller, face: Option<&Path>) {
            if self.1.show(text, caller, face).is_err() {
                self.balloon(text);
            }
        }

        pub fn clear(&self) {
            notice::clear();
        }

        /// L'ancienne notification, sans réponse possible, pour un Windows qui refuse l'autre. Muette : Decompii joue son propre son.
        pub fn balloon(&self, text: &str) {
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.0.window_handle(),
                uFlags: NIF_INFO,
                szInfo: wide(text),
                szInfoTitle: wide("Decompii"),
                dwInfoFlags: NIIF_USER | NIIF_NOSOUND,
                ..Default::default()
            };
            // tray-icon cache le numéro de son icône, parmi les tout premiers : Windows n'accepte que le bon.
            let _ = (1..=32).any(|id| {
                data.uID = id;
                // SAFETY: `data` est complet et vit pendant l'appel.
                unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
            });
        }
    }

    /// Un signal Windows par dossier de données : deux Decompii sur le même se disputeraient l'identité et les réglages.
    pub struct Signal(HANDLE);
    // SAFETY: un HANDLE d'évènement s'utilise depuis n'importe quel fil.
    unsafe impl Send for Signal {}

    /// `None` : une autre tourne déjà, et vient d'être rouverte.
    pub fn only_one(dir: &Path) -> Option<Signal> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        dir.hash(&mut hash);
        let name: Vec<u16> = std::ffi::OsStr::new(&format!("Local\\Decompii-{:016x}", hash.finish())).encode_wide().chain([0]).collect();
        // SAFETY: `name` finit par zéro, `rights` et `open` vivent pendant l'appel ; le HANDLE rendu n'est jamais fermé avant la
        // fin du programme.
        unsafe {
            // Ouvert à tous : lancé en administrateur, le premier serait sinon invisible au second, qui s'ouvrirait aussi.
            let mut rights: SECURITY_DESCRIPTOR = std::mem::zeroed();
            InitializeSecurityDescriptor((&raw mut rights).cast(), 1);
            SetSecurityDescriptorDacl((&raw mut rights).cast(), 1, std::ptr::null(), 0);
            let open = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: (&raw mut rights).cast(), bInheritHandle: 0 };
            let event = CreateEventW(&open, 0, 0, name.as_ptr());
            // Une version d'avant, lancée en administrateur : elle tourne, mais ne peut pas être rouverte d'ici.
            if event.is_null() && GetLastError() == ERROR_ACCESS_DENIED {
                return None;
            }
            if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                // Windows ne laisse passer devant que si le programme actif l'accepte.
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
                return None;
            }
            Some(Signal(event))
        }
    }

    /// Laisse un autre Decompii finir de se fermer, sans l'attendre plus de 30 secondes.
    pub fn wait_for(pid: u32) {
        // SAFETY: le HANDLE est vérifié avant l'attente, puis fermé une seule fois.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                WaitForSingleObject(process, 30_000);
                CloseHandle(process);
            }
        }
    }

    pub fn wait_for_others(signal: Signal, open: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let signal = signal;
            // SAFETY: le HANDLE est valide ou nul ; nul, l'attente échoue et le fil s'arrête.
            while unsafe { WaitForSingleObject(signal.0, INFINITE) } == WAIT_OBJECT_0 {
                open();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn logo_has_clear_corners_and_a_letter() {
        let rgba = super::logo(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        let pixel = |x: usize, y: usize| &rgba[(y * 32 + x) * 4..][..4];
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!((pixel(20, 20), pixel(11, 20)), (&[255; 4][..], &[255; 4][..]));
        assert_ne!(pixel(16, 3)[..3], [255; 3]);
    }

    #[cfg(windows)]
    #[test]
    fn long_messages_are_cut_between_letters() {
        assert_eq!(super::win::wide::<4>("ab"), [97, 98, 0, 0]);
        assert_eq!(super::win::wide::<4>("abcdef"), [97, 98, 99, 0]);
        assert_eq!(super::win::wide::<4>("ab🍌"), [97, 98, 0, 0]); // l'émoji prend deux places
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn second_start_wakes_the_first() {
        let dir = std::env::temp_dir().join(format!("decompii-seul-{}", std::process::id()));
        let first = super::only_one(&dir).expect("seule");
        let (tx, rx) = std::sync::mpsc::channel();
        super::wait_for_others(first, move || {
            let _ = tx.send(());
        });
        assert!(super::only_one(&dir).is_none());
        rx.recv_timeout(std::time::Duration::from_secs(5)).expect("réveillée");
    }
}
