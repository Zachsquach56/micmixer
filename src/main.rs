// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod bridge;
#[macro_use]
mod crashlog;
#[cfg(target_os = "linux")]
mod desktop;
mod extension;
mod media;
mod model;
mod rebrand;
mod tab_audio;
mod listen;
mod levels;
mod updater;
mod developer;
mod diagnostics;

#[derive(PartialEq, Eq)]
enum Page { Mixer, Diagnostics, Settings }
#[cfg(target_os = "linux")]
mod pulse;
#[cfg(target_os = "linux")]
use pulse as backend;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as backend;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, RichText};
use model::{Caps, Cmd, Shared};
use serde::{Deserialize, Serialize};

/// How long an app stays in the "playing" section after its last sound.
const ACTIVE_HOLD: Duration = Duration::from_secs(10);
/// Peak level (linear, 0..1) that counts as "making sound" (about -60 dB).
const SOUND_THRESHOLD: f32 = 0.001;
const BOOST_STEP: f32 = 10.0;

/// Set by SIGTERM/SIGINT/SIGHUP (logout, Ctrl+C) so we can close cleanly and remove the virtual mic.
static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    #[serde(default)]
    sends: std::collections::HashMap<String,levels::Level>,
    virtual_mic: bool,
    preferred_mic: Option<String>,
    /// Apps (by lower-case name) that are sent into the virtual mic.
    #[serde(default)]
    shared_apps: Vec<String>,
    /// Linux: the user said "don't ask again" about installing the AppImage.
    #[serde(default)]
    menu_prompt_dismissed: bool,
    /// Version last seen running, and when it was first started on this computer (Unix seconds).
    #[serde(default)]
    installed_version: Option<String>,
    #[serde(default)]
    installed_at: Option<u64>,
    /// The user rolled back to a specific version: don't install updates until they resume.
    #[serde(default)]
    updates_paused: bool,
    /// Sent to the call but not heard yourself ("send only"); a subset of `shared_apps`.
    #[serde(default)]
    send_only_apps: Vec<String>,
}

/// Shown after the previous run ended unexpectedly.
struct ReportDraft {
    title: String,
    body: String,
    pending: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    result: Option<Result<String, String>>,
}

struct CrashNotice {
    prev: crashlog::PrevRun,
    /// The virtual mic was switched off because the crash happened right after starting.
    safe_start: bool,
    open: bool,
    copied: bool,
}

fn settings_path() -> Option<PathBuf> {
    Some(crashlog::dir()?.join("settings.json"))
}

fn load_settings() -> Settings {
    let mut s: Settings = settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if WHOLE_BROWSER_SEND_BLOCKED {
        // Older versions allowed ticking a whole browser; drop it so it can't crash on start.
        let before = s.shared_apps.len();
        s.shared_apps.retain(|k| !is_browser(k));
        s.send_only_apps.retain(|k| !is_browser(k));
        if s.shared_apps.len() != before {
            clog!("settings: whole-browser Send removed (blocked on Windows)");
            save_settings(&s);
        }
    }
    s
}

fn save_settings(s: &Settings) {
    if let Some(p) = settings_path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(s) {
            let _ = std::fs::write(p, json);
        }
    }
}

/// The highest volume the user has approved without being asked again: 100%, or the
/// current level rounded up to the next 10% step if it is already boosted.
fn approved_for(vol: f32) -> f32 {
    if vol <= 100.5 {
        100.0
    } else {
        ((vol - 0.5) / BOOST_STEP).ceil() * BOOST_STEP
    }
}

#[derive(Clone, PartialEq)]
enum Target {
    App(String),
    Mic,
    Desktop,
    /// A browser tab: (extension connection, tab id).
    Tab(u32, i64),
}

struct BoostRequest {
    target: Target,
    label: String,
    to: f32,
}

struct AppRow {
    name: String,
    last_sound: Option<Instant>,
    approved: f32,
    /// Volume/mute the user set, re-applied to new streams of this app.
    wanted_volume: Option<f32>,
    wanted_mute: Option<bool>,
    meter: f32,
}

struct MixerApp {
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Cmd>,
    backend: Option<std::thread::JoinHandle<()>>,
    rows: HashMap<String, AppRow>,
    known_streams: HashSet<u32>,
    boost: Option<BoostRequest>,
    mic_approved: f32,
    desk_approved: f32,
    mic_meter: f32,
    settings: Settings,
    last_frame: Instant,
    scroll_acc: f32,
    caps: Caps,
    bridge: Arc<bridge::Bridge>,
    /// When each tab last played sound.
    tab_seen: HashMap<(u32, i64), Instant>,
    /// Tabs are capped at 100%, so this never changes; it only satisfies `approved_mut`.
    tab_approved: f32,
    /// Linux: show the "install MicMixer" prompt.
    menu_prompt: bool,
    /// Linux: running from a download location rather than the installed copy.
    menu_missing: bool,
    /// Install dialog option.
    install_autostart: bool,
    /// Started with --minimized (e.g. at login); minimize on the first frame.
    start_minimized: bool,
    autostart_on: bool,
    menu_msg: Option<(bool, String)>,
    media: media::Media,
    updater: Arc<updater::Updater>,
    /// Folder MicMixer keeps the browser extension in (load it from here).
    ext_dir: Option<PathBuf>,
    ext_help: bool,
    /// Browsers already asked to reload an outdated extension this run.
    ext_reloaded: HashSet<String>,
    dev: developer::Panel,
    page: Page,
    diagnostics: diagnostics::Dashboard,
    crash: Option<CrashNotice>,
    report: Option<ReportDraft>,
    last_heartbeat: Instant,
    /// Version chosen in the About page's list, waiting for confirmation.
    install_pick: Option<(updater::Version, bool)>,
    versions_requested: bool,
}

enum SliderResult {
    None,
    Changed(f32),
    WantsBoost { hold_at: f32, ask: f32 },
}

impl MixerApp {
    fn new(cc: &eframe::CreationContext, start: Instant) -> Self {
        // Renamed from MicMixer: rename old Windows shortcuts etc. (no-op elsewhere).
        if !developer::DEV { rebrand::run(); }
        let mut settings = load_settings();
        clog!(
            "settings: virtual mic {}, {} app(s) sent ({} send only), mic {}",
            if settings.virtual_mic { "on" } else { "off" },
            settings.shared_apps.len(),
            settings.send_only_apps.len(),
            if settings.preferred_mic.is_some() { "chosen" } else { "default" }
        );
        // Crash-loop guard: the last run ended unexpectedly soon after starting, so start without
        // the virtual mic (the part most likely involved) and say so.
        let crash = crashlog::previous_crash().map(|prev| {
            let safe_start = prev.crash_loop() && settings.virtual_mic;
            if safe_start {
                settings.virtual_mic = false;
                save_settings(&settings);
            }
            clog!(
                "previous run ({}) ended unexpectedly after {} s{}",
                prev.version,
                prev.uptime,
                if safe_start { "; safe start: virtual mic off" } else { "" }
            );
            // Pop up only for crashes soon after starting; a long run that ended abruptly is often
            // a shutdown/restart, so that just gets a small "Report last crash" button.
            let open = prev.crash_loop();
            CrashNotice { prev, safe_start, open, copied: false }
        });
        // Remember when this version first ran here (shown on the About page).
        if settings.installed_version.as_deref() != Some(updater::VERSION) {
            settings.installed_version = Some(updater::VERSION.to_string());
            settings.installed_at = Some(unix_now());
            save_settings(&settings);
        }
        levels::init(settings.sends.clone());
        let shared = Arc::new(Mutex::new(Shared::default()));
        {
            let mut s = shared.lock().unwrap();
            s.vmic.enabled = settings.virtual_mic;
            s.preferred_mic = settings.preferred_mic.clone();
            s.shared_apps = settings.shared_apps.iter().cloned().collect();
            s.send_only_apps = settings.send_only_apps.iter().cloned().collect();
        }
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        let ctx = cc.egui_ctx.clone();
        let backend = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || backend::run(sh, rx, move || ctx.request_repaint()))
            .expect("spawn audio thread");

        let ctx2 = cc.egui_ctx.clone();
        let bridge = bridge::Bridge::start(move || ctx2.request_repaint());
        let ctx3 = cc.egui_ctx.clone();
        let media = media::Media::start(move || ctx3.request_repaint());
        let ctx4 = cc.egui_ctx.clone();
        let updater = updater::Updater::start(move || ctx4.request_repaint(), settings.updates_paused);
        let ext_dir = extension::ensure();

        #[cfg(target_os = "linux")]
        let menu_missing = if developer::DEV { false } else {
            desktop::refresh_if_moved();
            desktop::status() == desktop::Status::NotInstalled
        };
        if !developer::DEV {autostart::refresh();}
        let autostart_on = autostart::enabled();
        #[cfg(not(target_os = "linux"))]
        let menu_missing = false;
        let menu_prompt = menu_missing && !settings.menu_prompt_dismissed;

