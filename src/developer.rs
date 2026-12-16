//! The installed stable executable owns the session lock and supervises a side-by-side build.
use crate::{
    crashlog, unix_now,
    updater::{self, VERSION},
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
pub const DEV: bool = !env!("CARGO_PKG_VERSION_PRE").is_empty();
const TIMEOUT: Duration = Duration::from_secs(45);
const WINDOW: u64 = 300;
const LIMIT: usize = 3;

pub fn profile(base: PathBuf, dev: bool) -> PathBuf {
    if dev { base.join("developer") } else { base }
}
fn root() -> PathBuf {
    crashlog::base()
        .expect("configuration directory")
        .join("developer")
}
fn file(name: &str) -> PathBuf {
    root().join(name)
}
pub fn binary(version: &str) -> PathBuf {
    file(&format!(
        "MicMixer-{version}.{}",
        if cfg!(windows) { "exe" } else { "AppImage" }
    ))
}
pub fn enabled() -> bool {
    file("enabled").is_file()
}
fn record(msg: &str) {
    if let Ok(mut f) = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file("supervisor.log"))
    {
        let _ = writeln!(f, "{} {}", unix_now(), msg);
    }
}
fn write(name: &str, data: &str) -> Result<(), String> {
    let tmp = file(&format!("{name}.tmp"));
    fs::write(&tmp, data)
        .and_then(|_| fs::rename(tmp, file(name)))
        .map_err(|e| e.to_string())
}
pub fn activate(version: &str, digest: &str) -> Result<(), String> {
    record(&format!("Verified and staged {version}"));
    write("active", &format!("{version} {digest}"))
}
fn disable() -> Result<(), String> {
    if enabled() {
        fs::remove_file(file("enabled")).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_file(file("active"));
    let _ = fs::remove_file(file("exits"));
    Ok(())
}
fn failure(times: &mut Vec<u64>, now: u64) -> bool {
    times.retain(|t| now.saturating_sub(*t) <= WINDOW);
    times.push(now);
    times.len() >= LIMIT
}

fn monitor(
    mut cmd: Command,
    ready: &Path,
    version: &str,
    timeout: Duration,
) -> Result<bool, String> {
    if ready.exists() {
        fs::remove_file(ready).map_err(|e| e.to_string())?;
    }
    // AppImage extraction can introduce a wrapper process.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Launch failed ({:?})", e.kind()))?;
    let start = Instant::now();
    loop {
        if fs::read_to_string(ready).ok().as_deref() == Some(version) {
            return child.wait().map(|s| s.success()).map_err(|e| e.to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) if fs::read_to_string(ready).ok().as_deref() == Some(version) => {
                return Ok(status.success());
            }
            Ok(Some(status)) => return Err(format!("Exited before UI startup ({status})")),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                #[cfg(unix)]
                // SAFETY: this is the private process group created above, before reaping.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err("Startup timeout or process error".into());
            }
        }
    }
}
fn supervise(version: &str, hash: &str) -> Result<bool, String> {
    if !updater::channel(version, true) || !updater::newer(version, VERSION) {
        return Err("Incompatible build".into());
    }
    let path = binary(version);
    if updater::digest(&path)? != hash {
        return Err("Local integrity check failed".into());
    }
    let mut cmd = Command::new(path);
    cmd.env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env("MICMIXER_SUPERVISED", version);
    if std::env::args_os().any(|a| a == "--minimized") {
        cmd.arg("--minimized");
    }
    record(&format!("Starting {version}"));
    monitor(cmd, &file("ready"), version, TIMEOUT)
}

pub fn ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if DEV {
        ONCE.call_once(|| {
            crate::clog!("DEV backend and bridge started, first mixer frame complete");
            let _ = write("ready", VERSION);
        });
    }
}

// Windows LockFileEx cannot lock an append-only handle. Never truncate a
// lock while another launcher may own it.
fn session_file(path: PathBuf) -> std::io::Result<fs::File> {
    fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)
}

