//! Sous Linux, une fenêtre ne peut pas en commander une autre : c'est au bureau de le faire.
use super::{Power, family};
use crate::engines::quiet;
use std::{
    fs, io,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Noté à chaque image : Wayland ne dit qu'à l'intéressé qui est au premier plan.
pub static FRONT: AtomicBool = AtomicBool::new(false);

pub fn in_front() -> bool {
    FRONT.load(Relaxed)
}

/// L'image du jeu lancé par ce processus. Les moteurs ouvrent leur fenêtre par X11, même sous Wayland ; une fenêtre
/// purement Wayland ne se laisse pas lire, et rend `None`.
pub fn shot(root: u32) -> Option<image::RgbImage> {
    use x11rb::{connection::Connection, protocol::xproto::{AtomEnum, ConnectionExt, ImageFormat}};
    let (x, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &str| Some(x.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let list = |window: u32, name: &str, kind: AtomEnum| -> Option<Vec<u32>> { Some(x.get_property(false, window, atom(name)?, kind, 0, 1024).ok()?.reply().ok()?.value32()?.collect()) };
    let family = family(root, &processes());
    let desk = x.setup().roots.get(screen)?.root;
    // Sans gestionnaire de fenêtres, comme sur une console de salon, elles sont posées à même l'écran.
    let windows = list(desk, "_NET_CLIENT_LIST", AtomEnum::WINDOW).filter(|l| !l.is_empty()).or_else(|| Some(x.query_tree(desk).ok()?.reply().ok()?.children))?;
    let window = windows.into_iter().find(|w| list(*w, "_NET_WM_PID", AtomEnum::CARDINAL).is_some_and(|p| p.first().is_some_and(|p| family.contains(p))))?;
    let size = x.get_geometry(window).ok()?.reply().ok()?;
    let seen = x.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0).ok()?.reply().ok()?;
    super::picture(size.width.into(), size.height.into(), &seen.data).filter(|_| seen.depth >= 24)
}

/// Monte ou baisse le son d'un cran : PipeWire d'abord, sinon PulseAudio.
pub fn volume(up: bool) {
    let sign = if up { "+" } else { "-" };
    let (wire, pulse) = (format!("5%{sign}"), format!("{sign}5%"));
    let run = |program: &str, args: &[&str]| quiet(program).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    std::thread::spawn(move || run("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &wire]) || run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pulse]));
}

/// Veille, arrêt ou redémarrage du PC, depuis la manette.
pub fn power(what: Power) -> io::Result<()> {
    let verb = match what {
        Power::Sleep => "suspend",
        Power::Off => "poweroff",
        Power::Restart => "reboot",
    };
    // `DECOMPII_ARRET` : le programme lancé à la place, pour essayer sans rien éteindre.
    quiet(std::env::var_os("DECOMPII_ARRET").unwrap_or("systemctl".into())).arg(verb).spawn().map(drop)
}

/// Les champs de `/proc/N/stat` après le nom du programme, qui peut contenir des espaces : état, père…
fn stat(id: u32) -> Option<Vec<String>> {
    let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    Some(text.rsplit_once(')')?.1.split_whitespace().map(String::from).collect())
}

/// Chaque processus et celui qui l'a lancé ; ceux qui sont finis n'y sont pas.
pub fn processes() -> Vec<(u32, u32)> {
    let ids = fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok());
    ids.filter_map(|id| Some((id, stat(id).filter(|s| s[0] != "Z")?.get(1)?.parse().ok()?))).collect()
}

/// Quand ce processus est né, en secondes.
fn born(id: u32) -> Option<u64> {
    let ticks: u64 = stat(id)?.get(19)?.parse().ok()?;
    let boot: u64 = fs::read_to_string("/proc/stat").ok()?.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok()?;
    // SAFETY: une simple question au système.
    let rate = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    Some(boot + ticks / rate)
}

/// Arrête un programme et tout ce qu'il a lancé, et rend la main quand plus rien ne tourne.
pub fn end_family(root: u32, since: SystemTime) {
    // Le numéro d'un processus fini est redonné : ceux nés avant le programme ne sont pas de lui.
    let since = since.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()).saturating_sub(1);
    let mut known = vec![root];
    for _ in 0..100 {
        let all = processes();
        // Père mort, ses enfants changent de père : ceux déjà vus restent connus.
        for id in known.clone() {
            known.extend(family(id, &all).into_iter().filter(|c| !known.contains(c)).collect::<Vec<_>>());
        }
        let left: Vec<u32> = known.iter().copied().filter(|id| all.iter().any(|(a, _)| a == id) && born(*id).is_some_and(|b| b >= since)).collect();
        if left.is_empty() {
            return;
        }
        // SAFETY: un numéro déjà libéré fait seulement échouer l'envoi.
        left.iter().for_each(|&id| unsafe { _ = libc::kill(id as i32, libc::SIGKILL) });
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    /// `xvfb-run cargo test a_window_is_pictured -- --ignored`
    #[test]
    #[ignore = "il faut un écran X11"]
    fn a_window_is_pictured_in_its_own_colours() {
        use x11rb::{COPY_DEPTH_FROM_PARENT, connection::Connection, protocol::xproto::*, wrapper::ConnectionExt as _};
        let (x, screen) = x11rb::connect(None).unwrap();
        let (desk, window, pen) = (x.setup().roots[screen].root, x.generate_id().unwrap(), x.generate_id().unwrap());
        x.create_window(COPY_DEPTH_FROM_PARENT, window, desk, 0, 0, 64, 32, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().background_pixel(0xff8000)).unwrap();
        let pid = x.intern_atom(false, b"_NET_WM_PID").unwrap().reply().unwrap().atom;
        x.change_property32(PropMode::REPLACE, window, pid, AtomEnum::CARDINAL, &[std::process::id()]).unwrap();
        x.map_window(window).unwrap();
        x.create_gc(pen, window, &CreateGCAux::new().foreground(0x0040c0)).unwrap();
        x.sync().unwrap();
        x.poly_fill_rectangle(window, pen, &[Rectangle { x: 32, y: 0, width: 32, height: 32 }]).unwrap();
        x.sync().unwrap();
        let img = super::shot(std::process::id()).unwrap();
        assert_eq!((img.dimensions(), img.get_pixel(5, 5).0, img.get_pixel(50, 20).0), ((64, 32), [0xff, 0x80, 0], [0, 0x40, 0xc0]));
    }

    #[test]
    fn stopping_takes_the_children_too() {
        let since = std::time::SystemTime::now();
        let mut child = crate::engines::quiet("sh").args(["-c", "sleep 30 & sleep 30; true"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let family = super::family(child.id(), &super::processes());
        assert_eq!(family.len(), 3);
        super::end_family(child.id(), since);
        assert!(!child.wait().unwrap().success());
        assert!(super::processes().iter().all(|(id, _)| !family.contains(id)));
    }
}
