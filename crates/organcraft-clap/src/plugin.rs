//! CLAP 1.2.2 descriptor, factory, plug-in lifecycle, and real-time audio processing.

use crate::engine::ClapOrganEngine;
use crate::ext;
use crate::loader::{Loader, Origin};
use crate::params::{
    param_index, GuiMsg, N_PARAMS, PARAM_REGISTRATION, PARAM_ROTARY_FAST, PARAM_SWELL,
};
use clap_sys::events::{
    clap_event_header, clap_event_midi, clap_event_note, clap_event_param_gesture,
    clap_event_param_value, clap_output_events, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI,
    CLAP_EVENT_NOTE_CHOKE, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_GESTURE_BEGIN,
    CLAP_EVENT_PARAM_GESTURE_END, CLAP_EVENT_PARAM_VALUE,
};
use clap_sys::ext::params::{clap_host_params, CLAP_EXT_PARAMS, CLAP_PARAM_RESCAN_VALUES};
use clap_sys::factory::plugin_factory::clap_plugin_factory;
use clap_sys::host::clap_host;
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::plugin_features::{
    CLAP_PLUGIN_FEATURE_INSTRUMENT, CLAP_PLUGIN_FEATURE_STEREO, CLAP_PLUGIN_FEATURE_SYNTHESIZER,
};
use clap_sys::process::{clap_process, CLAP_PROCESS_CONTINUE, CLAP_PROCESS_ERROR};
use clap_sys::version::CLAP_VERSION;
use std::ffi::{c_char, c_void, CStr};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Plug-in identifier reported to CLAP hosts (SoundCraft, REAPER, Bitwig, etc.).
pub const ENTRY_ID: &CStr = c"dev.sandraschi.organcraft";

struct Features([*const c_char; 4]);
// SAFETY: all pointers refer to immutable static C string literals.
unsafe impl Sync for Features {}

static FEATURES: Features = Features([
    CLAP_PLUGIN_FEATURE_INSTRUMENT.as_ptr(),
    CLAP_PLUGIN_FEATURE_SYNTHESIZER.as_ptr(),
    CLAP_PLUGIN_FEATURE_STEREO.as_ptr(),
    std::ptr::null(),
]);

pub(crate) static DESCRIPTOR: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: ENTRY_ID.as_ptr(),
    name: c"OrganCraft".as_ptr(),
    vendor: c"Sandra Schipal".as_ptr(),
    url: c"https://github.com/sandraschi/organcraft".as_ptr(),
    manual_url: c"https://github.com/sandraschi/organcraft".as_ptr(),
    support_url: c"https://github.com/sandraschi/organcraft/issues".as_ptr(),
    version: c"0.1.0".as_ptr(),
    description: c"Pure-Rust pipe organ (GrandOrgue ODF) and tonewheel instrument".as_ptr(),
    features: FEATURES.0.as_ptr(),
};

pub(crate) static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(factory_count),
    get_plugin_descriptor: Some(factory_descriptor),
    create_plugin: Some(factory_create),
};

unsafe extern "C" fn factory_count(_f: *const clap_plugin_factory) -> u32 {
    1
}

unsafe extern "C" fn factory_descriptor(
    _f: *const clap_plugin_factory,
    index: u32,
) -> *const clap_plugin_descriptor {
    if index == 0 {
        &DESCRIPTOR
    } else {
        std::ptr::null()
    }
}

unsafe extern "C" fn factory_create(
    _f: *const clap_plugin_factory,
    host: *const clap_host,
    plugin_id: *const c_char,
) -> *const clap_plugin {
    if plugin_id.is_null() {
        return std::ptr::null();
    }
    // SAFETY: host passes a NUL-terminated id; null was checked above.
    if unsafe { CStr::from_ptr(plugin_id) } != ENTRY_ID {
        return std::ptr::null();
    }
    Plugin::create(host)
}

/// Live CLAP plug-in instance stored behind `clap_plugin.plugin_data`.
pub(crate) struct Plugin {
    clap: clap_plugin,
    pub(crate) host: *const clap_host,
    pub(crate) engine: Arc<Mutex<ClapOrganEngine>>,
    pub(crate) param_cache: Arc<[AtomicU32; N_PARAMS]>,
    control_stop: Option<Arc<AtomicBool>>,
    /// The editor window, if open (main thread only).
    #[cfg(windows)]
    pub(crate) editor: std::cell::RefCell<Option<crate::gui::Editor>>,
    /// Editor zoom (`f32` bits), kept while the window is closed and reopened.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) editor_zoom: Arc<AtomicU32>,
    /// Host events of blocks in which another thread held the engine (saving state, the control
    /// port, the editor): kept and applied at the start of the next block, so a note-off or a
    /// parameter change is late by a block instead of lost. Only `process` and `params.flush`
    /// touch it, and the host never runs those two at once.
    pending: Mutex<Vec<RawEvent>>,
    /// Decodes sample sets off the main and audio threads.
    pub(crate) loader: Loader,
    /// The host renders offline (`clap.render`): `process` may wait for a set to decode.
    pub(crate) offline: AtomicBool,
}

/// The host pointer, for `request_callback` from the loader's thread.
#[derive(Clone, Copy)]
pub(crate) struct HostCallback(*const clap_host);

// SAFETY: only `clap_host.request_callback` is called through it, which CLAP marks thread-safe.
// The loader makes no call after `Loader::shutdown`, and `p_destroy` runs that before the
// instance ends, while the host is still valid for it.
unsafe impl Send for HostCallback {}

