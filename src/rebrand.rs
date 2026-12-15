//! Windows: MicMixer was renamed "Tab and App Mixer" (0.7.0). People who update through the app
//! never re-run the installer, so on start the app renames its own Start menu / desktop shortcuts
//! and its Settings > Apps entry. Internal names (install folder, MicMixer.exe, settings, the
//! startup entry) stay the same on purpose.

#[cfg(windows)]
pub const NAME: &str = "Tab and App Mixer";

#[cfg(windows)]
pub fn run() {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

    let folder = |id| unsafe {
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(std::path::PathBuf::from)
    };
    for dir in [folder(FOLDERID_Programs), folder(FOLDERID_Desktop)].into_iter().flatten() {
        let old = dir.join("MicMixer.lnk");
        let new = dir.join(format!("{NAME}.lnk"));
        if old.exists() {
            if new.exists() {
                let _ = std::fs::remove_file(&old);
            } else {
                // Renaming a shortcut keeps its target and icon.
                let _ = std::fs::rename(&old, &new);
            }
        }
    }

    // Settings > Apps entry (only if the installer created one).
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MicMixer";
    let reg = |args: &[&str]| {
        std::process::Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if reg(&["query", key, "/v", "DisplayName"]) {
        reg(&["add", key, "/v", "DisplayName", "/t", "REG_SZ", "/d", NAME, "/f"]);
        reg(&["add", key, "/v", "Publisher", "/t", "REG_SZ", "/d", NAME, "/f"]);
        reg(&["add", key, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", crate::updater::VERSION, "/f"]);
    }
}

#[cfg(not(windows))]
pub fn run() {}