        let mut style = (*cc.egui_ctx.global_style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.slider_rail_height = 6.0;
        cc.egui_ctx.set_global_style(style);

        Self {
            shared,
            tx,
            backend: Some(backend),
            rows: HashMap::new(),
            known_streams: HashSet::new(),
            boost: None,
            mic_approved: 100.0,
            desk_approved: 100.0,
            mic_meter: 0.0,
            settings,
            last_frame: Instant::now(),
            scroll_acc: 0.0,
            caps: Caps::default(),
            bridge,
            tab_seen: HashMap::new(),
            tab_approved: 100.0,
            menu_prompt,
            menu_missing,
            install_autostart: false,
            start_minimized: std::env::args().any(|a| a == "--minimized"),
            autostart_on,
            menu_msg: None,
            media,
            updater,
            ext_dir,
            ext_help: false,
            ext_reloaded: HashSet::new(),
            dev: Default::default(),
            page: Page::Mixer,
            diagnostics: diagnostics::Dashboard::new(start),
            crash,
            report: developer::recovery(),
            last_heartbeat: Instant::now(),
            install_pick: None,
            versions_requested: false,
        }
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    /// Apply a volume to a target, updating the shared state optimistically so sliders don't
    /// snap back while the server catches up.
    fn set_volume(&mut self, t: &Target, v: f32) {
        let mut s = self.shared.lock().unwrap();
        match t {
            Target::App(key) => {
                let list: Vec<(u32, u8)> = s
                    .streams
                    .values_mut()
                    .filter(|e| &e.app_key == key)
                    .map(|e| {
                        e.volume = v;
                        (e.index, e.channels)
                    })
                    .collect();
                drop(s);
                if let Some(r) = self.rows.get_mut(key) {
                    r.wanted_volume = Some(v);
                }
                if !list.is_empty() {
                    self.send(Cmd::StreamVolume(list, v));
                }
            }
            Target::Mic => {
                let name = s.mic_name.clone();
                if let Some(m) = s.sources.iter_mut().find(|x| x.name == name) {
                    m.volume = v;
                }
                drop(s);
                self.send(Cmd::MicVolume(v));
            }
            Target::Desktop => {
                s.vmic.desktop_volume = v;
                drop(s);
                self.send(Cmd::DesktopMixVolume(v));
            }
            Target::Tab(conn, tab) => {
                drop(s);
                self.bridge.set_tab_volume(*conn, *tab, v);
            }
        }
    }

    fn approved_mut(&mut self, t: &Target) -> &mut f32 {
        match t {
            Target::App(k) => &mut self.rows.get_mut(k).expect("row exists").approved,
            Target::Mic => &mut self.mic_approved,
            Target::Desktop => &mut self.desk_approved,
            Target::Tab(..) => &mut self.tab_approved,
        }
    }

    fn max_for(&self, t: &Target) -> f32 {
        match t {
            Target::App(_) => self.caps.app_max,
            Target::Mic => self.caps.mic_max,
            Target::Desktop => self.caps.mix_max,
            Target::Tab(..) => 100.0,
        }
    }

    /// A volume slider (0..max%) with mouse-wheel support and the boost confirmation rule.
    fn volume_slider(&mut self, ui: &mut egui::Ui, t: &Target, value: f32, width: f32) -> SliderResult {
        let max_volume = self.max_for(t);
        let approved = *self.approved_mut(t);
        let mut v = value.round();
        ui.spacing_mut().slider_width = width;
        let color = if v > 100.0 { Color32::from_rgb(230, 140, 40) } else { ui.visuals().selection.bg_fill };
        let resp = ui.add_enabled(
            self.boost.is_none(),
            egui::Slider::new(&mut v, 0.0..=max_volume)
                .step_by(1.0)
                .show_value(false)
                .trailing_fill(true)
                .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.5 }),
        );
        // Tint the filled part orange when boosted.
        if value > 100.5 {
            let r = resp.rect;
            let x = r.left() + r.width() * (100.0 / max_volume);
            ui.painter().line_segment(
                [egui::pos2(x, r.center().y - 7.0), egui::pos2(x, r.center().y + 7.0)],
                egui::Stroke::new(1.0, color),
            );
        }
        let mut changed = resp.changed();
        if resp.hovered() && self.boost.is_none() {
            let notches = ui.input_mut(|i| {
                let mut n = 0.0;
                for e in &i.events {
                    if let egui::Event::MouseWheel { unit, delta, .. } = e {
                        let d = delta.y + delta.x;
                        n += match unit {
                            egui::MouseWheelUnit::Point => d / 50.0,
                            egui::MouseWheelUnit::Line => d,
                            egui::MouseWheelUnit::Page => d * 10.0,
                        };
                    }
                }
                if n != 0.0 {
                    i.smooth_scroll_delta = egui::Vec2::ZERO;
                }
                n
            });
            self.scroll_acc += notches * 2.0; // 2% per wheel notch
            let step = self.scroll_acc.trunc();
            if step != 0.0 {
                self.scroll_acc -= step;
                v = (v + step).clamp(0.0, max_volume);
                changed = true;
            }
        }
        if !changed || (v - value).abs() < 0.5 {
            return SliderResult::None;
        }
        if v>100. && v>value && max_volume>100.{
            return SliderResult::WantsBoost{hold_at:value,ask:((value.max(100.)/10.).floor()*10.+10.).min(max_volume)};
        }
        if v>100. {v=(v/10.).floor()*10.;}
        if v > approved + 0.5 {
            return SliderResult::WantsBoost { hold_at: approved, ask: (approved + BOOST_STEP).min(max_volume) };
        }
        // Lowering the volume re-arms the confirmations for the steps above it.
        let new_approved = approved_for(v);
        if new_approved < approved {
            *self.approved_mut(t) = new_approved;
        }
        SliderResult::Changed(v)
    }

    fn handle_slider(&mut self, t: Target, label: &str, current: f32, r: SliderResult) {
        match r {
            SliderResult::None => {}
            SliderResult::Changed(v) => self.set_volume(&t, v),
            SliderResult::WantsBoost { hold_at, ask } => {
                if (current - hold_at).abs() > 0.5 {
                    self.set_volume(&t, hold_at);
                }
                self.boost = Some(BoostRequest { target: t, label: label.to_string(), to: ask });
            }
        }
    }

    fn boost_dialog(&mut self, ctx: &egui::Context) {
        let Some(req) = &self.boost else { return };
        let (label, to) = (req.label.clone(), req.to);
        let mut decision: Option<bool> = None;
        let resp = egui::Modal::new(egui::Id::unique("boost")).show(ctx, |ui| {
            ui.set_max_width(340.0);
            ui.heading(format!("Boost {label} to {to:.0}%?"));
            ui.add_space(4.0);
            ui.label(
                "Volume above 100% amplifies the audio digitally. It can cause distortion \
                 and may be loud enough to damage speakers or your hearing.",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(format!("Yes, boost to {to:.0}%")).strong()).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    decision = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decision = Some(false);
                }
            });
        });
        if resp.should_close() && decision.is_none() {
            decision = Some(false);
        }
        if let Some(yes) = decision {
            let req = self.boost.take().expect("boost request");
            if yes {
                *self.approved_mut(&req.target) = req.to;
                self.set_volume(&req.target, req.to);
            }
        }
    }
}

impl MixerApp {
    /// Hear unticked (with Send on): the call hears this app, you don't.
    fn set_send_only(&mut self, key: &str, on: bool) {
        self.settings.send_only_apps.retain(|k| k != key);
        if on {
            self.settings.send_only_apps.push(key.to_string());
            self.settings.send_only_apps.sort();
        }
        save_settings(&self.settings);
        {
            let mut s = self.shared.lock().unwrap();
            if on {
                s.send_only_apps.insert(key.to_string());
            } else {
                s.send_only_apps.remove(key);
            }
        }
        self.send(Cmd::Reconcile);
    }

    /// After an update, extensions loaded from MicMixer's folder are told to reload (once per
    /// browser per run) so they pick up the new files.
    fn reload_outdated_extensions(&mut self) {
        let bundled = extension::bundled_version();
        for (_, b) in self.bridge_browsers() {
            // A fresh connection hasn't reported its name/version yet.
            if b.name.is_empty() {
                continue;
            }
            if updater::newer(&bundled, &b.version) && self.ext_reloaded.insert(b.name.clone()) {
                self.bridge.reload_outdated(&bundled);
            }
        }
    }

    fn bridge_browsers(&self) -> Vec<(u32, bridge::BrowserConn)> {
        self.bridge.all()
    }

    /// An extension still older than the bundled one after we asked it to reload: it was loaded
    /// from a different folder.
    fn outdated_extension(&self) -> Option<String> {
        let bundled = extension::bundled_version();
        self.bridge_browsers()
            .into_iter()
            .find(|(_, b)| {
                !b.name.is_empty() && self.ext_reloaded.contains(&b.name) && updater::newer(&bundled, &b.version)
            })
            .map(|(_, b)| if b.version.is_empty() { "old version".to_string() } else { format!("v{}", b.version) })
    }

    fn ext_dialog(&mut self, ctx: &egui::Context) {
        if !self.ext_help || self.boost.is_some() {
            return;
        }
        let dir = self.ext_dir.clone();
        let path = dir.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| "(unavailable)".into());
        let mut close = false;
        let resp = egui::Modal::new(egui::Id::unique("ext")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading("Browser tab control (Brave, Chrome, Edge)");
            ui.add_space(4.0);
            ui.label(
                "Shows each tab that plays sound under its browser, with its own volume, pause and mute. \
                 Set it up once per browser:",
            );
            ui.add_space(4.0);
            ui.label("1. Open brave://extensions (or chrome://extensions, edge://extensions).");
            ui.label("2. Turn on Developer mode (top right).");
            ui.label("3. If an older \"MicMixer Tab Control\" or \"Tab and App Mixer – Tab Control\" is listed, click Remove.");
            ui.label("4. Click Load unpacked and choose this folder:");
            ui.add(egui::TextEdit::singleline(&mut path.clone()).desired_width(440.0).interactive(true));
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "MicMixer keeps this folder up to date and reloads the extension after updates, \
                     so you only do this once.",
                )
                .small()
                .weak(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy folder path").clicked() {
                    ui.ctx().copy_text(path.clone());
                }
                if let Some(d) = &dir {
                    if ui.button("Open folder").clicked() {
                        open_url(&d.display().to_string());
                    }
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            self.ext_help = false;
        }
    }

    /// Linux only: offer to install the AppImage (move to ~/Applications, add to the menu so it can
    /// be pinned, optionally start at login), then relaunch from there.
    fn menu_dialog(&mut self, ctx: &egui::Context) {
        if !self.menu_prompt || self.boost.is_some() {
            return;
        }
        let mut choice: Option<u8> = None;
        let mut autostart = self.install_autostart;
        let resp = egui::Modal::new(egui::Id::unique("install")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading("Install MicMixer?");
            ui.add_space(4.0);
            ui.label(
                "MicMixer will move itself to your Applications folder, add itself and its icon to your \
                 Menu (so you can pin it to the panel), and restart from there. No password needed; \
                 updates install automatically.",
            );
            ui.add_space(6.0);
            ui.checkbox(&mut autostart, "Start MicMixer when I log in");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Install").strong()).clicked() {
                    choice = Some(0);
                }
                if ui.button("Not now").clicked() {
                    choice = Some(1);
                }
                if ui.button("Don't ask again").clicked() {
                    choice = Some(2);
                }
            });
        });
        self.install_autostart = autostart;
        if resp.should_close() && choice.is_none() {
            choice = Some(1);
        }
        match choice {
            Some(0) => {
                self.menu_prompt = false;
                #[cfg(target_os = "linux")]
                match desktop::install(autostart) {
                    Ok(dest) => {
                        if desktop::relaunch(&dest) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        } else {
                            self.menu_missing = false;
                            self.menu_msg = Some((true, format!("Installed to {}. Start it from the Menu.", dest.display())));
                        }
                    }
                    Err(e) => self.menu_msg = Some((false, format!("Couldn't install: {e}"))),
                }
            }
            Some(1) => self.menu_prompt = false,
            Some(2) => {
                self.menu_prompt = false;
                self.settings.menu_prompt_dismissed = true;
                save_settings(&self.settings);
            }
            _ => {}
        }
    }
}

