//! Data shared between the UI thread and the platform audio backend (PulseAudio/PipeWire on
//! Linux, WASAPI on Windows).

// Some fields are only used by one platform's backend.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};

/// Platform differences the UI needs to know about.
#[derive(Clone, Debug)]
pub struct Caps {
    /// Highest volume for app sliders (Windows can't go above 100% for what you hear).
    pub app_max: f32,
    pub mic_max: f32,
    /// Highest level for "ticked apps in mix".
    pub mix_max: f32,
    /// The input device name to pick in Discord/Zoom/OBS.
    pub vmic_device: String,
    /// Where to get the virtual cable driver, if one is required and missing.
    pub vmic_install_url: Option<String>,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            app_max: 150.0,
            mic_max: 150.0,
            mix_max: 150.0,
            vmic_device: "MicMixer Virtual Mic".into(),
            vmic_install_url: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StreamEntry {
    pub index: u32,
    pub app_key: String,
    pub app_name: String,
    pub sink: u32,
    pub channels: u8,
    pub volume: f32,
    pub muted: bool,
    pub corked: bool,
    pub peak: f32,
    /// Process id and lower-case program name (used to match media players to apps).
    pub pid: u32,
    pub binary: String,
}

#[derive(Clone, Debug)]
pub struct SourceEntry {
    pub name: String,
    pub description: String,
    pub channels: u8,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VmicStatus {
    /// What the user asked for.
    pub enabled: bool,
    /// Whether the virtual mic currently exists.
    pub active: bool,
    pub error: Option<String>,
    /// The loopback stream that feeds desktop audio into the mix.
    pub desktop_stream: Option<(u32, u8)>,
    pub desktop_volume: f32,
}

#[derive(Default)]
pub struct Shared {
    pub readers:Option<u32>,
    pub endpoint:Option<u32>,
    pub previous_default:Option<String>,
    /// Last time the UI drew a frame. When it's stale the window is minimized/hidden, and the
    /// backends stop the level meters to save CPU.
    pub ui_seen: Option<std::time::Instant>,
    /// What this platform's backend can do; filled in by the backend at startup.
    pub caps: Caps,
    pub connected: bool,
    pub server_name: String,
    pub streams: HashMap<u32, StreamEntry>,
    pub sources: Vec<SourceEntry>,
    pub default_source: String,
    pub default_sink: String,
    /// Mic the user picked (None = follow system default).
    pub preferred_mic: Option<String>,
    /// App keys whose audio goes into the virtual mic.
    pub shared_apps: HashSet<String>,
    /// Of those, the ones you don't hear yourself ("send only").
    pub send_only_apps: HashSet<String>,
    /// Mic actually being controlled.
    pub mic_name: String,
    pub mic_peak: f32,
    pub vmic: VmicStatus,
}

impl Shared {
    /// True while the window is minimized/hidden (no frame for a while).
    pub fn ui_hidden(&self) -> bool {
        self.ui_seen.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(1500))
    }

    pub fn mic(&self) -> Option<&SourceEntry> {
        self.sources.iter().find(|s| s.name == self.mic_name)
    }
}

pub enum Cmd {
    StreamVolume(Vec<(u32, u8)>, f32),
    StreamMute(Vec<u32>, bool),
    MicVolume(f32),
    MicMute(bool),
    DesktopMixVolume(f32),
    /// Changes are picked up from `Shared` (preferred_mic / vmic.enabled); this just wakes reconciliation.
    Reconcile,
    Repair,
    #[cfg(target_os="linux")]
    DefaultInput(bool),
    Shutdown,
}

