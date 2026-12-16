//! Windows audio backend (WASAPI).
//!
//! * Per-app volume/mute/meters come from Windows audio sessions (what the Volume Mixer shows).
//! * The virtual mic: a mixer thread captures the chosen mic plus *only the ticked apps*
//!   (per-process loopback capture, Windows 10 2004+), mixes them and plays the result into the
//!   free VB-CABLE driver ("CABLE Input"). Call apps then use "CABLE Output" as their mic.
//!   Apps are never rerouted, so they keep playing to the user's speakers unchanged.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::*;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SetEvent, WaitForSingleObject,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows_core::{HRESULT, Interface, PCWSTR, PWSTR, implement};

const VBCABLE_URL: &str = "https://vb-audio.com/Cable/";
/// Mixer format. AUTOCONVERTPCM makes Windows convert every device to/from this.
const RATE: u32 = 48_000;
const CH: usize = 2;
const STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
const STREAMFLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
const STREAMFLAGS_SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
const STREAMFLAGS_AUTOCONVERTPCM: u32 = 0x8000_0000;
const BUFFERFLAGS_SILENT: u32 = 0x2;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// 100 ns units.
const BUFFER_HNS: i64 = 1_000_000; // 100 ms

fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

fn friendly_name(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else { return String::new() };
        let Ok(mut pv) = store.GetValue(&PKEY_Device_FriendlyName) else { return String::new() };
        let p = pv.Anonymous.Anonymous.Anonymous.pwszVal;
        let s = if p.is_null() { String::new() } else { p.to_string().unwrap_or_default() };
        let _ = PropVariantClear(&mut pv);
        s
    }
}

fn device_id(dev: &IMMDevice) -> String {
    unsafe { dev.GetId().map(take_pwstr).unwrap_or_default() }
}

fn is_cable_input(name: &str) -> bool {
    name.to_lowercase().contains("cable input")
}

fn is_cable_output(name: &str) -> bool {
    name.to_lowercase().contains("cable output")
}

fn pcm16_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 1, // WAVE_FORMAT_PCM
        nChannels: CH as u16,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * (CH as u32) * 2,
        nBlockAlign: (CH as u16) * 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

fn float_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CH as u16,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * (CH as u32) * 4,
        nBlockAlign: (CH as u16) * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

// ---------------------------------------------------------------------------------------------
// App names

/// ("Firefox", "firefox"): a friendly name from the exe's version info (else the exe name), and
/// the lower-case exe name.
fn process_name(pid: u32) -> Option<(String, String)> {
    if pid == 0 {
        return Some(("System sounds".into(), String::new()));
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        let desc = file_description(&buf[..=len as usize]).filter(|d| {
            let l = d.to_lowercase();
            !d.trim().is_empty() && l.len() < 48 && !l.contains("helper") && !l.contains("host process")
        });
        let binary = stem.to_lowercase();
        let name = desc.unwrap_or(stem);
        let mut c = name.chars();
        let name = match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => name,
        };
        Some((name, binary))
    }
}