const MEDIA_BTN_W: f32 = 30.0;
/// Width of the Hear / Send checkbox columns (also used by their header).
const COL_W: f32 = 30.0;

const HEAR_TIP: &str = "Hear: play it on your speakers/headset.\n\
    With Send on, untick Hear to make it \"Send only\": the people on your call hear it, you don't.";
const SEND_TIP: &str = "Send: put it into the virtual mic, so the people on your call hear it.";
const BROWSER_SEND_TIP: &str = "Send the WHOLE browser: every tab goes into the call, including tabs you open later \
    (a new page that starts playing would be heard on the call right away).\n\n\
    Safer: leave this off and tick Send on individual tabs (needs the browser extension, see \"Browser tab control\").";

/// Sending a whole browser (not single tabs) is blocked on Windows: capturing the browser process
/// crashes there (issue #14). Linux keeps it.
const WHOLE_BROWSER_SEND_BLOCKED: bool = cfg!(windows);
const BROWSER_SEND_BLOCKED_TIP: &str = "Sending a whole browser is turned off on Windows: it makes MicMixer crash.\n\n\
    Tick Send on the individual tabs below instead (needs the browser extension, see \"Browser tab control\"). \
    Sorry for the inconvenience!";

/// Lower-case app key or program name of a web browser.
fn is_browser(name: &str) -> bool {
    let n = name.to_lowercase();
    ["brave", "chrome", "chromium", "edge", "msedge", "firefox", "opera", "vivaldi", "librewolf", "waterfox", "floorp"]
        .iter()
        .any(|b| n.contains(b))
}
#[cfg(windows)]
const WINDOWS_NOTE: &str = "Windows note about \"Send only\" (Hear unticked):\n\n\
    Windows has no private audio channel, so Send only works by muting the app in Windows while \
    MicMixer keeps copying its sound into your call. On some Windows versions muting an app \
    also silences that copy, so the call hears nothing.\n\n\
    If people on your call can't hear a Send only app:\n\
    1. Easiest: tick Hear again (you hear it too), or\n\
    2. Open Windows Settings > System > Sound > Volume mixer, find the app and set its Output device \
    to \"CABLE Input (VB-Audio Virtual Cable)\". It then plays only into calls. In MicMixer, \
    untick Send for that app so it isn't sent twice. Set the output back to Default to undo.\n\n\
    Browser tabs aren't affected: their Send only works the same on every system.";

/// A checkbox centered in a fixed-width column, so rows and the header line up.
fn col_checkbox(ui: &mut egui::Ui, enabled: bool, on: &mut bool) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(COL_W, 20.0),
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| ui.add_enabled(enabled, egui::Checkbox::without_text(on)),
    )
    .inner
}

/// The labels above the Hear / Send columns, with explanations on hover.
fn route_header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let col = |ui: &mut egui::Ui, text: &str, tip: &str| {
            ui.allocate_ui_with_layout(
                egui::vec2(COL_W, 14.0),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| ui.add(egui::Label::new(RichText::new(text).small().weak()).sense(egui::Sense::hover())),
            )
            .inner
            .on_hover_text(tip);
        };
        col(ui, "Hear", HEAR_TIP);
        col(ui, "Send", SEND_TIP);
        #[cfg(windows)]
        ui.add(egui::Label::new(RichText::new("(i) Windows note").small().color(Color32::from_rgb(240, 180, 60))).sense(egui::Sense::hover()))
            .on_hover_text(WINDOWS_NOTE);
    });
}

/// Play/pause toggle with hand-drawn icons. `playing` shows the pause icon.
fn play_pause_button(ui: &mut egui::Ui, playing: bool, enabled: bool) -> bool {
    let resp = ui
        .add_enabled(enabled, egui::Button::new("").min_size(egui::vec2(MEDIA_BTN_W, 22.0)))
        .on_hover_text(if playing { "Pause" } else { "Play" });
    let r = resp.rect;
    let c = if enabled { ui.visuals().widgets.inactive.fg_stroke.color } else { ui.visuals().weak_text_color() };
    let p = ui.painter();
    let (cx, cy) = (r.center().x, r.center().y);
    if playing {
        for dx in [-3.5f32, 1.5] {
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(cx + dx, cy - 5.5), egui::vec2(2.5, 11.0)), 1.0, c);
        }
    } else {
        p.add(egui::Shape::convex_polygon(
            vec![egui::pos2(cx - 3.5, cy - 6.0), egui::pos2(cx + 5.5, cy), egui::pos2(cx - 3.5, cy + 6.0)],
            c,
            egui::Stroke::NONE,
        ));
    }
    resp.clicked()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Unix seconds -> "2026-12-15" (UTC).
fn fmt_date(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// "just now", "5 minutes ago", "3 hours ago", "2 days ago".
fn ago(secs: u64) -> String {
    let d = unix_now().saturating_sub(secs);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} minute{} ago", d / 60, if d / 60 == 1 { "" } else { "s" }),
        3600..=86_399 => format!("{} hour{} ago", d / 3600, if d / 3600 == 1 { "" } else { "s" }),
        _ => format!("{} day{} ago", d / 86_400, if d / 86_400 == 1 { "" } else { "s" }),
    }
}

