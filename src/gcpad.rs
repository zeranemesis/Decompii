//! L'adaptateur GameCube de Nintendo (WUP-028), et ceux qui l'imitent en mode « Wii U » : Windows n'en fait pas une manette,
//! il faut le lire en USB par son pilote WinUSB, celui que Dolphin et dolnative utilisent aussi.
//! Un seul programme peut l'ouvrir : Decompii ne le tient que s'il est au premier plan, et le lâche avant de lancer un jeu.
use std::{
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    time::Duration,
};

/// Une manette branchée sur l'adaptateur. Les boutons portent leur nom Xbox (voir `pad::BUTTONS`) : L et R sont LB et RB,
/// Z est Select, puisque la manette n'en a pas.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Port {
    pub pressed: Vec<&'static str>,
    /// Gauche x, y puis C x, y ; y vers le haut.
    pub sticks: [f32; 4],
    pub triggers: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Absent,
    /// Branché, mais avec un autre pilote que WinUSB.
    NoDriver,
    /// Un autre programme le tient.
    Busy,
    Open,
}

struct Adapter {
    status: Status,
    ports: [Option<Port>; 4],
    /// Le repos des sticks et gâchettes, pris au branchement comme sur la console : aucune manette n'est centrée pile à 128.
    rest: [[u8; 6]; 4],
    /// Les appuis pas encore lus par l'interface : un appui plus court qu'une image compte.
    presses: Vec<(usize, &'static str)>,
}

static ADAPTER: Mutex<Adapter> = Mutex::new(Adapter::new());
/// L'interface veut l'adaptateur : aucun jeu qui pourrait le vouloir n'est lancé.
static WANTED: AtomicBool = AtomicBool::new(false);
/// Le fil tient l'adaptateur, ou est en train de l'ouvrir.
static HELD: AtomicBool = AtomicBool::new(false);

fn adapter() -> MutexGuard<'static, Adapter> {
    ADAPTER.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Les deux octets de boutons d'un rapport, bit par bit.
const BITS: [(usize, u8, &str); 12] = [
    (1, 0x01, "A"),
    (1, 0x02, "B"),
    (1, 0x04, "X"),
    (1, 0x08, "Y"),
    (1, 0x10, later!("Gauche")),
    (1, 0x20, later!("Droite")),
    (1, 0x40, later!("Bas")),
    (1, 0x80, later!("Haut")),
    (2, 0x01, "Start"),
    (2, 0x02, "Select"),
    (2, 0x04, "RB"),
    (2, 0x08, "LB"),
];

impl Adapter {
    const fn new() -> Adapter {
        Adapter { status: Status::Absent, ports: [None, None, None, None], rest: [[0; 6]; 4], presses: vec![] }
    }