impl HostCallback {
    pub(crate) fn request(self) {
        // SAFETY: valid host pointer (see above); null handled.
        let Some(host) = (unsafe { self.0.as_ref() }) else {
            return;
        };
        if let Some(f) = host.request_callback {
            // SAFETY: thread-safe host callback with the host's own pointer.
            unsafe { f(self.0) };
        }
    }
}

/// Room for one stashed host event (note, MIDI and parameter events are at most 56 bytes).
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub(crate) struct RawEvent([u8; 64]);

const PENDING_EVENTS: usize = 1024;

/// Recover `&Plugin` from a `clap_plugin` pointer created by [`Plugin::create`].
///
/// # Safety
/// `p` must be null or a valid `clap_plugin` pointer created by this crate and not yet destroyed.
pub(crate) unsafe fn this<'a>(p: *const clap_plugin) -> Option<&'a Plugin> {
    // SAFETY: caller guarantees `p` is null or a live `clap_plugin` from `Plugin::create`.
    let raw = unsafe { p.as_ref() }?.plugin_data.cast::<Plugin>();
    // SAFETY: `plugin_data` points to the heap-allocated `Plugin` owned until `p_destroy`.
    unsafe { raw.as_ref() }
}

impl Plugin {
    fn create(host: *const clap_host) -> *const clap_plugin {
        let engine = ClapOrganEngine::new(48_000.0);
        let values = engine.param_values();
        let param_cache = Arc::new(std::array::from_fn(|i| AtomicU32::new(values[i].to_bits())));
        let engine = Arc::new(Mutex::new(engine));
        let control_stop = std::env::var("ORGANCRAFT_CLAP_CONTROL")
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .filter(|&port| port > 0)
            .and_then(|port| spawn_control_port(port, Arc::clone(&engine)));
        let boxed = Box::new(Plugin {
            clap: clap_plugin {
                desc: &DESCRIPTOR,
                plugin_data: std::ptr::null_mut(),
                init: Some(p_init),
                destroy: Some(p_destroy),
                activate: Some(p_activate),
                deactivate: Some(p_deactivate),
                start_processing: Some(p_start),
                stop_processing: Some(p_stop),
                reset: Some(p_reset),
                process: Some(p_process),
                get_extension: Some(p_get_extension),
                on_main_thread: Some(p_main_thread),
            },
            host,
            engine,
            param_cache,
            control_stop,
            #[cfg(windows)]
            editor: std::cell::RefCell::new(None),
            editor_zoom: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            pending: Mutex::new(Vec::with_capacity(PENDING_EVENTS)),
            loader: Loader::default(),
            offline: AtomicBool::new(false),
        });
        let raw = Box::into_raw(boxed);
        // SAFETY: `raw` was just produced by `Box::into_raw`, so it is valid and unique.
        unsafe {
            (*raw).clap.plugin_data = raw.cast();
            std::ptr::addr_of!((*raw).clap)
        }
    }

    pub(crate) fn host_callback(&self) -> HostCallback {
        HostCallback(self.host)
    }

    /// Hand the set the engine wants to the loader (main thread). `false` if it wants none.
    pub(crate) fn start_wanted(&self, engine: &mut ClapOrganEngine) -> bool {
        let Some(path) = engine.take_wanted() else {
            return false;
        };
        let cb = self.host_callback();
        self.loader.start(
            PathBuf::from(path),
            engine.decode_rate(),
            Origin::Project,
            move || cb.request(),
        );
        true
    }

    /// Install a finished decode: on the main thread, or in `process` when rendering offline.
    /// `true` if the organ changed.
    pub(crate) fn install_finished(&self, engine: &mut ClapOrganEngine) -> bool {
        let Some(f) = self.loader.take() else {
            return false;
        };
        match f.result {
            Ok(loaded) if engine.decode_rate() == f.rate => {
                engine.install(&f.path, loaded);
                self.loader.set_error(None);
            }
            Ok(_) => {
                // The host changed the rate meanwhile: decode again at the new one.
                let cb = self.host_callback();
                self.loader
                    .start(f.path, engine.decode_rate(), f.origin, move || cb.request());
                return false;
            }
            Err(e) => {
                let message = format!("Could not load {}: {e}", f.path.display());
                self.loader.set_error(Some(message));
                engine.load_failed(&f.path.display().to_string(), f.origin == Origin::Project);
            }
        }
        self.sync_param_cache(engine);
        true
    }

    pub(crate) fn sync_param_cache(&self, engine: &ClapOrganEngine) {
        let vals = engine.param_values();
        for (slot, val) in self.param_cache.iter().zip(vals.iter()) {
            slot.store(val.to_bits(), Ordering::Relaxed);
        }
    }

