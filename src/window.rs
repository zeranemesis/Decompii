//! La fenêtre du jeu 3DS en plein écran : ctrnative n'a pas de réglage pour s'ouvrir ainsi, seulement la touche F11.
use std::{mem::size_of, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT},
    Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow},
    System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
    System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess},
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_KEYDOWN, WM_KEYUP,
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

/// Monte ou baisse le son de Windows d'un cran, comme les touches de volume d'un clavier ; Windows montre son niveau.
pub fn volume(up: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_VOLUME_DOWN, VK_VOLUME_UP};
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: if up { VK_VOLUME_UP } else { VK_VOLUME_DOWN }, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let keys = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: deux entrées complètes, et leur taille annoncée.
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) };
}

#[derive(Clone, Copy, PartialEq)]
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

/// La fréquence de l'écran où est notre fenêtre.
fn hertz() -> Option<u32> {
    let window = window_of(&[std::process::id()])?;
    let mut screen = MONITORINFOEXW::default();
    screen.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: les deux structures annoncent leur taille et vivent pendant les appels.
    let known = unsafe {
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen as *mut _ as *mut MONITORINFO) != 0
            && EnumDisplaySettingsW(screen.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
    };
    // 0 et 1 : « celle du matériel », inconnue.
    Some(mode.dmDisplayFrequency).filter(|&hz| known && hz > 1)
}

/// Jamais plus d'images que l'écran n'en montre, même si le pilote est réglé pour ne pas l'attendre.
pub struct Beat {
    next: Instant,
    gap: Duration,
    asked: Option<Instant>,
}

impl Beat {
    pub fn new() -> Beat {
        Beat { next: Instant::now(), gap: Duration::ZERO, asked: None }
    }

    pub fn wait(&mut self) {
        // La fenêtre peut changer d'écran.
        if self.asked.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
            self.asked = Some(Instant::now());
            self.gap = hertz().map_or(Duration::ZERO, |hz| Duration::from_secs_f64(0.97 / hz as f64));
        }
        let now = Instant::now();
        std::thread::sleep(self.turn(now));
    }

    /// Combien attendre. Une image d'avance est permise : celles que l'écran cadence déjà n'attendent jamais.
    fn turn(&mut self, now: Instant) -> Duration {
        let left = self.next.saturating_duration_since(now);
        self.next = self.next.max(now.checked_sub(self.gap).unwrap_or(now)) + self.gap;
        left
    }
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
    fn frames_never_outrun_the_screen() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let ms = Duration::from_micros;
        // Calées sur l'écran, à un peu près : aucune attente.
        let mut beat = super::Beat { next: start, gap: ms(9_700), asked: None };
        for i in 0..100u64 {
            assert_eq!(beat.turn(start + ms(i * 10_000 + i % 3 * 900)), Duration::ZERO);
        }
        // Un pilote qui n'attend pas : 100 images prennent bien 100 tours.
        let (mut beat, mut now) = (super::Beat { next: start, gap: ms(9_700), asked: None }, start);
        for _ in 0..100 {
            now += beat.turn(now) + ms(500);
        }
        assert!(now - start > ms(98 * 9_700));
    }

    #[test]
    fn the_game_is_found_behind_its_launcher() {
        // 10 lance python (20), qui lance le jeu (30) ; 40 est à quelqu'un d'autre, et 10 se croit son propre père.
        let all = [(30, 20), (10, 10), (20, 10), (40, 1)];
        assert_eq!(super::family(10, &all), [10, 20, 30]);
        assert!(super::processes().iter().any(|(id, _)| *id == std::process::id()));
    }
}