    /// Un rapport : 0x21, puis neuf octets par port (état, deux de boutons, sticks, gâchettes).
    fn take(&mut self, report: &[u8]) {
        if report.len() < 37 || report[0] != 0x21 {
            return;
        }
        for (i, b) in report[1..37].chunks_exact(9).enumerate() {
            // 0x10 : manette à fil, 0x20 : WaveBird.
            if b[0] & 0x30 == 0 {
                self.ports[i] = None;
                continue;
            }
            let raw: [u8; 6] = std::array::from_fn(|k| b[3 + k]);
            if self.ports[i].is_none() {
                // Un stick tenu au branchement ne devient pas le repos.
                self.rest[i] = std::array::from_fn(|k| if k < 4 { if raw[k].abs_diff(128) < 40 { raw[k] } else { 128 } } else { raw[k].min(60) });
            }
            let rest = self.rest[i];
            let stick = |k: usize| ((raw[k] as f32 - rest[k] as f32) / 90.0).clamp(-1.0, 1.0);
            let trigger = |k: usize| ((raw[k] as f32 - rest[k] as f32) / 160.0).clamp(0.0, 1.0);
            let port = Port {
                pressed: BITS.iter().filter(|(at, bit, _)| b[*at] & bit != 0).map(|b| b.2).collect(),
                sticks: std::array::from_fn(stick),
                triggers: [trigger(4), trigger(5)],
            };
            let old = self.ports[i].replace(port);
            // Un bouton déjà tenu au branchement, ou au retour dans Decompii, n'est pas un appui.
            if let (Some(old), Some(new)) = (old, &self.ports[i]) {
                self.presses.extend(new.pressed.iter().filter(|n| !old.pressed.contains(n)).map(|n| (i, *n)));
            }
        }
    }
}

pub fn status() -> Status {
    adapter().status
}

/// Les manettes branchées, avec le numéro de leur prise (à partir de 0).
pub fn ports() -> Vec<(usize, Port)> {
    adapter().ports.iter().enumerate().filter_map(|(i, p)| Some((i, p.clone()?))).collect()
}

/// Les boutons appuyés depuis le dernier appel.
pub fn presses() -> Vec<(usize, &'static str)> {
    std::mem::take(&mut adapter().presses)
}

/// Start et Z tenus ensemble.
pub fn both() -> bool {
    adapter().ports.iter().flatten().any(|p| p.pressed.contains(&"Start") && p.pressed.contains(&"Select"))
}

pub fn want(yes: bool) {
    WANTED.store(yes, SeqCst);
}

/// Lâche l'adaptateur et attend qu'il soit libre : le jeu qui démarre ne le demande qu'une fois.
pub fn release() {
    want(false);
    for _ in 0..100 {
        if !HELD.load(SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn watch() {
    let wanted = || WANTED.load(SeqCst) && crate::window::in_front();
    std::thread::spawn(move || {
        loop {
            // Dans cet ordre : `release` voit toujours une ouverture commencée.
            HELD.store(true, SeqCst);
            if !wanted() {
                HELD.store(false, SeqCst);
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            let status = usb::session(wanted);
            {
                let mut a = adapter();
                *a = Adapter::new();
                a.status = status;
            }
            HELD.store(false, SeqCst);
            std::thread::sleep(Duration::from_millis(if status == Status::Open { 100 } else { 2000 }));
        }
    });
}

/// Linux en fait un « hidraw » : un fichier d'où sortent les mêmes rapports. Son accès demande une règle udev, comme pour Dolphin.
#[cfg(not(windows))]
mod usb {
    use super::{Status, adapter};
    use std::{fs, io::{ErrorKind, Read, Write}, os::fd::AsRawFd, path::PathBuf};

    /// Cherche l'adaptateur et le lit tant que `wanted`. `Open` : il a été lu.
    pub fn session(wanted: impl Fn() -> bool) -> Status {
        let ours = |dir: &PathBuf| fs::read_to_string(dir.join("device/uevent")).is_ok_and(|t| t.lines().any(|l| l.starts_with("HID_ID=") && l.ends_with(":0000057E:00000337")));
        let found = fs::read_dir("/sys/class/hidraw").into_iter().flatten().flatten().map(|e| e.path()).find(ours);
        let Some(name) = found.as_ref().and_then(|d| d.file_name()) else { return Status::Absent };
        let mut file = match fs::File::options().read(true).write(true).open(PathBuf::from("/dev").join(name)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return Status::NoDriver,
            Err(_) => return Status::Busy,
        };
        // Muet sans cette demande.
        if file.write_all(&[0x13]).is_err() {
            return Status::Busy;
        }
        adapter().status = Status::Open;
        let mut report = [0u8; 64];
        while wanted() {
            let mut ready = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: un seul descripteur, ouvert tant que `file` vit.
            match unsafe { libc::poll(&mut ready, 1, 100) } {
                0 => {}
                1 if ready.revents & libc::POLLIN != 0 => match file.read(&mut report) {
                    Ok(n) => adapter().take(&report[..n]),
                    Err(_) => break,
                },
                _ => break, // débranché
            }
        }
        Status::Open
    }
}

#[cfg(windows)]
mod usb {
    use super::{Status, adapter};
    use crate::hidpads::{devices, wide};
    use windows_sys::{
        Win32::{
            Devices::Usb::{GUID_DEVINTERFACE_USB_DEVICE, PIPE_TRANSFER_TIMEOUT, WINUSB_SETUP_PACKET, WinUsb_ControlTransfer, WinUsb_Free, WinUsb_Initialize, WinUsb_ReadPipe, WinUsb_SetPipePolicy, WinUsb_WritePipe},
            Foundation::{CloseHandle, ERROR_SEM_TIMEOUT, GENERIC_READ, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        },
    };

    const IN: u8 = 0x81;
    const OUT: u8 = 0x02;

    /// Cherche l'adaptateur et le lit tant que `wanted`. `Open` : il a été lu.
    pub fn session(wanted: impl Fn() -> bool) -> Status {
        let found = devices(&GUID_DEVINTERFACE_USB_DEVICE).into_iter().find(|(path, _)| path.to_lowercase().contains("vid_057e&pid_0337"));
        let Some((path, service)) = found else { return Status::Absent };
        if !service.eq_ignore_ascii_case("winusb") {
            return Status::NoDriver;
        }
        let name = wide(&path);
        // SAFETY: chemin terminé par zéro, poignées vérifiées et fermées ici, tampons annoncés avec leur taille ; WinUSB
        // demande FILE_FLAG_OVERLAPPED, et ses appels sans OVERLAPPED attendent leur fin.
        unsafe {
            let file = CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
            if file == INVALID_HANDLE_VALUE {
                return Status::Busy;
            }
            let mut usb = std::mem::zeroed();
            if WinUsb_Initialize(file, &mut usb) == 0 {
                CloseHandle(file);
                return Status::Busy;
            }
            let (patience, mut done) = (100u32, 0);
            for pipe in [0, IN, OUT] {
                WinUsb_SetPipePolicy(usb, pipe, PIPE_TRANSFER_TIMEOUT, size_of::<u32>() as u32, (&raw const patience).cast());
            }
            // Certains adaptateurs d'autres marques restent muets sans cette demande ; celui de Nintendo l'ignore.
            let wake = WINUSB_SETUP_PACKET { RequestType: 0x21, Request: 11, Value: 1, Index: 0, Length: 0 };
            WinUsb_ControlTransfer(usb, wake, std::ptr::null_mut(), 0, &mut done, std::ptr::null());
            WinUsb_WritePipe(usb, OUT, [0x13u8].as_ptr(), 1, &mut done, std::ptr::null());
            adapter().status = Status::Open;
            let mut report = [0u8; 64];
            while wanted() {
                if WinUsb_ReadPipe(usb, IN, report.as_mut_ptr(), report.len() as u32, &mut done, std::ptr::null()) != 0 {
                    adapter().take(&report[..done as usize]);
                } else if GetLastError() != ERROR_SEM_TIMEOUT {
                    break; // débranché
                }
            }
            WinUsb_Free(usb);
            CloseHandle(file);
        }
        Status::Open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(port: usize, bytes: [u8; 9]) -> [u8; 37] {
        let mut r = [0; 37];
        r[0] = 0x21;
        r[1 + port * 9..][..9].copy_from_slice(&bytes);
        r
    }

    #[test]
    fn reads_the_ports_and_counts_each_press_once() {
        let mut a = Adapter::new();
        // Branchée avec A déjà tenu : pas un appui. Le repos est celui de cette manette.
        a.take(&report(1, [0x14, 0x01, 0, 130, 125, 128, 128, 30, 35]));
        assert!(a.ports[0].is_none() && a.presses.is_empty());
        assert_eq!(a.ports[1].as_ref().unwrap().sticks, [0.0; 4]);
        a.take(&report(1, [0x14, 0x80, 0x03, 220, 35, 128, 128, 190, 35]));
        a.take(&report(1, [0x14, 0x80, 0x03, 220, 35, 128, 128, 190, 35]));
        assert_eq!(a.presses, [(1, "Haut"), (1, "Start"), (1, "Select")]);
        let p = a.ports[1].clone().unwrap();
        assert_eq!((p.sticks, p.triggers), ([1.0, -1.0, 0.0, 0.0], [1.0, 0.0]));
        // Débranchée, puis un rapport qui n'en est pas un.
        a.take(&report(1, [0x04, 0, 0, 0, 0, 0, 0, 0, 0]));
        a.take(&[0x21, 0x10]);
        assert!(a.ports.iter().all(Option::is_none));
    }

    #[test]
    fn a_stick_held_while_plugging_is_not_the_rest() {
        let mut a = Adapter::new();
        a.take(&report(0, [0x10, 0, 0, 220, 128, 128, 128, 200, 30]));
        let p = a.ports[0].clone().unwrap();
        assert!(p.sticks[0] > 0.9 && p.triggers[0] > 0.8);
    }
}
