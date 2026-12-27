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
