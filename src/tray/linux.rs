//! L'icône près de l'horloge, par le protocole que suivent KDE, Cinnamon, XFCE et les autres. GNOME n'en montre qu'avec une
//! extension : sans elle, fermer la fenêtre quitte.
use crate::{
    Event,
    friends::Caller,
    notice::{Act, Notices},
};
use ksni::blocking::{Handle, TrayMethods};
use std::{
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

struct Icon {
    act: Act,
    hint: String,
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "decompii".into()
    }
    fn title(&self) -> String {
        "Decompii".into()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.hint.clone(), ..Default::default() }
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let mut data = super::logo(32);
        data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1)); // la transparence d'abord
        vec![ksni::Icon { width: 32, height: 32, data }]
    }
    fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
        (self.act)(Event::Open);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let item = |label: &str, what: fn() -> Event| ksni::menu::StandardItem { label: label.into(), activate: Box::new(move |i: &mut Icon, _| (i.act)(what())), ..Default::default() }.into();
        vec![item(tr!("Ouvrir Decompii"), || Event::Open), ksni::MenuItem::Separator, item(tr!("Quitter Decompii"), || Event::Quit)]
    }
}

pub struct Tray {
    icon: Option<Handle<Icon>>,
    notices: Option<Notices>,
}

impl Tray {
    pub fn new(_: &Path, act: impl Fn(Event) + Send + Sync + 'static) -> Option<Tray> {
        let act: Act = Arc::new(act);
        Some(Tray { icon: Icon { act: act.clone(), hint: "Decompii".into() }.spawn().ok(), notices: Notices::new(act).ok() })
    }

    /// L'icône est là : la fenêtre peut se fermer sans quitter.
    pub fn stays(&self) -> bool {
        self.icon.as_ref().is_some_and(|i| !i.is_stopped())
    }

    pub fn tell(&self, text: &str) {
        if let Some(icon) = &self.icon {
            icon.update(|i| i.hint = text.into());
        }
    }

    pub fn notify(&self, text: &str, caller: Caller, face: Option<&Path>) {
        if let Some(notices) = &self.notices {
            let _ = notices.show(text, caller, face);
        }
    }

    /// Le repli des vieux Windows ; ici, une notification refusée n'en a pas.
    pub fn balloon(&self, _: &str) {}

    pub fn clear(&self) {
        if let Some(notices) = &self.notices {
            notices.clear();
        }
    }
}

/// Wayland ne dit pas ce qui cache une fenêtre : sans le curseur, elle passe pour cachée seulement pendant une partie.
pub fn covered(_: [i32; 4]) -> bool {
    true
}

/// Une prise par dossier de données : deux Decompii sur le même se disputeraient l'identité et les réglages.
pub struct Signal(Option<UnixListener>);

/// `None` : un autre tourne déjà, et vient d'être rouvert.
pub fn only_one(dir: &Path) -> Option<Signal> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    dir.hash(&mut hash);
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = base.join(format!("decompii-{:016x}", hash.finish()));
    if UnixStream::connect(&path).is_ok() {
        return None;
    }
    // Laissée par un arrêt brutal : personne n'y répond plus.
    let _ = std::fs::remove_file(&path);
    Some(Signal(UnixListener::bind(path).ok()))
}

/// Laisse un autre Decompii finir de se fermer, sans l'attendre plus de 30 secondes.
pub fn wait_for(pid: u32) {
    // `processes` tient pour finis ceux que leur père n'a pas encore oubliés. Leurs prises, elles, ne se ferment qu'avec leur dernier fil.
    let threads = || std::fs::read_dir(format!("/proc/{pid}/task")).map_or(0, |t| t.count());
    let runs = || threads() > 1 || crate::window::processes().iter().any(|(id, _)| *id == pid);
    for _ in 0..600 {
        if !runs() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn wait_for_others(signal: Signal, open: impl Fn() + Send + 'static) {
    std::thread::spawn(move || signal.0.iter().flat_map(|s| s.incoming()).take_while(Result::is_ok).for_each(|_| open()));
}
