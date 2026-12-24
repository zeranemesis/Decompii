//! L'installation sur le PC, pour l'utilisateur seul et sans droits d'administrateur : Decompii se copie dans
//! `%LOCALAPPDATA%\Programs\Decompii`, se range dans le menu Démarrer (et, au choix, sur le bureau), s'inscrit dans
//! « Applications installées » de Windows et, si on le veut, se lance caché près de l'horloge au démarrage du PC.
//! Les réglages, le Mii et les jeux restent dans `%LOCALAPPDATA%\Decompii` : installer ne les déplace pas.
use std::{
    io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW};

/// Lancé par Windows à l'ouverture de session : la fenêtre reste cachée.
pub const STARTUP: &str = "--demarrage";
/// Lancé depuis « Applications installées » de Windows.
pub const UNINSTALL: &str = "--desinstaller";

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Decompii";
const NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn set(key: &str, name: &str, value: &str) -> io::Result<()> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: textes terminés par zéro, vivants pendant l'appel ; la taille est en octets.
    let code = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), value.len() as u32 * 2) };
    if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code as i32)) }
}

fn get(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut out = vec![0u16; 1024];
    let mut len = (out.len() * 2) as u32;
    // SAFETY: tampon et taille à nous ; Windows n'écrit pas au-delà de `len` octets.
    let code = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), out.as_mut_ptr().cast(), &mut len) };
    (code == 0).then(|| String::from_utf16_lossy(&out[..(len as usize / 2).saturating_sub(1)]))
}

/// Le dossier où Decompii s'installe.
pub fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from).join("Programs").join("Decompii")
}

pub fn exe() -> PathBuf {
    home().join("decompii.exe")
}

fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Ce programme est-il la copie installée ?
pub fn running_installed() -> bool {
    std::env::current_exe().is_ok_and(|me| same(&me, &exe()))
}

/// Decompii se lance-t-il avec Windows ?
pub fn starts_with_windows() -> bool {
    get(RUN, "Decompii").is_some()
}

/// Inscrit ou retire le lancement à l'ouverture de session, sur ce programme-ci.
pub fn start_with_windows(on: bool) -> Result<(), String> {
    if on {
        let me = if exe().exists() { exe() } else { std::env::current_exe().map_err(|e| e.to_string())? };
        set(RUN, "Decompii", &format!("\"{}\" {STARTUP}", me.display())).map_err(|e| e.to_string())
    } else {
        let (key, name) = (wide(RUN), wide("Decompii"));
        // SAFETY: textes terminés par zéro. Une valeur déjà absente n'est pas une erreur.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        Ok(())
    }
}

/// L'icône de Decompii en .ico : une seule image 256 × 256 en PNG, ce que Windows lit depuis Vista.
fn icon(path: &Path) -> io::Result<()> {
    let mut png = vec![];
    let image = image::RgbaImage::from_raw(256, 256, crate::tray::logo(256)).ok_or(io::ErrorKind::InvalidData)?;
    image.write_to(&mut io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(io::Error::other)?;
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    std::fs::write(path, ico)
}

/// Les raccourcis, par l'objet de Windows qui les fabrique ; les chemins passent par l'environnement, sans guillemets.
fn shortcuts(make: bool, desktop: bool) -> Result<(), String> {
    let script = if make {
        "$w = New-Object -ComObject WScript.Shell
         $places = @([Environment]::GetFolderPath('Programs'))
         if ($env:DECOMPII_BUREAU -eq '1') { $places += [Environment]::GetFolderPath('Desktop') }
         foreach ($p in $places) {
           $s = $w.CreateShortcut((Join-Path $p 'Decompii.lnk'))
           $s.TargetPath = $env:DECOMPII_EXE; $s.WorkingDirectory = $env:DECOMPII_HOME
           $s.IconLocation = $env:DECOMPII_ICO; $s.Description = 'Decompii'; $s.Save()
         }"
    } else {
        "foreach ($p in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) {
           Remove-Item -LiteralPath (Join-Path $p 'Decompii.lnk') -ErrorAction SilentlyContinue
         }"
    };
    let status = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("DECOMPII_EXE", exe())
        .env("DECOMPII_HOME", home())
        .env("DECOMPII_ICO", home().join("decompii.ico"))
        .env("DECOMPII_BUREAU", if desktop { "1" } else { "0" })
        .creation_flags(NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(tr!("raccourcis non créés").into()) }
}