    fn store_param(&self, id: u32, value: f32) {
        if let Some(idx) = param_index(id) {
            self.param_cache[idx].store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub(crate) fn request_value_rescan(&self) {
        // SAFETY: `host` is valid for the life of the plug-in per the CLAP contract; null handled.
        let Some(host) = (unsafe { self.host.as_ref() }) else {
            return;
        };
        let Some(get_ext) = host.get_extension else {
            return;
        };
        // SAFETY: calling the host's own extension lookup with its own pointer.
        let ext_ptr = unsafe { get_ext(self.host, CLAP_EXT_PARAMS.as_ptr()) };
        // SAFETY: non-null result is the host's `clap_host_params` vtable.
        if let Some(hp) = unsafe { ext_ptr.cast::<clap_host_params>().as_ref() } {
            if let Some(rescan) = hp.rescan {
                // SAFETY: calling host rescan callback on the main thread.
                unsafe { rescan(self.host, CLAP_PARAM_RESCAN_VALUES) };
            }
        }
    }

    /// Apply the editor's parameter edits and report them to the host as automation.
    pub(crate) fn drain_gui(&self, engine: &mut ClapOrganEngine, out: Option<&clap_output_events>) {
        const MAX: usize = 64;
        let mut msgs = [GuiMsg::End(0); MAX];
        let mut n = 0;
        if let Some(rx) = engine.gui_rx.as_mut() {
            while n < MAX {
                match rx.pop() {
                    Ok(m) => {
                        msgs[n] = m;
                        n += 1;
                    }
                    Err(_) => break,
                }
            }
        }
        for m in &msgs[..n] {
            match *m {
                GuiMsg::Set(id, v) => {
                    if let Some(v) = engine.set_param(id, v) {
                        self.store_param(id, v);
                        push_param_value(out, id, v);
                    }
                }
                GuiMsg::Begin(id) => push_gesture(out, id, CLAP_EVENT_PARAM_GESTURE_BEGIN),
                GuiMsg::End(id) => push_gesture(out, id, CLAP_EVENT_PARAM_GESTURE_END),
            }
        }
    }

    /// Keep a host event for the next block (no allocation: the store is reserved up front).
    pub(crate) fn stash(&self, h: &clap_event_header) {
        let size = h.size as usize;
        if !(std::mem::size_of::<clap_event_header>()..=64).contains(&size) {
            return;
        }
        let Ok(mut pending) = self.pending.try_lock() else {
            return;
        };
        if pending.len() < pending.capacity() {
            let mut raw = RawEvent([0; 64]);
            // SAFETY: the host guarantees `size` readable bytes at `h`; `raw` has 64 >= size.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    std::ptr::from_ref(h).cast::<u8>(),
                    raw.0.as_mut_ptr(),
                    size,
                );
            }
            pending.push(raw);
        }
    }

    /// Apply the events stashed while the engine was busy.
    pub(crate) fn replay(&self, engine: &mut ClapOrganEngine, out: Option<&clap_output_events>) {
        let Ok(mut pending) = self.pending.try_lock() else {
            return;
        };
        for raw in pending.iter() {
            // SAFETY: `raw` holds a complete event copied by `stash`, 8-byte aligned.
            let h = unsafe { &*raw.0.as_ptr().cast::<clap_event_header>() };
            self.handle_event(engine, h, out);
        }
        pending.clear();
    }

    pub(crate) fn handle_event(
        &self,
        engine: &mut ClapOrganEngine,
        h: &clap_event_header,
        out: Option<&clap_output_events>,
    ) {
        if h.space_id != CLAP_CORE_EVENT_SPACE_ID {
            return;
        }
        match h.type_ {
            CLAP_EVENT_NOTE_ON | CLAP_EVENT_NOTE_OFF | CLAP_EVENT_NOTE_CHOKE => {
                if (h.size as usize) < std::mem::size_of::<clap_event_note>() {
                    return;
                }
                // SAFETY: type and size verified; CLAP guarantees `clap_event_note` layout.
                let ev = unsafe { &*std::ptr::from_ref(h).cast::<clap_event_note>() };
                let channel = u8::try_from(ev.channel).unwrap_or(0) & 0x0F;
                let Ok(key) = u8::try_from(ev.key) else {
                    if h.type_ != CLAP_EVENT_NOTE_ON {
                        engine.all_notes_off();
                    }
                    return;
                };
                match h.type_ {
                    CLAP_EVENT_NOTE_ON => engine.note_on(channel, key, ev.velocity as f32),
                    CLAP_EVENT_NOTE_OFF | CLAP_EVENT_NOTE_CHOKE => engine.note_off(channel, key),
                    _ => {}
                }
            }
            CLAP_EVENT_MIDI => {
                if (h.size as usize) < std::mem::size_of::<clap_event_midi>() {
                    return;
                }
                // SAFETY: type and size verified; CLAP guarantees `clap_event_midi` layout.
                let ev = unsafe { &*std::ptr::from_ref(h).cast::<clap_event_midi>() };
                let status = ev.data[0] & 0xF0;
                let channel = ev.data[0] & 0x0F;
                let d1 = ev.data[1] & 0x7F;
                let d2 = ev.data[2] & 0x7F;
                match status {
                    0x90 if d2 > 0 => engine.note_on(channel, d1, f32::from(d2) / 127.0),
                    0x90 | 0x80 => engine.note_off(channel, d1),
                    0xB0 => match d1 {
                        7 | 11 => {
                            let swell = f32::from(d2) / 127.0;
                            if let Some(v) = engine.set_param(PARAM_SWELL, swell) {
                                self.store_param(PARAM_SWELL, v);
                                push_param_value(out, PARAM_SWELL, v);
                            }
                        }
                        1 => {
                            let fast = if d2 >= 64 { 1.0 } else { 0.0 };
                            if let Some(v) = engine.set_param(PARAM_ROTARY_FAST, fast) {
                                self.store_param(PARAM_ROTARY_FAST, v);
                                push_param_value(out, PARAM_ROTARY_FAST, v);
                            }
                        }
                        120 | 123 => engine.all_notes_off(),
                        _ => {}
                    },
                    0xC0 => {
                        engine.program_change(d1);
                        // The stops are no longer the Registration parameter's step.
                        self.store_param(PARAM_REGISTRATION, 0.0);
                        push_param_value(out, PARAM_REGISTRATION, 0.0);
                    }
                    _ => {}
                }
            }
            CLAP_EVENT_PARAM_VALUE => {
                if (h.size as usize) < std::mem::size_of::<clap_event_param_value>() {
                    return;
                }
                // SAFETY: type and size verified; CLAP guarantees `clap_event_param_value` layout.
                let ev = unsafe { &*std::ptr::from_ref(h).cast::<clap_event_param_value>() };
                if let Some(v) = engine.set_param(ev.param_id, ev.value as f32) {
                    self.store_param(ev.param_id, v);
                }
            }
            _ => {}
        }
    }
}

