//! Windows : ses propres fonctions, sans programme à lancer sauf pour la luminosité des portables.
use super::{Device, Network, Order, Refusal, Seen, clean, sorted};
use std::{sync::{Arc, Mutex}, time::Duration};
use windows::{
    Devices::{
        Enumeration::{DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind, DevicePairingKinds, DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceUnpairingResultStatus, DeviceWatcher},
        Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
        WiFi::{WiFiAccessStatus, WiFiAdapter, WiFiConnectionStatus, WiFiReconnectionKind},
    },
    Foundation::{IPropertyValue, TypedEventHandler},
    Networking::Connectivity::NetworkAuthenticationType,
    Security::Credentials::PasswordCredential,
    Win32::{
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender},
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::{HSTRING, Interface, Result},
};

/// Decompii montre lui-même les réseaux et les appareils.
pub const LISTS: bool = true;
pub const SETTINGS: bool = true;
/// Windows ne laisse pas un programme relier un appareil déjà associé : il se relie en s'allumant.
pub const LINKS: bool = false;

/// Les deux Bluetooth, classique et basse consommation, tels que Windows les nomme.
const AROUND: &str = r#"(System.Devices.Aep.ProtocolId:="{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}" OR System.Devices.Aep.ProtocolId:="{bb7bb05e-5972-42b5-94fc-76eaa7084d49}")"#;
const LIVE: &str = "System.Devices.Aep.IsConnected";

fn radio(kind: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(kind))
}

fn on(kind: RadioKind) -> Option<bool> {
    Some(radio(kind)?.State().ok()? == RadioState::On)
}

fn switch(kind: RadioKind, on: bool) -> Result<bool> {
    let allowed = Radio::RequestAccessAsync()?.join()? == RadioAccessStatus::Allowed;
    let Some(radio) = radio(kind).filter(|_| allowed) else { return Ok(false) };
    Ok(radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()? == RadioAccessStatus::Allowed)
}

fn adapter() -> Option<WiFiAdapter> {
    WiFiAdapter::FindAllAdaptersAsync().ok()?.join().ok()?.into_iter().next()
}

/// Les réseaux autour, et si Windows les cache.
fn networks(scan: bool) -> (Vec<Network>, bool) {
    let hidden = !WiFiAdapter::RequestAccessAsync().and_then(|a| a.join()).is_ok_and(|a| a == WiFiAccessStatus::Allowed);
    let Some(card) = adapter().filter(|_| !hidden) else { return (Vec::new(), hidden) };
    if scan {
        let _ = card.ScanAsync().and_then(|s| s.join());
    }
    let joined = card.NetworkAdapter().and_then(|a| a.GetConnectedProfileAsync()?.join()).and_then(|p| p.ProfileName()).map(|n| n.to_string_lossy()).unwrap_or_default();
    let around = card.NetworkReport().and_then(|r| r.AvailableNetworks()).map(|all| all.into_iter().collect::<Vec<_>>()).unwrap_or_default();
    let read = around.iter().filter_map(|n| {
        let name = clean(&n.Ssid().ok()?.to_string_lossy());
        let open = n.SecuritySettings().and_then(|s| s.NetworkAuthenticationType()).is_ok_and(|t| t == NetworkAuthenticationType::Open80211);
        Some(Network { joined: name == joined, bars: n.SignalBars().unwrap_or(0).min(4), locked: !open, name })
    });
    (sorted(read.collect()), false)
}

fn device(info: &DeviceInformation) -> Option<Device> {
    let live = info.Properties().and_then(|p| p.Lookup(&LIVE.into())).and_then(|v| v.cast::<IPropertyValue>()?.GetBoolean()).unwrap_or(false);
    let device = Device { id: info.Id().ok()?.to_string_lossy(), name: clean(&info.Name().ok()?.to_string_lossy()), paired: info.Pairing().and_then(|p| p.IsPaired()).unwrap_or(false), live };
    (!device.name.is_empty()).then_some(device)
}

fn extras() -> windows_collections::IIterable<HSTRING> {
    vec![HSTRING::from(LIVE)].into()
}

