//! Linux: add MicMixer to the app menu so it can be pinned to the panel/taskbar.
//!
//! An AppImage doesn't install anything, so desktop environments (Cinnamon, GNOME, KDE...) have
//! no menu entry for it, can't pin it, and show a generic icon. Writing a .desktop file whose
//! StartupWMClass matches the window's class ("micmixer") fixes all three.

use std::path::PathBuf;

const ICON_PNG: &[u8] = include_bytes!("../packaging/micmixer-256.png");
/// Marks entries we wrote, so we only ever update our own file.
const MARKER: &str = "X-MicMixer-AppImage=true";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuStatus {
    /// Not running as an AppImage (e.g. `cargo run`): nothing to do.
    NotAppImage,
    Missing,
    Installed,
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

fn desktop_file() -> Option<PathBuf> {
    Some(data_home()?.join("applications/micmixer.desktop"))
}

fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

fn entry_text(exe: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=MicMixer\n\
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

pub fn status() -> MenuStatus {
    let (Some(_), Some(file)) = (appimage(), desktop_file()) else { return MenuStatus::NotAppImage };
    if file.exists() { MenuStatus::Installed } else { MenuStatus::Missing }
}

/// Write the icon and menu entry. Returns an error message for the UI on failure.
pub fn install() -> Result<(), String> {
    let exe = appimage().ok_or("Not running as an AppImage")?;
    let data = data_home().ok_or("Can't find your home folder")?;
    let icon_dir = data.join("icons/hicolor/256x256/apps");
    let app_dir = data.join("applications");
    std::fs::create_dir_all(&icon_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;
    std::fs::write(icon_dir.join("micmixer.png"), ICON_PNG).map_err(|e| e.to_string())?;
    std::fs::write(app_dir.join("micmixer.desktop"), entry_text(&exe)).map_err(|e| e.to_string())?;
    // Best effort: refresh caches so the menu picks it up immediately.
    let _ = std::process::Command::new("update-desktop-database").arg(&app_dir).status();
    let _ = std::process::Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(data.join("icons/hicolor"))
        .status();
    Ok(())
}

/// If the AppImage was moved or renamed, point our existing menu entry at the new location.
pub fn refresh_if_moved() {
    let (Some(exe), Some(file)) = (appimage(), desktop_file()) else { return };
    let Ok(current) = std::fs::read_to_string(&file) else { return };
    if current.contains(MARKER) && current != entry_text(&exe) {
        let _ = install();
    }
}
