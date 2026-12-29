//! Linux : NetworkManager, BlueZ, PipeWire ou PulseAudio par leurs commandes, et logind pour la dalle.
use super::{Device, Network, Order, Refusal, Seen, clean, sorted};
use crate::engines::quiet;
use std::{fs, io::Write, process::Stdio};

pub const LISTS: bool = true;
/// Chaque bureau a ses propres réglages, sans adresse commune.
pub const SETTINGS: bool = false;
pub const LINKS: bool = true;

fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = quiet(program).args(args).env("LC_ALL", "C").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Une ligne de `nmcli -t` : les deux-points d'un nom y sont précédés d'une barre oblique inverse.
fn fields(line: &str) -> Vec<String> {
    let (mut all, mut escaped) = (vec![String::new()], false);
    for c in line.chars() {
        match c {
            '\\' if !escaped => escaped = true,
            ':' if !escaped => all.push(String::new()),
            c => {
                escaped = false;
                all.last_mut().into_iter().for_each(|f| f.push(c));
            }
        }
    }
    all
}

fn networks(text: &str) -> Vec<Network> {
    let read = text.lines().filter_map(|l| {
        let [used, signal, lock, name] = fields(l).try_into().ok()?;
        Some(Network { name: clean(&name), bars: signal.parse::<u8>().ok()?.div_ceil(25).min(4), locked: !lock.is_empty() && lock != "--", joined: used == "*" })
    });
    sorted(read.collect())
}

/// Les lignes « Device ADRESSE Nom » de bluetoothctl.
fn devices(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.trim().strip_prefix("Device ")?.split_once(' ')).map(|(id, name)| (id.to_string(), clean(name))).filter(|(_, name)| !name.is_empty()).collect()
}

fn blue(args: &[&str]) -> Option<String> {
    run("bluetoothctl", &[&["--timeout", "4"], args].concat())
}

/// Le premier « 45 % » ou « 0.45 » d'un texte.
fn percent(text: &str) -> Option<u8> {
    let words = || text.split_whitespace();
    let whole = words().find_map(|w| w.strip_suffix('%')?.parse::<f32>().ok());
    Some(whole.or_else(|| words().find_map(|w| w.parse::<f32>().ok()).map(|v| v * 100.0))?.round().clamp(0.0, 100.0) as u8)
}

fn level() -> Option<u8> {
    percent(&run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).or_else(|| run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]))?)
}

pub fn volume(up: bool) -> Option<u8> {
    let (wire, pulse) = if up { ("5%+", "+5%") } else { ("5%-", "-5%") };
    run("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", wire]).or_else(|| run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", pulse]));
    level()
}

/// La dalle : son nom, son niveau et son maximum.
fn panel() -> Option<(String, u32, u32)> {
    let dir = fs::read_dir("/sys/class/backlight").ok()?.flatten().next()?;
    let read = |f: &str| fs::read_to_string(dir.path().join(f)).ok()?.trim().parse::<u32>().ok();
    Some((dir.file_name().into_string().ok()?, read("brightness")?, read("max_brightness").filter(|m| *m > 0)?))
}

fn lit() -> Option<u8> {
    let (_, now, most) = panel()?;
    Some((u64::from(now) * 100 / u64::from(most)).min(100) as u8)
}

pub fn light(up: bool) -> Option<u8> {
    let (name, now, most) = panel()?;
    let step = (most / 10).max(1);
    let new = if up { now.saturating_add(step).min(most) } else { now.saturating_sub(step).max((most / 20).max(1)) };
    // logind l'accorde au joueur assis devant l'écran, sans mot de passe d'administrateur.
    run("busctl", &["call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", &name, &new.to_string()]);
    lit()
}

pub fn read(scan: bool) -> Seen {
    let card = run("nmcli", &["-t", "-f", "TYPE", "device"]).is_some_and(|t| t.lines().any(|l| l == "wifi"));
    let wifi = card.then(|| run("nmcli", &["radio", "wifi"]).is_some_and(|t| t.trim() == "enabled"));
    let list = ["-t", "-f", "IN-USE,SIGNAL,SECURITY,SSID", "device", "wifi", "list", "--rescan", if scan { "yes" } else { "no" }];
    let around = if wifi == Some(true) { run("nmcli", &list).unwrap_or_default() } else { String::new() };
    let bluetooth = blue(&["show"]).filter(|t| t.contains("Powered:")).map(|t| t.contains("Powered: yes"));
    let mut paired = Vec::new();
    if bluetooth == Some(true) {
        let live = devices(&blue(&["devices", "Connected"]).unwrap_or_default());
        let known = blue(&["devices", "Paired"]).or_else(|| blue(&["paired-devices"])).unwrap_or_default();
        paired = devices(&known).into_iter().map(|(id, name)| Device { live: live.iter().any(|l| l.0 == id), id, name, paired: true }).collect();
    }
    Seen { wifi, networks: networks(&around), hidden: false, bluetooth, devices: paired, volume: level(), light: lit() }
}

