//! Self-update from the GitHub Releases page.
//!
//! On start (and every few hours) MicMixer asks GitHub for the latest Release. If it is newer,
//! the matching download (AppImage on Linux, .exe on Windows) replaces the running file and the
//! UI offers "Restart now". Nothing else is sent: one anonymous request to api.github.com.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

/// Public repository where development happens and the downloads and updates come from.
pub const REPO: &str = "Zachsquach56/micmixer";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[cfg(target_os = "linux")]
const ASSET: &str = "MicMixer-x86_64.AppImage";
#[cfg(windows)]
const ASSET: &str = "MicMixer-Windows-x64.exe";

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not a released build (e.g. `cargo run`), so there's nothing to replace.
    Disabled,
    Checking,
    UpToDate,
    Downloading(String),
    /// Installed; takes effect after a restart.
    Ready(String),
    Failed(String),
    /// Automatic updates paused (after a rollback); `Some(v)` if a newer version is available.
    Paused(Option<String>),
}

/// First version that understands "updates paused", so it can be rolled back to safely.
pub const MIN_ROLLBACK: &str = "0.6.0";

/// A published version that can be installed from the About page.
#[derive(Clone, Debug)]
pub struct Version {
    pub version: String,
    /// "2026-12-15"
    pub date: String,
    url: String,
}

/// True if version `a` is newer than `b` ("0.3.0" vs "0.2.9"; a leading "v" is ignored;
/// an empty `b` counts as older than anything).
pub fn newer(a: &str, b: &str) -> bool {
    fn parse(s: &str) -> Vec<u64> {
        s.trim().trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect()
    }
    if b.trim().is_empty() {
        return !a.trim().is_empty();
    }
    let (mut x, mut y) = (parse(a), parse(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x > y
}

/// The file this program runs from, if it's a released build we can replace.
fn target() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
    }
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
        // Don't replace a developer build inside the source tree.
        let s = exe.to_string_lossy().to_lowercase();
        if s.contains("\\target\\") { None } else { Some(exe) }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // ring keeps the build free of C/CMake dependencies (aws-lc) for easy cross-compiling.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::Rustls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

pub struct Updater {
    pub state: Mutex<State>,
    target: Option<PathBuf>,
    /// When GitHub was last asked (successfully or not).
    last_checked: Mutex<Option<std::time::SystemTime>>,
    /// Wakes the background thread for an immediate check.
    poke: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    /// Don't install updates (the user rolled back to a specific version).
    paused: std::sync::atomic::AtomicBool,
    /// Versions available for rollback: None = not loaded yet, Some(Err) = couldn't load.
    versions: Mutex<Option<Result<Vec<Version>, String>>>,
    repaint: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Updater {
    pub fn start(repaint: impl Fn() + Send + Sync + 'static, paused: bool) -> Arc<Self> {
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        cleanup_old();
        let target = target();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let u = Arc::new(Self {
            state: Mutex::new(if target.is_some() { State::Checking } else { State::Disabled }),
            target,
            last_checked: Mutex::new(None),
            poke: Mutex::new(Some(tx)),
            paused: std::sync::atomic::AtomicBool::new(paused),
            versions: Mutex::new(None),
            repaint: Mutex::new(Some(repaint.clone())),
        });
        if u.target.is_some() {
            let u2 = u.clone();
            let _ = std::thread::Builder::new().name("updater".into()).spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                loop {
                    *u2.state.lock().unwrap() = State::Checking;
                    repaint();
                    let r = u2.check_and_install(&*repaint);
                    crate::clog!("update check: {r:?}");
                    *u2.last_checked.lock().unwrap() = Some(std::time::SystemTime::now());
                    *u2.state.lock().unwrap() = r;
                    repaint();
                    if matches!(*u2.state.lock().unwrap(), State::Ready(_)) {
                        return;
                    }
                    // Sleep until the next scheduled check, or "Check now".
                    if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) = rx.recv_timeout(CHECK_EVERY) {
                        return;
                    }
                }
            });
        }
        u
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn last_checked(&self) -> Option<std::time::SystemTime> {
        *self.last_checked.lock().unwrap()
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Resume automatic updates and check right away.
    pub fn resume(&self) {
        self.paused.store(false, std::sync::atomic::Ordering::SeqCst);
        if matches!(self.state(), State::Paused(_) | State::UpToDate | State::Failed(_)) {
            *self.state.lock().unwrap() = State::UpToDate;
        }
        self.check_now();
    }

    pub fn versions(&self) -> Option<Result<Vec<Version>, String>> {
        self.versions.lock().unwrap().clone()
    }

    fn repaint(&self) {
        if let Some(r) = self.repaint.lock().unwrap().as_ref() {
            r();
        }
    }

    /// Load the list of versions that can be installed (in the background).
    pub fn load_versions(self: &Arc<Self>) {
        *self.versions.lock().unwrap() = None;
        let u = self.clone();
        let _ = std::thread::Builder::new().name("versions".into()).spawn(move || {
            let r = fetch_versions();
            *u.versions.lock().unwrap() = Some(r);
            u.repaint();
        });
    }

    /// Download `v` and replace this program with it (rollback or roll forward). Pauses automatic
    /// updates unless `v` is the newest version. The caller then offers "Restart now".
    pub fn install_version(self: &Arc<Self>, v: &Version, newest: bool) {
        let Some(target) = self.target.clone() else { return };
        if matches!(self.state(), State::Downloading(_)) {
            return;
        }
        self.paused.store(!newest, std::sync::atomic::Ordering::SeqCst);
        *self.state.lock().unwrap() = State::Downloading(v.version.clone());
        self.repaint();
        let (u, v) = (self.clone(), v.clone());
        let _ = std::thread::Builder::new().name("install-version".into()).spawn(move || {
            let r = match download_and_replace(&agent(), &v.url, &target) {
                Ok(()) => State::Ready(v.version.clone()),
                Err(e) => State::Failed(format!("Installing {} failed: {e}", v.version)),
            };
            *u.state.lock().unwrap() = r;
            u.repaint();
        });
    }

    /// Check right away (no-op while a check or download is running, or for developer builds).
    pub fn check_now(&self) {
        if matches!(self.state(), State::Checking | State::Downloading(_) | State::Disabled) {
            return;
        }
        if let Some(tx) = self.poke.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }
    }

    fn check_and_install(&self, repaint: &dyn Fn()) -> State {
        let Some(target) = &self.target else { return State::Disabled };
        let agent = agent();
        // MICMIXER_UPDATE_URL lets the update flow be tested against a local server.
        let url = std::env::var("MICMIXER_UPDATE_URL")
            .unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases/latest"));
        let resp = agent
            .get(&url)
            .header("User-Agent", "MicMixer-updater")
            .header("Accept", "application/vnd.github+json")
            .call();
        let mut resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => {
                return State::Failed("No update published yet.".into());
            }
            Err(e) => return State::Failed(format!("Couldn't check for updates: {e}")),
        };
        let body = match resp.body_mut().read_to_string() {
            Ok(b) => b,
            Err(e) => return State::Failed(format!("Couldn't check for updates: {e}")),
        };
        let Ok(rel) = serde_json::from_str::<Release>(&body) else {
            return State::Failed("Unexpected reply from GitHub".into());
        };
        let tag = rel.tag_name.trim_start_matches('v').to_string();
        if rel.draft || rel.prerelease || !newer(&tag, VERSION) {
            return if self.is_paused() { State::Paused(None) } else { State::UpToDate };
        }
        if self.is_paused() {
            return State::Paused(Some(tag));
        }
        let Some(asset) = rel.assets.iter().find(|a| a.name == ASSET) else { return State::UpToDate };

        *self.state.lock().unwrap() = State::Downloading(tag.clone());
        repaint();
        match download_and_replace(&agent, &asset.browser_download_url, target) {
            Ok(()) => State::Ready(tag),
            Err(e) => State::Failed(format!("Update to {tag} failed: {e}")),
        }
    }

    /// Start the updated program and return true; the caller then closes this window.
    pub fn restart(&self) -> bool {
        let Some(t) = &self.target else { return false };
        #[cfg(target_os = "linux")]
        {
            // Give this process a moment to exit (it removes its virtual mic and frees its port).
            std::process::Command::new("sh")
                .arg("-c")
                .arg("sleep 1.5; exec \"$0\"")
                .arg(t)
                .spawn()
                .is_ok()
        }
        #[cfg(windows)]
        {
            std::process::Command::new(t).spawn().is_ok()
        }
    }
}