impl MixerApp {
    /// After an unexpected exit: explain, offer a pre-filled GitHub issue, the log, or nothing.
    fn crash_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.crash else { return };
        if !c.open || self.boost.is_some() {
            return;
        }
        let (prev, safe_start) = (c.prev.clone(), c.safe_start);
        let mut close = false;
        let mut copied = c.copied;
        let resp = egui::Modal::new(egui::Id::unique("crash")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading("MicMixer closed unexpectedly last time");
            ui.add_space(4.0);
            if safe_start {
                ui.colored_label(
                    Color32::from_rgb(240, 180, 60),
                    "It crashed right after starting, so this time it started with the virtual mic OFF \
                     (safe start). You can turn it back on at the top of the window.",
                );
                ui.add_space(4.0);
            }
            ui.label(
                "You can review and send a crash report without a GitHub account. Reports are public on GitHub. Nothing is sent until you approve."
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Send crash report").strong()).clicked() {
                    let title = format!("Crash report: {} on {}", prev.version, crashlog::os_description());
                    self.report = Some(ReportDraft::new(title, crashlog::report_text(Some(&prev))));
                    close = true;
                }
                if ui.button(if copied { "Copied" } else { "Copy details" }).clicked() {
                    ui.ctx().copy_text(crashlog::report_text(Some(&prev)));
                    copied = true;
                }
                if let Some(d) = crashlog::dir() {
                    if ui.button("Open log folder").clicked() {
                        open_url(&d.display().to_string());
                    }
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        if let Some(c) = &mut self.crash {
            c.copied = copied;
            if close || resp.should_close() {
                c.open = false;
            }
        }
    }

    fn report_dialog(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.report else { return };
        if let Some(rx) = &draft.pending {
            match rx.try_recv() {
                Ok(result) => { draft.result = Some(result); draft.pending = None; }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    draft.result = Some(Err("Report sender stopped unexpectedly.".into()));
                    draft.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("report-preview")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading("Review report");
            ui.label("This report will be sent through Cloudflare and published on GitHub. Review and remove any private information before sending. No GitHub account is needed.");
            let busy = draft.pending.is_some();
            let sent = matches!(&draft.result, Some(Ok(_)));
            ui.add_enabled(!busy && !sent, egui::TextEdit::singleline(&mut draft.title));
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                ui.add_enabled(!busy && !sent, egui::TextEdit::multiline(&mut draft.body).desired_width(500.0));
            });
            if let Some(result) = &draft.result {
                match result {
                    Ok(msg) => { ui.label(msg); }
                    Err(msg) => { ui.label(msg); }
                }
            }
            if busy { ui.spinner(); ui.label("Sending report…"); }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!busy && !sent && !draft.title.trim().is_empty() && !draft.body.trim().is_empty(), egui::Button::new("Send public report")).clicked() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let title = draft.title.clone();
                    let body = draft.body.clone();
                    let ctx = ui.ctx().clone();
                    draft.pending = Some(rx);
                    draft.result = None;
                    std::thread::spawn(move || {
                        let _ = tx.send(submit_relay_report(&title, &body));
                        ctx.request_repaint();
                    });
                }
                if ui.add_enabled(!busy && !sent, egui::Button::new("Open GitHub manually")).clicked() {
                    send_report(ui.ctx(), &draft.title, &draft.body);
                }
                if ui.button("Copy details").clicked() { ui.ctx().copy_text(draft.body.clone()); }
                if ui.add_enabled(!busy, egui::Button::new("Close")).clicked() { close = true; }
            });
        });
        if close || (draft.pending.is_none() && modal.should_close()) { self.report = None; }
    }

    /// Confirm installing a version picked on the About page.
    fn install_dialog(&mut self, ctx: &egui::Context) {
        let Some((v, newest)) = self.install_pick.clone() else { return };
        let older = updater::newer(updater::VERSION, &v.version);
        let mut choice = None;
        let resp = egui::Modal::new(egui::Id::unique("install-version")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading(format!("{} version {}?", if older { "Go back to" } else { "Switch to" }, v.version));
            ui.add_space(4.0);
            ui.label(if newest {
                "MicMixer will download it and ask you to restart. Automatic updates stay on.".to_string()
            } else {
                format!(
                    "MicMixer will download it and ask you to restart. Automatic updates will be paused so you \
                     stay on {}; use \"Resume automatic updates\" on the About page to come back.",
                    v.version
                )
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(format!("Install {}", v.version)).strong()).clicked() {
                    choice = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(false);
                }
            });
        });
        if resp.should_close() && choice.is_none() {
            choice = Some(false);
        }
        if let Some(yes) = choice {
            self.install_pick = None;
            if yes {
                self.settings.updates_paused = !newest;
                save_settings(&self.settings);
                self.updater.install_version(&v, newest);
            }
        }
    }

    fn about_page(&mut self, ui: &mut egui::Ui) {
        let platform = if cfg!(windows) { "Windows" } else { "Linux" };
        let bullet = |ui: &mut egui::Ui, t: &str| {
            ui.horizontal_wrapped(|ui| {
                ui.label("•");
                ui.label(t);
            });
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            ui.heading(format!("MicMixer {}", updater::VERSION));
            ui.label(RichText::new(format!("{platform} · built {}", env!("MICMIXER_BUILD_DATE"))).weak());
            ui.add_space(8.0);

            self.dev.show(ui, &mut self.report, matches!(self.updater.state(),updater::State::Checking | updater::State::Downloading(_) | updater::State::Ready(_)));
            ui.add_space(8.0);
            // ---- Version & updates ----
            if !developer::enabled() { egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Version & updates").strong());
                egui::Grid::new("about_versions").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    ui.label("Installed version");
                    ui.label(updater::VERSION);
                    ui.end_row();
                    ui.label("Released (built)");
                    ui.label(env!("MICMIXER_BUILD_DATE"));
                    ui.end_row();
                    ui.label("Updated on this computer");
                    ui.label(match self.settings.installed_at {
                        Some(t) => format!("{} ({})", fmt_date(t), ago(t)),
                        None => "unknown".into(),
                    });
                    ui.end_row();
                    ui.label("Last checked for updates");
                    ui.label(match self.updater.last_checked() {
                        Some(t) => ago(t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)),
                        None => "not yet".into(),
                    });
                    ui.end_row();
                    ui.label("Status");
                    let (txt, col) = match self.updater.state() {
                        updater::State::Disabled => ("Automatic updates are off for this copy (not an installed release)".to_string(), None),
                        updater::State::Checking => ("Checking…".to_string(), None),
                        updater::State::UpToDate => ("Up to date".to_string(), Some(Color32::from_rgb(90, 210, 120))),
                        updater::State::Downloading(v) => (format!("Downloading {v}…"), None),
                        updater::State::Ready(v) => (format!("{v} is installed. Restart to use it."), Some(Color32::from_rgb(90, 210, 120))),
                        updater::State::Failed(e) => (e, Some(Color32::from_rgb(240, 180, 60))),
                        updater::State::Paused(None) => (
                            format!("Updates paused (staying on {})", updater::VERSION),
                            Some(Color32::from_rgb(240, 180, 60)),
                        ),
                        updater::State::Paused(Some(v)) => (
                            format!("Updates paused (staying on {}); {v} is available", updater::VERSION),
                            Some(Color32::from_rgb(240, 180, 60)),
                        ),
                    };
                    match col {
                        Some(c) => ui.colored_label(c, txt),
                        None => ui.label(txt),
                    };
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let busy = matches!(
                        self.updater.state(),
                        updater::State::Checking | updater::State::Downloading(_) | updater::State::Ready(_) | updater::State::Disabled
                    );
                    if ui.add_enabled(!busy, egui::Button::new("Check for updates now")).clicked() {
                        self.updater.check_now();
                    }
                    if let updater::State::Ready(_) = self.updater.state() {
                        if ui.button("Restart now").clicked() && self.updater.restart() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if self.updater.is_paused() && ui.button("Resume automatic updates").clicked() {
                        self.settings.updates_paused = false;
                        save_settings(&self.settings);
                        self.updater.resume();
                    }
                    if ui.button("Release notes").clicked() {
                        open_url(&format!("https://github.com/{}/releases", updater::REPO));
                    }
                });
                ui.label(
                    RichText::new("MicMixer checks for updates when it starts and every few hours, and installs them itself.")
                        .small()
                        .weak(),
                );
            });
            ui.add_space(8.0);

            // ---- Other versions (rollback) ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Other versions").strong());
                    if ui.small_button("Refresh").clicked() {
                        self.updater.load_versions();
                    }
                });
                if matches!(self.updater.state(), updater::State::Disabled) {
                    ui.label(RichText::new("Not available for this copy (not an installed release).").weak());
                    return;
                }
                if !self.versions_requested {
                    self.versions_requested = true;
                    self.updater.load_versions();
                }
                match self.updater.versions() {
                    None => {
                        ui.label(RichText::new("Loading…").weak());
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e).weak());
                    }
                    Some(Ok(list)) => {
                        let newest = list.first().map(|v| v.version.clone()).unwrap_or_default();
                        let busy = matches!(self.updater.state(), updater::State::Downloading(_));
                        egui::Grid::new("versions").num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
                            for v in &list {
                                ui.label(format!("{}{}", v.version, if v.version == newest { " (newest)" } else { "" }));
                                ui.label(RichText::new(&v.date).weak());
                                if v.version == updater::VERSION {
                                    ui.label(RichText::new("installed").weak());
                                } else if ui.add_enabled(!busy, egui::Button::new("Install")).clicked() {
                                    self.install_pick = Some((v.clone(), v.version == newest));
                                }
                                ui.end_row();
                            }
                        });
                        if list.len() <= 1 {
                            ui.label(
                                RichText::new(format!(
                                    "Versions from {} on appear here as they're released.",
                                    updater::MIN_ROLLBACK
                                ))
                                .small()
                                .weak(),
                            );
                        }
                    }
                }
                ui.label(
                    RichText::new(
                        "Installing an older version pauses automatic updates so you stay on it; \
                         \"Resume automatic updates\" above brings you back to the newest.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.add_space(8.0);

            }
            // ---- What it can do ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("What MicMixer can do").strong());
                bullet(ui, "Show every app that plays sound: apps making sound on top, quiet ones below, both alphabetical.");
                if cfg!(windows) {
                    bullet(ui, "Set each app's volume (0–100%) and mute it, with live level meters.");
                    bullet(ui, "Set your microphone's level and mute it; boost it to 150% in calls.");
                } else {
                    bullet(ui, "Set each app's volume (0–150%, with a confirmation above 100%) and mute it, with live level meters.");
                    bullet(ui, "Set your microphone's level (up to 150%) and mute it, and pick which mic.");
                }
                bullet(ui, "Pause/play desktop media apps that support the system media controls (Spotify, VLC, most players).");
                bullet(ui, "With the browser extension (Brave, Chrome, Edge): show each tab that plays sound, with its own volume, pause/play and mute.");
                if cfg!(windows) {
                    bullet(ui, "Virtual mic (with the free VB-CABLE driver): send your mic plus only the apps you tick into Discord, Zoom, OBS…");
                } else {
                    bullet(ui, "Virtual mic: send your mic plus only the apps you tick into Discord, Zoom, OBS… (\"MicMixer Virtual Mic\").");
                }
                bullet(ui, "With the extension, tick individual browser tabs to send just those tabs into a call. Ticked apps and tabs are listed first.");
                bullet(ui, "Choose where each app or tab plays: Hear (your headset), Send (the call), or both. Untick Hear on a sent app to make it \"Send only\": the call hears it, you don't.");
                bullet(ui, "Start when you log in (minimized) and update itself automatically, or go back to an earlier version (Other versions above).");
            });
            ui.add_space(8.0);

            // ---- What it can't do ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("What it can't do (yet)").strong());
                bullet(ui, "Firefox tabs: per-tab control only works in Brave, Chrome and Edge.");
                bullet(ui, "Guarantee tab capture on protected players or some web games. Silence can also mean the browser could not capture the media.");
                bullet(ui, "Tab volume above 100%, or volume for sound a web page generates itself (some web games); those tabs can still be muted.");
                bullet(ui, "Deafen you in Discord: Discord has no way for other programs to do that. Muting Discord's row silences it for you.");
                bullet(ui, "Pause apps that don't support the system media controls.");
                if cfg!(windows) {
                    bullet(ui, "Guarantee \"Send only\" for apps: on some Windows versions muting an app also silences what's sent. Hover \"Windows note\" above the app list for the workaround.");
                    bullet(ui, "Boost what you hear above 100%: Windows doesn't allow it.");
                    bullet(ui, "Create a virtual mic by itself: Windows needs the VB-CABLE driver for that.");
                }
            });
            ui.add_space(8.0);

            // ---- Troubleshooting ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Troubleshooting").strong());
                ui.label(
                    RichText::new(
                        "MicMixer keeps a short activity log (log.txt; the previous run's is log-previous.txt). \
                         If something goes wrong, \"Report a problem\" lets you review and send a public GitHub issue with your \
                         version, system and the last log lines (user name and home folder removed) for you to review.",
                    )
                    .small()
                    .weak(),
                );
                ui.horizontal(|ui| {
                    if ui.button("Report a problem").clicked() {
                        let title = format!("Problem report: {} on {}", updater::VERSION, crashlog::os_description());
                        self.report = Some(ReportDraft::new(title, crashlog::report_text(None)));
                    }
                    if let Some(d) = crashlog::dir() {
                        if ui.button("Open log folder").clicked() {
                            open_url(&d.display().to_string());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            // ---- Links & legal ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui.link("Project page").clicked() {
                        open_url(&format!("https://github.com/{}", updater::REPO));
                    }
                    ui.label("·");
                    if ui.link("All versions").clicked() {
                        open_url(&format!("https://github.com/{}/releases", updater::REPO));
                    }
                    ui.label("·");
                    if ui.link("Report a problem").clicked() {
                        open_url(&format!("https://github.com/{}/issues", updater::REPO));
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Copyright © 2026 Zachsquach56").strong());
                ui.label(
                    "MicMixer is free software: you can redistribute it and/or modify it under the terms of the \
                     GNU General Public License, version 3, as published by the Free Software Foundation. \
                     It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even \
                     the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.",
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Built with open-source software including egui/eframe, libpulse-binding, windows-rs, zbus, \
                         rustls, ureq and tungstenite (MIT / Apache-2.0 / LGPL licensed). VB-CABLE is a separate \
                         product of VB-Audio Software; Spotify, Discord and other names belong to their owners.",
                    )
                    .small()
                    .weak(),
                );
            });
            ui.add_space(8.0);
        });
    }
}

