//! Activity log, crash detection and crash reports.
//!
//! * `log.txt` (next to settings.json) gets a timestamped line for each notable event, flushed
//!   immediately, so it survives a crash. Each start moves it to `log-previous.txt`.
//! * Panics, and on Windows fatal exceptions (e.g. access violations), are written to the log.
//!   Heap corruption kills the process without running any handler, so the activity lines are what
//!   show where it happened.
//! * A `running.json` marker exists while the app runs and is removed on a clean exit. Finding it at
//!   startup means the previous run ended abnormally; if that run lasted under two minutes the UI
//!   starts in "safe start" (virtual mic off) to break crash loops.
//! * `report_url` builds a pre-filled GitHub issue (the user reviews and submits it).

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
/// A previous run shorter than this that ended abnormally counts as a crash loop.
pub const CRASH_LOOP_SECS: u64 = 120;

static LOG: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
static PREVIOUS: OnceLock<Option<PrevRun>> = OnceLock::new();

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Marker {
    version: String,
    started: u64,
    alive: u64,
}

/// The previous run, if it didn't exit cleanly.
#[derive(Clone, Debug)]
pub struct PrevRun {
    pub version: String,
    /// How long it ran (seconds, from its last heartbeat).
    pub uptime: u64,
}

impl PrevRun {
    pub fn crash_loop(&self) -> bool {
        self.uptime < CRASH_LOOP_SECS
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn dir() -> Option<PathBuf> {Some(crate::developer::profile(base()?,crate::developer::DEV))}

pub fn base() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("MicMixer"));
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("micmixer"));
    base
}

/// Call first thing in main().
pub fn init() {
    let Some(dir) = dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let log = dir.join("log.txt");
    let prev_log = dir.join("log-previous.txt");
    let marker = dir.join("running.json");

    // Previous run ended without a clean exit?
    let prev = std::fs::read_to_string(&marker).ok().and_then(|s| serde_json::from_str::<Marker>(&s).ok()).map(|m| {
        PrevRun { version: m.version, uptime: m.alive.saturating_sub(m.started) }
    });
    let _ = PREVIOUS.set(prev);

    let _ = std::fs::remove_file(&prev_log);
    let _ = std::fs::rename(&log, &prev_log);
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&log).ok();
    let _ = LOG.set(Mutex::new(file));
    write_marker(now());

    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        line(&format!("PANIC: {info}\n{bt}"));
    }));
    #[cfg(windows)]
    win::install();

    line(&format!(
        "start: Tab and App Mixer {} on {} (exe: {})",
        crate::updater::VERSION,
        os_description(),
        std::env::current_exe().map(|p| sanitize(&p.display().to_string())).unwrap_or_default()
    ));
}

fn write_marker(started: u64) {
    let Some(dir) = dir() else { return };
    let m = Marker { version: crate::updater::VERSION.into(), started, alive: now() };
    if let Ok(s) = serde_json::to_string(&m) {
        let _ = std::fs::write(dir.join("running.json"), s);
    }
}

/// Call every few seconds-minutes while running: records that the app was still alive.
pub fn heartbeat() {
    static STARTED: OnceLock<u64> = OnceLock::new();
    let started = *STARTED.get_or_init(now);
    write_marker(started);
}

/// Call on a clean exit.
pub fn clean_exit() {
    line("exit: clean");
    if let Some(dir) = dir() {
        let _ = std::fs::remove_file(dir.join("running.json"));
    }
}

pub fn previous_crash() -> Option<PrevRun> {
    PREVIOUS.get().cloned().flatten()
}

/// Append one timestamped line to the log (flushed immediately).
pub fn line(msg: &str) {
    let Some(lock) = LOG.get() else { return };
    // try_lock: never block or deadlock (e.g. when called from a crash handler).
    let Ok(mut guard) = lock.try_lock() else { return };
    let Some(f) = guard.as_mut() else { return };
    if f.metadata().map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        return;
    }
    let t = now();
    let (h, m, s) = ((t / 3600) % 24, (t / 60) % 60, t % 60);
    let _ = writeln!(f, "{} {h:02}:{m:02}:{s:02}Z {msg}", crate::fmt_date(t));
    let _ = f.flush();
}

/// Log a formatted line: `clog!("vmic: {}", on)`.
#[macro_export]
macro_rules! clog {
    ($($arg:tt)*) => { $crate::crashlog::line(&format!($($arg)*)) };
}

/// Replace the user's home folder and name with placeholders before anything is shared.
pub fn sanitize(s: &str) -> String {
    let mut out = s.to_string();
    for var in ["USERPROFILE", "HOME"] {
        if let Some(h) = std::env::var_os(var) {
            let h = h.to_string_lossy().to_string();
            if h.len() > 3 {
                out = out.replace(&h, "~");
            }
        }
    }
    for var in ["USERNAME", "USER"] {
        if let Some(u) = std::env::var_os(var) {
            let u = u.to_string_lossy().to_string();
            if u.len() >= 3 {
                out = out.replace(&u, "<user>");
            }
        }
    }
    out
}