fn push_event(out: Option<&clap_output_events>, header: &clap_event_header) {
    let Some(list) = out else {
        return;
    };
    if let Some(push) = list.try_push {
        // SAFETY: the host's own list for this call, and a complete event of `header.size`.
        let _ = unsafe { push(list, header) };
    }
}

fn push_param_value(out: Option<&clap_output_events>, id: u32, value: f32) {
    let ev = clap_event_param_value {
        header: clap_event_header {
            size: std::mem::size_of::<clap_event_param_value>() as u32,
            time: 0,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_: CLAP_EVENT_PARAM_VALUE,
            flags: 0,
        },
        param_id: id,
        cookie: std::ptr::null_mut(),
        note_id: -1,
        port_index: -1,
        channel: -1,
        key: -1,
        value: f64::from(value),
    };
    push_event(out, &ev.header);
}

fn push_gesture(out: Option<&clap_output_events>, id: u32, kind: u16) {
    let ev = clap_event_param_gesture {
        header: clap_event_header {
            size: std::mem::size_of::<clap_event_param_gesture>() as u32,
            time: 0,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_: kind,
            flags: 0,
        },
        param_id: id,
    };
    push_event(out, &ev.header);
}

impl Drop for Plugin {
    fn drop(&mut self) {
        if let Some(stop) = &self.control_stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Opt-in 127.0.0.1 JSON-line control server for driving a live CLAP instance from
/// `organcraft-mcp --connect PORT` or `organcraft-mcp run --connect PORT`.
fn spawn_control_port(port: u16, engine: Arc<Mutex<ClapOrganEngine>>) -> Option<Arc<AtomicBool>> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = TcpListener::bind(addr).ok()?;
    let _ = listener.set_nonblocking(true);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let _ = std::thread::Builder::new()
        .name(format!("organcraft-clap-ctl-{port}"))
        .spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        if let Ok(read_half) = stream.try_clone() {
                            let mut out = stream;
                            for line in BufReader::new(read_half).lines() {
                                let Ok(line) = line else { break };
                                if line.trim().is_empty() {
                                    continue;
                                }
                                let reply = match serde_json::from_str::<serde_json::Value>(&line) {
                                    Err(e) => {
                                        serde_json::json!({ "ok": false, "error": format!("not JSON: {e}") })
                                    }
                                    Ok(msg) => match msg.get("command").and_then(serde_json::Value::as_str) {
                                        None => serde_json::json!({ "ok": false, "error": "missing command" }),
                                        Some(cmd) => {
                                            let params = msg
                                                .get("params")
                                                .cloned()
                                                .unwrap_or_else(|| serde_json::json!({}));
                                            let res = match engine.lock() {
                                                Ok(mut e) => e.execute_control(cmd, &params),
                                                Err(_) => Err("engine lock poisoned".into()),
                                            };
                                            match res {
                                                Ok(v) => serde_json::json!({ "ok": true, "result": v }),
                                                Err(e) => serde_json::json!({ "ok": false, "error": e }),
                                            }
                                        }
                                    },
                                };
                                if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        });
    Some(stop)
}

/// Create a plug-in instance without a host, for unit tests.
pub fn create_for_test() -> *const clap_plugin {
    Plugin::create(std::ptr::null())
}

unsafe extern "C" fn p_init(_p: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn p_destroy(p: *const clap_plugin) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` was created by `Plugin::create` and is destroyed at most once.
        let Some(clap) = (unsafe { p.as_ref() }) else {
            return;
        };
        if !clap.plugin_data.is_null() {
            // SAFETY: `plugin_data` came from `Box::into_raw` in `Plugin::create`.
            let pl = unsafe { Box::from_raw(clap.plugin_data.cast::<Plugin>()) };
            // No loader callback may reach the host for this instance from now on.
            pl.loader.shutdown();
            drop(pl);
        }
    }));
}

unsafe extern "C" fn p_activate(
    p: *const clap_plugin,
    sample_rate: f64,
    _min_frames: u32,
    _max_frames: u32,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` is a live plug-in from `Plugin::create`.
        let Some(pl) = (unsafe { this(p) }) else {
            return false;
        };
        let Ok(mut engine) = pl.engine.lock() else {
            return false;
        };
        engine.activate(sample_rate as f32);
        if let Some((path, Origin::Project)) = pl.loader.loading() {
            // A project's set is still decoding (hosts often activate twice: at a default rate,
            // then at the project's). Stay silent, not the tonewheel voice a rate change brings
            // back, and decode at this rate now rather than finish at the old one and start
            // again (the loader keeps a decode of the same set at the same rate going).
            engine.want(path.display().to_string());
        }
        if !engine.has_sampled_organ() && !engine.wants_set() && !pl.loader.is_loading() {
            if let Ok(env_path) = std::env::var("ORGANCRAFT_ORGAN") {
                let p = Path::new(env_path.trim());
                if !env_path.trim().is_empty() && organcraft_core::source::exists(p) {
                    engine.want(env_path.trim().to_string());
                }
            }
        }
        pl.start_wanted(&mut engine);
        pl.sync_param_cache(&engine);
        true
    }))
    .unwrap_or(false)
}

