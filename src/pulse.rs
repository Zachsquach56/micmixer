//! Audio backend: talks to PulseAudio (or PipeWire through pipewire-pulse) on its own thread.
//!
//! The UI thread reads a `Shared` snapshot and sends `Cmd`s; this thread owns every libpulse object.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::*;
use libpulse_binding as pulse;
use pulse::callbacks::ListResult;
use pulse::context::introspect::{SinkInputInfo, SinkInfo, SourceInfo};
use pulse::context::subscribe::{Facility, InterestMaskSet, Operation as SubOp};
use pulse::context::{Context, FlagSet as CtxFlags, State as CtxState};
use pulse::def::BufferAttr;
use pulse::mainloop::standard::{IterateResult, Mainloop};
use pulse::time::MicroSeconds;
use pulse::proplist::{properties, Proplist};
use pulse::sample::{Format, Spec};
use pulse::stream::{FlagSet as StreamFlags, PeekResult, SeekMode, State as StreamState, Stream};
use pulse::volume::{ChannelVolumes, Volume};

/// Prefix used for every module argument / stream name we create, so we can recognise
/// (and clean up) our own objects.
const TAG: &str = "micmixer";
const MIX_SINK: &str = "micmixer_mix";
const VIRTUAL_MIC: &str = "micmixer_mic";
const DESKTOP_LOOP_NAME: &str = "micmixer_desktop_loop";

const SHARE_SINK: &str = "micmixer_share";
/// "Send only" apps: goes to the mix (the call) but not to your speakers/headphones.
const SEND_ONLY_SINK: &str = "micmixer_sendonly";



pub fn pct_of(cv: &ChannelVolumes) -> f32 {
    cv.avg().0 as f32 * 100.0 / Volume::NORMAL.0 as f32
}

fn volumes(pct: f32, channels: u8) -> ChannelVolumes {
    let mut cv = ChannelVolumes::default();
    let v = (pct.max(0.0) / 100.0 * Volume::NORMAL.0 as f32).round() as u32;
    cv.set(channels.max(1), Volume(v));
    cv
}

/// Pick a friendly app name. Some apps report generic library names; fall back to the binary.
fn app_name(p: &Proplist) -> String {
    let get = |k: &str| p.get_str(k).filter(|s| !s.trim().is_empty());
    let binary = get(properties::APPLICATION_PROCESS_BINARY);
    let name = get(properties::APPLICATION_NAME);
    let generic = |n: &str| {
        let l = n.to_lowercase();
        l.starts_with("webrtc")
            || l.starts_with("alsa plug-in")
            || l == "chromium input"
            || l == "playstream"
            || l == "audiostream"
            || l == "sdl application"
            || l == "openal soft"
    };
    let pick = match (&name, &binary) {
        (Some(n), Some(b)) if generic(n) => b.clone(),
        (Some(n), _) => n.clone(),
        (None, Some(b)) => b.clone(),
        (None, None) => get(properties::MEDIA_NAME).unwrap_or_else(|| "Unknown app".into()),
    };
    let mut c = pick.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => pick,
    }
}

// ---------------------------------------------------------------------------------------------

enum MeterTarget {
    Stream(u32),
    Mic,
}

struct Meter {
    stream: Rc<RefCell<Stream>>,
    /// For stream meters: the sink the stream was on when created. For mic: unused.
    sink: u32,
    /// Paused while the window is hidden (no level data is sent then).
    corked: bool,
}

impl Drop for Meter {
    fn drop(&mut self) {
        if let Ok(mut s) = self.stream.try_borrow_mut() {
            s.set_read_callback(None);
            // A stream the server hasn't confirmed yet can't be disconnected; it would stay on the
            // device after we let go of it (the extra "micmixer_send" streams on the mic). Keep it
            // until it is ready, then close it (see reap_unfinished_streams).
            if s.get_state() == StreamState::Creating {
                UNFINISHED.with(|u| u.borrow_mut().push(self.stream.clone()));
            } else {
                let _ = s.disconnect();
            }
        }
    }
}

thread_local! {
    /// Streams dropped while still being created, waiting to be closed once the server confirms them.
    static UNFINISHED: RefCell<Vec<Rc<RefCell<Stream>>>> = const { RefCell::new(Vec::new()) };
}

/// Closes streams that were dropped before the server finished creating them.
fn reap_unfinished_streams() {
    UNFINISHED.with(|u| {
        u.borrow_mut().retain(|st| {
            let Ok(mut s) = st.try_borrow_mut() else { return true };
            match s.get_state() {
                StreamState::Creating => true,
                StreamState::Ready => {
                    let _ = s.disconnect();
                    false
                }
                _ => false,
            }
        })
    });
}

#[derive(Default)]
struct VmicMods {
    null_sink: Option<u32>,
    remap: Option<u32>,
    mic_loop: Option<(u32, String)>,
    desk_loop: Option<(u32, String)>,
    share_sink: Option<u32>,
    hear_loop: Option<(u32, String)>,
    send_only_sink: Option<u32>,
    send_only_loop: Option<u32>,
}

#[derive(Default)]
struct Inner {
    voice:Option<(String,Meter)>,
    taps: HashMap<u32,(String,Meter)>,
    /// sink index -> (monitor source name, monitor source index)
    sinks: HashMap<u32, (String, u32)>,
    sink_names: HashMap<String, u32>,
    meters: HashMap<u32, Meter>,
    failed_meters: HashSet<(u32, u32)>,
    mic_meter: Option<(String, Meter)>,
    mods: VmicMods,
    our_modules: HashSet<u32>,
    /// Module loads/unloads in flight; we wait for them before deciding anything else.
    pending: u32,
    stale_cleanup_done: bool,
    vmic_failures: u32,
    /// Stream moves already requested: stream index -> target sink.
    moves: HashMap<u32, u32>,
    /// Playback streams carrying ticked browser tabs into the virtual mic.
    tab_streams: HashMap<crate::tab_audio::Key, Stream>,
}

