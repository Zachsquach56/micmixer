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
        .unwrap_or_else(|| {
            if key == "@master" {
                Level {
                    pct: 100.,
                    muted: false,
                }
            } else {
                Level::default()
            }
        })
}
pub fn gain(key: &str) -> f32 {
    let v = get(key);
    if v.muted {
        0.
    } else {
        v.pct.clamp(0., 150.) / 100.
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
            egui::Slider::new(&mut v.pct, 0.0..=old.pct.max(100.))
                .suffix("%")
                .integer(),
        );
        if v.pct > 100. {
            v.pct = (v.pct / 10.).floor() * 10.;
        }
        // Below 100% "+10" is an ordinary step that stops at 100% (it used to offer 110% straight
        // away, about 10x louder from 10%). Every step above 100% asks first.
        if old.pct < 150. {
            let (next, boost) = plus_ten(old.pct);
            if !boost {
                if ui.button("+10").clicked() {
                    v.pct = next;
                }
            } else {
                ui.menu_button("+10", |ui| {
                    ui.label(format!(
                        "Boost {label} to {next:.0}%? Loud audio can distort and damage hearing."
                    ));
                    if ui.button("Confirm boost").clicked() {
                        v.pct = next;
                        ui.close()
                    }
                });
            }
        }
        if old.pct > 100. && ui.button("−10").clicked() {
            v.pct = (old.pct - 10.).max(100.);
        }
        ui.checkbox(
            &mut v.muted,
            if label == "Hear" {
                "Mute local"
            } else {
                "Mute send"
            },
        );
    });
    if v == old {
        return None;
    }
    BUS.lock().unwrap().values.insert(key.into(), v);
    Some(v)
}
/// The level "+10" moves to from `pct`, and whether that step needs a boost confirmation.
pub fn plus_ten(pct: f32) -> (f32, bool) {
    if pct < 100. { ((pct + 10.).min(100.), false) } else { ((pct + 10.).min(150.), true) }
}
#[test]
fn plus_ten_below_100_never_boosts() {
    assert_eq!(plus_ten(10.), (20., false));
    assert_eq!(plus_ten(95.), (100., false));
    assert_eq!(plus_ten(100.), (110., true));
    assert_eq!(plus_ten(140.), (150., true));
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

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
pub static MONITOR: AtomicBool = AtomicBool::new(false);
static LIMIT: AtomicBool = AtomicBool::new(true);
static OVER: AtomicBool = AtomicBool::new(false);
fn ceiling(x: f32, on: bool) -> f32 {
    if !x.is_finite() {
        return 0.;
    }
    if on && x.abs() > 0.9 {
        x.signum() * (0.9 + 0.1 * ((x.abs() - 0.9) / 0.1).tanh())
    } else {
        x.clamp(-1., 1.)
    }
}
pub fn process(out: &mut [f32]) {
    let g = gain("@master");
    let limit = LIMIT.load(Relaxed);
    let mut high = 0f32;
    for x in out {
        let v = *x * g;
        if v.abs() >= 1. {
            OVER.store(true, Relaxed)
        }
        *x = ceiling(v, limit);
        high = high.max(x.abs());
    }
    peak("@master", high);
}
pub fn signal() -> bool {
    BUS.lock()
        .unwrap()
        .peaks
        .get("@master")
        .is_some_and(|(p, t)| *p > 0.001 && t.elapsed().as_millis() < 500)
}
pub fn master(ui: &mut eframe::egui::Ui) {
    row(ui, "@master", "Output");
    ui.horizontal_wrapped(|ui|{
 if OVER.load(Relaxed)&&ui.button("Peak ≥ 100% · clear").clicked(){OVER.store(false,Relaxed)}
 if LIMIT.load(Relaxed){
 ui.menu_button("Limiter on",|ui|{
 ui.label("Disabling soft limiting can cause harsh clipping and loud peaks. Lower your volume first.");
 if ui.button("Disable limiter").clicked(){LIMIT.store(false,Relaxed);ui.close();}
 });
 }else if ui.button("Limiter off · enable").clicked(){LIMIT.store(true,Relaxed)}
 if MONITOR.load(Relaxed){
 if ui.button("Stop monitoring").clicked(){MONITOR.store(false,Relaxed)}
 }else{
 ui.menu_button("Monitor output",|ui|{
 ui.label("Use headphones. Speakers may cause loud feedback. Check the default playback device first. You will hear the outgoing mix including your mic at 25%.");
 if ui.button("Start headphone monitoring").clicked(){MONITOR.store(true,Relaxed);ui.close();}
 });
 }
 });
}
#[test]
fn limiter_bounds() {
    assert_eq!(ceiling(0.7, true), 0.7);
    assert!(ceiling(1., true) < 1.);
    assert_eq!(ceiling(-2., false), -1.);
    assert_eq!(ceiling(f32::NAN, true), 0.);
}
