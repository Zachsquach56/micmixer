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
            Source { samples: VecDeque::new(), last: Instant::now() }
        });
        src.samples.extend(data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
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
        map.retain(|_, s| s.last.elapsed() < STALE || !s.samples.is_empty());
        map.keys().copied().collect()
    }

    /// Up to `max` stereo samples (interleaved) from one source.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn take(&self, key: Key, max: usize) -> Vec<i16> {
        let mut map = self.sources.lock().unwrap();
        let Some(src) = map.get_mut(&key) else { return vec![] };
        let n = max.min(src.samples.len()) & !1;
        src.samples.drain(..n).collect()
    }

    /// Mix `frames` stereo frames from every source into `out` (f32, added), with `gain`.
    /// Used by the Windows mixer.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn mix_into(&self, out: &mut [f32], gain: f32) {
        let mut map = self.sources.lock().unwrap();
        map.retain(|_, s| s.last.elapsed() < STALE || !s.samples.is_empty());
        for src in map.values_mut() {
            let n = out.len().min(src.samples.len()) & !1;
            for (o, s) in out.iter_mut().zip(src.samples.drain(..n)) {
                *o += s as f32 / 32768.0 * gain;
            }
        }
    }

    pub fn clear_connection(&self, conn: u32) {
        self.sources.lock().unwrap().retain(|k, _| k.0 != conn);
    }
}
