use eframe::egui;
use std::{
    sync::{LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};
const MAX: usize = 1920000;
#[derive(Default)]
struct Test {
    id: u64,
    active: bool,
    pcm: Vec<u8>,
    status: String,
    peak: f32,
}
static TEST: LazyLock<Mutex<Test>> = LazyLock::new(Default::default);
fn wav(data: &[u8]) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    for n in [16u32, 0x20001, 48000, 192000, 0x100004] {
        b.extend(n.to_le_bytes())
    }
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}
#[cfg(windows)]
use crate::win::read_output;
#[cfg(not(windows))]
fn read_output(mut accept: impl FnMut(&[u8]) -> bool) -> Result<(), String> {
    use std::{io::Read, process::*};
    let mut c = Command::new("parec")
        .args([
            "--device=micmixer_mic",
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--channels=2",
            "--latency-msec=40",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "Install pulseaudio-utils for recording")?;
    let mut pipe = c.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    thread::spawn(move || {
        loop {
            let mut b = vec![0; 3840];
            if pipe.read_exact(&mut b).is_err() || tx.send(b).is_err() {
                break;
            }
        }
    });
    let result = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(b) => {
                if !accept(&b) {
                    break Ok(());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if !accept(&[]) {
                    break Ok(());
                }
            }
            Err(_) => break Err("Check the virtual microphone and parec".into()),
        }
    };
    let _ = c.kill();
    let _ = c.wait();
    result
}
fn play(b: Vec<u8>) -> bool {
    #[cfg(windows)]
    unsafe {
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(p: *const u8, m: usize, f: u32) -> i32;
        }
        PlaySoundW(b.as_ptr(), 0, 6) != 0
    }
    #[cfg(not(windows))]
    {
        use std::{io::Write, process::*};
        let Ok(mut p) = Command::new("paplay")
            .args(["--raw", "--format=s16le", "--rate=48000", "--channels=2"])
            .stdin(Stdio::piped())
            .spawn()
        else {
            return false;
        };
        let ok = p.stdin.take().unwrap().write_all(&b[44..]).is_ok();
        p.wait().is_ok_and(|x| x.success()) && ok
    }
}
fn record(id: u64) {
    let start = Instant::now();
    let result = read_output(|b| {
        let mut t = TEST.lock().unwrap();
        if t.id != id {
            return false;
        }
        t.peak = b
            .chunks_exact(2)
            .map(|x| i16::from_le_bytes([x[0], x[1]]).unsigned_abs() as f32 / 32768.)
            .fold(0., f32::max);
        let n = b.len().min(MAX - t.pcm.len());
        t.pcm.extend(&b[..n]);
        t.pcm.len() < MAX && start.elapsed().as_secs() < 15
    });
    let mut t = TEST.lock().unwrap();
    if t.id == id {
        t.active = false;
        t.status = result.err().unwrap_or_else(|| {
            if t.pcm.len() < MAX {
                "Incomplete capture".into()
            } else {
                "Ready".into()
            }
        })
    }
}
pub fn panel(ui: &mut egui::Ui, on: bool) {
    let mut t = TEST.lock().unwrap();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                on && !t.active && t.pcm.is_empty(),
                egui::Button::new("Record output · 10 s"),
            )
            .clicked()
        {
            t.id += 1;
            t.active = true;
            t.status = "Recording".into();
            let id = t.id;
            thread::spawn(move || record(id));
        }
        if ui
            .add_enabled(on, egui::Button::new("Send test tone"))
            .clicked()
        {
            thread::spawn(|| {
                for i in 0..50 {
                    let b: Vec<_> = (i * 960..(i + 1) * 960)
                        .flat_map(|n| {
                            let a = ((n as f32 * std::f32::consts::TAU * 440. / 48000.).sin()
                                * 2000.) as i16;
                            [a, a]
                        })
                        .flat_map(i16::to_le_bytes)
                        .collect();
                    crate::tab_audio::TAB_AUDIO.push((0, 0, 0), &b);
                    thread::sleep(Duration::from_millis(20));
                }
            });
        }
        if t.active {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            crate::meter(ui, t.peak, 80., false);
        }
        if !t.active && !t.pcm.is_empty() {
            if ui.button("Play locally").clicked() {
                let b = wav(&t.pcm);
                let id = t.id;
                thread::spawn(move || {
                    let ok = play(b);
                    let mut t = TEST.lock().unwrap();
                    if !ok && t.id == id {
                        t.status = "Playback failed".into()
                    }
                });
            }
            if ui.button("Save WAV").clicked() {
                t.status = crate::crashlog::dir()
                    .and_then(|d| {
                        let p = d.join(format!("test-{}.wav", crate::unix_now()));
                        std::fs::File::create_new(&p)
                            .and_then(|mut f| std::io::Write::write_all(&mut f, &wav(&t.pcm)))
                            .ok()?;
                        Some(p.display().to_string())
                    })
                    .unwrap_or_else(|| "Save failed".into());
            }
        }
        if ui.button("Discard").clicked() || (!on && t.active) {
            *t = Test {
                id: t.id + 1,
                ..Default::default()
            }
        }
        ui.label(format!(
            "{} · {:.1}s",
            t.status,
            t.pcm.len() as f32 / 192000.
        ));
    });
    ui.small("Leave calls before testing. Tone goes out live. Use headphones. Discard clears the in-memory test.");
    ui.collapsing("Silent or missing input?",|ui|{ui.label("Check OBS first. Mint users with ALSA-only Audacity can select pulse or default and route recording in pavucontrol. Restart capture after changing devices. Try a normal YouTube clip. Silence alone cannot identify protected media.");});
}
#[test]
fn wave_header() {
    let b = wav(&[0; 8]);
    assert_eq!(b.len(), 52);
    assert_eq!(&b[36..40], b"data");
    assert_eq!(b[4], 44);
}
