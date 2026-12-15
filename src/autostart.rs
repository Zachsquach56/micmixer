//! "Start MicMixer when I log in".
//!
//! Linux: ~/.config/autostart/micmixer.desktop (the freedesktop standard: Cinnamon, GNOME, KDE...).
//! Windows: HKCU\Software\Microsoft\Windows\CurrentVersion\Run\MicMixer (the installer sets the
//! same value). Both start MicMixer minimized.

use std::path::PathBuf;

/// The program to start at login, if this is an installed/released build.
fn program() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
    }
    #[cfg(windows)]
    {
        std::env::current_exe().ok()
    }
}

pub fn available() -> bool {
    program().is_some()
}

#[cfg(target_os = "linux")]
fn entry_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("autostart/micmixer.desktop"))
}

#[cfg(target_os = "linux")]
pub fn enabled() -> bool {
    entry_path().is_some_and(|p| p.exists())
}

#[cfg(target_os = "linux")]
pub fn set(on: bool) -> Result<(), String> {
    let path = entry_path().ok_or("Can't find your home folder")?;
    if !on {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    let exe = program().ok_or("Not running as an AppImage")?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Tab and App Mixer\nExec=\"{}\" --minimized\nIcon=micmixer\n\
         Terminal=false\nX-GNOME-Autostart-enabled=true\nX-MicMixer-AppImage=true\n",
        exe.display().to_string().replace('"', "\\\"")
    );
    std::fs::write(&path, text).map_err(|e| e.to_string())
}

/// Keep the autostart entry pointing at the current AppImage (e.g. after it was installed/moved).
#[cfg(target_os = "linux")]
pub fn refresh() {
    if enabled() {
        let _ = set(true);
    }
}

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn reg(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
pub fn enabled() -> bool {
    reg(&["query", RUN_KEY, "/v", "MicMixer"])
}

#[cfg(windows)]
pub fn set(on: bool) -> Result<(), String> {
    if !on {
        reg(&["delete", RUN_KEY, "/v", "MicMixer", "/f"]);
        return Ok(());
    }
    let exe = program().ok_or("Can't find the app's location")?;
    let value = format!("\"{}\" --minimized", exe.display());
    if reg(&["add", RUN_KEY, "/v", "MicMixer", "/t", "REG_SZ", "/d", &value, "/f"]) {
        Ok(())
    } else {
        Err("Windows refused the change".into())
    }
}

#[cfg(windows)]
pub fn refresh() {
    if enabled() {
        let _ = set(true);
    }
}