/// Published versions (newest first) that support rollback and have a download for this OS.
fn fetch_versions() -> Result<Vec<Version>, String> {
    let url = std::env::var("MICMIXER_RELEASES_URL")
        .unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases?per_page=100"));
    let mut resp = agent()
        .get(&url)
        .header("User-Agent", "MicMixer-updater")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Couldn't load versions: {e}"))?;
    let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let list: Vec<Release> = serde_json::from_str(&body).map_err(|_| "Unexpected reply from GitHub".to_string())?;
    let mut out: Vec<Version> = list
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let version = r.tag_name.trim_start_matches('v').to_string();
            if newer(MIN_ROLLBACK, &version) {
                return None;
            }
            let asset = r.assets.into_iter().find(|a| a.name == ASSET)?;
            let date = r.published_at.unwrap_or_default().chars().take(10).collect();
            Some(Version { version, date, url: asset.browser_download_url })
        })
        .collect();
    out.sort_by(|a, b| if newer(&a.version, &b.version) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
    Ok(out)
}

fn download_and_replace(agent: &ureq::Agent, url: &str, target: &PathBuf) -> Result<(), String> {
    let mut resp = agent
        .get(url)
        .header("User-Agent", "MicMixer-updater")
        .call()
        .map_err(|e| e.to_string())?;
    let mut tmp_name = target.as_os_str().to_owned();
    tmp_name.push(".update");
    let tmp = PathBuf::from(tmp_name);
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("can't write next to the app: {e}"))?;
        let mut reader = resp.body_mut().with_config().limit(300 * 1024 * 1024).reader();
        let n = std::io::copy(&mut reader, &mut f).map_err(|e| e.to_string())?;
        f.flush().map_err(|e| e.to_string())?;
        if n < 1024 * 1024 {
            let _ = std::fs::remove_file(&tmp);
            return Err("download was incomplete".into());
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        // Renaming over the running AppImage is safe: this process keeps the old file open.
        std::fs::rename(&tmp, target).map_err(|e| e.to_string())?;
    }
    #[cfg(windows)]
    {
        // A running .exe can't be overwritten, but it can be renamed out of the way.
        let mut old_name = target.as_os_str().to_owned();
        old_name.push(".old");
        let old = PathBuf::from(old_name);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&tmp, target) {
            let _ = std::fs::rename(&old, target);
            return Err(e.to_string());
        }
    }
    Ok(())
}

/// Windows: delete the previous version left behind by an update.
fn cleanup_old() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let mut old = exe.as_os_str().to_owned();
        old.push(".old");
        let _ = std::fs::remove_file(PathBuf::from(old));
    }
}
