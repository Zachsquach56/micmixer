//! Play/pause for desktop media apps (Spotify, VLC, ...), through each OS's standard media
//! controls: MPRIS over D-Bus on Linux, System Media Transport Controls on Windows. These are what
//! keyboard media keys use, so any player that works with them works here.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Player {
    /// Backend-specific id used to send commands.
    pub id: String,
    /// Lower-case names to match against app rows (identity, desktop entry, exe name...).
    pub hints: Vec<String>,
    pub pid: Option<u32>,
    pub playing: bool,
}

pub struct Media {
    players: Arc<Mutex<Vec<Player>>>,
    tx: Sender<String>,
}

impl Media {
    pub fn start(repaint: impl Fn() + Send + 'static) -> Self {
        let players = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        let p2 = players.clone();
        let _ = std::thread::Builder::new().name("media".into()).spawn(move || backend::run(p2, rx, repaint));
        Self { players, tx }
    }

    pub fn toggle(&self, id: &str) {
        let _ = self.tx.send(id.to_string());
    }

    /// The player that belongs to an app row: same process, or a name that matches.
    pub fn find(&self, pids: &[u32], names: &[String]) -> Option<Player> {
        let names: Vec<String> = names.iter().filter(|n| n.len() >= 3).map(|n| n.to_lowercase()).collect();
        let list = self.players.lock().unwrap();
        list.iter()
            .find(|p| p.pid.is_some_and(|pid| pids.contains(&pid)))
            .or_else(|| {
                list.iter().find(|p| {
                    p.hints.iter().any(|h| names.iter().any(|n| h == n || h.contains(n.as_str()) || n.contains(h.as_str())))
                })
            })
            .cloned()
    }
}

/// Wait up to `d` for a command; returns it if one arrived.
fn wait(rx: &Receiver<String>, d: Duration) -> Result<Option<String>, ()> {
    match rx.recv_timeout(d) {
        Ok(id) => Ok(Some(id)),
        Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(()),
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use super::*;
    use zbus::blocking::{Connection, Proxy};

    const PREFIX: &str = "org.mpris.MediaPlayer2.";
    const PATH: &str = "/org/mpris/MediaPlayer2";

    fn scan(conn: &Connection) -> Vec<Player> {
        let Ok(dbus) = Proxy::new(conn, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus") else {
            return vec![];
        };
        let names: Vec<String> = dbus.call("ListNames", &()).unwrap_or_default();
        let mut out = vec![];
        for name in names.into_iter().filter(|n| n.starts_with(PREFIX)) {
            let Ok(player) = Proxy::new(conn, name.as_str(), PATH, "org.mpris.MediaPlayer2.Player") else { continue };
            let status: String = player.get_property("PlaybackStatus").unwrap_or_default();
            let mut hints = vec![];
            if let Ok(root) = Proxy::new(conn, name.as_str(), PATH, "org.mpris.MediaPlayer2") {
                if let Ok(i) = root.get_property::<String>("Identity") {
                    hints.push(i.to_lowercase());
                }
                if let Ok(d) = root.get_property::<String>("DesktopEntry") {
                    hints.push(d.to_lowercase());
                }
            }
            // "org.mpris.MediaPlayer2.spotify" / "...chromium.instance1234" -> "spotify" / "chromium"
            if let Some(short) = name[PREFIX.len()..].split('.').next() {
                hints.push(short.to_lowercase());
            }
            let pid: Option<u32> = dbus.call("GetConnectionUnixProcessID", &(name.as_str(),)).ok();
            out.push(Player { id: name.clone(), hints, pid, playing: status == "Playing" });
        }
        out
    }

    pub fn run(players: Arc<Mutex<Vec<Player>>>, rx: Receiver<String>, repaint: impl Fn()) {
        loop {
            let Ok(conn) = Connection::session() else {
                // No session bus (unusual on a desktop); check again later.
                match wait(&rx, Duration::from_secs(10)) {
                    Err(()) => return,
                    _ => continue,
                }
            };
            loop {
                let list = scan(&conn);
                let changed = {
                    let mut p = players.lock().unwrap();
                    let changed = p.len() != list.len()
                        || p.iter().zip(&list).any(|(a, b)| a.id != b.id || a.playing != b.playing);
                    *p = list;
                    changed
                };
                if changed {
                    repaint();
                }
                // Rescan every 2 s, or right after a button press.
                match wait(&rx, Duration::from_secs(2)) {
                    Err(()) => return,
                    Ok(Some(id)) => {
                        if let Ok(p) = Proxy::new(&conn, id.as_str(), PATH, "org.mpris.MediaPlayer2.Player") {
                            let _ = p.call_method("PlayPause", &());
                        }
                        // Let the player update its status before the next scan.
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    Ok(None) => {}
                }
            }
        }
    }
}

#[cfg(windows)]
mod backend {
    use super::*;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    fn scan(mgr: &Manager) -> Vec<Player> {
        let mut out = vec![];
        let Ok(sessions) = mgr.GetSessions() else { return out };
        for i in 0..sessions.Size().unwrap_or(0) {
            let Ok(s) = sessions.GetAt(i) else { continue };
            let aumid = s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default();
            let playing = s
                .GetPlaybackInfo()
                .and_then(|p| p.PlaybackStatus())
                .map(|st| st == Status::Playing)
                .unwrap_or(false);
            // "Spotify.exe", "chrome", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic" ...
            let lower = aumid.to_lowercase();
            let mut hints = vec![lower.clone()];
            let tail = lower.rsplit(['!', '\\']).next().unwrap_or(&lower).trim_end_matches(".exe").to_string();
            hints.push(tail);
            out.push(Player { id: aumid, hints, pid: None, playing });
        }
        out
    }

    pub fn run(players: Arc<Mutex<Vec<Player>>>, rx: Receiver<String>, repaint: impl Fn()) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            let Ok(mgr) = Manager::RequestAsync().and_then(|op| op.join()) else {
                // Not available (very old Windows 10); check again later.
                match wait(&rx, Duration::from_secs(30)) {
                    Err(()) => return,
                    _ => continue,
                }
            };
            loop {
                let list = scan(&mgr);
                let changed = {
                    let mut p = players.lock().unwrap();
                    let changed = p.len() != list.len()
                        || p.iter().zip(&list).any(|(a, b)| a.id != b.id || a.playing != b.playing);
                    *p = list;
                    changed
                };
                if changed {
                    repaint();
                }
                // Rescan every 2 s, or right after a button press.
                match wait(&rx, Duration::from_secs(2)) {
                    Err(()) => return,
                    Ok(Some(id)) => {
                        if let Ok(sessions) = mgr.GetSessions() {
                            for i in 0..sessions.Size().unwrap_or(0) {
                                let Ok(s) = sessions.GetAt(i) else { continue };
                                if s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default() == id {
                                    let _ = s.TryTogglePlayPauseAsync().and_then(|op| op.join());
                                    break;
                                }
                            }
                        }
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    Ok(None) => {}
                }
            }
        }
    }
}
