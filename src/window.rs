//! La fenêtre du jeu 3DS en plein écran : ctrnative n'a pas de réglage pour s'ouvrir ainsi, seulement la touche F11.
use std::{mem::size_of, time::Duration};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_KEYDOWN, WM_KEYUP,
    },
};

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

/// Monte ou baisse le son de Windows d'un cran, comme les touches de volume d'un clavier ; Windows montre son niveau.
pub fn volume(up: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_VOLUME_DOWN, VK_VOLUME_UP};
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: if up { VK_VOLUME_UP } else { VK_VOLUME_DOWN }, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let keys = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: deux entrées complètes, et leur taille annoncée.
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) };
}

#[derive(Clone, Copy)]
pub enum Power {
    Sleep,
    Off,
    Restart,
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
            let mut c = crate::engines::quiet("shutdown");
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
fn processes() -> Vec<(u32, u32)> {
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

/// Un processus et tous ceux lancés par lui : python lance le jeu.
fn family(root: u32, all: &[(u32, u32)]) -> Vec<u32> {
    let mut family = vec![root];
    let mut i = 0;
    while i < family.len() {
        let parent = family[i];
        let children: Vec<u32> = all.iter().filter(|(id, p)| *p == parent && !family.contains(id)).map(|(id, _)| *id).collect();
        family.extend(children);
        i += 1;
    }
    family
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

#[cfg(test)]
mod tests {
    #[test]
    fn the_game_is_found_behind_its_launcher() {
        // 10 lance python (20), qui lance le jeu (30) ; 40 est à quelqu'un d'autre, et 10 se croit son propre père.
        let all = [(30, 20), (10, 10), (20, 10), (40, 1)];
        assert_eq!(super::family(10, &all), [10, 20, 30]);
        assert!(super::processes().iter().any(|(id, _)| *id == std::process::id()));
    }
}
