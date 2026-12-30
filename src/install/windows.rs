//! L'installation sous Windows, pour l'utilisateur seul et sans droits d'administrateur : Decompii se copie dans
//! `%LOCALAPPDATA%\Programs\Decompii`, se range dans le menu Démarrer (et, au choix, sur le bureau), s'inscrit dans
//! « Applications installées » de Windows et, si on le veut, se lance caché près de l'horloge au démarrage du PC.
//! Les réglages, le Mii et les jeux restent dans `%LOCALAPPDATA%\Decompii` : installer ne les déplace pas.
use super::{STARTUP, UNINSTALL};
use std::{
    io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW};

const NO_WINDOW: u32 = 0x0800_0000;
/// Où va l'icône.
pub const ICON: &str = "decompii.ico";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Decompii";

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

/// Decompii se lance-t-il avec Windows ?
pub fn starts_with_session() -> bool {
    get(RUN, "Decompii").is_some()
}

/// Inscrit ou retire le lancement à l'ouverture de session, sur ce programme-ci.
pub fn start_with_session(on: bool) -> Result<(), String> {
    if on {
        let me = if exe().exists() { exe() } else { crate::updating::me().map_err(|e| e.to_string())? };
        set(RUN, "Decompii", &format!("\"{}\" {STARTUP}", me.display())).map_err(|e| e.to_string())
    } else {
        let (key, name) = (wide(RUN), wide("Decompii"));
        // SAFETY: textes terminés par zéro. Une valeur déjà absente n'est pas une erreur.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        Ok(())
    }
}

/// L'icône de Decompii en .ico : une seule image 256 × 256 en PNG, ce que Windows lit depuis Vista.
pub fn icon(path: &Path) -> io::Result<()> {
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
pub fn shortcuts(make: bool, desktop: bool) -> Result<(), String> {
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
    let status = crate::engines::quiet("powershell")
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

/// Oui ou non.
pub fn ask(text: &str, _: bool) -> bool {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    MessageDialog::new().set_title("Decompii").set_description(text).set_buttons(MessageButtons::YesNo).show() == MessageDialogResult::Yes
}

pub fn say(text: &str) {
    rfd::MessageDialog::new().set_title("Decompii").set_description(text).show();
}

/// Efface ce que nomme DECOMPII_EFFACER, un chemin par ligne ; les deux derniers dossiers ne partent que vides.
/// `Directory.Delete` ne suit pas les liens, contrairement à `Remove-Item -Recurse`.
const ERASE: &str = "$all = @($env:DECOMPII_EFFACER -split \"`n\" | Where-Object { $_ })
        for ($i = 0; $i -lt $all.Count; $i++) { try {
          if ([IO.Directory]::Exists($all[$i])) { [IO.Directory]::Delete($all[$i], $i -lt $all.Count - 2) } else { [IO.File]::Delete($all[$i]) }
        } catch {} }";

fn listed(wipe: &[PathBuf]) -> std::ffi::OsString {
    wipe.iter().map(|p| p.as_os_str()).collect::<Vec<_>>().join(std::ffi::OsStr::new("\n"))
}

#[cfg(test)]
pub fn erase(wipe: &[PathBuf]) {
    crate::engines::quiet("powershell").args(["-NoProfile", "-NonInteractive", "-Command", ERASE]).env("DECOMPII_EFFACER", listed(wipe)).status().unwrap();
}

/// Retire l'inscription, puis efface les dossiers une fois Decompii fermé.
pub fn remove(wipe: &[PathBuf]) {
    let key = wide(ENTRY);
    // SAFETY: texte terminé par zéro.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    // Ce programme est dans le dossier à effacer : un PowerShell détaché attend sa fin, ferme les autres copies
    // installées encore ouvertes (près de l'horloge), puis efface.
    let script = "Wait-Process -Id $env:DECOMPII_PID -ErrorAction SilentlyContinue
        Get-Process decompii -ErrorAction SilentlyContinue | Where-Object { $_.Path -like \"$env:DECOMPII_HOME\\*\" } | Stop-Process -Force
        Start-Sleep -Milliseconds 500
        Remove-Item -LiteralPath $env:DECOMPII_HOME -Recurse -Force -ErrorAction SilentlyContinue
        ";
    let _ = crate::engines::quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &format!("{script}{ERASE}")])
        .env("DECOMPII_PID", std::process::id().to_string())
        .env("DECOMPII_HOME", home())
        .env("DECOMPII_EFFACER", listed(wipe))
        .current_dir(std::env::temp_dir())
        .creation_flags(NO_WINDOW)
        .spawn();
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