/// Share of the app rows' slider width that tab rows use (the rest goes to the tab title).
const TAB_SLIDER_SHARE: f32 = 0.55;
/// Width of the "playing" badge on tab rows (app rows use the wider level meter).
const TAB_BADGE_W: f32 = 46.0;

/// A tab's display label: its title, plus " — site" only when the title doesn't already name the
/// site (e.g. "… - YouTube" on youtube.com needs no suffix).
fn tab_label(title: &str, site: &str) -> String {
    let base = site.split('.').rev().nth(1).unwrap_or(site).to_lowercase();
    let t = title.to_lowercase();
    if site.is_empty() || t.contains(&site.to_lowercase()) || (base.len() >= 3 && t.contains(&base)) {
        title.to_string()
    } else if title.is_empty() {
        site.to_string()
    } else {
        format!("{title} — {site}")
    }
}

/// Tabs don't report sound levels, only whether they're playing; show that instead of a meter.
fn tab_indicator(ui: &mut egui::Ui, width: f32, playing: bool) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 10.0), egui::Sense::hover());
    if playing {
        let p = ui.painter();
        p.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "playing",
            egui::FontId::proportional(10.0),
            Color32::from_rgb(80, 200, 120),
        );
    }
    resp.on_hover_text("Browsers report whether a tab is playing, not how loud it is.");
}

fn level_to_frac(peak: f32) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * peak.log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn meter(ui: &mut egui::Ui, level: f32, width: f32, dim: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 10.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    let f = level_to_frac(level);
    if f > 0.0 {
        let mut r = rect;
        r.set_width(rect.width() * f);
        let c = if dim {
            Color32::from_gray(110)
        } else if f > 0.95 {
            Color32::from_rgb(230, 70, 60)
        } else if f > 0.8 {
            Color32::from_rgb(230, 190, 60)
        } else {
            Color32::from_rgb(80, 200, 120)
        };
        p.rect_filled(r, 3.0, c);
    }
}

/// Mute toggle with a hand-drawn speaker icon (no emoji font needed).
fn mute_button(ui: &mut egui::Ui, muted: bool) -> egui::Response {
    let fill = if muted { Color32::from_rgb(150, 45, 45) } else { ui.visuals().widgets.inactive.weak_bg_fill };
    let resp = ui
        .add(egui::Button::new("").min_size(egui::vec2(34.0, 22.0)).fill(fill))
        .on_hover_text(if muted { "Unmute" } else { "Mute" });
    let r = resp.rect;
    let p = ui.painter();
    let c = if muted { Color32::WHITE } else { ui.visuals().widgets.inactive.fg_stroke.color };
    let stroke = egui::Stroke::new(1.6, c);
    let cx = r.center().x - 5.0;
    let cy = r.center().y;
    // Speaker body + cone.
    p.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(cx - 6.0, cy - 3.0),
            egui::pos2(cx - 3.0, cy - 3.0),
            egui::pos2(cx + 2.0, cy - 7.0),
            egui::pos2(cx + 2.0, cy + 7.0),
            egui::pos2(cx - 3.0, cy + 3.0),
            egui::pos2(cx - 6.0, cy + 3.0),
        ],
        c,
        egui::Stroke::NONE,
    ));
    if muted {
        p.line_segment([egui::pos2(cx + 5.0, cy - 4.0), egui::pos2(cx + 12.0, cy + 4.0)], stroke);
        p.line_segment([egui::pos2(cx + 5.0, cy + 4.0), egui::pos2(cx + 12.0, cy - 4.0)], stroke);
    } else {
        for (rad, a) in [(5.0f32, 0.9f32), (9.0, 0.8)] {
            let pts: Vec<egui::Pos2> = (0..=8)
                .map(|i| {
                    let t = -a + 2.0 * a * i as f32 / 8.0;
                    egui::pos2(cx + 2.0 + rad * t.cos(), cy + rad * t.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, stroke));
        }
    }
    resp
}