fn file_description(path_nul: &[u16]) -> Option<String> {
    unsafe {
        let p = PCWSTR(path_nul.as_ptr());
        let size = GetFileVersionInfoSizeW(p, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(p, None, size, data.as_mut_ptr() as *mut _).ok()?;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let tr: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut langs: Vec<(u16, u16)> = vec![];
        if VerQueryValueW(data.as_ptr() as *const _, PCWSTR(tr.as_ptr()), &mut ptr, &mut len).as_bool() && len >= 4 {
            let pairs = std::slice::from_raw_parts(ptr as *const u16, (len / 2) as usize);
            for c in pairs.chunks_exact(2) {
                langs.push((c[0], c[1]));
            }
        }
        langs.push((0x0409, 0x04b0));
        langs.push((0x0409, 0x04e4));
        for (lang, cp) in langs {
            let key: Vec<u16> = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription\0").encode_utf16().collect();
            if VerQueryValueW(data.as_ptr() as *const _, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() && len > 1 {
                let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
                let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------------------------
// Control thread

struct Session {
    id: u32,
    pid: u32,
    ctl: IAudioSessionControl2,
    vol: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
    /// Cached (volume %, muted, active); refreshed a few times a second, not every tick.
    state: (f32, bool, bool),
}

struct MicDev {
    id: String,
    vol: IAudioEndpointVolume,
    meter: Option<IAudioMeterInformation>,
}

pub fn run(shared: Arc<Mutex<Shared>>, rx: Receiver<Cmd>, repaint: impl Fn() + Clone + 'static) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        timeBeginPeriod(1);
    }
    {
        let mut s = shared.lock().unwrap();
        s.caps = Caps {
            app_max: 100.0,
            mic_max: 100.0,
            mix_max: 150.0,
            vmic_device: "CABLE Output (VB-Audio Virtual Cable)".into(),
            vmic_install_url: Some(VBCABLE_URL.into()),
        };
        s.server_name = "Windows audio".into();
    }
    let enumerator: IMMDeviceEnumerator = match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
        Ok(e) => e,
        Err(_) => return,
    };
    let me = unsafe { GetCurrentProcessId() };

    let mut sessions: HashMap<String, Session> = HashMap::new();
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut next_id = 1u32;
    let mut names: HashMap<u32, (String, String)> = HashMap::new();
    let mut managers: Vec<IAudioSessionManager2> = vec![];
    let mut mic: Option<MicDev> = None;
    let mut cable_input: Option<String> = None;
    let mut mic_boost = 1.0f32;
    let mixer = Mixer::new();

    let mut last_devices = Instant::now() - Duration::from_secs(60);
    let mut last_sessions = Instant::now() - Duration::from_secs(60);
    let mut last_repaint = Instant::now();
    // Volume/mute/state are read 4x a second (or right after a command); peaks every tick.
    let mut last_slow = Instant::now() - Duration::from_secs(1);
    let mut mic_cache: (f32, bool) = (100.0, false);
    // Sessions we muted for "send only" (the copy for the call keeps going); we unmute only these.
    let mut send_only_muted: HashSet<u32> = HashSet::new();
    let mut last_logged: (bool, bool, Option<String>, Vec<u32>) = (false, false, None, vec![]);

    loop {
        // ---- Commands ----
        loop {
            match rx.try_recv() {
                Ok(Cmd::Shutdown) | Err(TryRecvError::Disconnected) => {
                    mixer.stop();
                    // Give "send only" apps their sound back.
                    for s in sessions.values().filter(|s| send_only_muted.contains(&s.id)) {
                        let _ = unsafe { s.vol.SetMute(false, std::ptr::null()) };
                    }
                    return;
                }
                Ok(cmd) => unsafe {
                    last_slow = Instant::now() - Duration::from_secs(1);
                    match cmd {
                        Cmd::StreamVolume(list, pct) => {
                            for s in sessions.values().filter(|s| list.iter().any(|(i, _)| *i == s.id)) {
                                let _ = s.vol.SetMasterVolume((pct / 100.0).clamp(0.0, 1.0), std::ptr::null());
                            }
                        }
                        Cmd::StreamMute(list, m) => {
                            for s in sessions.values().filter(|s| list.contains(&s.id)) {
                                let _ = s.vol.SetMute(m, std::ptr::null());
                            }
                        }
                        Cmd::MicVolume(pct) => {
                            if let Some(m) = &mic {
                                let (level, boost) = if pct <= 100.0 { (pct / 100.0, 1.0) } else { (1.0, pct / 100.0) };
                                mic_boost = boost;
                                let _ = m.vol.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
                            }
                        }
                        Cmd::MicMute(m) => {
                            if let Some(d) = &mic {
                                let _ = d.vol.SetMute(m, std::ptr::null());
                            }
                        }
                        Cmd::DesktopMixVolume(pct) => mixer.set_apps_gain(pct / 100.0),
                        Cmd::Repair=>{
                            mixer.stop();
                            last_devices=Instant::now()-Duration::from_secs(60);
                        }
                        Cmd::Reconcile => last_devices = Instant::now() - Duration::from_secs(60),
                        Cmd::Shutdown => {}
                    }
                },
                Err(TryRecvError::Empty) => break,
            }
        }

        // ---- Devices (every 2 s or when asked) ----
        if last_devices.elapsed() > Duration::from_secs(2) {
            last_devices = Instant::now();
            managers.clear();
            cable_input = None;
            shared.lock().unwrap().readers=None;
            unsafe {
                if let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                    for i in 0..coll.GetCount().unwrap_or(0) {
                        let Ok(dev) = coll.Item(i) else { continue };
                        if is_cable_input(&friendly_name(&dev)) {
                            cable_input = Some(device_id(&dev));
                        }
                        if let Ok(m) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                            managers.push(m);
                        }
                    }
                }
                let mut sources = vec![];
                if let Ok(coll) = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
                    for i in 0..coll.GetCount().unwrap_or(0) {
                        let Ok(dev) = coll.Item(i) else { continue };
                        let name = friendly_name(&dev);
                        if is_cable_output(&name) {
                            if let Ok(manager)=dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL,None){
                                if let Ok(list)=manager.GetSessionEnumerator(){
                                    if let Ok(n)=list.GetCount(){
                                        let count=(0..n).filter(|&j|list.GetSession(j).and_then(|c|c.GetState()).is_ok_and(|st|st==AudioSessionStateActive)).count();
                                        shared.lock().unwrap().readers=Some(count as u32);
                                    }
                                }
                            }
                            continue;
                        }
                        sources.push((device_id(&dev), name));
                    }
                }
                let default_mic = enumerator
                    .GetDefaultAudioEndpoint(eCapture, eConsole)
                    .map(|d| device_id(&d))
                    .unwrap_or_default();
                let (preferred, vmic_on) = {
                    let s = shared.lock().unwrap();
                    (s.preferred_mic.clone(), s.vmic.enabled)
                };
                let exists = |n: &str| sources.iter().any(|(id, _)| id == n);
                let chosen = match preferred {
                    Some(p) if exists(&p) => p,
                    _ if exists(&default_mic) => default_mic.clone(),
                    _ => sources.first().map(|s| s.0.clone()).unwrap_or_default(),
                };
                if mic.as_ref().map(|m| m.id.as_str()) != Some(chosen.as_str()) {
                    mic = None;
                    mic_boost = 1.0;
                    if !chosen.is_empty() {
                        let wide: Vec<u16> = chosen.encode_utf16().chain(Some(0)).collect();
                        if let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) {
                            if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                                let meter = dev.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok();
                                mic = Some(MicDev { id: chosen.clone(), vol, meter });
                            }
                        }
                    }
                }
                if !vmic_on {
                    mic_boost = 1.0;
                }
                let mut s = shared.lock().unwrap();
                s.connected = true;
                s.default_source = default_mic;
                s.mic_name = chosen;
                s.caps.mic_max = if vmic_on { 150.0 } else { 100.0 };
                let old: HashMap<String, (f32, bool)> =
                    s.sources.iter().map(|x| (x.name.clone(), (x.volume, x.muted))).collect();
                s.sources = sources
                    .into_iter()
                    .map(|(id, name)| {
                        let (volume, muted) = old.get(&id).copied().unwrap_or((100.0, false));
                        SourceEntry { name: id, description: name, channels: 2, volume, muted }
                    })
                    .collect();
                s.sources.sort_by_key(|a| a.description.to_lowercase());
            }
        }

        // ---- Sessions (every 500 ms) ----
        if last_sessions.elapsed() > Duration::from_millis(500) {
            last_sessions = Instant::now();
            let mut seen = HashSet::new();
            unsafe {
                for m in &managers {
                    let Ok(en) = m.GetSessionEnumerator() else { continue };
                    for i in 0..en.GetCount().unwrap_or(0) {
                        let Ok(ctl) = en.GetSession(i) else { continue };
                        let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                        if ctl2.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                            continue;
                        }
                        let pid = ctl2.GetProcessId().unwrap_or(0);
                        if pid == me {
                            continue;
                        }
                        let key = ctl2.GetSessionInstanceIdentifier().map(take_pwstr).unwrap_or_default();
                        if key.is_empty() {
                            continue;
                        }
                        seen.insert(key.clone());
                        if sessions.contains_key(&key) {
                            continue;
                        }
                        let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else { continue };
                        let meter = ctl.cast::<IAudioMeterInformation>().ok();
                        let id = *ids.entry(key.clone()).or_insert_with(|| {
                            next_id += 1;
                            next_id
                        });
                        names.entry(pid).or_insert_with(|| process_name(pid).unwrap_or_else(|| (format!("App {pid}"), String::new())));
                        sessions.insert(key, Session { id, pid, ctl: ctl2, vol, meter, state: (100.0, false, false) });
                        last_slow = Instant::now() - Duration::from_secs(1);
                    }
                }
            }
            sessions.retain(|k, _| seen.contains(k));
            ids.retain(|k, _| seen.contains(k));
            let live_pids: HashSet<u32> = sessions.values().map(|s| s.pid).collect();
            names.retain(|p, _| live_pids.contains(p));
        }

        // ---- Poll: meters 25x a second while the window is visible; volume/mute/state 4x ----
        let (vmic_on, shared_apps, send_only_apps, hidden) = {
            let s = shared.lock().unwrap();
            (s.vmic.enabled, s.shared_apps.clone(), s.send_only_apps.clone(), s.ui_hidden())
        };
        // "Send only": mute the app in Windows; its per-process copy for the call keeps going
        // (if a Windows version mutes that copy too, the UI's Windows note explains the fix).
        let cable_ok = cable_input.is_some();
        for s in sessions.values_mut() {
            let key = names.get(&s.pid).map(|n| n.0.to_lowercase()).unwrap_or_default();
            let want = vmic_on && cable_ok && s.pid != 0 && shared_apps.contains(&key) && send_only_apps.contains(&key);
            let have = send_only_muted.contains(&s.id);
            if want != have {
                let _ = unsafe { s.vol.SetMute(want, std::ptr::null()) };
                if want {
                    send_only_muted.insert(s.id);
                } else {
                    send_only_muted.remove(&s.id);
                }
                s.state.1 = want;
            }
        }
        let live_ids: HashSet<u32> = sessions.values().map(|s| s.id).collect();
        send_only_muted.retain(|id| live_ids.contains(id));
        let slow = last_slow.elapsed() >= Duration::from_millis(250);
        if slow {
            last_slow = Instant::now();
            unsafe {
                for s in sessions.values_mut() {
                    s.state = (
                        s.vol.GetMasterVolume().unwrap_or(1.0) * 100.0,
                        s.vol.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                        s.ctl.GetState().map(|st| st == AudioSessionStateActive).unwrap_or(false),
                    );
                }
                if let Some(m) = &mic {
                    mic_cache = (
                        m.vol.GetMasterVolumeLevelScalar().unwrap_or(1.0) * 100.0,
                        m.vol.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                    );
                }
            }
        }
        let mut streams = HashMap::new();
        let mut app_keys=HashMap::new();
        let mut pids_to_share: Vec<u32> = vec![];
        unsafe {
            for s in sessions.values() {
                let (name, binary) = names.get(&s.pid).cloned().unwrap_or_else(|| ("Unknown app".into(), String::new()));
                let key = name.to_lowercase();
                // Whole-browser capture crashes on Windows (issue #14), so browsers are never captured
                // as a whole here; their tabs are sent through the extension instead.
                let browser = crate::is_browser(&key) || crate::is_browser(&binary);
                if vmic_on && s.pid != 0 && !browser && shared_apps.contains(&key) && !pids_to_share.contains(&s.pid) {
                    pids_to_share.push(s.pid);
                    app_keys.insert(s.pid,key.clone());
                }
                let (volume, muted, active) = s.state;
                // No meters while the window is hidden: nobody sees them.
                let peak = if hidden { 0.0 } else { s.meter.as_ref().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.0) };
                streams.insert(
                    s.id,
                    StreamEntry {
                        index: s.id,
                        app_key: key,
                        app_name: name,
                        sink: 0,
                        channels: 2,
                        volume,
                        muted,
                        corked: !active,
                        peak,
                        pid: s.pid,
                        binary,
                    },
                );
            }
        }
        let mic_state = mic.as_ref().map(|m| unsafe {
            let (level, muted) = mic_cache;
            let peak = if hidden { 0.0 } else { m.meter.as_ref().and_then(|x| x.GetPeakValue().ok()).unwrap_or(0.0) };
            (if level >= 99.5 { 100.0 * mic_boost } else { level }, muted, peak)
        });

        // ---- Virtual mic ----
        // Activity log (only when something changes).
        let log_state = (vmic_on, cable_input.is_some(), mic.as_ref().map(|m| m.id.clone()), {
            let mut p = pids_to_share.clone();
            p.sort();
            p
        });
        if log_state != last_logged {
            let apps: Vec<String> = log_state
                .3
                .iter()
                .map(|pid| format!("{} (pid {pid})", names.get(pid).map(|n| n.0.as_str()).unwrap_or("?")))
                .collect();
            crate::clog!(
                "win: virtual mic {}, VB-CABLE {}, mic {}, capturing apps: [{}]",
                if vmic_on { "on" } else { "off" },
                if cable_ok { "found" } else { "NOT found" },
                if log_state.2.is_some() { "selected" } else { "none" },
                apps.join(", ")
            );
            last_logged = log_state;
        }
        let mic_id = mic.as_ref().map(|m| m.id.clone());
        let mic_muted = mic_state.map(|m| m.1).unwrap_or(true);
        mixer.configure(MixerConfig {
            enabled: vmic_on && cable_input.is_some(),
            cable: cable_input.clone().unwrap_or_default(),
            mic: mic_id,
            mic_gain: if mic_muted { 0.0 } else { mic_boost },
            pids: pids_to_share, app_keys,
        });
        let status = mixer.status();

        {
            let mut s = shared.lock().unwrap();
            s.streams = streams;
            if let Some((vol, muted, peak)) = mic_state {
                let name = s.mic_name.clone();
                if let Some(x) = s.sources.iter_mut().find(|x| x.name == name) {
                    x.volume = vol;
                    x.muted = muted;
                }
                // The endpoint meter only moves while something records the mic; the mixer does.
                s.mic_peak = if status.running { status.mic_peak.max(peak) } else { peak };
            }
            if vmic_on && cable_input.is_none() {
                s.vmic.active = false;
                s.vmic.error = Some("VB-CABLE is not installed".into());
            } else if vmic_on {
                s.vmic.active = status.running;
                s.vmic.error = status.error.clone();
            } else {
                s.vmic.active = false;
                s.vmic.error = None;
            }
            s.vmic.desktop_stream = if s.vmic.active { Some((0, 2)) } else { None };
            s.vmic.desktop_volume = mixer.apps_gain() * 100.0;
        }
        if last_repaint.elapsed() > Duration::from_millis(250) {
            repaint();
            last_repaint = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(if hidden { 250 } else { 40 }));
    }
}

