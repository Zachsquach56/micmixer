//! In-memory, process-local statistics. Never include window titles, paths or audio.
use crate::{bridge::Bridge, developer, model::Shared, updater};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Sample {
    cpu_seconds: Option<f64>,
    resident: Option<u64>,
    peak: Option<u64>,
}

#[cfg(target_os = "linux")]
fn sample() -> Sample {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kib = |key: &str| {
        status.lines().find_map(|line| {
            line.strip_prefix(key)?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
    };
    let mut usage = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage initializes the output on success.
    let cpu_seconds = unsafe {
        (libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) == 0).then(|| {
            let u = usage.assume_init();
            let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
            seconds(u.ru_utime) + seconds(u.ru_stime)
        })
    };
    Sample {
        cpu_seconds,
        resident: kib("VmRSS:"),
        peak: kib("VmHWM:"),
    }
}

#[cfg(windows)]
fn sample() -> Sample {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    // SAFETY: current process pseudo-handle is valid and all output buffers are local.
    unsafe {
        let p = GetCurrentProcess();
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        let ticks = |x: &FILETIME| ((x.dwHighDateTime as u64) << 32) | x.dwLowDateTime as u64;
        let cpu_seconds =
            (GetProcessTimes(p, a, b, k, u) != 0).then(|| (ticks(k) + ticks(u)) as f64 / 1e7);
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        mem.cb = std::mem::size_of_val(&mem) as u32;
        let ok = GetProcessMemoryInfo(
            p,
            &mut mem,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ) != 0;
        Sample {
            cpu_seconds,
            resident: ok.then_some(mem.WorkingSetSize as u64 / 1024),
            peak: ok.then_some(mem.PeakWorkingSetSize as u64 / 1024),
        }
    }
}

pub struct Dashboard {
    start: Instant,
    first_frame: Option<Duration>,
    last: Instant,
    current: Sample,
    percent: Option<f64>,
    copied: Option<Instant>,
    baseline: Option<(Instant, Sample)>,
}

fn cpu(before: Option<f64>, after: Option<f64>, elapsed: f64) -> Option<f64> {
    let delta = after? - before?;
    (elapsed > 0. && delta >= 0.).then(|| 100. * delta / elapsed)
}

fn memory(kib: Option<u64>) -> String {
    kib.map(|n| format!("{:.1} MiB", n as f64 / 1024.))
        .unwrap_or_else(|| "Unavailable".into())
}

impl Dashboard {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            first_frame: None,
            last: Instant::now(),
            current: sample(),
            percent: None,
            copied: None,
            baseline: None,
        }
    }
    pub fn frame(&mut self) {
        if self.first_frame.is_none() {
            let elapsed = self.start.elapsed();
            self.first_frame = Some(elapsed);
            crate::clog!("First mixer frame in {} ms", elapsed.as_millis());
        }
    }
    pub fn tick(&mut self) {
        let elapsed = self.last.elapsed();
        if elapsed >= Duration::from_secs(2) {
            let next = sample();
            self.percent = cpu(
                self.current.cpu_seconds,
                next.cpu_seconds,
                elapsed.as_secs_f64(),
            );
            self.current = next;
            self.last = Instant::now();
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, shared: &std::sync::Mutex<Shared>, bridge: &Bridge) {
        let (backend, mic, vmic, error, streams) = {
            let s = shared.lock().unwrap();
            let server = if s.connected {
                s.server_name.clone()
            } else {
                "Disconnected".into()
            };
            let mic = mic_status(&s);
            let state = if !s.vmic.enabled {
                "Off"
            } else if !s.connected {
                "Disconnected"
            } else if s.vmic.error.is_some() {
                "Error"
            } else if s.vmic.active {
                "Active"
            } else {
                "Starting"
            };
            (server, mic, state, s.vmic.error.clone(), s.streams.len())
        };
        let readers = shared.lock().unwrap().readers;
        let versions = bridge.versions();
        let uptime = self.start.elapsed().as_secs();
        let version = format!(
            "MicMixer {} · {} · {}",
            updater::VERSION,
            if developer::DEV {
                "Developer"
            } else {
                "Stable"
            },
            std::env::consts::OS
        );
        let mut report = format!("{version}\nBuilt {}\n", env!("MICMIXER_BUILD_DATE"));
        let audio = [
            ("Audio server", backend),
            ("Physical microphone", mic.to_owned()),
            ("Virtual microphone", vmic.to_owned()),
            (
                "Output signal",
                if crate::levels::signal() {
                    "Present"
                } else {
                    "Quiet"
                }
                .to_string(),
            ),
            (
                "Active capture sessions",
                readers.map_or_else(|| "Unknown".into(), |v| v.to_string()),
            ),
            ("App streams", streams.to_string()),
            ("Browser connections", versions.len().to_string()),
        ];
        let perf = [
            (
                "CPU",
                self.percent
                    .map(|p| format!("{p:.1}%"))
                    .unwrap_or_else(|| "Sampling…".into()),
            ),
            ("Memory", memory(self.current.resident)),
            ("Peak memory", memory(self.current.peak)),
            (
                "First mixer frame",
                self.first_frame
                    .map(|d| format!("{} ms", d.as_millis()))
                    .unwrap_or_else(|| "Starting".into()),
            ),
            (
                "Running time",
                format!(
                    "{}h {:02}m {:02}s",
                    uptime / 3600,
                    uptime / 60 % 60,
                    uptime % 60
                ),
            ),
        ];
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.heading("Diagnostics");
            ui.weak(&version);
            for (section,rows) in [("Audio and browser integration",audio.as_slice()),("Performance",perf.as_slice())]{
                ui.add_space(8.);
                ui.strong(section);
                egui::Grid::new(section).spacing([25.,5.]).show(ui,|ui|{
                    for (label,value) in rows{
                        ui.label(*label); ui.label(value); ui.end_row();
                        // Server strings may identify the user's host.
                        if *label!="Audio server"{report.push_str(&format!("{label}: {value}\n"));}
                    }
                });
                if section=="Audio and browser integration"{
                    if let Some(e)=error.as_ref(){ui.colored_label(egui::Color32::LIGHT_RED,e);}
                    if !versions.is_empty(){ui.weak(format!("Extension versions  {}",versions.join(", ")));}
                    if vmic=="Active"{ui.weak("Sessions include test recording. A connected app may still receive silence.");}
                }
            }
            ui.weak("CPU is sampled every two seconds. 100% represents one logical core.");
            if ui.button("Start or reset performance sample").clicked(){self.baseline=Some((Instant::now(),sample()));}
            if let Some((since,before))=&self.baseline{
                if let Some(elapsed)=self.last.checked_duration_since(*since){
                    if let Some(mean)=cpu(before.cpu_seconds,self.current.cpu_seconds,elapsed.as_secs_f64()){
                        let line=format!("{} s average CPU {:.1}% · initial memory {}",elapsed.as_secs(),mean,memory(before.resident));
                        ui.label(&line);report.push_str(&line);report.push('\n');
                    }
                }
            }
            ui.separator();
            if ui.button("Copy diagnostic summary").clicked(){
                ui.ctx().copy_text(report);
                self.copied=Some(Instant::now());
            }
            if self.copied.is_some_and(|t|t.elapsed().as_secs()<3){ui.label("Copied to clipboard.");}
            ui.weak("The summary stays local and excludes device names, tabs, logs and audio.");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_cpu_uses_elapsed_wall_time() {
        assert_eq!(cpu(Some(1.), Some(1.5), 2.), Some(25.));
        assert_eq!(cpu(None, Some(1.), 2.), None);
        assert_eq!(cpu(Some(2.), Some(1.), 2.), None);
    }
    #[test]
    fn process_sample_is_available() {
        let s = sample();
        assert!(s.cpu_seconds.is_some());
        assert!(s.resident.unwrap() > 0 && s.peak.unwrap() > 0);
        assert_eq!(memory(Some(1536)), "1.5 MiB");
    }
}

/// Status of the physical mic for Diagnostics. When the mic chosen in the Mixer is unplugged, MicMixer
/// falls back to another input; say so instead of reporting only the fallback's state
/// (an unplugged headset used to show as "Muted" when the fallback happened to be muted).
fn mic_status(s: &crate::model::Shared) -> &'static str {
    let chosen_missing = s
        .preferred_mic
        .as_ref()
        .is_some_and(|p| !s.sources.iter().any(|x| x.name == *p));
    match (chosen_missing, s.mic()) {
        (true, Some(m)) if m.muted => "Chosen mic unplugged · using another input (muted)",
        (true, Some(_)) => "Chosen mic unplugged · using another input",
        (true, None) => "Chosen mic unplugged",
        (false, Some(m)) if m.muted => "Muted",
        (false, Some(_)) => "Connected",
        (false, None) => "Unavailable",
    }
}
#[test]
fn unplugged_chosen_mic_is_reported() {
    let src = |name: &str, muted| crate::model::SourceEntry { name: name.into(), description: String::new(), channels: 2, volume: 1., muted };
    let mut s = crate::model::Shared::default();
    s.sources = vec![src("builtin", true)];
    s.mic_name = "builtin".into();
    assert_eq!(mic_status(&s), "Muted");
    s.preferred_mic = Some("headset".into());
    assert_eq!(mic_status(&s), "Chosen mic unplugged · using another input (muted)");
    s.sources.push(src("headset", false));
    s.mic_name = "headset".into();
    assert_eq!(mic_status(&s), "Connected");
}