fn join(name: &str, word: Option<&str>) -> Result<(), Refusal> {
    // Le mot de passe passe par l'entrée du programme : parmi ses arguments, les autres comptes du PC le verraient.
    let args = ["--ask", "--wait", "30", "device", "wifi", "connect", name];
    let mut child = quiet("nmcli").args(if word.is_some() { &args[..] } else { &args[1..] }).env("LC_ALL", "C").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| Refusal::from(tr!("Connexion impossible")))?;
    if let (Some(mut to), Some(word)) = (child.stdin.take(), word) {
        let _ = writeln!(to, "{word}");
    }
    let out = child.wait_with_output().map_err(|_| Refusal::from(tr!("Connexion impossible")))?;
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    match () {
        _ if out.status.success() && !said.contains("Error") => Ok(()),
        _ if said.contains("ecrets were required") || said.contains("802-11-wireless-security") => Err(Refusal::Password),
        _ if said.contains("No network with SSID") => Err(tr!("Ce réseau n'est plus à portée").into()),
        _ => Err(tr!("Connexion impossible").into()),
    }
}

pub fn act(order: &Order, _say: &dyn Fn(String)) -> Result<Vec<Device>, Refusal> {
    let switch = |on: bool| if on { "on" } else { "off" };
    let done = |out: Option<String>, why: &'static str| out.map(|_| Vec::new()).ok_or(Refusal::from(why));
    let refused = tr!("Le système a refusé");
    match order {
        Order::Wifi(on) => done(run("nmcli", &["radio", "wifi", switch(*on)]), refused),
        Order::Bluetooth(on) => done(blue(&["power", switch(*on)]), refused),
        Order::Join(name, word) => join(name, word.as_deref()).map(|()| Vec::new()),
        Order::Find => {
            run("bluetoothctl", &["--timeout", "10", "scan", "on"]);
            let known = devices(&blue(&["devices", "Paired"]).or_else(|| blue(&["paired-devices"])).unwrap_or_default());
            let all = devices(&blue(&["devices"]).unwrap_or_default());
            // Sans vrai nom, bluetoothctl répète l'adresse : ce sont les téléphones et montres du voisinage.
            Ok(all.into_iter().filter(|d| !known.contains(d) && d.1.replace('-', ":") != d.0).map(|(id, name)| Device { id, name, paired: false, live: false }).collect())
        }
        Order::Pair(id, _) => {
            let failed = tr!("L'association a échoué. Remets l'appareil en mode association et réessaie.");
            done(run("bluetoothctl", &["--timeout", "25", "--agent", "NoInputNoOutput", "pair", id]), failed)?;
            blue(&["trust", id]);
            run("bluetoothctl", &["--timeout", "12", "connect", id]);
            Ok(Vec::new())
        }
        Order::Link(id, _) => done(run("bluetoothctl", &["--timeout", "12", "connect", id]), tr!("Connexion impossible")),
        Order::Forget(id) => done(blue(&["remove", id]), refused),
        Order::Volume(_) | Order::Light(_) => Ok(Vec::new()),
    }
}

pub fn settings(_page: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_the_tools_are_read() {
        let got = networks("*:82:WPA2:Maison\n:30::Café \\: gratuit\n:12:WPA2:\n");
        assert_eq!(got, [Network { name: "Maison".into(), bars: 4, locked: true, joined: true }, Network { name: "Café : gratuit".into(), bars: 2, locked: false, joined: false }]);
        assert_eq!(devices("Device AA:BB:CC:DD:EE:FF Xbox Wireless Controller\nAgent registered\n"), [("AA:BB:CC:DD:EE:FF".to_string(), "Xbox Wireless Controller".to_string())]);
        assert_eq!(["Volume: 0.45", "Volume: front-left: 29491 /  45% / -20.81 dB", "rien"].map(percent), [Some(45), Some(45), None]);
    }
}