// ---------------------------------------------------------------------------------------------
// Mixer thread

#[derive(Clone, PartialEq, Default)]
struct MixerConfig {
    enabled: bool,
    cable: String,
    mic: Option<String>,
    mic_gain: f32,
    pids: Vec<u32>,
    app_keys: HashMap<u32,String>,
}

#[derive(Clone, Default)]
struct MixerStatus {
    running: bool,
    error: Option<String>,
    mic_peak: f32,
}

struct MixerShared {
    config: Mutex<MixerConfig>,
    status: Mutex<MixerStatus>,
    apps_gain: Mutex<f32>,
    stop: AtomicBool,
}

struct Mixer {
    sh: Arc<MixerShared>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Don't restart a failing mixer more than once every few seconds.
    last_start: Mutex<Option<Instant>>,
}

impl Mixer {
    fn new() -> Self {
        Self {
            sh: Arc::new(MixerShared {
                config: Mutex::new(MixerConfig::default()),
                status: Mutex::new(MixerStatus::default()),
                apps_gain: Mutex::new(1.0),
                stop: AtomicBool::new(false),
            }),
            thread: Mutex::new(None),
            last_start: Mutex::new(None),
        }
    }

    fn configure(&self, c: MixerConfig) {
        let enabled = c.enabled;
        *self.sh.config.lock().unwrap() = c;
        let mut t = self.thread.lock().unwrap();
        let running = t.as_ref().is_some_and(|h| !h.is_finished());
        if enabled && !running {
            let mut last = self.last_start.lock().unwrap();
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                return;
            }
            *last = Some(Instant::now());
            self.sh.stop.store(false, Ordering::SeqCst);
            let sh = self.sh.clone();
            *t = std::thread::Builder::new()
                .name("mixer".into())
                .spawn(move || {
                    crate::clog!("win mixer: starting");
                    let r = mixer_thread(&sh);
                    crate::clog!("win mixer: stopped ({})", r.as_ref().err().map(|e| e.as_str()).unwrap_or("ok"));
                    let mut st = sh.status.lock().unwrap();
                    st.running = false;
                    if let Err(e) = r {
                        st.error = Some(e);
                    }
                })
                .ok();
        } else if !enabled && running {
            self.sh.stop.store(true, Ordering::SeqCst);
            if let Some(h) = t.take() {
                let _ = h.join();
            }
            *self.sh.status.lock().unwrap() = MixerStatus::default();
        }
    }

    fn status(&self) -> MixerStatus {
        self.sh.status.lock().unwrap().clone()
    }

    fn apps_gain(&self) -> f32 {
        *self.sh.apps_gain.lock().unwrap()
    }

    fn set_apps_gain(&self, g: f32) {
        *self.sh.apps_gain.lock().unwrap() = g.clamp(0.0, 1.5);
    }

    fn stop(&self) {
        self.sh.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.lock().unwrap().take() {
            let _ = h.join();
        }
    }
}