unsafe extern "C" fn p_deactivate(p: *const clap_plugin) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` is a live plug-in from `Plugin::create`.
        if let Some(pl) = unsafe { this(p) } {
            if let Ok(mut engine) = pl.engine.lock() {
                engine.all_notes_off();
            }
        }
    }));
}

unsafe extern "C" fn p_start(_p: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn p_stop(_p: *const clap_plugin) {}

unsafe extern "C" fn p_reset(p: *const clap_plugin) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` is a live plug-in from `Plugin::create`.
        if let Some(pl) = unsafe { this(p) } {
            if let Ok(mut engine) = pl.engine.try_lock() {
                engine.all_notes_off();
            }
        }
    }));
}

unsafe extern "C" fn p_process(p: *const clap_plugin, process: *const clap_process) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` and `process` are provided by the CLAP host for this audio block.
        let (Some(pl), Some(proc)) = (unsafe { this(p) }, unsafe { process.as_ref() }) else {
            return CLAP_PROCESS_ERROR;
        };
        let frames = proc.frames_count as usize;
        if proc.audio_outputs_count == 0 || proc.audio_outputs.is_null() {
            return CLAP_PROCESS_CONTINUE;
        }
        // SAFETY: `audio_outputs_count >= 1` and `audio_outputs` is non-null.
        let out_bus = unsafe { &*proc.audio_outputs };
        if out_bus.channel_count < 2 || out_bus.data32.is_null() {
            return CLAP_PROCESS_ERROR;
        }
        // SAFETY: `channel_count >= 2` and `data32` holds channel pointers for `frames` samples.
        let (left_ptr, right_ptr) = unsafe { (*out_bus.data32, *out_bus.data32.add(1)) };
        if left_ptr.is_null() || right_ptr.is_null() {
            return CLAP_PROCESS_ERROR;
        }
        // SAFETY: host guarantees disjoint writable buffers of `frames` f32 samples each.
        let left = unsafe { std::slice::from_raw_parts_mut(left_ptr, frames) };
        // SAFETY: as above for the right channel.
        let right = unsafe { std::slice::from_raw_parts_mut(right_ptr, frames) };

        // SAFETY: `out_events` may be null or a valid host event list for this block.
        let out = unsafe { proc.out_events.as_ref() };
        let offline = pl.offline.load(Ordering::Relaxed);
        if offline && pl.loader.is_loading() {
            // A bounce must not start with silence while the project's set decodes: offline,
            // waiting is allowed, but not with the engine held (the host's main thread may
            // need it meanwhile).
            pl.loader.wait(Duration::from_secs(600));
        }
        // Offline, wait for the engine too rather than render a silent block into the bounce.
        let engine = if offline {
            pl.engine.lock().ok()
        } else {
            pl.engine.try_lock().ok()
        };
        let Some(mut engine) = engine else {
            // Another thread holds the engine (saving state, the control port, the editor):
            // silence for this block, but keep its events for the next one.
            // SAFETY: `in_events` may be null or a valid host event list for this block.
            if let Some(list) = unsafe { proc.in_events.as_ref() } {
                // SAFETY: calling host callback with its own list pointer.
                let n = list.size.map_or(0, |f| unsafe { f(list) });
                for i in 0..n {
                    let Some(get) = list.get else { break };
                    // SAFETY: `i < n` and `list` is valid for this block.
                    if let Some(ev) = unsafe { get(list, i).as_ref() } {
                        pl.stash(ev);
                    }
                }
            }
            left.fill(0.0);
            right.fill(0.0);
            return CLAP_PROCESS_CONTINUE;
        };

        if offline {
            pl.install_finished(&mut engine);
        }
        pl.replay(&mut engine, out);
        pl.drain_gui(&mut engine, out);
        let mut cursor = 0usize;
        // SAFETY: `in_events` may be null or a valid host event list for this block.
        if let Some(list) = unsafe { proc.in_events.as_ref() } {
            // SAFETY: calling host callback with its own list pointer.
            let n = list.size.map_or(0, |f| unsafe { f(list) });
            for i in 0..n {
                let Some(get) = list.get else { break };
                // SAFETY: `i < n` and `list` is valid for this block.
                let Some(ev) = (unsafe { get(list, i).as_ref() }) else {
                    continue;
                };
                let at = (ev.time as usize).min(frames);
                if at > cursor {
                    engine.render_stereo(&mut left[cursor..at], &mut right[cursor..at]);
                    cursor = at;
                }
                pl.handle_event(&mut engine, ev, out);
            }
        }
        if cursor < frames {
            engine.render_stereo(&mut left[cursor..frames], &mut right[cursor..frames]);
        }
        CLAP_PROCESS_CONTINUE
    }))
    .unwrap_or(CLAP_PROCESS_ERROR)
}

unsafe extern "C" fn p_get_extension(_p: *const clap_plugin, id: *const c_char) -> *const c_void {
    if id.is_null() {
        return std::ptr::null();
    }
    // SAFETY: host passes a NUL-terminated extension id; null checked above.
    ext::lookup(unsafe { CStr::from_ptr(id) })
}

unsafe extern "C" fn p_main_thread(p: *const clap_plugin) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` is a live plug-in from `Plugin::create`.
        let Some(pl) = (unsafe { this(p) }) else {
            return;
        };
        let Ok(mut engine) = pl.engine.lock() else {
            return;
        };
        if pl.install_finished(&mut engine) {
            drop(engine);
            pl.request_value_rescan();
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::PARAMS;
    use clap_sys::audio_buffer::clap_audio_buffer;
    use clap_sys::events::{clap_input_events, clap_output_events};
    use clap_sys::ext::audio_ports::{clap_audio_port_info, clap_plugin_audio_ports};
    use clap_sys::ext::note_ports::{clap_note_port_info, clap_plugin_note_ports};
    use clap_sys::ext::params::{clap_param_info, clap_plugin_params};
    use clap_sys::ext::state::{clap_plugin_state, CLAP_EXT_STATE};
    use clap_sys::stream::{clap_istream, clap_ostream};

    #[test]
    fn factory_exposes_descriptor_and_ports() {
        // SAFETY: calling static CLAP factory callbacks in unit test.
        unsafe {
            assert_eq!((FACTORY.get_plugin_count.unwrap())(&FACTORY), 1);
            let desc = &*(FACTORY.get_plugin_descriptor.unwrap())(&FACTORY, 0);
            assert_eq!(CStr::from_ptr(desc.id), ENTRY_ID);
            assert_eq!(CStr::from_ptr(desc.name), c"OrganCraft");

            let p = create_for_test();
            assert!(!p.is_null());
            let audio_ext = &*((*p).get_extension.unwrap())(
                p,
                clap_sys::ext::audio_ports::CLAP_EXT_AUDIO_PORTS.as_ptr(),
            )
            .cast::<clap_plugin_audio_ports>();
            assert_eq!((audio_ext.count.unwrap())(p, false), 1);
            assert_eq!((audio_ext.count.unwrap())(p, true), 0);
            let mut ainfo: clap_audio_port_info = std::mem::zeroed();
            assert!((audio_ext.get.unwrap())(p, 0, false, &mut ainfo));
            assert_eq!(ainfo.channel_count, 2);

            let note_ext = &*((*p).get_extension.unwrap())(
                p,
                clap_sys::ext::note_ports::CLAP_EXT_NOTE_PORTS.as_ptr(),
            )
            .cast::<clap_plugin_note_ports>();
            assert_eq!((note_ext.count.unwrap())(p, true), 1);
            let mut ninfo: clap_note_port_info = std::mem::zeroed();
            assert!((note_ext.get.unwrap())(p, 0, true, &mut ninfo));

            ((*p).destroy.unwrap())(p);
        }
    }

    #[test]
    fn note_on_renders_non_silent_stereo_audio() {
        let mut events = vec![clap_event_note {
            header: clap_event_header {
                size: std::mem::size_of::<clap_event_note>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_NOTE_ON,
                flags: 0,
            },
            note_id: 1,
            port_index: 0,
            channel: 0,
            key: 60,
            velocity: 0.9,
        }];

        unsafe extern "C" fn ev_size(list: *const clap_input_events) -> u32 {
            // SAFETY: ctx points to `Vec<clap_event_note>` for the duration of this test.
            let v = unsafe { &*(*list).ctx.cast::<Vec<clap_event_note>>() };
            v.len() as u32
        }
        unsafe extern "C" fn ev_get(
            list: *const clap_input_events,
            idx: u32,
        ) -> *const clap_event_header {
            // SAFETY: ctx points to `Vec<clap_event_note>` for the duration of this test.
            let v = unsafe { &*(*list).ctx.cast::<Vec<clap_event_note>>() };
            std::ptr::from_ref(&v[idx as usize].header)
        }

        let in_events = clap_input_events {
            ctx: std::ptr::from_mut(&mut events).cast(),
            size: Some(ev_size),
            get: Some(ev_get),
        };
        let out_events = clap_output_events {
            ctx: std::ptr::null_mut(),
            try_push: None,
        };

        let mut left = vec![0.0f32; 512];
        let mut right = vec![0.0f32; 512];
        let mut ptrs = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut bus = clap_audio_buffer {
            data32: ptrs.as_mut_ptr(),
            data64: std::ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };
        let proc = clap_process {
            steady_time: 0,
            frames_count: 512,
            transport: std::ptr::null(),
            audio_inputs: std::ptr::null(),
            audio_outputs: &mut bus,
            audio_inputs_count: 0,
            audio_outputs_count: 1,
            in_events: &in_events,
            out_events: &out_events,
        };

        // SAFETY: driving a live test plug-in instance through CLAP lifecycle.
        unsafe {
            let p = create_for_test();
            assert!(((*p).init.unwrap())(p));
            assert!(((*p).activate.unwrap())(p, 48_000.0, 64, 512));
            let rc = ((*p).process.unwrap())(p, &proc);
            assert_eq!(rc, CLAP_PROCESS_CONTINUE);
            let peak_l = left.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
            let peak_r = right.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
            assert!(
                peak_l > 0.01 && peak_r > 0.01,
                "expected audio, got {peak_l}/{peak_r}"
            );
            ((*p).deactivate.unwrap())(p);
            ((*p).destroy.unwrap())(p);
        }
    }

    /// A block whose engine is held elsewhere (state save, editor) is silent, but its note is
    /// kept and plays from the next block instead of being lost.
    #[test]
    fn events_of_a_busy_block_play_in_the_next() {
        let mut events = vec![clap_event_note {
            header: clap_event_header {
                size: std::mem::size_of::<clap_event_note>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_NOTE_ON,
                flags: 0,
            },
            note_id: 1,
            port_index: 0,
            channel: 0,
            key: 60,
            velocity: 0.9,
        }];
        unsafe extern "C" fn ev_size(list: *const clap_input_events) -> u32 {
            // SAFETY: ctx points to `Vec<clap_event_note>` for the duration of this test.
            let v = unsafe { &*(*list).ctx.cast::<Vec<clap_event_note>>() };
            v.len() as u32
        }
        unsafe extern "C" fn ev_get(
            list: *const clap_input_events,
            idx: u32,
        ) -> *const clap_event_header {
            // SAFETY: ctx points to `Vec<clap_event_note>` for the duration of this test.
            let v = unsafe { &*(*list).ctx.cast::<Vec<clap_event_note>>() };
            std::ptr::from_ref(&v[idx as usize].header)
        }
        let mut none: Vec<clap_event_note> = Vec::new();
        let with_note = clap_input_events {
            ctx: std::ptr::from_mut(&mut events).cast(),
            size: Some(ev_size),
            get: Some(ev_get),
        };
        let empty = clap_input_events {
            ctx: std::ptr::from_mut(&mut none).cast(),
            size: Some(ev_size),
            get: Some(ev_get),
        };
        let out_events = clap_output_events {
            ctx: std::ptr::null_mut(),
            try_push: None,
        };
        let mut left = vec![0.0f32; 512];
        let mut right = vec![0.0f32; 512];
        let mut ptrs = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut bus = clap_audio_buffer {
            data32: ptrs.as_mut_ptr(),
            data64: std::ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };
        let mut proc = clap_process {
            steady_time: 0,
            frames_count: 512,
            transport: std::ptr::null(),
            audio_inputs: std::ptr::null(),
            audio_outputs: &mut bus,
            audio_inputs_count: 0,
            audio_outputs_count: 1,
            in_events: &with_note,
            out_events: &out_events,
        };
        // SAFETY: driving a live test plug-in instance through CLAP lifecycle.
        unsafe {
            let p = create_for_test();
            assert!(((*p).init.unwrap())(p));
            assert!(((*p).activate.unwrap())(p, 48_000.0, 64, 512));
            let pl = this(p).unwrap();
            {
                let _busy = pl.engine.lock().unwrap();
                assert_eq!(((*p).process.unwrap())(p, &proc), CLAP_PROCESS_CONTINUE);
            }
            let peak = |v: &[f32]| v.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
            assert_eq!(peak(&left), 0.0, "a busy block must be silent");
            proc.in_events = &empty;
            assert_eq!(((*p).process.unwrap())(p, &proc), CLAP_PROCESS_CONTINUE);
            assert!(peak(&left) > 0.01, "the kept note did not play");
            ((*p).deactivate.unwrap())(p);
            ((*p).destroy.unwrap())(p);
        }
    }

    #[test]
    fn params_and_state_roundtrip() {
        let mut saved: Vec<u8> = Vec::new();
        let mut read_pos = 0usize;

        unsafe extern "C" fn os_write(
            stream: *const clap_ostream,
            buf: *const c_void,
            size: u64,
        ) -> i64 {
            // SAFETY: ctx points to `saved` Vec for this test.
            let dst = unsafe { &mut *(*stream).ctx.cast::<Vec<u8>>() };
            // SAFETY: `buf` has `size` readable bytes.
            let src = unsafe { std::slice::from_raw_parts(buf.cast::<u8>(), size as usize) };
            dst.extend_from_slice(src);
            size as i64
        }
        unsafe extern "C" fn is_read(
            stream: *const clap_istream,
            buf: *mut c_void,
            size: u64,
        ) -> i64 {
            // SAFETY: ctx points to `(Vec<u8>, usize)` for this test.
            let (src, pos) = unsafe { &mut *(*stream).ctx.cast::<(&[u8], usize)>() };
            let rem = src.len().saturating_sub(*pos);
            let n = rem.min(size as usize);
            if n == 0 {
                return 0;
            }
            // SAFETY: `buf` has `size` writable bytes.
            let dst = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), n) };
            dst.copy_from_slice(&src[*pos..*pos + n]);
            *pos += n;
            n as i64
        }

        // SAFETY: driving CLAP params & state extensions on a live test instance.
        unsafe {
            let p = create_for_test();
            let params_ext = &*((*p).get_extension.unwrap())(p, CLAP_EXT_PARAMS.as_ptr())
                .cast::<clap_plugin_params>();
            assert_eq!((params_ext.count.unwrap())(p), N_PARAMS as u32);
            let mut info: clap_param_info = std::mem::zeroed();
            assert!((params_ext.get_info.unwrap())(p, 0, &mut info));
            assert_eq!(info.id, PARAMS[0].id);

            // Mutate swell via engine and save state.
            let pl = this(p).unwrap();
            {
                let mut eng = pl.engine.lock().unwrap();
                let v = eng.set_param(PARAM_SWELL, 0.42).unwrap();
                pl.store_param(PARAM_SWELL, v);
            }
            let state_ext = &*((*p).get_extension.unwrap())(p, CLAP_EXT_STATE.as_ptr())
                .cast::<clap_plugin_state>();
            let os = clap_ostream {
                ctx: std::ptr::from_mut(&mut saved).cast(),
                write: Some(os_write),
            };
            assert!((state_ext.save.unwrap())(p, &os));
            assert!(!saved.is_empty());

            // Load into a fresh instance and verify swell restored.
            let p2 = create_for_test();
            let mut cursor: (&[u8], usize) = (&saved, read_pos);
            let _ = &mut read_pos;
            let is = clap_istream {
                ctx: std::ptr::from_mut(&mut cursor).cast(),
                read: Some(is_read),
            };
            assert!((state_ext.load.unwrap())(p2, &is));
            let mut swell_out = 0.0f64;
            assert!((params_ext.get_value.unwrap())(
                p2,
                PARAM_SWELL,
                &mut swell_out
            ));
            assert!(
                (swell_out - 0.42).abs() < 0.01,
                "expected 0.42, got {swell_out}"
            );

            ((*p).destroy.unwrap())(p);
            ((*p2).destroy.unwrap())(p2);
        }
    }
}