fn paired() -> Result<Vec<Device>> {
    let wanted = format!("{AROUND} AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True");
    let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&wanted.into(), &extras(), DeviceInformationKind::AssociationEndpoint)?.join()?;
    let mut all: Vec<Device> = all.into_iter().filter_map(|d| device(&d)).collect();
    all.sort_by(|a, b| (b.live, &a.name).cmp(&(a.live, &b.name)));
    Ok(all)
}

fn find() -> Result<Vec<Device>> {
    let wanted = format!("{AROUND} AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#False");
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&wanted.into(), &extras(), DeviceInformationKind::AssociationEndpoint)?;
    let found = Arc::<Mutex<Vec<Device>>>::default();
    let seen = found.clone();
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
        if let Some(d) = info.as_ref().and_then(device) {
            seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(d);
        }
        Ok(())
    }))?;
    watcher.Start()?;
    std::thread::sleep(Duration::from_secs(12));
    let _ = watcher.Stop();
    let mut all = std::mem::take(&mut *found.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    // Une manette se présente parfois sous les deux Bluetooth.
    all.dedup_by(|a, b| a.name == b.name);
    Ok(all)
}

fn pair(id: &str, say: &dyn Fn(String)) -> Result<bool> {
    let pairing = DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(&id.into(), &extras(), DeviceInformationKind::AssociationEndpoint)?.join()?.Pairing()?.Custom()?;
    // Un clavier demande de taper un code ; il arrive sur un autre fil que celui qui attend.
    let (tx, codes) = std::sync::mpsc::channel();
    pairing.PairingRequested(&TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(move |_, asked| {
        let Some(asked) = asked.as_ref() else { return Ok(()) };
        if asked.PairingKind()? == DevicePairingKinds::DisplayPin {
            let _ = tx.send(asked.Pin()?.to_string_lossy());
        }
        asked.Accept()
    }))?;
    let going = pairing.PairAsync(DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin)?;
    let (done, over) = std::sync::mpsc::channel();
    going.when(move |r| drop(done.send(r)))?;
    loop {
        if let Ok(result) = over.recv_timeout(Duration::from_millis(200)) {
            return Ok(matches!(result?.Status()?, DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired));
        }
        if let Ok(code) = codes.try_recv() {
            say(tr!("Tape {0} sur l'appareil, puis Entrée", code));
        }
    }
}

fn forget(id: &str) -> Result<bool> {
    let done = DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(&id.into(), &extras(), DeviceInformationKind::AssociationEndpoint)?.join()?.Pairing()?.UnpairAsync()?.join()?;
    Ok(matches!(done.Status()?, DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired))
}

fn join(name: &str, word: Option<&str>) -> std::result::Result<(), Refusal> {
    let failed = || Refusal::from(tr!("Connexion impossible"));
    let card = adapter().ok_or_else(failed)?;
    let around = card.NetworkReport().and_then(|r| r.AvailableNetworks()).map_err(|_| failed())?;
    let wanted = around.into_iter().find(|n| n.Ssid().is_ok_and(|s| clean(&s.to_string_lossy()) == name)).ok_or_else(|| Refusal::from(tr!("Ce réseau n'est plus à portée")))?;
    let kind = WiFiReconnectionKind::Automatic;
    let going = match word {
        Some(word) => PasswordCredential::new().and_then(|c| {
            c.SetPassword(&word.into())?;
            card.ConnectWithPasswordCredentialAsync(&wanted, kind, &c)
        }),
        None => card.ConnectAsync(&wanted, kind),
    };
    let status = going.and_then(|g| g.join()).and_then(|r| r.ConnectionStatus()).map_err(|_| failed())?;
    let open = wanted.SecuritySettings().and_then(|s| s.NetworkAuthenticationType()).is_ok_and(|t| t == NetworkAuthenticationType::Open80211);
    match status {
        WiFiConnectionStatus::Success => Ok(()),
        WiFiConnectionStatus::InvalidCredential => Err(Refusal::Password),
        WiFiConnectionStatus::NetworkNotAvailable => Err(tr!("Ce réseau n'est plus à portée").into()),
        // Sans mot de passe retenu par Windows, il répond n'importe quoi d'autre.
        _ if word.is_none() && !open => Err(Refusal::Password),
        _ => Err(failed()),
    }
}