/// L'entrée de « Applications installées » ; refaite à chaque démarrage, pour suivre les mises à jour.
pub fn register() -> io::Result<()> {
    let size = std::fs::metadata(exe()).map_or(0, |m| m.len() / 1024);
    for (name, value) in [
        ("DisplayName", "Decompii".to_string()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_string()),
        ("Publisher", "zeranemesis".to_string()),
        ("DisplayIcon", home().join("decompii.ico").display().to_string()),
        ("InstallLocation", home().display().to_string()),
        ("UninstallString", format!("\"{}\" {UNINSTALL}", exe().display())),
        ("URLInfoAbout", "https://github.com/zeranemesis/Decompii".to_string()),
    ] {
        set(ENTRY, name, &value)?;
    }
    let (key, name) = (wide(ENTRY), wide("EstimatedSize"));
    let size = size as u32;
    // SAFETY: un entier de quatre octets, vivant pendant l'appel.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), windows_sys::Win32::System::Registry::REG_DWORD, (&size as *const u32).cast(), 4) };
    for flag in ["NoModify", "NoRepair"] {
        let (key, name, one) = (wide(ENTRY), wide(flag), 1u32);
        // SAFETY: comme ci-dessus.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), windows_sys::Win32::System::Registry::REG_DWORD, (&one as *const u32).cast(), 4) };
    }
    Ok(())
}

/// Copie ce programme à sa place, puis raccourcis, inscription, et lancement avec Windows si demandé.
pub fn install(startup: bool, desktop: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(home()).map_err(|e| format!("{e} ({})", home().display()))?;
    if !same(&me, &exe()) {
        // Une copie installée qui tourne encore ne s'écrase pas ; Windows la laisse renommer.
        let old = exe().with_extension("ancien");
        if exe().exists() {
            let _ = std::fs::remove_file(&old);
            std::fs::rename(exe(), &old).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&me, exe()).map_err(|e| format!("{e} ({})", exe().display()))?;
    }
    icon(&home().join("decompii.ico")).map_err(|e| e.to_string())?;
    shortcuts(true, desktop)?;
    register().map_err(|e| e.to_string())?;
    start_with_windows(startup)
}

/// Démarre la copie installée, qui attend que celle-ci soit fermée (voir `updating::AFTER`).
pub fn launch_installed() -> io::Result<()> {
    Command::new(exe()).current_dir(home()).args([crate::updating::AFTER, &std::process::id().to_string()]).spawn().map(drop)
}

/// La désinstallation, demandée par Windows : on confirme, on efface les traces, puis le dossier une fois fermé.
pub fn uninstall() {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    let ask = |text: &str, level| MessageDialog::new().set_title("Decompii").set_description(text).set_level(level).set_buttons(MessageButtons::YesNo).show() == MessageDialogResult::Yes;
    if !ask(tr!("Désinstaller Decompii de ce PC ?"), MessageLevel::Info) {
        return;
    }
    let data = crate::library::data_dir();
    let wipe = ask(&tr!("Effacer aussi tes réglages, ton Mii et ta liste d'amis ({0}) ? Tes jeux ne sont jamais effacés.", data.display()), MessageLevel::Warning);
    let _ = start_with_windows(false);
    let _ = shortcuts(false, false);
    let key = wide(ENTRY);
    // SAFETY: texte terminé par zéro.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    // Ce programme est dans le dossier à effacer : un PowerShell détaché attend sa fin, ferme les autres copies
    // installées encore ouvertes (près de l'horloge), puis efface.
    let script = "Wait-Process -Id $env:DECOMPII_PID -ErrorAction SilentlyContinue
        Get-Process decompii -ErrorAction SilentlyContinue | Where-Object { $_.Path -like \"$env:DECOMPII_HOME\\*\" } | Stop-Process -Force
        Start-Sleep -Milliseconds 500
        Remove-Item -LiteralPath $env:DECOMPII_HOME -Recurse -Force -ErrorAction SilentlyContinue
        if ($env:DECOMPII_EFFACER -eq '1') { Remove-Item -LiteralPath $env:DECOMPII_DONNEES -Recurse -Force -ErrorAction SilentlyContinue }";
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("DECOMPII_PID", std::process::id().to_string())
        .env("DECOMPII_HOME", home())
        .env("DECOMPII_DONNEES", &data)
        .env("DECOMPII_EFFACER", if wipe { "1" } else { "0" })
        .current_dir(std::env::temp_dir())
        .creation_flags(NO_WINDOW)
        .spawn();
    MessageDialog::new().set_title("Decompii").set_description(tr!("Decompii est désinstallé.")).set_level(MessageLevel::Info).show();
}

/// Les choix de l'écran d'installation.
pub struct Setup {
    startup: bool,
    desktop: bool,
    failed: Option<String>,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { startup: false, desktop: true, failed: None }
    }
}

