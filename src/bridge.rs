//! Link to the "MicMixer Tab Control" browser extension (Brave / Chrome / Edge).
//!
//! The extension connects to ws://127.0.0.1:47391, reports the tabs that play sound and accepts
//! mute / volume commands. Only connections from browser extensions are accepted (the browser
//! sets the Origin header and web pages can't fake it), and only from this computer.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Message, WebSocket};

pub const PORT: u16 = 47391;

#[derive(Clone, Debug, Deserialize)]
pub struct TabEntry {
    pub id: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub audible: bool,
    #[serde(default)]
    pub muted: bool,
    /// Paused by MicMixer (cleared when it plays again).
    #[serde(default)]
    pub paused: bool,
    /// Ticked: this tab's audio is sent into the virtual mic.
    #[serde(default)]
    pub shared: bool,
    /// False for "send only": muted in the browser so only the call hears it.
    #[serde(default = "yes")]
    pub hear: bool,
    /// 0..1 from the extension; stored here as a percentage.
    #[serde(default = "one")]
    pub volume: f32,
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default)]
pub struct BrowserConn {
    pub name: String,
    /// Extension version, e.g. "0.3.0" (empty for versions that didn't report it).
    pub version: String,
    pub focus:bool,
    pub tabs: Vec<TabEntry>,
}

#[derive(Deserialize)]
struct StateMsg {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    browser: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    capabilities:Vec<String>,
    #[serde(default)]
    tabs: Vec<TabEntry>,
}

pub struct Bridge {
    browsers: Mutex<HashMap<u32, BrowserConn>>,
    senders: Mutex<HashMap<u32, Sender<String>>>,
    next: AtomicU32,
    /// False if the port couldn't be opened (e.g. MicMixer is already running).
    pub listening: AtomicBool,
}

