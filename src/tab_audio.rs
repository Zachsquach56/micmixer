//! Audio of browser tabs ticked for the virtual mic.
//!
//! The extension sends 48 kHz 16-bit stereo chunks per tab (and per frame inside the tab, e.g. an
//! embedded video). They're buffered here, and the audio backend mixes them into the virtual mic.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const RATE: u32 = 48_000;
const MAX_BUFFER: usize = (RATE as usize / 1000) * 400 * 2; // 400 ms of stereo samples
const KEEP_AFTER_TRIM: usize = (RATE as usize / 1000) * 150 * 2;
/// A source that sent nothing for this long is dropped (tab closed, silent or unshared).
const STALE: Duration = Duration::from_secs(3);

/// (extension connection, tab id, frame id)
pub type Key = (u32, i64, u32);

struct Source {
    samples: VecDeque<i16>,
    last: Instant,
}

#[derive(Default)]
pub struct TabAudio {
    sources: Mutex<HashMap<Key, Source>>,
}

pub static TAB_AUDIO: LazyLock<TabAudio> = LazyLock::new(TabAudio::default);

impl TabAudio {
    pub fn push(&self, key: Key, data: &[u8]) {
        let mut map = self.sources.lock().unwrap();
        let src = map.entry(key).or_insert_with(|| {
            crate::clog!("tab audio: receiving tab {} (frame {})", key.1, key.2);
            Source {
                samples: VecDeque::new(),
                last: Instant::now(),
            }
        });
        src.samples.extend(
            data.chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]])),
        );
        src.last = Instant::now();
        // Keep latency bounded if the browser runs ahead of the sound card.
        if src.samples.len() > MAX_BUFFER {
            let extra = src.samples.len() - KEEP_AFTER_TRIM;
            src.samples.drain(..extra);
        }
    }

    /// Currently active sources (stale ones are removed). Used by the Linux backend.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn keys(&self) -> Vec<Key> {
        let mut map = self.sources.lock().unwrap();
        map.retain(|_, s| s.last.elapsed() < STALE);
        map.keys().copied().collect()
    }

    /// Up to `max` stereo samples (interleaved) from one source.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn take(&self, key: Key, max: usize) -> Vec<i16> {
        let mut map = self.sources.lock().unwrap();
        let Some(src) = map.get_mut(&key) else {
            return vec![];
        };
        let n = max.min(src.samples.len()) & !1;
        src.samples.drain(..n).collect()
    }

    /// Mix `frames` stereo frames from every source into `out` (f32, added), with `gain`.
    /// Used by the Windows mixer.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn mix_into(&self, out: &mut [f32], gain: f32) {
        let mut map = self.sources.lock().unwrap();
        map.retain(|_, s| s.last.elapsed() < STALE);
        for (key, src) in map.iter_mut() {
            let n = out.len().min(src.samples.len()) & !1;
            let gain = tab_gain(*key, gain, src.samples.iter().take(n));
            for (o, s) in out.iter_mut().zip(src.samples.drain(..n)) {
                *o += s as f32 / 32768.0 * gain;
            }
        }
    }

    pub fn drop_source(&self, key: Key) {
        self.sources.lock().unwrap().remove(&key);
    }
    pub fn stop_tab(&self, conn: u32, tab: i64) {
        self.sources
            .lock()
            .unwrap()
            .retain(|k, _| k.0 != conn || k.1 != tab);
    }
    pub fn reset(&self) {
        self.sources.lock().unwrap().clear();
    }

    pub fn clear_connection(&self, conn: u32) {
        self.sources.lock().unwrap().retain(|k, _| k.0 != conn);
    }
}

pub fn tab_gain<'a>(key: Key, master: f32, samples: impl Iterator<Item = &'a i16>) -> f32 {
    if key.0 == 0 {
        return master;
    }
    let name = format!("tab:{}:{}", key.0, key.1);
    let g = master * crate::levels::gain(&name);
    crate::levels::peak(
        &name,
        samples.map(|x| x.unsigned_abs()).max().unwrap_or(0) as f32 * g / 32768.,
    );
    g
}
#[test]
fn per_tab_mix_and_disconnect() {
    let b = TabAudio::default();
    for id in [1, 2] {
        b.push((id, 3, 0), &[0, 32, 0, 32]);
    }
    b.clear_connection(1);
    let mut out = [0.; 2];
    b.mix_into(&mut out, 1.);
    assert_eq!(out, [0.125; 2]);
}

#[test]
fn stress_toggle_preserves_other_senders() {
    let b = TabAudio::default();
    b.push((1, 1, 0), &[1, 0, 1, 0]);
    for i in 0..1000 {
        b.push((2, i, 0), &[0; 64]);
        b.push((2, i, 1), &[0; 64]);
        b.stop_tab(2, i);
        assert_eq!(b.keys(), vec![(1, 1, 0)]);
    }
    b.reset();
    assert!(b.keys().is_empty());
}
#[test]
fn backlog_is_bounded() {
    let b = TabAudio::default();
    b.push((1, 1, 1), &vec![0; MAX_BUFFER * 4]);
    assert_eq!(b.take((1, 1, 1), usize::MAX).len(), KEEP_AFTER_TRIM);
}