/// Fixed-width, left-aligned, truncating label.
fn name_label(ui: &mut egui::Ui, width: f32, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.allocate_ui_with_layout(egui::vec2(width, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

fn pct_label(ui: &mut egui::Ui, v: f32) {
    let t = RichText::new(format!("{:>3.0}%", v.round())).monospace();
    let t = if v > 100.5 { t.color(Color32::from_rgb(240, 150, 50)) } else { t };
    ui.add_sized([44.0, 18.0], egui::Label::new(t));
}

impl eframe::App for MixerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.diagnostics.tick();
        if self.last_heartbeat.elapsed() > Duration::from_secs(30) {
            self.last_heartbeat = Instant::now();
            crashlog::heartbeat();
        }
        // Runs even while minimized (the audio thread requests a repaint at least every 500 ms).
        if QUIT.load(std::sync::atomic::Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if std::mem::take(&mut self.start_minimized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        let now = Instant::now();
        // Coming back from minimized: the level meters were paused, so treat apps that are still
        // streaming as recently heard instead of letting them drop to "Quiet" for a moment.
        let prev_frame = self.last_frame;
        let was_hidden = now.duration_since(prev_frame) > Duration::from_millis(1500);
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.2);
        self.last_frame = now;
        // Meters fall back at ~24 dB per second.
        let decay = 10f32.powf(-1.2 * dt);

        // ---- Snapshot shared state ----
        let (connected, server, streams, sources, mic_name, mic_peak, vmic) = {
            let mut s = self.shared.lock().unwrap();
            s.ui_seen = Some(now);
            self.caps = s.caps.clone();
            (
                s.connected,
                s.server_name.clone(),
                s.streams.values().cloned().collect::<Vec<_>>(),
                s.sources.clone(),
                s.mic_name.clone(),
                s.mic_peak,
                s.vmic.clone(),
            )
        };

        // ---- Update app rows ----
        let mut by_app: HashMap<String, Vec<&model::StreamEntry>> = HashMap::new();
        for e in &streams {
            by_app.entry(e.app_key.clone()).or_default().push(e);
        }
        let mut new_stream_cmds: Vec<Cmd> = vec![];
        for (key, list) in &by_app {
            let first = list[0];
            let row = self.rows.entry(key.clone()).or_insert_with(|| AppRow {
                name: first.app_name.clone(),
                last_sound: None,
                approved: approved_for(first.volume),
                wanted_volume: None,
                wanted_mute: None,
                meter: 0.0,
            });
            let peak = list.iter().filter(|e| !e.corked).map(|e| e.peak).fold(0.0, f32::max);
            // Meters read audio after volume/mute, so a muted (or 0%) app looks silent. If it was
            // playing when it got silenced and its stream is still running, keep it on top so it
            // can be found and turned back up.
            let silenced_but_running = list.iter().any(|e| !e.corked && (e.muted || e.volume < 0.5))
                && list.iter().all(|e| e.corked || e.muted || e.volume < 0.5)
                && row.last_sound.is_some_and(|t| now.duration_since(t) < ACTIVE_HOLD);
            let resumed = was_hidden
                && list.iter().any(|e| !e.corked)
                // ...and it was in "Playing sound" when the window was hidden.
                && row.last_sound.is_some_and(|t| prev_frame.duration_since(t) < ACTIVE_HOLD);
            if peak > SOUND_THRESHOLD || silenced_but_running || resumed {
                row.last_sound = Some(now);
            }
            row.meter = peak.max(row.meter * decay);
            // New streams from an app the user already adjusted get the same settings.
            for e in list {
                if self.known_streams.insert(e.index) {
                    if let Some(v) = row.wanted_volume {
                        if (e.volume - v).abs() > 0.5 {
                            new_stream_cmds.push(Cmd::StreamVolume(vec![(e.index, e.channels)], v));
                        }
                    }
                    if let Some(m) = row.wanted_mute {
                        if e.muted != m {
                            new_stream_cmds.push(Cmd::StreamMute(vec![e.index], m));
                        }
                    }
                }
            }
        }
        for c in new_stream_cmds {
            self.send(c);
        }
        let live: HashSet<u32> = streams.iter().map(|e| e.index).collect();
        self.known_streams.retain(|i| live.contains(i));
        for (key, row) in self.rows.iter_mut() {
            if !by_app.contains_key(key) {
                row.meter *= decay;
            }
        }
        self.mic_meter = mic_peak.max(self.mic_meter * decay);

        // ---- Browser tabs (from the extension), attached to their browser's row ----
        let mut tabs_by_row: HashMap<String, Vec<(u32, bridge::TabEntry)>> = HashMap::new();
        let mut active_tabs: HashSet<(u32, i64)> = HashSet::new();
        let mut live_tabs: HashSet<(u32, i64)> = HashSet::new();
        for (conn, b) in self.bridge.snapshot() {
            let lname = b.name.to_lowercase();
            let token = ["brave", "edge", "opera", "chrome", "chromium"]
                .into_iter()
                .find(|t| lname.contains(t))
                .unwrap_or(lname.as_str())
                .to_string();
            // Prefer a row that currently has audio streams.
            let mut key = by_app
                .keys()
                .find(|k| k.contains(&token))
                .cloned()
                .or_else(|| self.rows.keys().find(|k| k.contains(&token)).cloned());
            if key.is_none() {
                let k = lname.clone();
                self.rows.entry(k.clone()).or_insert_with(|| AppRow {
                    name: b.name.clone(),
                    last_sound: None,
                    approved: 100.0,
                    wanted_volume: None,
                    wanted_mute: None,
                    meter: 0.0,
                });
                key = Some(k);
            }
            let key = key.expect("row key");
            for t in b.tabs {
                let id = (conn, t.id);
                live_tabs.insert(id);
                let recently = self.tab_seen.get(&id).is_some_and(|w| now.duration_since(*w) < ACTIVE_HOLD);
                // Like apps: a tab turned down to 0% stops being "audible", so keep it on top.
                if t.audible || (recently && t.volume < 0.5) {
                    self.tab_seen.insert(id, now);
                }
                if self.tab_seen.get(&id).is_some_and(|w| now.duration_since(*w) < ACTIVE_HOLD) {
                    active_tabs.insert(id);
                    if let Some(r) = self.rows.get_mut(&key) {
                        r.last_sound = Some(r.last_sound.map_or(now, |l| l.max(*self.tab_seen.get(&id).unwrap())));
                    }
                }
                tabs_by_row.entry(key.clone()).or_default().push((conn, t));
            }
        }
        self.tab_seen.retain(|k, _| live_tabs.contains(k));
        for list in tabs_by_row.values_mut() {
            // Ticked (sent to the call) first, then playing, then the rest; alphabetical in each.
            list.sort_by(|a, b| {
                let aa = active_tabs.contains(&(a.0, a.1.id));
                let ba = active_tabs.contains(&(b.0, b.1.id));
                b.1.shared
                    .cmp(&a.1.shared)
                    .then(ba.cmp(&aa))
                    .then(a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
                    .then(a.1.id.cmp(&b.1.id))
            });
        }

        let is_active = |r: &AppRow, has_streams: bool| {
            has_streams && r.last_sound.is_some_and(|t| now.duration_since(t) < ACTIVE_HOLD)
        };
        let has_audio = |k: &String| by_app.contains_key(k) || tabs_by_row.contains_key(k);
        let mut active: Vec<String> = vec![];
        let mut quiet: Vec<String> = vec![];
        for (k, r) in &self.rows {
            if is_active(r, has_audio(k)) {
                active.push(k.clone());
            } else {
                quiet.push(k.clone());
            }
        }
        // Ticked apps (or browsers with ticked tabs) first, then the rest; alphabetical in each.
        let ticked = |k: &String| {
            self.settings.shared_apps.contains(k) || tabs_by_row.get(k).is_some_and(|t| t.iter().any(|(_, t)| t.shared))
        };
        let sort = |v: &mut Vec<String>, rows: &HashMap<String, AppRow>| {
            v.sort_by(|a, b| {
                ticked(b)
                    .cmp(&ticked(a))
                    .then(rows[a].name.to_lowercase().cmp(&rows[b].name.to_lowercase()))
                    .then(a.cmp(b))
            })
        };
        sort(&mut active, &self.rows);
        sort(&mut quiet, &self.rows);

        // ---- Layout ----
        egui::CentralPanel::default().show(ui, |ui| {
            // Page switch.
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.page, Page::Mixer, RichText::new("Mixer").strong());
                ui.selectable_value(&mut self.page, Page::Diagnostics, RichText::new("Diagnostics").strong());
                ui.selectable_value(&mut self.page, Page::Settings, RichText::new("Settings & About").strong());
                self.dev.tick(ui);
                if let updater::State::Ready(v) = self.updater.state() {
                    ui.colored_label(Color32::from_rgb(90, 210, 120), RichText::new(format!("· {v} ready, restart to update")).small());
                }
            });
            ui.add_space(2.0);
            if self.page == Page::Diagnostics {
                listen::panel(ui,vmic.enabled);
                ui.collapsing("Audio recovery and default input",|ui|{
                    ui.label("Reconnect interrupts audio briefly. Re-select the input in your recording app if necessary.");
                    if ui.button("Reconnect audio").clicked(){
                        levels::MONITOR.store(false,std::sync::atomic::Ordering::Relaxed);
                        tab_audio::TAB_AUDIO.reset();
                        self.send(Cmd::Repair);
                    }
                    #[cfg(target_os="linux")]{
                        let s=self.shared.lock().unwrap();
                        let selected=s.default_source=="micmixer_mic";
                        ui.label(if selected{"MicMixer is the default input"}else{"Another device is the default input"});
                        if ui.add_enabled(!selected&&vmic.active,egui::Button::new("Set MicMixer as system default")).clicked(){self.send(Cmd::DefaultInput(false));}
                        if ui.add_enabled(s.previous_default.is_some(),egui::Button::new("Restore previous default")).clicked(){self.send(Cmd::DefaultInput(true));}
                        ui.small("This changes the system input. Restore it before exiting this session.");
                    }
                    #[cfg(windows)]
                    if ui.button("Open Windows recording devices").clicked(){let _=std::process::Command::new("control.exe").arg("mmsys.cpl,,1").spawn();}
                });
                self.diagnostics.show(ui, &self.shared, &self.bridge);
                return;
            }
            if self.page == Page::Settings {
                self.about_page(ui);
                return;
            }
            let full = ui.available_width();
            let name_w = (full * 0.26).clamp(110.0, 220.0);
            let meter_w = 70.0;
            let slider_w = (full - name_w - meter_w - 44.0 - 32.0 - 5.0 * 8.0 - 8.0).max(80.0);
            // App and tab rows also have a play/pause button.
            let row_slider_w = (slider_w - MEDIA_BTN_W - 8.0).max(60.0);

            if !connected {
                ui.colored_label(
                    Color32::from_rgb(240, 180, 60),
                    if cfg!(windows) {
                        "Connecting to Windows audio…"
                    } else {
                        "Connecting to the sound server (PulseAudio / PipeWire)…"
                    },
                );
                ui.separator();
            }

            // ---- Microphone ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Microphone").strong().size(16.0));
                    let current = sources
                        .iter()
                        .find(|s| s.name == mic_name)
                        .map(|s| s.description.clone())
                        .unwrap_or_else(|| "No microphone found".into());
                    let mut pick: Option<Option<String>> = None;
                    egui::ComboBox::from_id_salt("mic_pick")
                        .selected_text(current)
                        .width((ui.available_width() - 8.0).max(120.0))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(self.settings.preferred_mic.is_none(), "System default").clicked() {
                                pick = Some(None);
                            }
                            for s in &sources {
                                let sel = self.settings.preferred_mic.as_deref() == Some(&s.name);
                                if ui.selectable_label(sel, &s.description).clicked() {
                                    pick = Some(Some(s.name.clone()));
                                }
                            }
                        });
                    if let Some(p) = pick {
                        self.settings.preferred_mic = p.clone();
                        save_settings(&self.settings);
                        self.shared.lock().unwrap().preferred_mic = p;
                        self.mic_approved = 100.0;
                        self.send(Cmd::Reconcile);
                    }
                });
                if let Some(mic) = sources.iter().find(|s| s.name == mic_name).cloned() {
                    if self.mic_approved < approved_for(mic.volume) {
                        self.mic_approved = approved_for(mic.volume);
                    }
                    ui.horizontal(|ui| {
                        name_label(ui, name_w, "Mic level");
                        meter(ui, self.mic_meter, meter_w, mic.muted);
                        let r = self.volume_slider(ui, &Target::Mic, mic.volume, slider_w);
                        self.handle_slider(Target::Mic, "your microphone", mic.volume, r);
                        pct_label(ui, mic.volume);
                        if mute_button(ui, mic.muted).clicked() {
                            let m = !mic.muted;
                            if let Some(x) = self.shared.lock().unwrap().sources.iter_mut().find(|x| x.name == mic.name) {
                                x.muted = m;
                            }
                            self.send(Cmd::MicMute(m));
                        }
                    });
                }

                // ---- Virtual mic ----
                ui.separator();
                let mut on = vmic.enabled;
                if self.crash.as_ref().is_some_and(|c| c.safe_start) && !vmic.enabled {
                    ui.colored_label(
                        Color32::from_rgb(240, 180, 60),
                        RichText::new(
                            "Safe start: the virtual mic was turned off because the app closed unexpectedly right \
                             after starting last time. Tick it below to turn it back on.",
                        )
                        .small(),
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut on, RichText::new("Virtual mic: send my mic + the apps I tick into calls").strong())
                        .on_hover_text(format!(
                            "Mixes your mic and the apps you tick into \"{}\". Select it as the \
                             microphone in Discord, OBS, Zoom, etc.",
                            self.caps.vmic_device
                        ))
                        .changed()
                    {
                        self.settings.virtual_mic = on;
                        save_settings(&self.settings);
                        {
                            let mut s = self.shared.lock().unwrap();
                            s.vmic.enabled = on;
                            s.vmic.error = None;
                        }
                        clog!("virtual mic turned {}", if on { "on" } else { "off" });
                        if !on {
                            self.bridge.share_none();
                            levels::MONITOR.store(false,std::sync::atomic::Ordering::Relaxed);
                            tab_audio::TAB_AUDIO.reset();
                        }
                        if let Some(c) = &mut self.crash {
                            c.safe_start = false;
                        }
                        self.desk_approved = 100.0;
                        self.send(Cmd::Reconcile);
                    }
                    if vmic.enabled {
                        let (txt, col) = match (&vmic.error, vmic.active) {
                            (Some(e), _) => (format!("Error: {e}"), Color32::from_rgb(240, 90, 80)),
                            (None, true) => ("Active".to_string(), Color32::from_rgb(90, 210, 120)),
                            (None, false) => ("Starting…".to_string(), Color32::GRAY),
                        };
                        ui.colored_label(col, txt);
                    }
                });
                if let (Some(url), Some(_)) = (&self.caps.vmic_install_url, &vmic.error) {
                    if vmic.enabled {
                        ui.horizontal(|ui| {
                            ui.label("MicMixer needs the free VB-CABLE virtual audio driver for this.");
                            if ui.button("Get VB-CABLE").clicked() {
                                open_url(url);
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Install it (run VBCABLE_Setup_x64.exe as administrator), restart your PC, \
                                 then reopen MicMixer.",
                            )
                            .small()
                            .weak(),
                        );
                    }
                }
                if vmic.enabled && vmic.active {
                    levels::master(ui);
                    if let Some(_d) = vmic.desktop_stream {
                        let dv = vmic.desktop_volume;
                        if self.desk_approved < approved_for(dv) {
                            self.desk_approved = approved_for(dv);
                        }
                        ui.horizontal(|ui| {
                            name_label(ui, name_w, "Ticked apps in mix");
                            ui.add_space(meter_w + ui.spacing().item_spacing.x);
                            let r = self.volume_slider(ui, &Target::Desktop, dv, slider_w);
                            self.handle_slider(Target::Desktop, "the ticked apps in the mix", dv, r);
                            pct_label(ui, dv);
                        });
                    }
                    ui.label(
                        RichText::new(format!(
                            "Pick \"{}\" as the microphone in Discord/Zoom/OBS. Tick the box next to an \
                             app to send it into the call. Unticked apps (and anything new) only play to you.",
                            self.caps.vmic_device
                        ))
                        .small()
                        .weak(),
                    );
                }
            });

            ui.add_space(6.0);

            // ---- Apps ----
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let vmic_on = vmic.enabled;
                route_header(ui);
                let section = |ui: &mut egui::Ui, app: &mut MixerApp, title: &str, keys: &[String], dim: bool| {
                    ui.label(RichText::new(format!("{title} ({})", keys.len())).strong().size(14.0));
                    if keys.is_empty() {
                        ui.label(RichText::new("  none").weak());
                    }
                    for key in keys {
                        let list = by_app.get(key);
                        let (name, level) = {
                            let r = &app.rows[key];
                            (r.name.clone(), r.meter)
                        };
                        // Browsers: whole-browser Send also sends tabs opened later, so warn about it.
                        let browser = tabs_by_row.contains_key(key)
                            || is_browser(key)
                            || list.is_some_and(|l| l.iter().any(|e| is_browser(&e.binary)));
                        let (vol, muted, closed) = match list {
                            Some(l) => (
                                l.iter().map(|e| e.volume).fold(0.0, f32::max),
                                l.iter().all(|e| e.muted),
                                false,
                            ),
                            None => {
                                let r = &app.rows[key];
                                (r.wanted_volume.unwrap_or(100.0), r.wanted_mute.unwrap_or(false), true)
                            }
                        };
                        let count = list.map_or(0, |l| l.len());
                        ui.horizontal(|ui| {
                            let mut txt = RichText::new(&name);
                            if dim {
                                txt = txt.color(ui.visuals().weak_text_color());
                            }
                            // Hear / Send: headset only (default), both, or send only.
                            let blocked = browser && WHOLE_BROWSER_SEND_BLOCKED;
                            let send = app.settings.shared_apps.contains(key) && !blocked;
                            let send_only = send && app.settings.send_only_apps.contains(key);
                            let mut hear = !send_only;
                            let h = col_checkbox(ui, vmic_on && send, &mut hear)
                                .on_hover_text(HEAR_TIP)
                                .on_disabled_hover_text(if vmic_on {
                                    "You always hear apps that aren't sent to the call. Tick Send first to make this one Send only."
                                } else {
                                    "Turn on the virtual mic above to choose where this app plays"
                                });
                            if h.changed() {
                                app.set_send_only(key, !hear);
                            }
                            let mut on = send;
                            let cb = col_checkbox(ui, vmic_on && !blocked, &mut on)
                                .on_hover_text(if browser { BROWSER_SEND_TIP } else { SEND_TIP })
                                .on_disabled_hover_text(if blocked {
                                    BROWSER_SEND_BLOCKED_TIP
                                } else {
                                    "Turn on the virtual mic above to send apps into a call"
                                });
                            if cb.changed() {
                                if on {
                                    // The whole browser now goes to the call; don't send its tabs twice.
                                    if let Some(tabs) = tabs_by_row.get(key) {
                                        for (conn, t) in tabs.iter().filter(|(_, t)| t.shared) {
                                            app.bridge.set_tab_shared(*conn, t.id, false, true);
                                        }
                                    }
                                    app.settings.shared_apps.push(key.clone());
                                    app.settings.shared_apps.sort();
                                } else {
                                    app.settings.shared_apps.retain(|k| k != key);
                                    app.settings.send_only_apps.retain(|k| k != key);
                                }
                                save_settings(&app.settings);
                                {
                                    let mut s = app.shared.lock().unwrap();
                                    if on {
                                        s.shared_apps.insert(key.clone());
                                    } else {
                                        s.shared_apps.remove(key);
                                        s.send_only_apps.remove(key);
                                    }
                                }
                                app.send(Cmd::Reconcile);
                            }
                            let used = h.rect.width() + cb.rect.width() + 2.0 * ui.spacing().item_spacing.x;
                            let lbl = name_label(ui, (name_w - used).max(40.0), txt);
                            lbl.on_hover_text(if closed {
                                format!("{name}: no audio stream open right now. Changes apply when it plays again.")
                            } else if count > 1 {
                                format!("{name}: {count} audio streams")
                            } else {
                                name.clone()
                            });
                            meter(ui, level, meter_w, muted);
                            #[cfg(not(windows))]
                            if send && vmic_on {ui.small("Source").on_hover_text("System volume feeds both Hear and Send. Adjust those separately below.");}
                            let t = Target::App(key.clone());
                            let width=if cfg!(target_os="linux") && send && vmic_on {(row_slider_w-40.).max(60.)}else{row_slider_w};
                            let r = app.volume_slider(ui, &t, vol, width);
                            app.handle_slider(t, &name, vol, r);
                            pct_label(ui, vol);
                            // Play/pause through the system media controls, if this app supports them.
                            let pids: Vec<u32> = list.map(|l| l.iter().map(|e| e.pid).filter(|p| *p != 0).collect()).unwrap_or_default();
                            let mut names = vec![key.clone()];
                            names.extend(list.into_iter().flatten().map(|e| e.binary.clone()).filter(|b| !b.is_empty()));
                            // Browsers with per-tab rows use those instead: the browser-wide
                            // control only follows one of its tabs.
                            let player = if tabs_by_row.contains_key(key) { None } else { app.media.find(&pids, &names) };
                            match player {
                                Some(p) => {
                                    if play_pause_button(ui, p.playing, true) {
                                        app.media.toggle(&p.id);
                                    }
                                }
                                None => {
                                    ui.add_space(MEDIA_BTN_W + ui.spacing().item_spacing.x);
                                }
                            }
                            // Windows "send only" works by muting the app there; the button would undo it.
                            let lock_mute = cfg!(windows) && send_only && vmic_on;
                            let mute_resp = ui
                                .add_enabled_ui(!lock_mute, |ui| mute_button(ui, muted))
                                .inner
                                .on_disabled_hover_text("Send only: muted for you, still sent to the call. Untick Send to stop sending it.");
                            if mute_resp.clicked() {
                                let m = !muted;
                                let idx: Vec<u32> = list.map(|l| l.iter().map(|e| e.index).collect()).unwrap_or_default();
                                {
                                    let mut s = app.shared.lock().unwrap();
                                    for i in &idx {
                                        if let Some(e) = s.streams.get_mut(i) {
                                            e.muted = m;
                                        }
                                    }
                                }
                                if let Some(r) = app.rows.get_mut(key) {
                                    r.wanted_mute = Some(m);
                                }
                                if !idx.is_empty() {
                                    app.send(Cmd::StreamMute(idx, m));
                                }
                            }
                        });
                        if vmic_on && app.settings.shared_apps.contains(key) {
                            #[cfg(not(windows))]
                            if !app.settings.send_only_apps.contains(key){
                                let local=format!("hear:{key}");
                                if let Some(value)=levels::row(ui,&local,"Hear"){
                                    app.settings.sends.insert(local,value);
                                    save_settings(&app.settings);
                                }
                            }
                            if let Some(value)=levels::row(ui,key,"Send"){
                                app.settings.sends.insert(key.clone(),value);
                                save_settings(&app.settings);
                            }
                        }
                        if browser && !WHOLE_BROWSER_SEND_BLOCKED && vmic_on && app.settings.shared_apps.contains(key) {
                            ui.horizontal(|ui| {
                                ui.add_space(2.0 * COL_W + 2.0 * ui.spacing().item_spacing.x);
                                ui.colored_label(
                                    Color32::from_rgb(240, 160, 60),
                                    RichText::new("Sending every tab in this browser, including new ones you open.").small(),
                                )
                                .on_hover_text(BROWSER_SEND_TIP);
                            });
                        }
                        if let Some(tabs) = tabs_by_row.get(key) {
                            for (conn, t) in tabs {
                                let playing = active_tabs.contains(&(*conn, t.id));
                                ui.horizontal(|ui| {
                                    // Per-tab Hear / Send. Ticking the whole browser already sends every
                                    // tab, so the tab boxes show the browser's choice and are locked then.
                                    let browser_ticked = app.settings.shared_apps.contains(key);
                                    let browser_send_only = browser_ticked && app.settings.send_only_apps.contains(key);
                                    let mut hear = if browser_ticked { !browser_send_only } else { !t.shared || t.hear };
                                    let h = col_checkbox(ui, vmic_on && !browser_ticked && t.shared, &mut hear)
                                        .on_hover_text(HEAR_TIP)
                                        .on_disabled_hover_text(if browser_ticked {
                                            "The whole browser is being sent; change it on the browser's row"
                                        } else if vmic_on {
                                            "You always hear tabs that aren't sent to the call. Tick Send first to make this one Send only."
                                        } else {
                                            "Turn on the virtual mic above to choose where this tab plays"
                                        });
                                    if h.changed() {
                                        app.bridge.set_tab_shared(*conn, t.id, true, hear);
                                    }
                                    let mut on = t.shared || browser_ticked;
                                    let cb = col_checkbox(ui, vmic_on && !browser_ticked, &mut on)
                                        .on_hover_text(SEND_TIP)
                                        .on_disabled_hover_text(if browser_ticked {
                                            "The whole browser is being sent; untick it to choose tabs"
                                        } else {
                                            "Turn on the virtual mic above to send tabs into a call"
                                        });
                                    if cb.changed() {
                                        app.bridge.set_tab_shared(*conn, t.id, on, true);
                                    }
                                    let indent = 8.0;
                                    ui.add_space(indent);
                                    let indent = indent
                                        + h.rect.width()
                                        + cb.rect.width()
                                        + 3.0 * ui.spacing().item_spacing.x;
                                    let label = tab_label(&t.title, &t.site);
                                    let mut txt = RichText::new(label.clone()).size(12.5);
                                    if !playing {
                                        txt = txt.color(ui.visuals().weak_text_color());
                                    }
                                    // Tab rows give the title more room: a shorter volume slider and a
                                    // narrower "playing" badge. The row's total width is unchanged, so the
                                    // %, pause and mute buttons still line up with the app rows.
                                    let tab_slider_w = (row_slider_w * TAB_SLIDER_SHARE).max(60.0);
                                    let extra = (row_slider_w - tab_slider_w) + (meter_w - TAB_BADGE_W);
                                    // (+ one spacing: makes the row exactly as wide as an app row.)
                                    let title_w = (name_w - indent + ui.spacing().item_spacing.x + extra).max(40.0);
                                    let site = if t.site.is_empty() { String::new() } else { format!("\n{}", t.site) };
                                    let focus=app.bridge.can_focus(*conn);
                                    if ui.add_enabled(focus,egui::Button::new("↗").small()).on_disabled_hover_text("Requires extension 0.8.1 or newer").on_hover_text("Show browser tab").clicked(){app.bridge.focus(*conn,t.id);}
                                    let title_response=name_label(ui, (title_w-30.).max(12.), txt).interact(egui::Sense::click());title_response.context_menu(|ui|{if ui.add_enabled(focus,egui::Button::new("Show browser tab")).clicked(){app.bridge.focus(*conn,t.id);ui.close();}});
                                    title_response
                                        .on_hover_text(format!("{}{site}\nTab in {}", t.title, app.rows[key].name));
                                    tab_indicator(ui, TAB_BADGE_W, t.audible && !t.muted);
                                    let tg = Target::Tab(*conn, t.id);
                                    let r = app.volume_slider(ui, &tg, t.volume, tab_slider_w);
                                    app.handle_slider(tg, &label, t.volume, r);
                                    pct_label(ui, t.volume);
                                    // Paused tabs show "play"; anything else shows "pause".
                                    if play_pause_button(ui, !t.paused, t.paused || t.audible) {
                                        app.bridge.set_tab_paused(*conn, t.id, !t.paused);
                                    }
                                    // A "send only" tab is muted here on purpose; untick Send to stop it.
                                    let send_only_tab = t.shared && !t.hear;
                                    ui.add_enabled_ui(!send_only_tab, |ui| {
                                        if mute_button(ui, t.muted)
                                            .on_disabled_hover_text("Send only: muted for you, still sent to the call. Untick Send to stop sending it.")
                                            .clicked()
                                        {
                                            app.bridge.set_tab_mute(*conn, t.id, !t.muted);
                                        }
                                    });
                                });
                                if t.shared && vmic_on && !app.settings.shared_apps.contains(key){
                                    let k=format!("tab:{conn}:{}",t.id);
                                    ui.push_id(&k,|ui|{levels::row(ui,&k,"Tab send");});
                                }
                            }
                        }
                    }
                };
                section(ui, self, "Playing sound", &active, false);
                ui.add_space(8.0);
                section(ui, self, "Quiet", &quiet, true);
                if self.rows.is_empty() && connected {
                    ui.add_space(8.0);
                    ui.label(RichText::new("No apps have opened audio yet. Play something and it will show up here.").weak());
                }
            });

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.horizontal(|ui| {
                    if connected && !server.is_empty() {
                        ui.label(RichText::new(format!("Connected to {server}")).small().weak());
                    }
                    let n = self.bridge.versions().len();
                    if n > 0 {
                        ui.label(RichText::new("· Tab control connected").small().weak());
                    } else if !self.bridge.listening.load(std::sync::atomic::Ordering::Relaxed) {
                        ui.label(RichText::new("· Tab control unavailable (port in use)").small().weak());
                    }
                    if ui.small_button("Browser tab control").clicked() {
                        self.ext_help = true;
                    }
                    if let Some(c) = &mut self.crash {
                        if !c.open
                            && ui
                                .small_button("Report last crash")
                                .on_hover_text("The last run didn't close normally. Click to review and send a report.")
                                .clicked()
                        {
                            c.open = true;
                        }
                    }
                    if self.menu_missing && !self.menu_prompt {
                        if ui.small_button("Install").on_hover_text("Move MicMixer to Applications and add it to the Menu").clicked() {
                            self.menu_prompt = true;
                        }
                    }
                    if !developer::DEV && autostart::available() {
                        let mut on = self.autostart_on;
                        if ui.checkbox(&mut on, RichText::new("Start when I log in").small()).changed() {
                            match autostart::set(on) {
                                Ok(()) => self.autostart_on = on,
                                Err(e) => self.menu_msg = Some((false, format!("Couldn't change startup: {e}"))),
                            }
                        }
                    }
                });
                // Updates.
                match self.updater.state() {
                    updater::State::Downloading(v) => {
                        ui.label(RichText::new(format!("Downloading MicMixer {v}…")).small().weak());
                    }
                    updater::State::Ready(v) => {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                Color32::from_rgb(90, 210, 120),
                                RichText::new(format!("MicMixer {v} is installed.")).small(),
                            );
                            if ui.small_button("Restart now").clicked() && self.updater.restart() {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    updater::State::Failed(e) => {
                        ui.label(RichText::new(e).small().weak()).on_hover_text("MicMixer checks again in a few hours.");
                    }
                    _ => {}
                }
                if let Some(old) = self.outdated_extension() {
                    ui.colored_label(
                        Color32::from_rgb(240, 180, 60),
                        RichText::new(format!(
                            "Your tab control extension ({old}) is out of date. Click \"Browser tab control\" to update it."
                        ))
                        .small(),
                    );
                }
                if let Some((ok, msg)) = &self.menu_msg {
                    let c = if *ok { Color32::from_rgb(90, 210, 120) } else { Color32::from_rgb(240, 90, 80) };
                    ui.colored_label(c, RichText::new(msg).small());
                }
            });
        });

        self.boost_dialog(&ctx);
        self.menu_dialog(&ctx);
        self.ext_dialog(&ctx);
        self.install_dialog(&ctx);
        self.crash_dialog(&ctx);
        self.report_dialog(&ctx);
        self.diagnostics.frame();
        if self.backend.as_ref().is_some_and(|thread| !thread.is_finished()) { developer::ready(); }
        if !developer::DEV { self.reload_outdated_extensions(); }
        // Animate meters at 20 fps only while something is moving; otherwise just check once a
        // second (changes from the audio system trigger an immediate redraw anyway).
        let moving = self.mic_meter > 0.0005 || self.rows.values().any(|r| r.meter > 0.0005);
        ctx.request_repaint_after(Duration::from_millis(if moving { 50 } else { 1000 }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crashlog::clean_exit();
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(h) = self.backend.take() {
            // The backend removes the virtual mic modules before exiting; give it a moment.
            let deadline = Instant::now() + Duration::from_secs(2);
            while !h.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

impl ReportDraft {
    fn new(title: String, body: String) -> Self {
        Self { title, body, pending: None, result: None }
    }
}

fn submit_relay_report(title: &str, body: &str) -> Result<String, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier).build())
        .timeout_global(Some(Duration::from_secs(25)))
        .build().into();
    let payload = serde_json::json!({"title": title, "body": body, "consent": true}).to_string();
    let mut response = agent.post("https://micmixer-crash-relay.nullarc500-cloudflare.workers.dev/report")
        .header("Content-Type", "application/json")
        .send(payload.as_bytes())
        .map_err(|_| "Could not confirm submission. Wait before retrying, or use manual reporting.".to_string())?;
    let raw = response.body_mut().read_to_string().map_err(|_| "Could not read relay response.".to_string())?;
    relay_response(&raw)
}