impl Bridge {
    pub fn start(repaint: impl Fn() + Send + Sync + Clone + 'static) -> Arc<Self> {
        let b = Arc::new(Self {
            browsers: Mutex::new(HashMap::new()),
            senders: Mutex::new(HashMap::new()),
            next: AtomicU32::new(1),
            listening: AtomicBool::new(false),
        });
        let b2 = b.clone();
        let _ = std::thread::Builder::new().name("tab-bridge".into()).spawn(move || {
            // Retry for a while: right after an update the previous MicMixer may still be closing.
            let mut listener = None;
            for _ in 0..20 {
                if let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) {
                    listener = Some(l);
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            let Some(listener) = listener else { return };
            b2.listening.store(true, Ordering::SeqCst);
            for stream in listener.incoming().flatten() {
                let b3 = b2.clone();
                let rp = repaint.clone();
                let _ = std::thread::Builder::new().name("tab-conn".into()).spawn(move || b3.serve(stream, rp));
            }
        });
        b
    }

    /// Browsers with at least one tab that has played sound.
    pub fn snapshot(&self) -> Vec<(u32, BrowserConn)> {
        let mut v: Vec<_> = self
            .browsers
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, b)| !b.tabs.is_empty())
            .map(|(k, b)| (*k, b.clone()))
            .collect();
        v.sort_by_key(|(k, _)| *k);
        v
    }

    fn send(&self, conn: u32, json: String) {
        if let Some(tx) = self.senders.lock().unwrap().get(&conn) {
            let _ = tx.send(json);
        }
    }

    pub fn set_tab_volume(&self, conn: u32, tab: i64, pct: f32) {
        let v = (pct / 100.0).clamp(0.0, 1.0);
        self.tab_mut(conn, tab, |t| t.volume = v * 100.0);
        self.send(conn, format!(r#"{{"type":"volume","tab":{tab},"volume":{v}}}"#));
    }

    pub fn can_focus(&self,conn:u32)->bool{
        self.browsers.lock().unwrap().get(&conn).is_some_and(|b|b.focus)
    }
    pub fn focus(&self, conn:u32, tab:i64) { self.send(conn,format!(r#"{{"type":"focus","tab":{tab}}}"#)); }
    pub fn set_tab_mute(&self, conn: u32, tab: i64, muted: bool) {
        self.tab_mut(conn, tab, |t| t.muted = muted);
        self.send(conn, format!(r#"{{"type":"mute","tab":{tab},"muted":{muted}}}"#));
    }

    /// Tick/untick a tab for the virtual mic.
    /// `hear` = false: "send only" (muted in the browser, still sent to the call).
    pub fn set_tab_shared(&self, conn: u32, tab: i64, on: bool, hear: bool) {
        if !on{crate::tab_audio::TAB_AUDIO.stop_tab(conn,tab);}
        let hear = hear || !on;
        crate::clog!("tab {tab}: send {}{}", if on { "on" } else { "off" }, if on && !hear { " (send only)" } else { "" });
        self.tab_mut(conn, tab, |t| {
            t.shared = on;
            t.hear = hear;
        });
        self.send(conn, format!(r#"{{"type":"share","tab":{tab},"on":{on},"hear":{hear}}}"#));
    }

    /// Stop sending every tab (e.g. the virtual mic was turned off).
    pub fn share_none(&self) {
        let conns: Vec<u32> = {
            let mut b = self.browsers.lock().unwrap();
            for c in b.values_mut() {
                for t in &mut c.tabs {
                    t.shared = false;
                    t.hear = true;
                }
            }
            b.keys().copied().collect()
        };
        for c in conns {
            self.send(c, r#"{"type":"share-none"}"#.into());
        }
    }

    pub fn set_tab_paused(&self, conn: u32, tab: i64, pause: bool) {
        self.tab_mut(conn, tab, |t| t.paused = pause);
        let kind = if pause { "pause" } else { "play" };
        self.send(conn, format!(r#"{{"type":"{kind}","tab":{tab}}}"#));
    }

    /// Ask every connected extension older than `version` to reload itself from disk
    /// (after MicMixer has written the new files). Returns how many were asked.
    pub fn reload_outdated(&self, version: &str) -> usize {
        let outdated: Vec<u32> = self
            .browsers
            .lock()
            .unwrap()
            .iter()
            // Only browsers that have reported in (a fresh connection has no version yet).
            .filter(|(_, b)| !b.name.is_empty() && crate::updater::newer(version, &b.version))
            .map(|(k, _)| *k)
            .collect();
        for c in &outdated {
            self.send(*c, r#"{"type":"reload"}"#.into());
        }
        outdated.len()
    }

    /// All connected browsers, including ones with no tabs yet.
    pub fn all(&self) -> Vec<(u32, BrowserConn)> {
        self.browsers.lock().unwrap().iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    /// Versions of the connected extensions.
    pub fn versions(&self) -> Vec<String> {
        self.browsers.lock().unwrap().values().map(|b| b.version.clone()).collect()
    }

    fn tab_mut(&self, conn: u32, tab: i64, f: impl FnOnce(&mut TabEntry)) -> Option<()> {
        let mut b = self.browsers.lock().unwrap();
        let t = b.get_mut(&conn)?.tabs.iter_mut().find(|t| t.id == tab)?;
        f(t);
        Some(())
    }

    fn serve(&self, stream: TcpStream, repaint: impl Fn()) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
            let origin = req.headers().get("origin").and_then(|o| o.to_str().ok()).unwrap_or("");
            if origin.starts_with("chrome-extension://") {
                Ok(resp)
            } else {
                let mut r = ErrorResponse::new(Some("only the MicMixer browser extension may connect".into()));
                *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
                Err(r)
            }
        };
        let Ok(mut ws) = tungstenite::accept_hdr(stream, check) else { return };
        let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(50)));

        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel::<String>();
        self.senders.lock().unwrap().insert(id, tx);
        self.browsers.lock().unwrap().insert(id, BrowserConn::default());
        let _ = ws.send(Message::text(r#"{"type":"refresh","protocol":1,"capabilities":["focus","tabGain"]}"#));

        self.pump(&mut ws, &rx, id, &repaint);

        crate::clog!("extension disconnected (connection {id})");
        self.senders.lock().unwrap().remove(&id);
        self.browsers.lock().unwrap().remove(&id);
        crate::tab_audio::TAB_AUDIO.clear_connection(id);
        repaint();
    }

    fn pump(&self, ws: &mut WebSocket<TcpStream>, rx: &Receiver<String>, id: u32, repaint: &impl Fn()) {
        loop {
            loop {
                match rx.try_recv() {
                    Ok(m) => {
                        if ws.send(Message::text(m)).is_err() {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            match ws.read() {
                Ok(Message::Text(t)) => {
                    if let Ok(m) = serde_json::from_str::<StateMsg>(t.as_str()) {
                        if m.kind == "state" {
                            let mut b = self.browsers.lock().unwrap();
                            let e = b.entry(id).or_default();
                            if e.name.is_empty() {
                                crate::clog!("extension connected: {} v{} (connection {id})", m.browser, m.version);
                            }
                            e.name = if m.browser.is_empty() { "Browser".into() } else { m.browser };
                            e.focus=m.capabilities.iter().any(|s|s=="focus")||m.version=="0.8.1";
                            e.version = m.version;
                            for t in e.tabs.iter().filter(|t|t.shared){
                                if !m.tabs.iter().any(|n|n.id==t.id&&n.shared){crate::tab_audio::TAB_AUDIO.stop_tab(id,t.id);}
                            }
                            e.tabs = m.tabs;
                            for t in &mut e.tabs {
                                t.volume = (t.volume * 100.0).clamp(0.0, 100.0);
                            }
                            drop(b);
                            repaint();
                        }
                    }
                }
                // Audio of a shared tab: [tab u32][frame u32][rate u32][i16 stereo samples...]
                Ok(Message::Binary(b)) => {
                    if b.len() > 12 {
                        let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
                        let shared=self.browsers.lock().unwrap().get(&id).is_some_and(|c|c.tabs.iter().any(|t|t.id==u(0) as i64&&t.shared));
                        if shared && u(8) == crate::tab_audio::RATE {
                            crate::tab_audio::TAB_AUDIO.push((id, u(0) as i64, u(4)), &b[12..]);
                        }
                    }
                }
                Ok(Message::Close(_)) => return,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    // Flush anything queued while the read timed out.
                    let _ = ws.flush();
                }
                Err(_) => return,
            }
        }
    }
}