impl crate::App {
    /// L'écran d'installation : Deco salue, deux cases à cocher, installer ou continuer sans.
    pub fn setup_screen(&mut self, ui: &mut eframe::egui::Ui, screen: eframe::egui::Rect) {
        use crate::ui::{Kind, paragraph, text};
        use eframe::egui::{Align2, Id, Rect, Stroke, pos2, vec2};
        let Some(mut setup) = self.setup.take() else { return };
        (self.ux.first, self.ux.last) = (None, None);
        let pal = self.ux.pal;
        let r = Rect::from_center_size(screen.center(), vec2(940.0_f32.min(screen.width() - 60.0), 540.0_f32.min(screen.height() - 60.0)));
        self.ux.glass(ui.painter(), r, 34.0);
        let p = ui.painter().clone();
        let stage = Rect::from_min_size(r.min, vec2(300.0_f32.min(r.width() * 0.32), r.height()));
        crate::guide::wave(&p, stage.center_bottom() - vec2(0.0, r.height() * 0.2), stage.width() * 0.75, ui.input(|i| i.time) as f32, pal.accent, pal.second);
        ui.ctx().request_repaint();
        let (x, width) = (stage.right() + 10.0, r.right() - stage.right() - 50.0);
        let title = text(&p, pos2(x, r.top() + 36.0), Align2::LEFT_TOP, tr!("Installer Decompii sur ce PC"), 32.0, true, pal.text, width);
        let intro = tr!("Pour toi seul, sans droits d'administrateur : Decompii rejoint le menu Démarrer et se désinstalle depuis les Paramètres de Windows. Tes jeux, tes réglages et ton Mii ne bougent pas.");
        let line = paragraph(&p, title.left_bottom() + vec2(0.0, 10.0), intro, 17.0, false, pal.muted, width, 4);
        let mut y = line.bottom() + 22.0;
        for (id, label, detail, on) in [
            ("au démarrage", tr!("Lancer Decompii au démarrage de Windows"), tr!("Caché près de l'horloge : tes amis et leurs messages arrivent dès l'allumage."), &mut setup.startup),
            ("bureau", tr!("Raccourci sur le bureau"), tr!("En plus du menu Démarrer."), &mut setup.desktop),
        ] {
            let row = Rect::from_min_size(pos2(x, y), vec2(width, 62.0));
            let resp = self.ux.hit(ui, row, Id::unique(("installation", id)), label);
            p.rect_filled(row, 18.0, pal.plate[0]);
            let tick = Rect::from_center_size(pos2(row.left() + 30.0, row.center().y), vec2(26.0, 26.0));
            if *on {
                p.rect_filled(tick, 8.0, pal.accent);
                p.line(vec![tick.center() + vec2(-6.0, 0.0), tick.center() + vec2(-1.5, 5.0), tick.center() + vec2(7.0, -5.0)], Stroke::new(3.0, crate::ui::INK));
            } else {
                p.rect_stroke(tick, 8.0, Stroke::new(2.0, pal.muted), eframe::egui::StrokeKind::Inside);
            }
            text(&p, pos2(row.left() + 56.0, row.top() + 11.0), Align2::LEFT_TOP, label, 16.0, true, pal.text, width - 70.0);
            text(&p, pos2(row.left() + 56.0, row.top() + 34.0), Align2::LEFT_TOP, detail, 13.5, false, pal.muted, width - 70.0);
            if resp.has_focus() {
                self.ux.ring(ui, row, 18.0);
            }
            if resp.clicked() {
                *on = !*on;
            }
            y += 74.0;
        }
        let go = Rect::from_min_size(pos2(x, y + 8.0), vec2(width, 50.0));
        let mut keep = true;
        if self.ux.button(ui, go, Id::unique("installer"), tr!("Installer"), Kind::Primary) {
            match install(setup.startup, setup.desktop).and_then(|()| launch_installed().map_err(|e| e.to_string())) {
                Ok(()) => {
                    self.cfg.install_asked = true;
                    self.save();
                    self.leave();
                    keep = false;
                }
                Err(e) => setup.failed = Some(tr!("Installation impossible : {0}", e)),
            }
        }
        let later = Rect::from_min_size(pos2(x, go.bottom() + 12.0), vec2(width, 44.0));
        if self.ux.button(ui, later, Id::unique("sans installer"), tr!("Continuer sans installer"), Kind::Plain) {
            self.cfg.install_asked = true;
            self.save();
            keep = false;
        }
        if let Some(why) = &setup.failed {
            paragraph(&p, pos2(x, later.bottom() + 12.0), why, 14.0, true, crate::ui::CORAL, width, 2);
        } else {
            text(&p, pos2(x, later.bottom() + 14.0), Align2::LEFT_TOP, &home().display().to_string(), 13.0, false, pal.muted.gamma_multiply(0.8), width);
        }
        if keep {
            self.setup = Some(setup);
            // Au clavier ou à la manette, le focus part d'« Installer » : les cases sont déjà bien réglées.
            if self.ux.last.is_none() && self.ux.refocus.is_none() {
                self.ux.refocus = Some(Id::unique("installer"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_png_inside_an_ico() {
        let path = std::env::temp_dir().join(format!("decompii-icone-{}.ico", std::process::id()));
        icon(&path).unwrap();
        let ico = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(u32::from_le_bytes(ico[14..18].try_into().unwrap()) as usize, ico.len() - 22);
        assert_eq!(&ico[22..26], b"\x89PNG");
    }
}
