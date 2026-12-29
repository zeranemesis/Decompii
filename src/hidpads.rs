//! Les manettes PlayStation et Switch lues directement (HID), pour Select + Start : Windows ne donne leurs boutons
//! à gilrs que si Decompii est au premier plan, et pendant un jeu il ne l'est pas.
//! Un fil par manette, qui dort entre deux lectures : presque rien pour le processeur.
use std::{
    collections::HashMap,
    sync::Mutex,
    time::Duration,
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SPDRP_SERVICE, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
            SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW, SetupDiGetDeviceRegistryPropertyW,
        },
        HumanInterfaceDevice::{HIDD_ATTRIBUTES, HidD_GetAttributes, HidD_GetHidGuid, HidD_SetNumInputBuffers},
    },
    Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile},
};

/// Ce qu'une manette tient : Select et Start ensemble ; Select et R1 ensemble, ou le bouton de capture.
pub type Held = [bool; 2];

/// Chaque manette ouverte, par son chemin.
static OPEN: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);

fn open() -> std::sync::MutexGuard<'static, Option<HashMap<String, Held>>> {
    OPEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// (au moins une manette lue, ce qu'elles tiennent)
pub fn state() -> (bool, Held) {
    let open = open();
    let map = open.as_ref();
    (map.is_some_and(|m| !m.is_empty()), [0, 1].map(|i| map.is_some_and(|m| m.values().any(|h| h[i]))))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Family {
    Ds4,
    DualSense,
    /// Manette Pro, et les 8BitDo en mode Switch, qui s'annoncent comme elle.
    SwitchPro,
}

fn family(vendor: u16, product: u16) -> Option<Family> {
    match (vendor, product) {
        (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => Some(Family::Ds4),
        (0x054c, 0x0ce6 | 0x0df2) => Some(Family::DualSense),
        (0x057e, 0x2009) => Some(Family::SwitchPro),
        _ => None,
    }
}

/// Select (Share, Create, −), Start (Options, +), R1 et le bouton de capture, d'après un rapport de la manette.
/// `None` : un rapport qui ne dit rien des boutons.
fn held(family: Family, report: &[u8]) -> Option<Held> {
    let byte = |i: usize| report.get(i).copied();
    // Sony range Select, Start et R1 dans le même octet ; Nintendo met R dans celui d'avant.
    let (at, r) = match (family, *report.first()?) {
        // DualShock 4 : USB et Bluetooth simple (0x01), Bluetooth complet (0x11, deux octets de plus).
        (Family::Ds4, 0x01) => (6, None),
        (Family::Ds4, 0x11) => (8, None),
        // DualSense : USB (0x01, long), Bluetooth simple (0x01, court, comme la DualShock 4), Bluetooth complet (0x31).
        (Family::DualSense, 0x01) if report.len() >= 32 => (9, None),
        (Family::DualSense, 0x01) => (6, None),
        (Family::DualSense, 0x31) => (10, None),
        // Switch : rapport complet (0x30, 0x21) ou simple (0x3F) ; − et + sont les deux premiers bits.
        (Family::SwitchPro, 0x30 | 0x21) => (4, Some(0x40)),
        (Family::SwitchPro, 0x3F) => (2, Some(0x20)),
        _ => return None,
    };
    let now = byte(at)?;
    Some(match r {
        None => [now & 0x30 == 0x30, now & 0x12 == 0x12],
        Some(r) => [now & 0x03 == 0x03, now & 0x20 != 0 || now & 0x01 != 0 && byte(at - 1)? & r != 0],
    })
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Les appareils branchés de cette classe : leur chemin, et le nom de leur pilote.
pub fn devices(class: &windows_sys::core::GUID) -> Vec<(String, String)> {
    let mut found = vec![];
    // SAFETY: structures annoncées par leur taille, liste détruite à la fin ; le détail est lu dans un tampon aligné assez grand.
    unsafe {
        let set = SetupDiGetClassDevsW(class, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set as isize == -1 {
            return found;
        }
        for index in 0.. {
            let mut data = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..std::mem::zeroed() };
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), class, index, &mut data) == 0 {
                break;
            }
            let mut buffer = [0u64; 128]; // 1 Ko, aligné
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut device = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..std::mem::zeroed() };
            if SetupDiGetDeviceInterfaceDetailW(set, &data, detail, size_of_val(&buffer) as u32, std::ptr::null_mut(), &mut device) == 0 {
                continue;
            }
            let path = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            let mut driver = [0u16; 64];
            // Le dernier caractère reste à zéro ; sans pilote, le nom est vide.
            SetupDiGetDeviceRegistryPropertyW(set, &device, SPDRP_SERVICE, std::ptr::null_mut(), driver.as_mut_ptr().cast(), size_of_val(&driver) as u32 - 2, std::ptr::null_mut());
            let end = driver.iter().position(|c| *c == 0).unwrap_or(driver.len());
            found.push((String::from_utf16_lossy(std::slice::from_raw_parts(path, len)), String::from_utf16_lossy(&driver[..end])));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    found
}

/// Lit une manette jusqu'à ce qu'elle soit débranchée.
fn follow(path: String, family: Family, handle: windows_sys::Win32::Foundation::HANDLE) {
    let mut report = [0u8; 128];
    loop {
        let mut read = 0;
        // SAFETY: `report` est assez grand pour tous les rapports de ces manettes ; lecture bloquante, sans OVERLAPPED.
        if unsafe { ReadFile(handle, report.as_mut_ptr(), report.len() as u32, &mut read, std::ptr::null_mut()) } == 0 {
            break;
        }
        if let Some(held) = held(family, &report[..read as usize])
            && let Some(map) = open().as_mut()
        {
            map.insert(path.clone(), held);
        }
        // Deux rapports gardés par Windows (voir `watch`) : celui lu après la pause est récent.
        std::thread::sleep(Duration::from_millis(40));
    }
    // SAFETY: la poignée ouverte dans `watch`, fermée une seule fois.
    unsafe { CloseHandle(handle) };
    if let Some(map) = open().as_mut() {
        map.remove(&path);
    }
}

/// Cherche les manettes connues toutes les trois secondes, et ouvre un fil pour chaque nouvelle.
pub fn watch() {
    open().get_or_insert_default();
    std::thread::spawn(|| {
        // SAFETY: remplit la structure qu'on lui donne.
        let class = unsafe {
            let mut guid = std::mem::zeroed();
            HidD_GetHidGuid(&mut guid);
            guid
        };
        loop {
            for (path, _) in devices(&class) {
                if open().as_ref().is_some_and(|m| m.contains_key(&path)) {
                    continue;
                }
                let name = wide(&path);
                // SAFETY: chemin terminé par zéro ; la poignée est vérifiée, puis confiée à `follow` ou fermée.
                unsafe {
                    let handle = CreateFileW(name.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
                    if handle == INVALID_HANDLE_VALUE {
                        continue; // clavier, souris : Windows les garde pour lui
                    }
                    let mut attributes = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..std::mem::zeroed() };
                    let known = HidD_GetAttributes(handle, &mut attributes).then(|| family(attributes.VendorID, attributes.ProductID)).flatten();
                    let Some(family) = known else {
                        CloseHandle(handle);
                        continue;
                    };
                    HidD_SetNumInputBuffers(handle, 2);
                    if let Some(map) = open().as_mut() {
                        map.insert(path.clone(), [false; 2]);
                    }
                    let (path, handle) = (path.clone(), handle as usize);
                    std::thread::spawn(move || follow(path, family, handle as _));
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_and_start_in_each_report() {
        let mut ds4 = [0u8; 64];
        ds4[0] = 0x01;
        ds4[6] = 0x30 | 0x01;
        assert_eq!(held(Family::Ds4, &ds4), Some([true, false]));
        ds4[6] = 0x12;
        assert_eq!(held(Family::Ds4, &ds4), Some([false, true]));
        let mut usb5 = [0u8; 64];
        (usb5[0], usb5[9]) = (0x01, 0x30);
        assert_eq!(held(Family::DualSense, &usb5), Some([true, false]));
        let mut bt5 = [0u8; 78];
        (bt5[0], bt5[10]) = (0x31, 0x20);
        assert_eq!(held(Family::DualSense, &bt5), Some([false; 2]));
        let pro = [0x30, 0, 0, 0, 0x03, 0];
        assert_eq!(held(Family::SwitchPro, &pro), Some([true, false]));
        assert_eq!(held(Family::SwitchPro, &[0x30, 0, 0, 0x40, 0x01, 0]), Some([false, true]), "− et R");
        assert_eq!(held(Family::SwitchPro, &[0x30, 0, 0, 0, 0x20, 0]), Some([false, true]), "capture");
        assert_eq!(held(Family::SwitchPro, &[0x3F, 0, 0x02]), Some([false; 2]));
        assert_eq!(held(Family::SwitchPro, &[0x81, 1, 2, 3]), None);
        assert_eq!(family(0x057e, 0x2009), Some(Family::SwitchPro));
        assert_eq!(family(0x046d, 0xc52b), None);
    }
}