/// Proof that the audio-thread paths for registrations do not allocate: a counting allocator
/// (counts only on the thread that asks, while it asks).
#[cfg(test)]
mod alloc_tests {
    use crate::engine::ClapOrganEngine;
    use crate::params::{PARAM_REGISTRATION, PARAM_VIBRATO};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct Counting;

    thread_local! {
        static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
    }

    fn bump() {
        let _ = COUNT.try_with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
    }

    // SAFETY: every call is forwarded unchanged to the system allocator; this only counts.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            bump();
            // SAFETY: same contract as the caller's.
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: `ptr` came from `System` through this allocator.
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            bump();
            // SAFETY: same contract as the caller's.
            unsafe { System.alloc_zeroed(layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            bump();
            // SAFETY: `ptr` came from `System` through this allocator.
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOC: Counting = Counting;

    fn allocations(f: impl FnOnce()) -> usize {
        COUNT.with(|c| c.set(Some(0)));
        f();
        COUNT.with(|c| c.replace(None)).unwrap_or(0)
    }

    /// Generals that set console switches, one stating the whole registration and one only
    /// what it governs.
    #[test]
    fn program_change_that_moves_switches_does_not_allocate() {
        use organcraft_core::combinations::{CombinationBank, Registration};
        let path = crate::engine::tests::synthetic_organ_with("noalloc-sw", true);
        let mut e = ClapOrganEngine::new(48_000.0);
        e.activate(48_000.0);
        e.load_organ_path(&path).unwrap();
        let mut bank = CombinationBank::new("noalloc");
        let whole = Registration {
            switches: Some(Vec::new()),
            ..Registration::default()
        };
        let partial = Registration {
            stops: vec!["Stop001".into()],
            switches: Some(vec!["Switch001".into(), "Switch002".into()]),
            governs: vec!["Stop001".into(), "Switch001".into(), "Switch002".into()],
            ..Registration::default()
        };
        bank.store_general(0, whole).unwrap();
        bank.store_general(1, partial).unwrap();
        e.set_combos(bank);
        let run = |e: &mut ClapOrganEngine| {
            for p in [1u8, 2, 1, 2] {
                e.program_change(p);
            }
        };
        run(&mut e);
        let n = allocations(|| run(&mut e));
        assert_eq!(n, 0, "{n} allocations recalling switches");
    }

    #[test]
    fn program_change_and_the_registration_parameter_do_not_allocate() {
        let path = crate::engine::tests::synthetic_organ("noalloc");
        let mut e = ClapOrganEngine::new(48_000.0);
        e.activate(48_000.0);
        e.load_organ_path(&path).unwrap();
        let run = |e: &mut ClapOrganEngine| {
            for p in [0u8, 1, 2, 3, 4, 5, 6, 126, 127, 0] {
                e.program_change(p);
            }
            for step in [1.0f32, 3.0, 0.0, 5.0, 2.0] {
                let _ = e.set_param(PARAM_REGISTRATION, step);
            }
        };
        // First use may size buffers that live on (the renderer's queues).
        run(&mut e);
        let n = allocations(|| run(&mut e));
        assert_eq!(n, 0, "{n} allocations drawing registrations");
    }

    #[test]
    fn vibrato_parameter_change_through_process_does_not_allocate() {
        let mut e = ClapOrganEngine::new(48_000.0);
        e.activate(48_000.0);
        e.note_on(0, 69, 1.0);
        let mut left = [0.0f32; 128];
        let mut right = [0.0f32; 128];
        let mut run = |e: &mut ClapOrganEngine| {
            for step in [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.0] {
                let _ = e.set_param(PARAM_VIBRATO, step);
                e.render_stereo(&mut left, &mut right);
            }
        };
        run(&mut e);
        let n = allocations(|| run(&mut e));
        assert_eq!(n, 0, "{n} allocations changing vibrato during process");
    }

    #[test]
    fn legacy_plugin_state_without_vibrato_loads_as_off() {
        let old_json = br#"{"schema_version":2,"master_volume":0.9,"swell":1.0,"tremulant":false,"tremulant_rate_hz":5.5,"tremulant_depth":0.15,"rotary_fast":true,"drawbars":[8,8,8,0,0,0,0,0,0]}"#;
        let mut e = ClapOrganEngine::new(48_000.0);
        e.activate(48_000.0);
        let _ = e.set_param(PARAM_VIBRATO, 6.0);
        assert_eq!(e.get_param(PARAM_VIBRATO), Some(6.0));
        e.load_state_json(old_json).unwrap();
        assert_eq!(e.get_param(PARAM_VIBRATO), Some(0.0));
    }
}