#[derive(Default)]
struct Flags {
    sinks: Cell<bool>,
    sources: Cell<bool>,
    server: Cell<bool>,
    dirty: Cell<bool>,
}

pub fn run(shared: Arc<Mutex<Shared>>, rx: Receiver<Cmd>, repaint: impl Fn() + Clone + 'static) {
    loop {
        match session(&shared, &rx, repaint.clone()) {
            SessionEnd::Shutdown => return,
            SessionEnd::Lost => {
                crate::tab_audio::TAB_AUDIO.reset();
                crate::levels::MONITOR.store(false,std::sync::atomic::Ordering::Relaxed);
                {
                    let mut s = shared.lock().unwrap();
                    s.connected = false;
                    s.readers=None; s.endpoint=None;
                    s.streams.clear();
                    s.vmic.active = false;
                    s.vmic.desktop_stream = None;
                }
                repaint();
                // Wait a bit before reconnecting, but stay responsive to Shutdown.
                let until = Instant::now() + Duration::from_secs(1);
                while Instant::now() < until {
                    if let Ok(Cmd::Shutdown) = rx.try_recv() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

enum SessionEnd {
    Shutdown,
    Lost,
}

fn session(shared: &Arc<Mutex<Shared>>, rx: &Receiver<Cmd>, repaint: impl Fn() + Clone + 'static) -> SessionEnd {
    let mut props = Proplist::new().unwrap();
    let _ = props.set_str(properties::APPLICATION_NAME, "MicMixer");
    let _ = props.set_str(properties::APPLICATION_ID, "io.github.micmixer");
    let _ = props.set_str(properties::APPLICATION_ICON_NAME, "audio-input-microphone");

    let Some(mut ml) = Mainloop::new() else { return SessionEnd::Lost };
    let Some(ctx) = Context::new_with_proplist(&ml, "MicMixer", &props) else { return SessionEnd::Lost };
    let ctx = Rc::new(RefCell::new(ctx));
    if ctx.borrow_mut().connect(None, CtxFlags::NOFLAGS, None).is_err() {
        return SessionEnd::Lost;
    }

    // Wait for the connection.
    let start = Instant::now();
    loop {
        if let IterateResult::Quit(_) | IterateResult::Err(_) = ml.iterate(false) {
            return SessionEnd::Lost;
        }
        match ctx.borrow().get_state() {
            CtxState::Ready => {
                crate::clog!("linux: connected to the sound server");
                break;
            }
            CtxState::Failed | CtxState::Terminated => return SessionEnd::Lost,
            _ => {}
        }
        if start.elapsed() > Duration::from_secs(5) {
            return SessionEnd::Lost;
        }
        if let Ok(Cmd::Shutdown) = rx.try_recv() {
            return SessionEnd::Shutdown;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let inner = Rc::new(RefCell::new(Inner::default()));
    let flags = Rc::new(Flags::default());
    let events: Rc<RefCell<Vec<(Facility, SubOp, u32)>>> = Rc::default();

    {
        let mut s = shared.lock().unwrap();
        s.connected = true;
        s.streams.clear();
    }

    // Subscriptions.
    {
        let ev = events.clone();
        let mut c = ctx.borrow_mut();
        c.set_subscribe_callback(Some(Box::new(move |fac, op, idx| {
            if let (Some(f), Some(o)) = (fac, op) {
                ev.borrow_mut().push((f, o, idx));
            }
        })));
        c.subscribe(
            InterestMaskSet::SINK_INPUT | InterestMaskSet::SINK | InterestMaskSet::SOURCE | InterestMaskSet::SERVER,
            |_| {},
        );
    }

    // Server name (shown in the UI) + initial data.
    {
        let sh = shared.clone();
        ctx.borrow().introspect().get_server_info(move |info| {
            let mut s = sh.lock().unwrap();
            s.server_name = info.server_name.as_deref().unwrap_or("").to_string();
        });
    }
    flags.sinks.set(true);
    flags.sources.set(true);
    flags.server.set(true);
    request_all_sink_inputs(&ctx, shared, &inner, &flags);
    cleanup_stale_modules(&ctx, &inner, &flags);

    let mut last_dirty_check = Instant::now();
    let mut meters_paused = false;
    loop {
        // Sleep until the sound server sends something, or at most 20 ms (so UI commands are
        // picked up quickly) instead of spinning.
        if ml.prepare(Some(MicroSeconds(20_000))).is_err() || ml.poll().is_err() || ml.dispatch().is_err() {
            return SessionEnd::Lost;
        }
        match ctx.borrow().get_state() {
            CtxState::Failed | CtxState::Terminated => return SessionEnd::Lost,
            _ => {}
        }
        feed_tabs(&ctx, shared, &inner);
        reap_unfinished_streams();
        // Window shown/hidden: pause or resume the level meters.
        let hidden = shared.lock().unwrap().ui_hidden();
        if hidden != meters_paused {
            meters_paused = hidden;
            flags.dirty.set(true);
        }

        // Subscription events.
        let evs: Vec<_> = events.borrow_mut().drain(..).collect();
        for (fac, op, idx) in evs {
            match fac {
                Facility::SinkInput => match op {
                    SubOp::Removed => {
                        let mut s = shared.lock().unwrap();
                        s.streams.remove(&idx);
                        if s.vmic.desktop_stream.map(|d| d.0) == Some(idx) {
                            s.vmic.desktop_stream = None;
                        }
                        flags.dirty.set(true);
                    }
                    _ => request_sink_input(&ctx, shared, &inner, &flags, idx),
                },
                Facility::Sink => flags.sinks.set(true),
                Facility::Source => flags.sources.set(true),
                Facility::Server => flags.server.set(true),
                _ => {}
            }
        }

        if flags.sinks.replace(false) {
            request_sinks(&ctx, &inner, &flags);
        }
        if flags.sources.replace(false) {
            request_sources(&ctx, shared, &flags);
        }
        if flags.server.replace(false) {
            let sh = shared.clone();
            let fl = flags.clone();
            ctx.borrow().introspect().get_server_info(move |info| {
                let mut s = sh.lock().unwrap();
                s.default_sink = info.default_sink_name.as_deref().unwrap_or("").to_string();
                s.default_source = info.default_source_name.as_deref().unwrap_or("").to_string();
                fl.dirty.set(true);
            });
        }

        // Commands from the UI.
        loop {
            match rx.try_recv() {
                Ok(Cmd::Shutdown) | Err(TryRecvError::Disconnected) => {
                    shutdown(&mut ml, &ctx, &inner, shared);
                    return SessionEnd::Shutdown;
                }
                Ok(Cmd::Repair)=>{
                    let enabled=shared.lock().unwrap().vmic.enabled;
                    shutdown(&mut ml,&ctx,&inner,shared);
                    shared.lock().unwrap().vmic.enabled=enabled;
                    return SessionEnd::Lost;
                }
                Ok(cmd) => handle_cmd(&ctx, shared, &flags, cmd),
                Err(TryRecvError::Empty) => break,
            }
        }

        // Periodically re-check (covers meter streams that failed or finished connecting).
        if last_dirty_check.elapsed() > Duration::from_millis(500) {
            flags.dirty.set(true);
            last_dirty_check = Instant::now();
            let endpoint=shared.lock().unwrap().endpoint;
            if let Some(endpoint)=endpoint{
                let sh=shared.clone();
                let mut count=0;
                ctx.borrow().introspect().get_source_output_info_list(move|r|match r{
                    ListResult::Item(i) if i.source==endpoint && !i.corked=>count+=1,
                    ListResult::End=>{let mut s=sh.lock().unwrap();if s.endpoint==Some(endpoint){s.readers=Some(count);}},
                    ListResult::Error=>sh.lock().unwrap().readers=None,
                    _=>{}
                });
            }
        }
        if flags.dirty.replace(false) {
            reconcile_meters(&ctx, shared, &inner, &repaint);
            pause_meters(&inner, meters_paused);
            reconcile_vmic(&ctx, shared, &inner, &flags);
            repaint();
        }

    }
}

/// Pull all inputs into the master block. Keep local playback and preview out of that mix.
fn feed_tabs(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>) {
    use crate::tab_audio::{RATE, TAB_AUDIO};
    let (active, gain) = {
        let s = shared.lock().unwrap();
        (s.vmic.enabled && s.vmic.active, s.vmic.desktop_volume / 100.0)
    };
    let speakers=real_default_sink(shared,inner).map(|x|x.1);
    let mut inn = inner.borrow_mut();
    if !active {
        inn.voice=None;
        inn.taps.clear();
        for (_, mut st) in inn.tab_streams.drain() {
            let _ = st.disconnect();
        }
        return;
    }
    let preview=crate::levels::MONITOR.load(std::sync::atomic::Ordering::Relaxed);
    let master=(0,-4,0);
    let mut keys=vec![master];
    if preview&&speakers.is_some(){keys.push((0,-5,0));}
    let mut sends=Vec::new();
    for k in TAB_AUDIO.keys(){
        if k.1>=0 {sends.push((k,None));}
        else if k.1 == -3 && inn.voice.is_some(){sends.push((k,Some("@mic".to_owned())));}
        else if let Some((name,m))=inn.taps.get(&k.2){
            if k.1== -1{sends.push((k,Some(name.clone())));}
            if k.1== -2&&Some(&m.sink)==inn.sink_names.get(SHARE_SINK){keys.push(k);}
        }
    }
    inn.tab_streams.retain(|k, st| {
        let keep = keys.contains(k) && !matches!(st.get_state(), StreamState::Failed | StreamState::Terminated);
        if !keep {
            let _ = st.disconnect();
        }
        keep
    });
    for key in keys {
        let local=key!=master;
        let dest=if local{let Some(name)=speakers.as_deref() else{continue};name}else{MIX_SINK};
        if !inn.tab_streams.contains_key(&key) {
            let spec = Spec { format: Format::S16le, channels: 2, rate: RATE };
            let Some(mut props) = Proplist::new() else { continue };
            let _ = props.set_str(properties::APPLICATION_ID, "io.github.micmixer");
            let _ = props.set_str(properties::APPLICATION_NAME, "MicMixer");
            let _ = props.set_str(properties::MEDIA_NAME, "micmixer_tab");
            let Some(mut st) = Stream::new_with_proplist(&mut ctx.borrow_mut(), "micmixer_tab", &spec, None, &mut props)
            else {
                continue;
            };
            // Keep the final render queue short for headphone monitoring.
            let bytes_per_ms = RATE / 1000 * 4;
            let attr = BufferAttr {
                maxlength: u32::MAX,
                tlength: bytes_per_ms * 80,
                prebuf: bytes_per_ms * 40,
                minreq: bytes_per_ms*10,
                fragsize: u32::MAX,
            };
            if st.connect_playback(Some(dest), Some(&attr), StreamFlags::ADJUST_LATENCY, None, None).is_ok() {
                inn.tab_streams.insert(key, st);
            }
            continue;
        }
        let app=inn.taps.get(&key.2).filter(|_|key.1<0).map(|a|a.0.clone());
        let st = inn.tab_streams.get_mut(&key).unwrap();
        if st.get_state() != StreamState::Ready {
            continue;
        }
        let Some(writable) = st.writable_size() else { continue };
        let n=(writable/2).min(7680)&!1;
        if n==0{continue}
        let bytes:Vec<u8>=if key==master{
            let mut out=vec![0f32;n];
            for (source,app) in &sends{
                let samples=TAB_AUDIO.take(*source,n);
                let g=match app.as_deref(){
                    Some("@mic")=>1.,
                    Some(name)=>{
                        let g=gain*crate::levels::gain(name);
                        crate::levels::peak(name,samples.iter().map(|x|x.unsigned_abs()).max().unwrap_or(0) as f32*g/32768.);
                        g
                    }
                    None=>crate::tab_audio::tab_gain(*source,gain,samples.iter())
                };
                for (x,v) in out.iter_mut().zip(samples){*x+=v as f32*g/32768.;}
            }
            crate::levels::process(&mut out);
            let bytes:Vec<_>=out.iter().flat_map(|v|((v*32767.) as i16).to_le_bytes()).collect();
            if preview&&speakers.is_some(){TAB_AUDIO.push((0,-5,0),&bytes);}
            bytes
        }else{
            let samples=TAB_AUDIO.take(key,n);
            if samples.is_empty(){continue}
            let g=if key.1== -5{0.25}else{
                let name=format!("hear:{}",app.unwrap());
                let g=crate::levels::gain(&name);
                crate::levels::peak(&name,samples.iter().map(|x|x.unsigned_abs()).max().unwrap_or(0) as f32*g/32768.);
                g
            };
            samples.iter().flat_map(|s|((*s as f32*g) as i16).to_le_bytes()).collect()
        };
        let _ = st.write(&bytes, None, 0, SeekMode::Relative);
    }
}

/// Cork (pause) every level-meter stream while the window is hidden; uncork when it's back.
fn pause_meters(inner: &Rc<RefCell<Inner>>, pause: bool) {
    let mut inn = inner.borrow_mut();
    let inn = &mut *inn;
    let all = inn.meters.values_mut().chain(inn.mic_meter.as_mut().map(|(_, m)| m));
    for m in all {
        if m.corked == pause {
            continue;
        }
        let Ok(mut s) = m.stream.try_borrow_mut() else { continue };
        // Only a connected stream can be corked; others are handled on a later pass.
        if s.get_state() != StreamState::Ready {
            continue;
        }
        if pause {
            s.cork(None);
        } else {
            s.uncork(None);
        }
        m.corked = pause;
    }
}

fn handle_cmd(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, flags: &Rc<Flags>, cmd: Cmd) {
    let mut intro = ctx.borrow().introspect();
    match cmd {
        Cmd::StreamVolume(list, pct) => {
            for (idx, ch) in list {
                intro.set_sink_input_volume(idx, &volumes(pct, ch), None);
            }
        }
        Cmd::StreamMute(list, m) => {
            for idx in list {
                intro.set_sink_input_mute(idx, m, None);
            }
        }
        Cmd::MicVolume(pct) => {
            let s = shared.lock().unwrap();
            if let Some(mic) = s.mic() {
                intro.set_source_volume_by_name(&mic.name, &volumes(pct, mic.channels), None);
            }
        }
        Cmd::MicMute(m) => {
            let s = shared.lock().unwrap();
            if !s.mic_name.is_empty() {
                intro.set_source_mute_by_name(&s.mic_name, m, None);
            }
        }
        Cmd::DesktopMixVolume(pct) => shared.lock().unwrap().vmic.desktop_volume=pct,
        Cmd::Reconcile => flags.dirty.set(true),
        Cmd::DefaultInput(restore)=>{
            let mut s=shared.lock().unwrap();
            let target=if restore{
                let Some(saved)=s.previous_default.clone() else{return};saved
            }else{
                if s.default_source.is_empty()||s.default_source==VIRTUAL_MIC||!s.vmic.active{return}
                s.previous_default=Some(s.default_source.clone());
                VIRTUAL_MIC.to_string()
            };
            drop(s);
            let sh=shared.clone();
            ctx.borrow_mut().set_default_source(&target,move|ok|{
                if ok && restore{sh.lock().unwrap().previous_default=None}
            });
        }
        Cmd::Repair|Cmd::Shutdown => {}
    }
}

fn store_sink_input(shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>, info: &SinkInputInfo) {
    let media = info.proplist.get_str(properties::MEDIA_NAME).unwrap_or_default();
    let ours = info.owner_module.is_some_and(|m| inner.borrow().our_modules.contains(&m))
        || media.starts_with(TAG)
        || info.proplist.get_str(properties::APPLICATION_ID).as_deref() == Some("io.github.micmixer");
    let mut s = shared.lock().unwrap();
    if ours {
        if media == DESKTOP_LOOP_NAME {
            s.vmic.desktop_stream = Some((info.index, info.volume.len()));
            s.vmic.desktop_volume = pct_of(&info.volume);
        }
        return;
    }
    // Filter streams that are not meant to be user-controllable (e.g. other tools' peak monitors).
    if !info.has_volume {
        return;
    }
    let name = app_name(&info.proplist);
    let peak = s.streams.get(&info.index).map(|e| e.peak).unwrap_or(0.0);
    s.streams.insert(
        info.index,
        StreamEntry {
            index: info.index,
            app_key: name.to_lowercase(),
            app_name: name,
            sink: info.sink,
            channels: info.volume.len(),
            volume: pct_of(&info.volume),
            muted: info.mute,
            corked: info.corked,
            peak,
            pid: info
                .proplist
                .get_str(properties::APPLICATION_PROCESS_ID)
                .and_then(|p| p.parse().ok())
                .unwrap_or(0),
            binary: info
                .proplist
                .get_str(properties::APPLICATION_PROCESS_BINARY)
                .unwrap_or_default()
                .to_lowercase(),
        },
    );
}

fn request_all_sink_inputs(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>) {
    let (sh, inn, fl) = (shared.clone(), inner.clone(), flags.clone());
    ctx.borrow().introspect().get_sink_input_info_list(move |r| match r {
        ListResult::Item(info) => store_sink_input(&sh, &inn, info),
        _ => fl.dirty.set(true),
    });
}

fn request_sink_input(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>, idx: u32) {
    let (sh, inn, fl) = (shared.clone(), inner.clone(), flags.clone());
    ctx.borrow().introspect().get_sink_input_info(idx, move |r| match r {
        ListResult::Item(info) => store_sink_input(&sh, &inn, info),
        _ => fl.dirty.set(true),
    });
}

fn request_sinks(ctx: &Rc<RefCell<Context>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>) {
    let collected: Rc<RefCell<Vec<(u32, String, String, u32)>>> = Rc::default();
    let (inn, fl) = (inner.clone(), flags.clone());
    ctx.borrow().introspect().get_sink_info_list(move |r: ListResult<&SinkInfo>| match r {
        ListResult::Item(i) => collected.borrow_mut().push((
            i.index,
            i.name.as_deref().unwrap_or("").to_string(),
            i.monitor_source_name.as_deref().unwrap_or("").to_string(),
            i.monitor_source,
        )),
        ListResult::End => {
            let mut inn = inn.borrow_mut();
            inn.sinks.clear();
            inn.sink_names.clear();
            for (idx, name, mon, mon_idx) in collected.borrow_mut().drain(..) {
                inn.sinks.insert(idx, (mon, mon_idx));
                inn.sink_names.insert(name, idx);
            }
            fl.dirty.set(true);
        }
        ListResult::Error => {}
    });
}

fn request_sources(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, flags: &Rc<Flags>) {
    let mut endpoint=None;
    let collected: Rc<RefCell<Vec<SourceEntry>>> = Rc::default();
    let (sh, fl) = (shared.clone(), flags.clone());
    ctx.borrow().introspect().get_source_info_list(move |r: ListResult<&SourceInfo>| match r {
        ListResult::Item(i) => {
            let name = i.name.as_deref().unwrap_or("").to_string();
            if name==VIRTUAL_MIC{endpoint=Some(i.index);}
            if i.monitor_of_sink.is_some() || name.starts_with(TAG) || name.is_empty() {
                return;
            }
            collected.borrow_mut().push(SourceEntry {
                description: i.description.as_deref().unwrap_or(&name).to_string(),
                name,
                channels: i.volume.len(),
                volume: pct_of(&i.volume),
                muted: i.mute,
            });
        }
        ListResult::End => {
            let mut v = std::mem::take(&mut *collected.borrow_mut());
            v.sort_by_key(|a| a.description.to_lowercase());
            let mut s=sh.lock().unwrap();
            if s.endpoint!=endpoint{s.readers=None;}
            s.endpoint=endpoint;
            s.sources=v;
            fl.dirty.set(true);
        }
        ListResult::Error => {}
    });
}

fn new_meter(
    ctx: &Rc<RefCell<Context>>,
    shared: &Arc<Mutex<Shared>>,
    device: &str,
    monitor_stream: Option<u32>,
    target: MeterTarget,
    repaint: &(impl Fn() + Clone + 'static),
) -> Option<Rc<RefCell<Stream>>> {
    let spec = Spec { format: Format::FLOAT32NE, channels: 1, rate: 25 };
    let mut props = Proplist::new()?;
    let _ = props.set_str(properties::APPLICATION_ID, "io.github.micmixer");
    let _ = props.set_str(properties::APPLICATION_NAME, "MicMixer");
    let _ = props.set_str(properties::MEDIA_NAME, "micmixer_peak");
    let stream = Stream::new_with_proplist(&mut ctx.borrow_mut(), "micmixer_peak", &spec, None, &mut props)?;
    let stream = Rc::new(RefCell::new(stream));
    {
        let mut s = stream.borrow_mut();
        if let Some(si) = monitor_stream {
            s.set_monitor_stream(si).ok()?;
        }
        let weak: Weak<RefCell<Stream>> = Rc::downgrade(&stream);
        let sh = shared.clone();
        let rp = repaint.clone();
        let _ = &rp;
        s.set_read_callback(Some(Box::new(move |_len| {
            let Some(st) = weak.upgrade() else { return };
            let Ok(mut st) = st.try_borrow_mut() else { return };
            let mut peak = 0.0f32;
            let mut got = false;
            loop {
                match st.peek() {
                    Ok(PeekResult::Empty) => break,
                    Ok(PeekResult::Hole(_)) => {
                        let _ = st.discard();
                    }
                    Ok(PeekResult::Data(d)) => {
                        for c in d.chunks_exact(4) {
                            let v = f32::from_ne_bytes([c[0], c[1], c[2], c[3]]).abs();
                            if v.is_finite() {
                                peak = peak.max(v);
                            }
                        }
                        got = true;
                        let _ = st.discard();
                    }
                    Err(_) => break,
                }
            }
            if !got {
                return;
            }
            let mut s = sh.lock().unwrap();
            match target {
                MeterTarget::Stream(i) => {
                    if let Some(e) = s.streams.get_mut(&i) {
                        e.peak = peak;
                    }
                }
                MeterTarget::Mic => s.mic_peak = peak,
            }
        })));
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: 4,
        };
        let fl = StreamFlags::DONT_MOVE
            | StreamFlags::PEAK_DETECT
            | StreamFlags::ADJUST_LATENCY
            | StreamFlags::DONT_INHIBIT_AUTO_SUSPEND;
        s.connect_record(Some(device), Some(&attr), fl).ok()?;
    }
    Some(stream)
}

fn reconcile_meters(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>, repaint: &(impl Fn() + Clone + 'static)) {
    // Effective mic.
    let (streams, mic_name) = {
        let mut s = shared.lock().unwrap();
        let exists = |n: &str| s.sources.iter().any(|x| x.name == n);
        let mic = match &s.preferred_mic {
            Some(p) if exists(p) => p.clone(),
            _ if s.default_source==VIRTUAL_MIC && exists(&s.mic_name)=>s.mic_name.clone(),
            _ if exists(&s.default_source) => s.default_source.clone(),
            _ => s.sources.first().map(|x| x.name.clone()).unwrap_or_default(),
        };
        if s.mic_name != mic {
            s.mic_name = mic.clone();
            s.mic_peak = 0.0;
        }
        let streams: Vec<(u32, u32)> = s.streams.values().map(|e| (e.index, e.sink)).collect();
        (streams, mic)
    };

    let mut inn = inner.borrow_mut();
    let live: HashSet<u32> = streams.iter().map(|x| x.0).collect();

    // Drop meters for gone / moved / failed streams.
    let mut drop_list = vec![];
    for (idx, m) in inn.meters.iter() {
        let moved = streams.iter().any(|(i, s)| i == idx && *s != m.sink);
        let failed = matches!(m.stream.borrow().get_state(), StreamState::Failed | StreamState::Terminated);
        if !live.contains(idx) || moved || failed {
            drop_list.push((*idx, failed && !moved));
        }
    }
    for (idx, failed) in drop_list {
        if let Some(m) = inn.meters.remove(&idx) {
            if failed {
                inn.failed_meters.insert((idx, m.sink));
            }
        }
    }
    inn.failed_meters.retain(|(i, _)| live.contains(i));

    for (idx, sink) in streams {
        if inn.meters.contains_key(&idx) || inn.failed_meters.contains(&(idx, sink)) {
            continue;
        }
        let Some((_, mon_idx)) = inn.sinks.get(&sink).cloned() else { continue };
        match new_meter(ctx, shared, &mon_idx.to_string(), Some(idx), MeterTarget::Stream(idx), repaint) {
            Some(st) => {
                inn.meters.insert(idx, Meter { stream: st, sink, corked: false });
            }
            None => {
                inn.failed_meters.insert((idx, sink));
            }
        }
    }

    // Mic meter.
    let need_new = match &inn.mic_meter {
        Some((n, m)) => {
            *n != mic_name || matches!(m.stream.borrow().get_state(), StreamState::Failed | StreamState::Terminated)
        }
        None => true,
    };
    if need_new {
        inn.mic_meter = None;
        if !mic_name.is_empty() {
            if let Some(st) = new_meter(ctx, shared, &mic_name, None, MeterTarget::Mic, repaint) {
                inn.mic_meter = Some((mic_name, Meter { stream: st, sink: u32::MAX, corked: false }));
            }
        }
    }
}

fn load_module(
    ctx: &Rc<RefCell<Context>>,
    inner: &Rc<RefCell<Inner>>,
    shared: &Arc<Mutex<Shared>>,
    flags: &Rc<Flags>,
    name: &str,
    args: String,
    store: impl Fn(&mut VmicMods, u32) + 'static,
) {
    inner.borrow_mut().pending += 1;
    let (inn, sh, fl) = (inner.clone(), shared.clone(), flags.clone());
    let what = name.to_string();
    ctx.borrow().introspect().load_module(name, &args, move |idx| {
        let mut i = inn.borrow_mut();
        i.pending -= 1;
        fl.dirty.set(true);
        if idx == u32::MAX {
            i.vmic_failures += 1;
            crate::clog!("linux: loading {what} failed");
            sh.lock().unwrap().vmic.error = Some(format!("Audio server refused to load {what}"));
            return;
        }
        i.our_modules.insert(idx);
        store(&mut i.mods, idx);
    });
}

fn unload_module(ctx: &Rc<RefCell<Context>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>, idx: u32) {
    inner.borrow_mut().pending += 1;
    let (inn, fl) = (inner.clone(), flags.clone());
    ctx.borrow().introspect().unload_module(idx, move |_| {
        let mut i = inn.borrow_mut();
        i.pending -= 1;
        i.our_modules.remove(&idx);
        fl.dirty.set(true);
    });
}

/// Remove virtual-mic modules left behind by a previous run that was killed.
fn cleanup_stale_modules(ctx: &Rc<RefCell<Context>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>) {
    inner.borrow_mut().pending += 1;
    let found: Rc<RefCell<Vec<u32>>> = Rc::default();
    let (inn, fl, c) = (inner.clone(), flags.clone(), ctx.clone());
    ctx.borrow().introspect().get_module_info_list(move |r| match r {
        ListResult::Item(m) => {
            if m.argument.as_deref().is_some_and(|a| a.contains(TAG)) {
                found.borrow_mut().push(m.index);
            }
        }
        _ => {
            let list = std::mem::take(&mut *found.borrow_mut());
            {
                let mut i = inn.borrow_mut();
                i.pending -= 1;
                i.stale_cleanup_done = true;
            }
            // Unload remote loopbacks first, the sink last.
            for idx in list.into_iter().rev() {
                let Ok(ctxb) = c.try_borrow() else { continue };
                inn.borrow_mut().pending += 1;
                let (inn2, fl2) = (inn.clone(), fl.clone());
                ctxb.introspect().unload_module(idx, move |_| {
                    inn2.borrow_mut().pending -= 1;
                    fl2.dirty.set(true);
                });
            }
            fl.dirty.set(true);
        }
    });
}

impl VmicMods {
    /// Module indices in safe unload order (loopbacks first, sinks last).
    fn unload_order(self) -> Vec<u32> {
        [
            self.mic_loop.map(|m| m.0),
            self.desk_loop.map(|m| m.0),
            self.hear_loop.map(|m| m.0),
            self.send_only_loop,
            self.remap,
            self.share_sink,
            self.send_only_sink,
            self.null_sink,
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// Index of the user's real output device (the default sink, unless that is one of ours).
fn real_default_sink(shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>) -> Option<(u32, String)> {
    let name = shared.lock().unwrap().default_sink.clone();
    if name.is_empty() || name.starts_with(TAG) {
        return None;
    }
    inner.borrow().sink_names.get(&name).map(|i| (*i, name))
}

/// Move ticked apps' streams onto the shared sink and everything else off it.
fn reconcile_routing(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>) {
    let share_idx = inner.borrow().sink_names.get(SHARE_SINK).copied();
    let Some(share_idx) = share_idx else {
        inner.borrow_mut().moves.clear();
        return;
    };
    let Some((default_idx, _)) = real_default_sink(shared, inner) else { return };
    let send_only_idx = inner.borrow().sink_names.get(SEND_ONLY_SINK).copied();
    let (active, wanted): (bool, Vec<(u32, u32)>) = {
        let s = shared.lock().unwrap();
        let active = s.vmic.enabled;
        let list = s
            .streams
            .values()
            .filter_map(|e| {
                let send = active && s.shared_apps.contains(&e.app_key);
                let target = if send && s.send_only_apps.contains(&e.app_key) && send_only_idx.is_some() {
                    send_only_idx.unwrap()
                } else if send {
                    share_idx
                } else if e.sink == share_idx || Some(e.sink) == send_only_idx {
                    default_idx
                } else {
                    return None;
                };
                (e.sink != target).then_some((e.index, target))
            })
            .collect();
        (active, list)
    };
    let mut taps=std::mem::take(&mut inner.borrow_mut().taps);
    let old:Vec<_>=taps.keys().copied().collect();
    let s=shared.lock().unwrap();
    taps.retain(|id,(key,m)|active&&s.streams.get(id).is_some_and(|e|e.sink==m.sink&&e.app_key==*key&&s.shared_apps.contains(key))&&!matches!(m.stream.borrow().get_state(),StreamState::Failed|StreamState::Terminated));
    for id in old.into_iter().filter(|id|!taps.contains_key(id)){
        for kind in [-1,-2]{crate::tab_audio::TAB_AUDIO.drop_source((0,kind,id));}
    }
    for e in s.streams.values().filter(|e|active&&s.shared_apps.contains(&e.app_key)&&(e.sink==share_idx||Some(e.sink)==send_only_idx)){
        if taps.contains_key(&e.index){continue}
        if let Some((device,_))=inner.borrow().sinks.get(&e.sink){
            if let Some(stream)=tap(ctx,device,e.index,e.sink==share_idx){
                taps.insert(e.index,(e.app_key.clone(),Meter{stream,sink:e.sink,corked:false}));
            }
        }
    }
    drop(s);
    inner.borrow_mut().taps=taps;
    let mut inn = inner.borrow_mut();
    let live: HashSet<u32> = wanted.iter().map(|w| w.0).collect();
    inn.moves.retain(|k, _| live.contains(k));
    let mut intro = ctx.borrow().introspect();
    for (idx, target) in wanted {
        if inn.moves.get(&idx) == Some(&target) {
            continue;
        }
        inn.moves.insert(idx, target);
        intro.move_sink_input_by_index(idx, target, None);
    }
}

fn reconcile_vmic(ctx: &Rc<RefCell<Context>>, shared: &Arc<Mutex<Shared>>, inner: &Rc<RefCell<Inner>>, flags: &Rc<Flags>) {
    {
        let i = inner.borrow();
        if i.pending > 0 || !i.stale_cleanup_done {
            return;
        }
    }
    let (enabled, mic) = {
        let s = shared.lock().unwrap();
        (s.vmic.enabled, s.mic_name.clone())
    };


    if !enabled {
        // Send shared apps back to the speakers first, then remove our devices.
        reconcile_routing(ctx, shared, inner);
        let mods = std::mem::take(&mut inner.borrow_mut().mods);
        for idx in mods.unload_order() {
            unload_module(ctx, inner, flags, idx);
        }
        inner.borrow_mut().vmic_failures = 0;
        let mut s = shared.lock().unwrap();
        s.vmic.active = false;
        s.vmic.error = None;
        s.vmic.desktop_stream = None;
        return;
    }

    if inner.borrow().vmic_failures >= 3 {
        // Do not hammer the server; the error is shown in the UI.
        return;
    }

    let mods = {
        let i = inner.borrow();
        (
            i.mods.null_sink.is_some(),
            i.mods.share_sink.is_some(),
            i.mods.remap.is_some(),
            i.mods.mic_loop.clone(),
            i.mods.desk_loop.is_some(),
            i.mods.hear_loop.clone(),
            i.mods.send_only_sink.is_some(),
            i.mods.send_only_loop.is_some(),
        )
    };
    let (has_mix, has_share, has_remap, _mic_loop, _has_desk, _hear_loop, has_so_sink, _has_so_loop) = mods;

    if !has_mix {
        load_module(
            ctx,
            inner,
            shared,
            flags,
            "module-null-sink",
            format!("sink_name={MIX_SINK} sink_properties='device.description=\"MicMixer Mix (internal)\"'"),
            |m, i| m.null_sink = Some(i),
        );
        return;
    }
    if !has_share {
        load_module(
            ctx,
            inner,
            shared,
            flags,
            "module-null-sink",
            format!("sink_name={SHARE_SINK} sink_properties='device.description=\"MicMixer Shared Apps (internal)\"'"),
            |m, i| m.share_sink = Some(i),
        );
        return;
    }
    if !has_so_sink {
        load_module(
            ctx,
            inner,
            shared,
            flags,
            "module-null-sink",
            format!(
                "sink_name={SEND_ONLY_SINK} sink_properties='device.description=\"MicMixer Send Only (internal)\"'"
            ),
            |m, i| m.send_only_sink = Some(i),
        );
        return;
    }
    if !has_remap {
        load_module(
            ctx,
            inner,
            shared,
            flags,
            "module-remap-source",
            format!(
                "master={MIX_SINK}.monitor source_name={VIRTUAL_MIC} \
                 source_properties='device.description=\"MicMixer Virtual Mic\"'"
            ),
            |m, i| m.remap = Some(i),
        );
        return;
    }

    // Capture the selected mic into the same render block as media, before limiting.
    {
        let mut i=inner.borrow_mut();
        if i.voice.as_ref().is_some_and(|(name,m)|*name!=mic||matches!(m.stream.borrow().get_state(),StreamState::Failed|StreamState::Terminated)){
            i.voice=None;
            crate::tab_audio::TAB_AUDIO.drop_source((0,-3,u32::MAX));
        }
        if i.voice.is_none()&&!mic.is_empty(){
            if let Some(stream)=tap(ctx,&mic,u32::MAX,false){
                i.voice=Some((mic,Meter{stream,sink:0,corked:false}));
            }
        }
    }
    // Separate each sender before applying its send level.
    {
        let mut s=shared.lock().unwrap();
        if s.vmic.desktop_stream.is_none(){s.vmic.desktop_stream=Some((0,2));s.vmic.desktop_volume=100.;}
    }
    reconcile_routing(ctx, shared, inner);
    let mut s = shared.lock().unwrap();
    s.vmic.active = s.endpoint.is_some();
    s.vmic.error = if inner.borrow().taps.values().any(|(_,m)|m.stream.borrow().get_state()==StreamState::Failed){
        Some("A per-app monitor failed. Check PipeWire or PulseAudio and reconnect audio.".into())
    }else{None};
}

fn shutdown(ml: &mut Mainloop, ctx: &Rc<RefCell<Context>>, inner: &Rc<RefCell<Inner>>, shared: &Arc<Mutex<Shared>>) {
    {
        let mut i = inner.borrow_mut();
        i.meters.clear();
        i.mic_meter = None;
    }
    let flags = Rc::new(Flags::default());
    // Wait for in-flight loads so their modules can be unloaded too.
    let deadline = Instant::now() + Duration::from_millis(1500);
    while inner.borrow().pending > 0 && Instant::now() < deadline {
        ml.iterate(false);
        std::thread::sleep(Duration::from_millis(2));
    }
    // Put shared apps back on the real output before removing the shared sink.
    shared.lock().unwrap().vmic.enabled = false;
    inner.borrow_mut().moves.clear();
    reconcile_routing(ctx, shared, inner);
    let mods = std::mem::take(&mut inner.borrow_mut().mods);
    for idx in mods.unload_order() {
        unload_module(ctx, inner, &flags, idx);
    }
    while inner.borrow().pending > 0 && Instant::now() < deadline {
        ml.iterate(false);
        std::thread::sleep(Duration::from_millis(2));
    }
    ctx.borrow_mut().disconnect();
    shared.lock().unwrap().connected = false;
}

fn tap(ctx:&Rc<RefCell<Context>>,device:&str,id:u32,hear:bool)->Option<Rc<RefCell<Stream>>>{
    let spec=Spec{format:Format::S16le,channels:2,rate:48000};
    let mut props=Proplist::new()?;
    props.set_str(properties::APPLICATION_ID,"io.github.micmixer").ok()?;
    let mut st=Stream::new_with_proplist(&mut ctx.borrow_mut(),"micmixer_send",&spec,None,&mut props)?;
    if id!=u32::MAX{st.set_monitor_stream(id).ok()?;}
    let stream=Rc::new(RefCell::new(st));
    let weak=Rc::downgrade(&stream);
    stream.borrow_mut().set_read_callback(Some(Box::new(move |_|{
        let Some(s)=weak.upgrade() else{return};
        let Ok(mut s)=s.try_borrow_mut() else{return};
        loop{
            match s.peek(){
                Ok(PeekResult::Data(d))=>{
                    crate::tab_audio::TAB_AUDIO.push((0,if id==u32::MAX{-3}else{-1},id),d);
                    if hear{crate::tab_audio::TAB_AUDIO.push((0,-2,id),d);}
                },
                Ok(PeekResult::Hole(_))=>{},
                _=>break,
            }
            if s.discard().is_err(){break}
        }
    })));
    let attr=BufferAttr{maxlength:u32::MAX,tlength:u32::MAX,prebuf:u32::MAX,minreq:u32::MAX,fragsize:3840};
    stream.borrow_mut().connect_record(Some(device),Some(&attr),StreamFlags::ADJUST_LATENCY|StreamFlags::DONT_MOVE).ok()?;
    Some(stream)
}
