use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Instant,
};
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Level {
    pub pct: f32,
    pub muted: bool,
}
impl Default for Level {
    fn default() -> Self {
        Self {
            pct: 50.,
            muted: false,
        }
    }
}
#[derive(Default)]
struct Bus {
    values: HashMap<String, Level>,
    peaks: HashMap<String, (f32, Instant)>,
}
static BUS: LazyLock<Mutex<Bus>> = LazyLock::new(Default::default);
pub fn init(values: HashMap<String, Level>) {
    BUS.lock().unwrap().values = values
}
pub fn get(key: &str) -> Level {
    BUS.lock()
        .unwrap()
        .values
        .get(key)
        .copied()
        .unwrap_or_default()
}
pub fn gain(key: &str) -> f32 {
    let v = get(key);
    if v.muted {
        0.
    } else {
        v.pct.clamp(0., 100.) / 100.
    }
}
pub fn peak(key: &str, p: f32) {
    let mut b = BUS.lock().unwrap();
    let e = b.peaks.entry(key.into()).or_insert((0., Instant::now()));
    if p >= e.0 || e.1.elapsed().as_millis() > 120 {
        *e = (p, Instant::now())
    }
}
pub fn row(ui: &mut eframe::egui::Ui, key: &str, label: &str) -> Option<Level> {
    use eframe::egui;
    let old = get(key);
    let mut v = old;
    let peak = BUS
        .lock()
        .unwrap()
        .peaks
        .get(key)
        .filter(|e| e.1.elapsed().as_millis() < 350)
        .map_or(0., |e| e.0);
    ui.horizontal(|ui| {
        ui.add_space(30.);
        ui.label(label);
        crate::meter(ui, peak, 55., v.muted);
        ui.add(
            egui::Slider::new(&mut v.pct, 0.0..=100.0)
                .suffix("%")
                .integer(),
        );
        ui.checkbox(&mut v.muted, if label=="Hear"{"Mute local"}else{"Mute send"});
    });
    if v == old {
        return None;
    }
    BUS.lock().unwrap().values.insert(key.into(), v);
    Some(v)
}
#[test]
fn separate_sends() {
    assert_eq!(gain("first"), 0.5);
    BUS.lock().unwrap().values.insert(
        "second".into(),
        Level {
            pct: 88.,
            muted: true,
        },
    );
    assert_eq!(gain("second"), 0.);
    assert_eq!(gain("first"), 0.5);
}
