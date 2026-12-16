//! Linux: the AppImage installs itself.
//!
//! On first run from wherever it was downloaded, MicMixer offers to install: it moves itself to
//! ~/Applications/MicMixer.AppImage, adds a menu entry + icon (so it can be pinned to the panel and
//! shows its own icon instead of a generic one), optionally starts on login, and relaunches from
//! there. Nothing needs a password, and self-updates keep working because the file is the user's.

use std::path::{Path, PathBuf};

const ICON_PNG: &[u8] = include_bytes!("../packaging/micmixer-256.png");
/// Marks entries we wrote, so we only ever update our own file.
const MARKER: &str = "X-MicMixer-AppImage=true";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    /// Not running as an AppImage (e.g. `cargo run`): nothing to do.
    NotAppImage,
    /// Running from a download location; offer to install.
    NotInstalled,
    /// Running from ~/Applications.
    Installed,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(home()?.join(".local/share")))
}

fn desktop_file() -> Option<PathBuf> {
    Some(data_home()?.join("applications/micmixer.desktop"))
}

/// Where the installed copy lives.
pub fn installed_path() -> Option<PathBuf> {
    Some(home()?.join("Applications/MicMixer.AppImage"))
}

fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn status() -> Status {
    let Some(me) = appimage() else { return Status::NotAppImage };
    match installed_path() {
        Some(inst) if same_file(&me, &inst) => Status::Installed,
        _ => Status::NotInstalled,
    }
}

fn entry_text(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Tab and App Mixer\n\
         GenericName=Per-app volume mixer\n\
         Comment=Control each app's volume and your microphone, and send chosen apps into calls\n\
         Exec=\"{}\"\n\
         Icon=micmixer\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Mixer;\n\
         Keywords=volume;mixer;microphone;mic;audio;\n\
         StartupWMClass=micmixer\n\
         {MARKER}\n",
        exe.display().to_string().replace('"', "\\\"")
    )
}

/// Write the icon and a menu entry that starts `exe`.
fn write_menu_entry(exe: &Path) -> Result<(), String> {
    let data = data_home().ok_or("Can't find your home folder")?;
    let icon_dir = data.join("icons/hicolor/256x256/apps");
    let app_dir = data.join("applications");
    std::fs::create_dir_all(&icon_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;
    std::fs::write(icon_dir.join("micmixer.png"), ICON_PNG).map_err(|e| e.to_string())?;
    std::fs::write(app_dir.join("micmixer.desktop"), entry_text(exe)).map_err(|e| e.to_string())?;
    // Best effort: refresh caches so the menu picks it up immediately.
    let _ = std::process::Command::new("update-desktop-database").arg(&app_dir).status();
    let _ = std::process::Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(data.join("icons/hicolor"))
        .status();
    Ok(())
}

/// Install: copy this AppImage to ~/Applications, add the menu entry (and autostart if asked),
/// then remove the downloaded copy. Returns the installed path to relaunch.
pub fn install(autostart: bool) -> Result<PathBuf, String> {
    let me = appimage().ok_or("Not running as an AppImage")?;
    let dest = installed_path().ok_or("Can't find your home folder")?;
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    if !same_file(&me, &dest) {
        let tmp = dest.with_extension("AppImage.part");
        std::fs::copy(&me, &tmp).map_err(|e| format!("couldn't copy the app: {e}"))?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    }
    write_menu_entry(&dest)?;
    if autostart {
        // Point autostart at the installed copy.
        let path = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".config")))
            .ok_or("Can't find your config folder")?
            .join("autostart/micmixer.desktop");
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=Tab and App Mixer\nExec=\"{}\" --minimized\nIcon=micmixer\n\
             Terminal=false\nX-GNOME-Autostart-enabled=true\n{MARKER}\n",
            dest.display().to_string().replace('"', "\\\"")
        );
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    // It's now in ~/Applications; remove the downloaded copy (best effort).
    if !same_file(&me, &dest) {
        let _ = std::fs::remove_file(&me);
    }
    Ok(dest)
}

/// Start `exe` once this process has exited (it frees its port and removes its virtual mic).
pub fn relaunch(exe: &Path) -> bool {
    std::process::Command::new("sh")
        .arg("-c")
        .arg("sleep 1.5; exec \"$0\" --restart")
        .arg(exe)
        // The AppImage runtime sets this itself; set it anyway so nothing sees the old location.
        .env("APPIMAGE", exe)
        .spawn()
        .is_ok()
}

/// Keep our menu entry pointing at the running AppImage (e.g. if the user moved it).
pub fn refresh_if_moved() {
    let (Some(exe), Some(file)) = (appimage(), desktop_file()) else { return };
    let Ok(current) = std::fs::read_to_string(&file) else {
        // Installed copy without a menu entry (e.g. it was deleted): restore it.
        if status() == Status::Installed {
            let _ = write_menu_entry(&exe);
        }
        return;
    };
    if current.contains(MARKER) && current != entry_text(&exe) && (status() == Status::Installed || !installed_exists()) {
        let _ = write_menu_entry(&exe);
    }
}

fn installed_exists() -> bool {
    installed_path().is_some_and(|p| p.is_file())
}