pub fn enter() -> Option<fs::File> {
    let base = crashlog::base()?;
    fs::create_dir_all(root()).ok()?;
    let lock = session_file(base.join("session.lock")).ok()?;
    if DEV {
        if std::env::var("MICMIXER_SUPERVISED").as_deref() != Ok(VERSION) {
            return None;
        }
        let audio = session_file(file("audio.lock")).ok()?;
        audio.try_lock().ok()?;
        return Some(audio);
    }
    let restart = std::env::args_os().any(|a| a == "--restart");
    for attempt in 0..=100 {
        if lock.try_lock().is_ok() {
            break;
        }
        if !restart || attempt == 100 {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let audio = session_file(file("audio.lock")).ok()?;
    audio.try_lock().ok()?;
    drop(audio);
    while enabled() {
        let Ok(active) = fs::read_to_string(file("active")) else {
            break;
        };
        let (version, hash) = active.split_once(' ').unwrap_or(("invalid", ""));
        let reason = match supervise(version, hash) {
            Ok(true) if !enabled() => break,
            Ok(true) if fs::read_to_string(file("active")).ok() != Some(active.clone()) => continue,
            Ok(true) => return None,
            Ok(false) => {
                let mut times: Vec<u64> = fs::read_to_string(file("exits"))
                    .unwrap_or_default()
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                let rollback = failure(&mut times, unix_now());
                record(&format!("{version} unexpected exit {}/3", times.len()));
                if !rollback
                    && write(
                        "exits",
                        &times
                            .iter()
                            .map(u64::to_string)
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                    .is_ok()
                {
                    continue;
                }
                "Repeated crashes or recovery history unavailable".into()
            }
            Err(e) => e,
        };
        let msg = format!("Recovered to stable {VERSION} after DEV {version} failed. {reason}");
        record(&msg);
        // Quarantine first, so an interrupted recovery cannot restart a failed build.
        let _ = fs::rename(file("active"), file("failed"));
        let _ = disable();
        let _ = write("recovered", &msg);
        let _ = fs::remove_file(file("exits"));
        break;
    }
    Some(lock)
}

pub fn recovery() -> Option<crate::ReportDraft> {
    if DEV {
        return None;
    }
    let msg = fs::read_to_string(file("recovered")).ok()?;
    let _ = fs::remove_file(file("recovered"));
    Some(crate::ReportDraft::new(
        msg.clone(),
        format!(
            "{msg}\nOS: {}\nDeveloper diagnostics remain in the developer folder.",
            crashlog::os_description()
        ),
    ))
}

enum Action {
    Install,
    Restore,
    Crash,
}
enum Response {
    Checked(Option<updater::Version>),
    Installed,
    Healthy,
}
#[derive(Default)]
pub struct Panel {
    available: Option<updater::Version>,
    message: String,
    confirm: Option<Action>,
    job: Option<std::thread::JoinHandle<Result<Response, String>>>,
    checked: Option<Instant>,
    installing: bool,
}
impl Panel {
    fn check(&mut self) {
        self.confirm = None;
        self.checked = Some(Instant::now());
        self.message = "Checking developer releases…".into();
        self.available = None;
        self.job = Some(std::thread::spawn(|| {
            let list = updater::fetch_versions(true)?;
            Ok(Response::Checked(
                list.into_iter()
                    .find(|v| updater::newer(&v.version, VERSION)),
            ))
        }));
    }
    pub fn tick(&mut self, ui: &mut egui::Ui) {
        if DEV {
            ui.colored_label(
                egui::Color32::from_rgb(255, 150, 30),
                egui::RichText::new(format!("DEV {VERSION}")).strong(),
            );
        }
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.installing = false;
            self.message = match self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Worker stopped".into()))
            {
                Ok(Response::Checked(v)) => {
                    self.available = v;
                    if let Some(v) = &self.available {
                        format!("{} available", v.version)
                    } else if DEV {
                        "No newer developer build.".into()
                    } else {
                        "No newer developer build. Stable remains installed.".into()
                    }
                }
                Ok(Response::Healthy) => "Relay online. No report sent.".into(),
                Ok(Response::Installed) => {
                    if DEV || restart() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    "Verified. Reopen MicMixer to start the developer build.".into()
                }
                Err(e) => e,
            };
        }
        if enabled()
            && self.confirm.is_none()
            && self.job.is_none()
            && self.checked.is_none_or(|t| t.elapsed().as_secs() > 21600)
        {
            self.check()
        }
        if self.available.is_some() {
            ui.label("DEV update in Settings");
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, report: &mut Option<crate::ReportDraft>, busy: bool) {
        ui.group(|ui| {
            ui.heading("Developer Mode");
            let mut on = enabled();
            let running = if DEV { "DEV" } else { "stable" };
            let channel = if on { "developer" } else { "stable" };
            ui.label(format!("Running {running} {VERSION} · Updates: {channel}"));
            if self.job.is_some() { ui.spinner(); }
            if !self.message.is_empty() { ui.label(&self.message); }
            if !on {
                let toggle = egui::Checkbox::new(&mut on, "Notify me about experimental builds");
                if ui.add_enabled(!busy, toggle).changed() {
                    if let Err(e) = enable() { self.message=e } else { self.check() }
                }
                if busy { ui.label("Finish the stable update or check first."); }
                return;
            }
            ui.label("Experimental builds may crash. Stable updates are paused. Your stable settings stay separate.");
            if self.confirm.is_some() {
                self.confirmation(ui);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(self.job.is_none(), egui::Button::new("Check developer updates")).clicked() {
                    self.check();
                }
                if let Some(v) = &self.available {
                    let button=egui::Button::new(format!("Install {}…",v.version));
                    if ui.add_enabled(self.job.is_none(),button).clicked() { self.confirm=Some(Action::Install); }
                }
                if ui.add_enabled(!self.installing, egui::Button::new("Disable and restore stable…")).clicked(){
                    self.confirm=Some(Action::Restore);
                }
                if DEV && !self.installing && ui.button("Force test crash…").clicked(){
                    self.confirm=Some(Action::Crash);
                }
                if ui.add_enabled(self.job.is_none(),egui::Button::new("Check relay (no submission)")).clicked(){
                    self.message="Checking relay…".into();
                    self.job=Some(std::thread::spawn(health));
                }
                if ui.button("Preview public test issue…").clicked(){
                    *report=Some(crate::ReportDraft::new(format!("MicMixer {VERSION} relay test"),"Intentional public test of the MicMixer crash relay.".into()));
                }
            });
        });
    }
    fn confirmation(&mut self, ui: &mut egui::Ui) {
        let label=match self.confirm.as_ref().unwrap(){
            Action::Install=>format!("Download, verify and restart into {}?",self.available.as_ref().unwrap().version),
            Action::Restore=>"Disable developer updates and return to the installed stable app and its original settings? Developer files will be kept.".into(),
            Action::Crash=>"Terminate DEV now? Three crashes in five minutes restore stable.".into()
        };
        ui.label(label);
        if ui.button("Cancel").clicked() {
            self.confirm = None;
            return;
        }
        if !ui.button("Confirm").clicked() {
            return;
        }
        match self.confirm.take().unwrap() {
            Action::Install => {
                let v = self.available.take().unwrap();
                self.installing = true;
                self.message = "Downloading and checking SHA-256…".into();
                self.job = Some(std::thread::spawn(move || {
                    record(&format!("Approved download {}", v.version));
                    updater::stage(&v).map(|_| Response::Installed)
                }));
            }
            Action::Crash => {
                record("User requested test crash");
                std::process::abort()
            }
            Action::Restore => match disable() {
                Ok(()) => {
                    self.job = None;
                    self.available = None;
                    self.message = "Stable updates restored.".into();
                    if DEV {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close)
                    }
                }
                Err(e) => self.message = e,
            },
        }
    }
}

fn enable() -> Result<(), String> {
    if file("active").exists() {
        fs::remove_file(file("active")).map_err(|e| e.to_string())?;
    }
    write("enabled", "yes")
}

fn health() -> Result<Response, String> {
    let body = updater::agent()
        .get("https://micmixer-crash-relay.nullarc500-cloudflare.workers.dev/")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    if v["status"] == "online" && v["configured"] == true {
        Ok(Response::Healthy)
    } else {
        Err("Relay not ready".into())
    }
}

fn restart() -> bool {
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    exe.is_some_and(|p| Command::new(p).arg("--restart").spawn().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exits_expire_at_five_minutes() {
        let mut history = vec![];
        assert!(!failure(&mut history, 1));
        assert!(!failure(&mut history, 100));
        assert!(!failure(&mut history, 302));
        assert!(failure(&mut history, 400));
    }
    #[test]
    fn exclusive_session_lock() {
        let path = std::env::temp_dir().join(format!("mm-session-{}", std::process::id()));
        let owner = session_file(path.clone()).unwrap();
        owner.try_lock().unwrap();
        let other = session_file(path.clone()).unwrap();
        assert!(other.try_lock().is_err());
        drop(owner);
        other.try_lock().unwrap();
        drop(other);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn isolated_profiles() {
        let base = PathBuf::from("micmixer");
        assert_eq!(profile(base.clone(), false), base);
        assert_eq!(profile(base.clone(), true), base.join("developer"));
    }
    #[test]
    fn relay_acknowledgement() {
        use crate::relay_response;
        assert!(
            relay_response(r#"{"success":true,"issue_number":8}"#)
                .unwrap()
                .contains("#8")
        );
        assert!(
            relay_response(r#"{"success":true,"issue_number":8,"duplicate":true}"#)
                .unwrap()
                .contains("already")
        );
        for body in ["", r#"{"success":false}"#, r#"{"success":true}"#] {
            assert!(relay_response(body).is_err())
        }
    }
    #[test]
    fn fixture() {
        let Ok(path) = std::env::var("MM_TEST_READY") else {
            return;
        };
        match std::env::var("MM_TEST_MODE").unwrap().as_str() {
            "early" => return,
            "hang" => std::thread::sleep(Duration::from_secs(20)),
            mode => {
                fs::write(path, "test").unwrap();
                std::thread::sleep(Duration::from_millis(250));
                if mode == "crash" {
                    std::process::exit(9)
                }
            }
        }
    }
    #[test]
    fn real_process_handshake() {
        let path = std::env::temp_dir().join(format!("mm-ready-{}", std::process::id()));
        let run = |mode: &str| {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", "developer::tests::fixture"])
                .env("MM_TEST_READY", &path)
                .env("MM_TEST_MODE", mode);
            monitor(cmd, &path, "test", Duration::from_secs(2))
        };
        assert!(run("ok").unwrap());
        assert!(run("early").is_err());
        assert!(!run("crash").unwrap());
        assert!(run("hang").is_err());
        assert!(monitor(Command::new(&path), &path, "test", TIMEOUT).is_err());
    }
}