pub fn os_description() -> String {
    #[cfg(windows)]
    {
        win::version()
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("PRETTY_NAME="))
                    .map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches('"').to_string())
            })
            .unwrap_or_else(|| "Linux".into())
    }
}

/// Last `n` lines of the previous run's log (or this run's), sanitized.
pub fn log_tail(previous: bool, n: usize) -> String {
    let Some(dir) = dir() else { return String::new() };
    let file = dir.join(if previous { "log-previous.txt" } else { "log.txt" });
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    sanitize(&lines[lines.len().saturating_sub(n)..].join("\n"))
}

/// Text of a crash/problem report (what the user reviews before sending).
pub fn report_text(prev: Option<&PrevRun>) -> String {
    let mut s = String::new();
    s.push_str(&format!("**Version:** {}\n", crate::updater::VERSION));
    s.push_str(&format!("**System:** {}\n", os_description()));
    if let Some(p) = prev {
        s.push_str(&format!(
            "**Previous run:** {} ended unexpectedly after about {} s\n",
            p.version, p.uptime
        ));
    }
    s.push_str("\n**What I was doing:** (please describe)\n\n");
    s.push_str("**Last log lines:**\n```\n");
    s.push_str(&log_tail(prev.is_some(), 60));
    s.push_str("\n```\n");
    s
}

/// Saves the full report next to the logs (crash-report.txt) so it can be attached by hand.
pub fn save_report(text: &str) {
    if let Some(d) = dir() {
        let _ = std::fs::write(d.join("crash-report.txt"), text);
    }
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A "new issue" page on the public repo, pre-filled. Long logs are trimmed to fit in a URL
/// (the full log can be attached from the log folder).
pub fn report_url(title: &str, body: &str) -> String {
    // Keep the whole URL under ~2000 characters: Windows' ShellExecute and some browsers cut
    // or refuse longer ones. The full report is also on the clipboard and in crash-report.txt.
    let note = "> The log below is shortened. The full report is on your clipboard: click in this box, \
                press Ctrl+A then Ctrl+V to put it in. (It is also saved as crash-report.txt in the \
                log folder.)\n\n";
    let mut body = format!("{note}{body}");
    let budget = 1900usize.saturating_sub(encode(title).len());
    while encode(&body).len() > budget && body.len() > 200 {
        // Drop the oldest log lines first.
        if let Some(start) = body.find("```\n") {
            let after = start + 4;
            if let Some(nl) = body[after..].find('\n') {
                body.replace_range(after..after + nl + 1, "");
                continue;
            }
        }
        body.truncate(body.floor_char_boundary(body.len() - 200));
    }
    format!(
        "https://github.com/{}/issues/new?labels=crash&title={}&body={}",
        crate::updater::REPO,
        encode(title),
        encode(&body)
    )
}

#[cfg(windows)]
mod win {
    use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};

    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        unsafe {
            if let Some(rec) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
                let base = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                    .map(|h| h.0 as usize)
                    .unwrap_or(0);
                let addr = rec.ExceptionAddress as usize;
                super::line(&format!(
                    "FATAL: Windows exception 0x{:08X} at 0x{addr:X} (MicMixer.exe base 0x{base:X}, offset 0x{:X})",
                    rec.ExceptionCode.0 as u32,
                    addr.wrapping_sub(base)
                ));
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH: let Windows record/report it as usual
    }

    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }

    /// "Windows 11 24H2 (build 26100.8972)" from the registry.
    pub fn version() -> String {
        let q = |name: &str| -> String {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("reg")
                .args(["query", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "/v", name])
                .creation_flags(0x0800_0000)
                .output()
                .ok()
                .and_then(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .find(|l| l.contains(name))
                        .and_then(|l| l.split_whitespace().last().map(String::from))
                })
                .unwrap_or_default()
        };
        let build: u32 = q("CurrentBuild").parse().unwrap_or(0);
        let product = if build >= 22000 { "Windows 11" } else { "Windows 10" };
        let ubr = u32::from_str_radix(q("UBR").trim_start_matches("0x"), 16).unwrap_or(0);
        format!("{product} {} (build {build}.{ubr})", q("DisplayVersion"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_url_is_encoded_and_fits() {
        let long_log: String = (0..2000).map(|i| format!("line {i} with some text\n")).collect();
        let body = format!("**Version:** 1\n\n**Last log lines:**\n```\n{long_log}```\n");
        let url = report_url("Crash report: 0.8.2 on Windows 11", &body);
        assert!(url.starts_with("https://github.com/Zachsquach56/micmixer/issues/new?labels=crash&title=Crash%20report"));
        assert!(url.len() < 2100, "url too long: {}", url.len());
        assert!(!url.contains(' ') && !url.contains('\n'));
        // The newest lines are kept, the oldest dropped.
        assert!(url.contains("line%201999"));
        assert!(!url.contains("line%200%20"));
    }

    #[test]
    fn sanitize_removes_home_and_user() {
        // SAFETY: tests in this module run single-threaded with respect to these variables.
        unsafe {
            std::env::set_var("HOME", "/home/alice");
            std::env::set_var("USER", "alice");
        }
        let s = sanitize("opened /home/alice/Downloads as alice");
        assert_eq!(s, "opened ~/Downloads as <user>");
    }
}