pub fn act(order: &Order, say: &dyn Fn(String)) -> std::result::Result<Vec<Device>, Refusal> {
    let refused = || Refusal::from(tr!("Windows a refusé"));
    let done = |r: Result<bool>| if r.unwrap_or(false) { Ok(Vec::new()) } else { Err(refused()) };
    match order {
        Order::Wifi(on) => done(switch(RadioKind::WiFi, *on)),
        Order::Bluetooth(on) => done(switch(RadioKind::Bluetooth, *on)),
        Order::Join(name, word) => join(name, word.as_deref()).map(|()| Vec::new()),
        Order::Find => find().map_err(|_| refused()),
        Order::Pair(id, _) => pair(id, say).ok().filter(|ok| *ok).map(|_| Vec::new()).ok_or_else(|| tr!("L'association a échoué. Remets l'appareil en mode association et réessaie.").into()),
        Order::Forget(id) => done(forget(id)),
        Order::Link(..) | Order::Volume(_) | Order::Light(_) => Ok(Vec::new()),
    }
}

/// Le haut-parleur que Windows utilise en ce moment.
fn speaker() -> Result<IAudioEndpointVolume> {
    // SAFETY: des appels COM ordinaires ; le fil est d'abord inscrit, et l'être deux fois est permis.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

/// Le niveau du son, après l'avoir monté ou baissé d'un cran s'il le faut.
fn sound(step: f32) -> Result<u8> {
    let speaker = speaker()?;
    // SAFETY: l'objet vient d'être rendu par Windows, et vit jusqu'au retour.
    unsafe {
        let now = speaker.GetMasterVolumeLevelScalar()?;
        let new = (now + step).clamp(0.0, 1.0);
        if step != 0.0 {
            speaker.SetMasterVolumeLevelScalar(new, std::ptr::null())?;
            if step > 0.0 {
                speaker.SetMute(false, std::ptr::null())?;
            }
        }
        Ok((new * 100.0).round() as u8)
    }
}

pub fn volume(up: bool) -> Option<u8> {
    sound(if up { 0.05 } else { -0.05 }).ok()
}

/// La dalle d'un portable ne se règle que par WMI ; un écran de bureau a ses propres boutons.
fn panel(step: i32) -> Option<u8> {
    crate::battery::device()?;
    let script = format!(
        "$n=(Get-CimInstance -Namespace root/WMI WmiMonitorBrightness -ErrorAction Stop|Select-Object -First 1).CurrentBrightness;$v=[Math]::Max(5,[Math]::Min(100,$n+({step})));if({step}){{$m=Get-CimInstance -Namespace root/WMI WmiMonitorBrightnessMethods|Select-Object -First 1;[void](Invoke-CimMethod $m WmiSetBrightness @{{Timeout=[uint32]0;Brightness=[byte]$v}})}};$v"
    );
    let out = crate::engines::quiet("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

pub fn light(up: bool) -> Option<u8> {
    panel(if up { 10 } else { -10 })
}

pub fn read(scan: bool) -> Seen {
    let (wifi, bluetooth) = (on(RadioKind::WiFi), on(RadioKind::Bluetooth));
    let (networks, hidden) = if wifi == Some(true) { networks(scan) } else { Default::default() };
    let devices = if bluetooth == Some(true) { paired().unwrap_or_default() } else { Vec::new() };
    Seen { wifi, networks, hidden, bluetooth, devices, volume: sound(0.0).ok(), light: panel(0) }
}

pub fn settings(page: &str) {
    let link = match page {
        "wifi" => "ms-availablenetworks:",
        "position" => "ms-settings:privacy-location",
        _ => "ms-settings:",
    };
    let _ = crate::engines::quiet("explorer").arg(link).spawn();
}

#[cfg(test)]
mod tests {
    /// Lire ne change rien, et ne doit jamais bloquer ni échouer, même sans carte.
    #[test]
    fn reading_this_pc_is_harmless() {
        let seen = super::read(false);
        assert!(seen.volume.is_none_or(|v| v <= 100));
        assert!(seen.wifi.is_some() || seen.networks.is_empty());
    }
}