/// One audio input to the mix, with its own buffer (interleaved stereo f32).
struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Option<HANDLE>,
    ring: VecDeque<f32>,
    primed: bool,
    /// Samples arrive as 16-bit PCM instead of f32 (fallback format).
    pcm16: bool,
}

impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            if let Some(e) = self.event {
                let _ = CloseHandle(e);
            }
        }
    }
}

impl Source {
    /// Pull everything Windows has captured into the ring buffer.
    fn drain(&mut self) -> windows_core::Result<()> {
        unsafe {
            loop {
                let n = self.capture.GetNextPacketSize()?;
                if n == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize * CH;
                if flags & BUFFERFLAGS_SILENT != 0 || data.is_null() {
                    self.ring.extend(std::iter::repeat_n(0.0, count));
                } else if self.pcm16 {
                    let s = std::slice::from_raw_parts(data as *const i16, count);
                    self.ring.extend(s.iter().map(|&v| v as f32 / 32768.0));
                } else {
                    let s = std::slice::from_raw_parts(data as *const f32, count);
                    self.ring.extend(s.iter().copied());
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        // Keep latency bounded: if a device runs ahead (clock drift), drop the oldest audio.
        let max = (RATE as usize / 1000) * 120 * CH;
        let keep = (RATE as usize / 1000) * 40 * CH;
        if self.ring.len() > max {
            let extra = self.ring.len() - keep;
            self.ring.drain(..extra);
        }
        if !self.primed && self.ring.len() >= (RATE as usize / 1000) * 20 * CH {
            self.primed = true;
        }
        Ok(())
    }

    fn take(&mut self) -> f32 {
        if !self.primed {
            return 0.0;
        }
        match self.ring.pop_front() {
            Some(v) => v,
            None => {
                self.primed = false;
                0.0
            }
        }
    }
}

fn open_mic(enumerator: &IMMDeviceEnumerator, id: &str) -> windows_core::Result<Source> {
    unsafe {
        let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        let dev = enumerator.GetDevice(PCWSTR(wide.as_ptr()))?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = float_format();
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            STREAMFLAGS_AUTOCONVERTPCM | STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_HNS,
            0,
            &fmt,
            None,
        )?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(Source { client, capture, event: None, ring: VecDeque::new(), primed: false, pcm16: false })
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivateHandler {
    /// Event handle (as an integer so the handler is Send + Sync) signalled when activation is done.
    /// The result is read by the caller from the operation object, on its own thread, the way
    /// Microsoft's ApplicationLoopback sample does; nothing else happens on Windows' callback thread.
    done: isize,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivateHandler_Impl {
    fn ActivateCompleted(
        &self,
        _op: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows_core::Result<()> {
        unsafe {
            let _ = SetEvent(HANDLE(self.done as *mut core::ffi::c_void));
        }
        Ok(())
    }
}

/// Capture one process (and its children) without touching anything else.
/// Tries 32-bit float first, then the 16-bit PCM format Microsoft's own sample uses.
fn open_process_loopback(pid: u32) -> windows_core::Result<Source> {
    open_process_loopback_as(pid, false).or_else(|e| {
        crate::clog!("win loopback: float format failed ({:?}), trying 16-bit", e.code());
        open_process_loopback_as(pid, true)
    })
}

fn open_process_loopback_as(pid: u32, pcm16: bool) -> windows_core::Result<Source> {
    unsafe {
        // Heap-allocated and kept alive until activation has finished (or leaked if it never does),
        // so Windows can never read them after they're gone.
        let mut params = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        });
        let mut pv = Box::new(PROPVARIANT::default());
        {
            let inner = &mut *pv.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob.cbSize = std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32;
            inner.Anonymous.blob.pBlobData = &mut *params as *mut AUDIOCLIENT_ACTIVATION_PARAMS as *mut u8;
        }
        let done = CreateEventW(None, true, false, PCWSTR::null())?;
        let handler: IActivateAudioInterfaceCompletionHandler = ActivateHandler { done: done.0 as isize }.into();
        crate::clog!("win loopback: activating pid {pid} ({})", if pcm16 { "16-bit" } else { "float" });
        let op = match ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*pv as *const PROPVARIANT),
            &handler,
        ) {
            Ok(op) => op,
            Err(e) => {
                let _ = CloseHandle(done);
                return Err(e);
            }
        };
        crate::clog!("win loopback: waiting for activation");
        if WaitForSingleObject(done, 3000) != WAIT_OBJECT_0 {
            // Still pending: leave everything Windows might touch alive rather than risk it.
            crate::clog!("win loopback: activation timed out");
            std::mem::forget(params);
            std::mem::forget(pv);
            std::mem::forget(handler);
            std::mem::forget(op);
            return Err(windows_core::Error::from(E_FAIL));
        }
        let _ = CloseHandle(done);
        let mut hr = HRESULT(0);
        let mut unk: Option<windows_core::IUnknown> = None;
        op.GetActivateResult(&mut hr, &mut unk)?;
        crate::clog!("win loopback: activation result {:?}", hr);
        hr.ok()?;
        let client: IAudioClient = unk.ok_or_else(|| windows_core::Error::from(E_FAIL))?.cast()?;
        drop(op);
        drop(handler);
        drop(pv);
        drop(params);
        let fmt = if pcm16 { pcm16_format() } else { float_format() };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            STREAMFLAGS_LOOPBACK | STREAMFLAGS_EVENTCALLBACK | STREAMFLAGS_AUTOCONVERTPCM,
            BUFFER_HNS,
            0,
            &fmt,
            None,
        )?;
        crate::clog!("win loopback: initialized");
        let event = CreateEventW(None, false, false, PCWSTR::null())?;
        client.SetEventHandle(event)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        crate::clog!("win loopback: started");
        Ok(Source { client, capture, event: Some(event), ring: VecDeque::new(), primed: false, pcm16 })
    }
}

fn mixer_thread(sh: &MixerShared) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| e.message())?;

    let cfg0 = sh.config.lock().unwrap().clone();
    // Output: VB-CABLE's "CABLE Input".
    let (render_client, render, buffer_frames) = unsafe {
        let wide: Vec<u16> = cfg0.cable.encode_utf16().chain(Some(0)).collect();
        let dev = enumerator.GetDevice(PCWSTR(wide.as_ptr())).map_err(|e| format!("VB-CABLE: {}", e.message()))?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(|e| e.message())?;
        let fmt = float_format();
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                STREAMFLAGS_AUTOCONVERTPCM | STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER_HNS,
                0,
                &fmt,
                None,
            )
            .map_err(|e| format!("VB-CABLE: {}", e.message()))?;
        let render: IAudioRenderClient = client.GetService().map_err(|e| e.message())?;
        let frames = client.GetBufferSize().map_err(|e| e.message())?;
        client.Start().map_err(|e| e.message())?;
        (client, render, frames)
    };
    {
        let mut st = sh.status.lock().unwrap();
        st.running = true;
        st.error = None;
    }

    let mut mic: Option<(String, Source)> = None;
    let mut apps: HashMap<u32, Source> = HashMap::new();
    let mut failed_pids: HashMap<u32, Instant> = HashMap::new();
    let mut mic_retry = Instant::now();
    let target_fill = (RATE / 1000 * 40).min(buffer_frames); // keep ~40 ms queued
    let mut mic_peak = 0.0f32;
    let cable_now = cfg0.cable.clone();
    let mut preview:Option<(IAudioClient,IAudioRenderClient,u32)>=None;

    while !sh.stop.load(Ordering::SeqCst) {
        let cfg = sh.config.lock().unwrap().clone();
        if cfg.cable != cable_now {
            // VB-CABLE was reinstalled / changed: stop; the control thread restarts us.
            break;
        }
        let apps_gain = *sh.apps_gain.lock().unwrap();

        // Mic follows the selected device.
        match (&cfg.mic, &mic) {
            (Some(want), Some((have, _))) if want == have => {}
            (Some(want), _) if mic_retry <= Instant::now() => {
                mic = None;
                crate::clog!("win mixer: opening mic capture");
                match open_mic(&enumerator, want) {
                    Ok(s) => {
                        crate::clog!("win mixer: mic capture open");
                        mic = Some((want.clone(), s))
                    }
                    Err(e) => {
                        crate::clog!("win mixer: mic capture failed: {}", e.message());
                        mic_retry = Instant::now() + Duration::from_secs(3)
                    }
                }
            }
            (None, Some(_)) => mic = None,
            _ => {}
        }
        // One loopback capture per ticked app process.
        apps.retain(|pid, _| cfg.pids.contains(pid));
        failed_pids.retain(|pid, t| cfg.pids.contains(pid) && t.elapsed() < Duration::from_secs(5));
        for pid in &cfg.pids {
            if apps.contains_key(pid) || failed_pids.contains_key(pid) {
                continue;
            }
            crate::clog!("win mixer: opening per-app capture for pid {pid}");
            match open_process_loopback(*pid) {
                Ok(s) => {
                    crate::clog!("win mixer: per-app capture open for pid {pid} ({})", if s.pcm16 { "16-bit" } else { "float" });
                    apps.insert(*pid, s);
                }
                Err(e) => {
                    crate::clog!("win mixer: per-app capture FAILED for pid {pid}: {} ({:?})", e.message(), e.code());
                    failed_pids.insert(*pid, Instant::now());
                    let msg = if e.code() == windows_core::HRESULT(0x80070032u32 as i32) {
                        "Per-app capture needs Windows 10 version 2004 or newer".to_string()
                    } else {
                        format!("Couldn't capture an app: {}", e.message())
                    };
                    sh.status.lock().unwrap().error = Some(msg);
                }
            }
        }

        // Pull captured audio.
        if let Some((_, m)) = &mut mic {
            if m.drain().is_err() {
                mic = None;
            }
        }
        apps.retain(|_, s| s.drain().is_ok());

        // Render the mix into the cable.
        unsafe {
            let padding = render_client.GetCurrentPadding().map_err(|e|e.to_string())?;
            if padding < target_fill {
                let frames = target_fill - padding;
                if let Ok(ptr) = render.GetBuffer(frames) {
                    let out = std::slice::from_raw_parts_mut(ptr as *mut f32, frames as usize * CH);
                    // Ticked browser tabs (sent by the extension, already 48 kHz stereo).
                    let mut tabs = vec![0.0f32; out.len()];
                    crate::tab_audio::TAB_AUDIO.mix_into(&mut tabs, apps_gain);
                    let mut peak = 0.0f32;
                    for (pid,source) in apps.iter_mut(){
                        let Some(key)=cfg.app_keys.get(pid) else{continue};
                        let gain=crate::levels::gain(key)*apps_gain;
                        let mut high=0f32;
                        for sample in &mut tabs{
                            let a=source.take()*gain;
                            high=high.max(a.abs());
                            *sample+=a;
                        }
                        crate::levels::peak(key,high);
                    }
                    for (o, t) in out.iter_mut().zip(tabs) {
                        let m = mic.as_mut().map(|(_, s)| s.take()).unwrap_or(0.0) * cfg.mic_gain;
                        peak = peak.max(m.abs());
                        let x = m + t;
                        *o=x;
                    }
                    crate::levels::process(out);
                    if crate::levels::MONITOR.load(Ordering::Relaxed){
                        if preview.is_none(){
                            preview=open_preview(&enumerator).ok();
                        }
                        if let Some((client,writer,size))=&preview{
                            if let Ok(used)=client.GetCurrentPadding(){
                                if size.saturating_sub(used)>=frames {
                                    if let Ok(p)=writer.GetBuffer(frames){
                                        for (dst,src) in std::slice::from_raw_parts_mut(p as *mut f32,out.len()).iter_mut().zip(out.iter()){
                                            *dst=*src*0.25;
                                        }
                                        let _=writer.ReleaseBuffer(frames,0);
                                    }
                                }
                            }else{preview=None;}
                        }else{crate::levels::MONITOR.store(false,Ordering::Relaxed);}
                    }else{preview=None;}
                    let _ = render.ReleaseBuffer(frames, 0);
                    mic_peak = peak;
                }
            }
        }
        {
            let mut st = sh.status.lock().unwrap();
            st.mic_peak = mic_peak;
            if apps.len() == cfg.pids.len() && failed_pids.is_empty() {
                st.error = None;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    unsafe {
        let _ = render_client.Stop();
    }
    Ok(())
}

pub fn read_output(mut accept:impl FnMut(&[u8])->bool)->Result<(),String>{
 unsafe {
 let _=CoInitializeEx(None,COINIT_MULTITHREADED);
 let e:IMMDeviceEnumerator=CoCreateInstance(&MMDeviceEnumerator,None,CLSCTX_ALL).map_err(|err|err.to_string())?;
 let list=e.EnumAudioEndpoints(eCapture,DEVICE_STATE_ACTIVE).map_err(|err|err.to_string())?;
 for i in 0..list.GetCount().unwrap_or(0){
 let Ok(d)=list.Item(i) else{continue};
 if !is_cable_output(&friendly_name(&d)){continue}
 let mut s=open_mic(&e,&device_id(&d)).map_err(|err|err.to_string())?;
 loop{
 s.drain().map_err(|err|err.to_string())?;
 let bytes:Vec<_>=s.ring.drain(..).flat_map(|x|((x.clamp(-1.,1.)*32767.) as i16).to_le_bytes()).collect();
 if !accept(&bytes){return Ok(())}
 std::thread::sleep(Duration::from_millis(10));
 }
 }
 Err("CABLE Output unavailable".into())
 }
}

fn open_preview(e:&IMMDeviceEnumerator)->windows_core::Result<(IAudioClient,IAudioRenderClient,u32)>{
    unsafe{
        let device=e.GetDefaultAudioEndpoint(eRender,eMultimedia)?;
        if is_cable_input(&friendly_name(&device)){return Err(E_FAIL.into())}
        let client:IAudioClient=device.Activate(CLSCTX_ALL,None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED,STREAMFLAGS_AUTOCONVERTPCM|STREAMFLAGS_SRC_DEFAULT_QUALITY,BUFFER_HNS,0,&float_format(),None)?;
        let writer=client.GetService::<IAudioRenderClient>()?;
        let size=client.GetBufferSize()?;
        client.Start()?;
        Ok((client,writer,size))
    }
}
