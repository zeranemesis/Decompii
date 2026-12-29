//! Android ne laisse pas une application ordinaire changer le Wi-Fi ni le Bluetooth : Decompii dit où ils en sont et ouvre le
//! bon panneau du système. Le son et la luminosité se règlent ici.
use super::{Device, Order, Refusal, Seen};
use crate::android::call;

pub const LISTS: bool = false;
pub const SETTINGS: bool = true;
pub const LINKS: bool = false;

/// « wifi|bluetooth|son|luminosité » : voir `Ecran.appareil`.
pub fn read(_scan: bool) -> Seen {
    let line = call("appareil", &[]).unwrap_or_default();
    let mut parts = line.split('|').map(|v| v.parse::<u8>().ok());
    let mut next = || parts.next().flatten();
    let on = |v: Option<u8>| v.map(|v| v != 0);
    Seen { wifi: on(next()), bluetooth: on(next()), volume: next(), light: next(), ..Seen::default() }
}

pub fn volume(up: bool) -> Option<u8> {
    call("son", &[if up { "oui" } else { "" }]);
    read(false).volume
}

/// La première fois, Android demande au joueur de permettre à Decompii de régler l'écran.
pub fn light(up: bool) -> Option<u8> {
    call("lumiere", &[if up { "oui" } else { "" }]);
    read(false).light
}

pub fn act(_: &Order, _: &dyn Fn(String)) -> Result<Vec<Device>, Refusal> {
    Ok(Vec::new())
}

pub fn settings(page: &str) {
    call("reglage", &[page]);
}