fn relay_response(raw: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|_| "Invalid relay response.".to_string())?;
    if value["success"].as_bool() != Some(true) {
        return Err("Relay did not confirm submission. Wait before retrying.".into());
    }
    let number = value["issue_number"].as_u64().ok_or("Relay did not return an issue number.")?;
    let duplicate = value["duplicate"].as_bool().unwrap_or(false);
    Ok(if duplicate { format!("Report already recorded as GitHub issue #{number}.") }
        else { format!("Report sent successfully as GitHub issue #{number}.") })
}

/// Copies the full report to the clipboard, saves it as crash-report.txt in the log folder and
/// opens a pre-filled GitHub issue (short enough for any browser) where it can be pasted.
fn send_report(ctx: &egui::Context, title: &str, text: &str) {
    ctx.copy_text(text.to_string());
    crashlog::save_report(text);
    open_url(&crashlog::report_url(title, text));
}

fn open_url(url: &str) {
    // ShellExecute hands URLs to the default browser and folders to Explorer. (Passing a long
    // URL to explorer.exe makes it silently open the Documents folder instead.)
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};
        let r = ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
        if (r.0 as isize) <= 32 {
            clog!("open_url failed ({}) for {}", r.0 as isize, url.chars().take(80).collect::<String>());
        }
    }
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn main() -> eframe::Result {
    if developer::DEV && std::env::var_os("MICMIXER_SUPERVISED").is_none(){
        return eframe::run_native("MicMixer version manager",eframe::NativeOptions{
            viewport:egui::ViewportBuilder::default().with_inner_size([640.,520.]),
            ..Default::default()
        },Box::new(|_|Ok(Box::new(developer::Manager::new()))));
    }
    let start = Instant::now();
    let Some(_session) = developer::enter() else {return Ok(())};
    crashlog::init();
    #[cfg(unix)]
    unsafe {
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(sig, on_signal as *const () as libc::sighandler_t);
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("MicMixer {}", updater::VERSION))
            .with_app_id("micmixer")
            .with_inner_size([640.0, 620.0])
            .with_min_inner_size([460.0, 360.0])
            .with_icon(egui::IconData {
                rgba: include_bytes!("../packaging/icon-128.rgba").to_vec(),
                width: 128,
                height: 128,
            }),
        ..Default::default()
    };
    eframe::run_native("MicMixer", options, Box::new(move |cc| Ok(Box::new(MixerApp::new(cc, start)))))
}

#[cfg(test)]
mod tests {
    use super::tab_label;

    #[test]
    fn tab_label_drops_site_already_in_title() {
        assert_eq!(tab_label("lofi hip hop radio - YouTube", "youtube.com"), "lofi hip hop radio - YouTube");
        assert_eq!(tab_label("Top hits - YouTube Music", "music.youtube.com"), "Top hits - YouTube Music");
        assert_eq!(tab_label("#general | Server - Discord", "discord.com"), "#general | Server - Discord");
    }

    #[test]
    fn tab_label_keeps_site_when_title_doesnt_say_it() {
        assert_eq!(tab_label("Cat video", "x.com"), "Cat video — x.com");
        assert_eq!(tab_label("Now Playing", "pandora.com"), "Now Playing — pandora.com");
        assert_eq!(tab_label("", "example.com"), "example.com");
        assert_eq!(tab_label("Local page", ""), "Local page");
    }
}
