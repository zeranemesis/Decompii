//! La fenêtre du jeu 3DS en plein écran : ctrnative n'a pas de réglage pour s'ouvrir ainsi, seulement la touche F11.
use super::{Power, family};
use std::{mem::size_of, time::Duration};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT},
    Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SelectObject,
    },
    Storage::Xps::{PW_CLIENTONLY, PrintWindow},
    System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
    System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess},
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetClientRect, GetForegroundWindow, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_KEYDOWN, WM_KEYUP,
    },
};

/// Une fenêtre de Decompii est au premier plan.
pub fn in_front() -> bool {
    let mut owner = 0;
    // SAFETY: sans fenêtre au premier plan, l'appel échoue et `owner` reste à zéro.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
    owner == std::process::id()
}

/// Remet devant la fenêtre du jeu lancé par ce processus. Decompii, alors au premier plan, a le droit de la lui donner.
pub fn bring_front(root: u32) -> bool {
    let Some(window) = window_of(&family(root, &processes())) else { return false };
    // SAFETY: une fenêtre fermée entre-temps fait seulement échouer les appels.
    unsafe {
        // Seulement réduite : sur une fenêtre agrandie, « restaurer » la rapetisserait.
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window) != 0
    }
}

/// L'image du jeu lancé par ce processus, sans le bord de sa fenêtre, même derrière une autre. `None` : réduite, ou elle ne se laisse pas lire.
pub fn shot(root: u32) -> Option<image::RgbImage> {
    /// `PW_RENDERFULLCONTENT` : ce que la carte graphique dessine compte aussi.
    const FULL: u32 = 2;
    let window = window_of(&family(root, &processes()))?;
    let mut at = RECT::default();
    // SAFETY: le dessin en mémoire est créé, lu puis détruit ici ; `bits` vit autant que `picture`, et fait w × h × 4 octets.
    unsafe {
        if IsIconic(window) != 0 || GetClientRect(window, &mut at) == 0 || at.right <= 0 || at.bottom <= 0 {
            return None;
        }
        let (w, h) = (at.right, at.bottom);
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let (info, mut bits) = (BITMAPINFO { bmiHeader: header, ..Default::default() }, std::ptr::null_mut());
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let picture = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut shot = None;
        if !picture.is_null() {
            let before = SelectObject(dc, picture);
            if PrintWindow(window, dc, PW_CLIENTONLY | FULL) != 0 {
                GdiFlush();
                shot = super::picture(w as u32, h as u32, std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4));
            }
            SelectObject(dc, before);
            DeleteObject(picture);
        }
        DeleteDC(dc);
        shot
    }
}

/// Monte ou baisse le son de Windows d'un cran, comme les touches de volume d'un clavier ; Windows montre son niveau.
pub fn volume(up: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_VOLUME_DOWN, VK_VOLUME_UP};
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: if up { VK_VOLUME_UP } else { VK_VOLUME_DOWN }, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let keys = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: deux entrées complètes, et leur taille annoncée.
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) };
}

/// Les DLL demandées en cours de route ne se cherchent plus à côté du programme (celles du démarrage : `build.rs`).
pub fn only_windows_dlls() {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS, SetDefaultDllDirectories};
    // SAFETY: deux drapeaux, sans pointeur.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS) };
}

/// Veille, arrêt ou redémarrage du PC, depuis la manette.
pub fn power(what: Power) -> std::io::Result<()> {
    let mut cmd = match what {
        // .NET demande lui-même le droit de mettre en veille ; rundll32 mettrait en veille prolongée si elle est active.
        Power::Sleep => {
            let mut c = crate::engines::quiet("powershell");
            c.args(["-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms; [void][System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)"]);
            c
        }
        Power::Off | Power::Restart => {
            // `DECOMPII_ARRET` : le programme lancé à la place, pour essayer sans rien éteindre.
            let mut c = crate::engines::quiet(std::env::var_os("DECOMPII_ARRET").unwrap_or("shutdown".into()));
            c.args([if matches!(what, Power::Off) { "/s" } else { "/r" }, "/t", "0"]);
            c
        }
    };
    cmd.spawn().map(drop)
}

/// Attend la fenêtre du jeu lancé par ce processus, puis y appuie sur F11, sauf si elle remplit déjà l'écran.
pub fn fill_screen(root: u32) {
    for _ in 0..150 {
        std::thread::sleep(Duration::from_millis(200));
        if let Some(window) = window_of(&family(root, &processes())) {
            if !fills(window) {
                // SAFETY: une fenêtre fermée entre-temps fait seulement échouer l'envoi. 0x57 : place de F11 sur le clavier.
                unsafe {
                    PostMessageW(window, WM_KEYDOWN, 0x7A, 0x0057_0001);
                    PostMessageW(window, WM_KEYUP, 0x7A, 0xC057_0001);
                }
            }
            return;
        }
    }
}

/// Chaque processus et celui qui l'a lancé.
pub fn processes() -> Vec<(u32, u32)> {
    let mut all = vec![];
    // SAFETY: `entry` annonce sa taille, et le HANDLE est vérifié puis fermé ici.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return all;
        }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    all
}

/// Arrête un programme et tout ce qu'il a lancé, et rend la main quand plus rien ne tourne.
/// Un groupe de processus ne suffirait pas : le Python du Microsoft Store en sort ses enfants.
pub fn end_family(root: u32, since: std::time::SystemTime) {
    // Le numéro d'un processus fini est redonné : ceux nés avant le programme ne sont pas de lui.
    let since = since.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100 + 116_444_736_000_000_000);
    let mut known = vec![root];
    for _ in 0..100 {
        let all = processes();
        // Père mort, ses enfants le nomment encore.
        for id in known.clone() {
            known.extend(family(id, &all).into_iter().filter(|c| !known.contains(c)).collect::<Vec<_>>());
        }
        let mut left = false;
        for &id in known.iter().filter(|id| all.iter().any(|(a, _)| a == *id)) {
            // SAFETY: le numéro est vérifié puis fermé ici, et les quatre heures vivent pendant l'appel.
            unsafe {
                let process = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
                if process.is_null() {
                    continue;
                }
                let [mut born, mut a, mut b, mut c] = [FILETIME::default(); 4];
                GetProcessTimes(process, &mut born, &mut a, &mut b, &mut c);
                let ended = a.dwLowDateTime != 0 || a.dwHighDateTime != 0;
                if !ended && (u64::from(born.dwHighDateTime) << 32 | u64::from(born.dwLowDateTime)) >= since {
                    TerminateProcess(process, 1);
                    left = true;
                }
                CloseHandle(process);
            }
        }
        if !left {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn window_of(family: &[u32]) -> Option<HWND> {
    struct Search<'a>(&'a [u32], Option<HWND>);
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> i32 {
        // SAFETY: `search` est le `Search` ci-dessous, vivant pendant toute l'énumération.
        unsafe {
            let search = &mut *(search as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if search.0.contains(&owner) && IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() {
                search.1 = Some(window);
            }
            search.1.is_none() as i32
        }
    }
    let mut search = Search(family, None);
    // SAFETY: `look` ne garde pas le pointeur après l'appel.
    unsafe { EnumWindows(Some(look), &mut search as *mut Search as LPARAM) };
    search.1
}

fn fills(window: HWND) -> bool {
    let mut at = RECT::default();
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: les deux structures vivent pendant les appels.
    unsafe {
        GetWindowRect(window, &mut at);
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen);
    }
    let all = screen.rcMonitor;
    at.left <= all.left && at.top <= all.top && at.right >= all.right && at.bottom >= all.bottom
}
