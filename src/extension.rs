//! The browser extension ships inside MicMixer. On start MicMixer writes it to a fixed folder
//! (Linux: ~/.local/share/micmixer/browser-extension, Windows: %APPDATA%\MicMixer\browser-extension).
//! The user loads that folder once with "Load unpacked"; after a MicMixer update the folder gets
//! the new files and MicMixer tells the extension to reload itself.

use std::path::PathBuf;

const FILES: &[(&str, &[u8])] = &[
    ("manifest.json", include_bytes!("../extension/manifest.json")),
    ("background.js", include_bytes!("../extension/background.js")),
    ("page.js", include_bytes!("../extension/page.js")),
    ("share.js", include_bytes!("../extension/share.js")),
    ("capture-worklet.js", include_bytes!("../extension/capture-worklet.js")),
    ("README.md", include_bytes!("../extension/README.md")),
    ("icons/icon-16.png", include_bytes!("../extension/icons/icon-16.png")),
    ("icons/icon-32.png", include_bytes!("../extension/icons/icon-32.png")),
    ("icons/icon-48.png", include_bytes!("../extension/icons/icon-48.png")),
    ("icons/icon-128.png", include_bytes!("../extension/icons/icon-128.png")),
];

/// Version of the extension bundled in this build (from its manifest).
pub fn bundled_version() -> String {
    let manifest = FILES[0].1;
    serde_json::from_slice::<serde_json::Value>(manifest)
        .ok()
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from))
        .unwrap_or_default()
}

pub fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("MicMixer"));
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|p| p.join("micmixer"));
    Some(crate::developer::profile(base?,crate::developer::DEV).join("browser-extension"))
}

/// Write the bundled extension to its folder (only files that changed). Returns the folder.
pub fn ensure() -> Option<PathBuf> {
    let dir = folder()?;
    for (name, data) in FILES {
        let path = dir.join(name);
        if std::fs::read(&path).ok().as_deref() == Some(*data) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        std::fs::write(&path, data).ok()?;
    }
    Some(dir)
}
