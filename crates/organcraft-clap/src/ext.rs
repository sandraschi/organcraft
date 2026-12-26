//! CLAP 1.2.2 extensions: audio-ports, note-ports, params, state, and gui on Windows.

use crate::params::{
    param_def, param_index, N_PARAMS, PARAMS, PARAM_REGISTRATION, PARAM_VIBRATO, REGISTRATIONS,
    VIBRATOS,
};
use crate::plugin::this;
use clap_sys::events::{clap_input_events, clap_output_events};
use clap_sys::ext::audio_ports::{
    clap_audio_port_info, clap_plugin_audio_ports, CLAP_AUDIO_PORT_IS_MAIN, CLAP_EXT_AUDIO_PORTS,
    CLAP_PORT_STEREO,
};
use clap_sys::ext::note_ports::{
    clap_note_port_info, clap_plugin_note_ports, CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP,
    CLAP_NOTE_DIALECT_MIDI,
};
use clap_sys::ext::params::{
    clap_param_info, clap_plugin_params, CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE,
    CLAP_PARAM_IS_STEPPED,
};
use clap_sys::ext::render::{
    clap_plugin_render, clap_plugin_render_mode, CLAP_EXT_RENDER, CLAP_RENDER_OFFLINE,
};
use clap_sys::ext::state::{clap_plugin_state, CLAP_EXT_STATE};
use clap_sys::id::clap_id;
use clap_sys::plugin::clap_plugin;
use clap_sys::stream::{clap_istream, clap_ostream};
use std::ffi::{c_char, c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;

/// Maximum state payload accepted from a host project (hostile-input cap).
const MAX_STATE_BYTES: usize = 4 * 1024 * 1024;

static AUDIO_PORTS_EXT: clap_plugin_audio_ports = clap_plugin_audio_ports {
    count: Some(audio_ports_count),
    get: Some(audio_ports_get),
};

static NOTE_PORTS_EXT: clap_plugin_note_ports = clap_plugin_note_ports {
    count: Some(note_ports_count),
    get: Some(note_ports_get),
};

static PARAMS_EXT: clap_plugin_params = clap_plugin_params {
    count: Some(params_count),
    get_info: Some(params_get_info),
    get_value: Some(params_get_value),
    value_to_text: Some(params_value_to_text),
    text_to_value: Some(params_text_to_value),
    flush: Some(params_flush),
};

static STATE_EXT: clap_plugin_state = clap_plugin_state {
    save: Some(state_save),
    load: Some(state_load),
};

static RENDER_EXT: clap_plugin_render = clap_plugin_render {
    has_hard_realtime_requirement: Some(render_hard_realtime),
    set: Some(render_set),
};

unsafe extern "C" fn render_hard_realtime(_p: *const clap_plugin) -> bool {
    false
}

/// Offline rendering lets `process` wait for a set that is still decoding.
unsafe extern "C" fn render_set(p: *const clap_plugin, mode: clap_plugin_render_mode) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` is a live plug-in from `Plugin::create`.
        let Some(pl) = (unsafe { this(p) }) else {
            return false;
        };
        pl.offline
            .store(mode == CLAP_RENDER_OFFLINE, Ordering::Relaxed);
        true
    }))
    .unwrap_or(false)
}

/// Return the CLAP extension vtable pointer for `id`, or null if unsupported.
pub(crate) fn lookup(id: &CStr) -> *const c_void {
    if id == CLAP_EXT_AUDIO_PORTS {
        std::ptr::from_ref(&AUDIO_PORTS_EXT).cast()
    } else if id == CLAP_EXT_NOTE_PORTS {
        std::ptr::from_ref(&NOTE_PORTS_EXT).cast()
    } else if id == CLAP_EXT_PARAMS {
        std::ptr::from_ref(&PARAMS_EXT).cast()
    } else if id == CLAP_EXT_STATE {
        std::ptr::from_ref(&STATE_EXT).cast()
    } else if id == CLAP_EXT_RENDER {
        std::ptr::from_ref(&RENDER_EXT).cast()
    } else if cfg!(windows) && id == clap_sys::ext::gui::CLAP_EXT_GUI {
        gui_ext()
    } else {
        std::ptr::null()
    }
}

#[cfg(windows)]
fn gui_ext() -> *const c_void {
    std::ptr::from_ref(&crate::gui::GUI_EXT).cast()
}

#[cfg(not(windows))]
fn gui_ext() -> *const c_void {
    std::ptr::null()
}

fn copy_str<const N: usize>(dst: &mut [c_char; N], src: &str) {
    dst.fill(0);
    for (d, b) in dst.iter_mut().zip(src.bytes().take(N - 1)) {
        *d = b as c_char;
    }
}

unsafe extern "C" fn audio_ports_count(_p: *const clap_plugin, is_input: bool) -> u32 {
    if is_input {
        0
    } else {
        1
    }
}

unsafe extern "C" fn audio_ports_get(
    _p: *const clap_plugin,
    index: u32,
    is_input: bool,
    info: *mut clap_audio_port_info,
) -> bool {
    if is_input || index != 0 || info.is_null() {
        return false;
    }
    // SAFETY: `info` is non-null and the host provides writable storage for one struct.
    let info = unsafe { &mut *info };
    info.id = 0;
    copy_str(&mut info.name, "Main Out");
    info.flags = CLAP_AUDIO_PORT_IS_MAIN;
    info.channel_count = 2;
    info.port_type = CLAP_PORT_STEREO.as_ptr();
    info.in_place_pair = clap_sys::id::CLAP_INVALID_ID;
    true
}

unsafe extern "C" fn note_ports_count(_p: *const clap_plugin, is_input: bool) -> u32 {
    if is_input {
        1
    } else {
        0
    }
}

unsafe extern "C" fn note_ports_get(
    _p: *const clap_plugin,
    index: u32,
    is_input: bool,
    info: *mut clap_note_port_info,
) -> bool {
    if !is_input || index != 0 || info.is_null() {
        return false;
    }
    // SAFETY: `info` is non-null and writable per the CLAP contract.
    let info = unsafe { &mut *info };
    info.id = 0;
    info.supported_dialects = CLAP_NOTE_DIALECT_CLAP | CLAP_NOTE_DIALECT_MIDI;
    info.preferred_dialect = CLAP_NOTE_DIALECT_MIDI;
    copy_str(&mut info.name, "Manuals & Pedal");
    true
}

unsafe extern "C" fn params_count(_p: *const clap_plugin) -> u32 {
    N_PARAMS as u32
}

unsafe extern "C" fn params_get_info(
    _p: *const clap_plugin,
    index: u32,
    info: *mut clap_param_info,
) -> bool {
    let Some(def) = PARAMS.get(index as usize) else {
        return false;
    };
    if info.is_null() {
        return false;
    }
    // SAFETY: `info` is non-null and writable per the CLAP contract.
    let info = unsafe { &mut *info };
    info.id = def.id;
    info.flags = if def.stepped {
        CLAP_PARAM_IS_AUTOMATABLE | CLAP_PARAM_IS_STEPPED
    } else {
        CLAP_PARAM_IS_AUTOMATABLE
    };
    info.cookie = std::ptr::null_mut();
    copy_str(&mut info.name, def.name);
    copy_str(&mut info.module, def.module);
    info.min_value = f64::from(def.min);
    info.max_value = f64::from(def.max);
    info.default_value = f64::from(def.default);
    true
}

unsafe extern "C" fn params_get_value(p: *const clap_plugin, id: clap_id, out: *mut f64) -> bool {
    if out.is_null() {
        return false;
    }
    // SAFETY: `p` is one of ours; null is handled in `this`.
    let (Some(pl), Some(idx)) = (unsafe { this(p) }, param_index(id)) else {
        return false;
    };
    let val = f32::from_bits(pl.param_cache[idx].load(Ordering::Relaxed));
    // SAFETY: `out` is non-null and writable per the CLAP contract.
    unsafe { *out = f64::from(val) };
    true
}

unsafe extern "C" fn params_value_to_text(
    _p: *const clap_plugin,
    id: clap_id,
    value: f64,
    buf: *mut c_char,
    cap: u32,
) -> bool {
    let Some(def) = param_def(id) else {
        return false;
    };
    if buf.is_null() || cap == 0 {
        return false;
    }
    let text = if id == PARAM_REGISTRATION {
        let step = value.round().clamp(0.0, (REGISTRATIONS.len() - 1) as f64) as usize;
        REGISTRATIONS[step].to_owned()
    } else if id == PARAM_VIBRATO {
        let step = value.round().clamp(0.0, (VIBRATOS.len() - 1) as f64) as usize;
        VIBRATOS[step].to_owned()
    } else if def.stepped {
        format!("{:.0}", value.round())
    } else {
        format!("{value:.2}")
    };
    // SAFETY: host provides `cap` writable bytes at `buf`.
    let dst = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), cap as usize) };
    let n = text.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&text.as_bytes()[..n]);
    dst[n] = 0;
    true
}

unsafe extern "C" fn params_text_to_value(
    _p: *const clap_plugin,
    id: clap_id,
    text: *const c_char,
    out: *mut f64,
) -> bool {
    if param_def(id).is_none() || text.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: NUL-terminated text from the host; null checked above.
    let s = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    if id == PARAM_REGISTRATION {
        if let Some(step) = REGISTRATIONS
            .iter()
            .position(|r| r.eq_ignore_ascii_case(s.trim()))
        {
            // SAFETY: `out` is non-null and writable.
            unsafe { *out = step as f64 };
            return true;
        }
    }
    if id == PARAM_VIBRATO {
        if let Some(step) = VIBRATOS
            .iter()
            .position(|r| r.eq_ignore_ascii_case(s.trim()))
        {
            // SAFETY: `out` is non-null and writable.
            unsafe { *out = step as f64 };
            return true;
        }
    }
    match s.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => {
            // SAFETY: `out` is non-null and writable.
            unsafe { *out = v };
            true
        }
        _ => false,
    }
}

unsafe extern "C" fn params_flush(
    p: *const clap_plugin,
    input: *const clap_input_events,
    _output: *const clap_output_events,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` and `input` come from the host for this call.
        let (Some(pl), Some(list)) = (unsafe { this(p) }, unsafe { input.as_ref() }) else {
            return;
        };
        // SAFETY: `_output` may be null or the host's list for this call.
        let out = unsafe { _output.as_ref() };
        // SAFETY: calling host callback with its own list pointer.
        let n = list.size.map_or(0, |f| unsafe { f(list) });
        let Ok(mut engine) = pl.engine.try_lock() else {
            // The engine is busy on another thread: keep the events for the next block.
            for i in 0..n {
                let Some(get) = list.get else { break };
                // SAFETY: `i < n` and `list` is valid for this call.
                if let Some(ev) = unsafe { get(list, i).as_ref() } {
                    pl.stash(ev);
                }
            }
            return;
        };
        pl.replay(&mut engine, out);
        for i in 0..n {
            let Some(get) = list.get else { break };
            // SAFETY: `i < n` and `list` is valid for this call.
            let Some(ev) = (unsafe { get(list, i).as_ref() }) else {
                continue;
            };
            pl.handle_event(&mut engine, ev, out);
        }
        pl.drain_gui(&mut engine, out);
    }));
}

unsafe extern "C" fn state_save(p: *const clap_plugin, stream: *const clap_ostream) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` and `stream` come from the host for this call.
        let (Some(pl), Some(os)) = (unsafe { this(p) }, unsafe { stream.as_ref() }) else {
            return false;
        };
        let Some(write_fn) = os.write else {
            return false;
        };
        let Ok(engine) = pl.engine.lock() else {
            return false;
        };
        let Ok(bytes) = engine.save_state_json() else {
            return false;
        };
        let mut written = 0usize;
        while written < bytes.len() {
            let rem = &bytes[written..];
            // SAFETY: calling host stream writer with valid slice pointer and length.
            let n = unsafe { write_fn(stream, rem.as_ptr().cast(), rem.len() as u64) };
            if n <= 0 {
                return false;
            }
            written += n as usize;
        }
        true
    }))
    .unwrap_or(false)
}

unsafe extern "C" fn state_load(p: *const clap_plugin, stream: *const clap_istream) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `p` and `stream` come from the host for this call.
        let (Some(pl), Some(is)) = (unsafe { this(p) }, unsafe { stream.as_ref() }) else {
            return false;
        };
        let Some(read_fn) = is.read else {
            return false;
        };
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            // SAFETY: calling host stream reader with writable stack buffer.
            let n = unsafe { read_fn(stream, chunk.as_mut_ptr().cast(), chunk.len() as u64) };
            if n < 0 {
                return false;
            }
            if n == 0 {
                break;
            }
            let got = (n as usize).min(chunk.len());
            if buf.len().saturating_add(got) > MAX_STATE_BYTES {
                return false;
            }
            buf.extend_from_slice(&chunk[..got]);
        }
        let Ok(mut engine) = pl.engine.lock() else {
            return false;
        };
        if engine.load_state_json(&buf).is_err() {
            return false;
        }
        if !pl.start_wanted(&mut engine) {
            // This project has no set to decode now: a project decode still in flight belongs
            // to the state it replaces (a set picked in the editor is left alone).
            if matches!(
                pl.loader.loading(),
                Some((_, crate::loader::Origin::Project))
            ) {
                pl.loader.cancel();
            }
        }
        pl.sync_param_cache(&engine);
        drop(engine);
        pl.request_value_rescan();
        true
    }))
    .unwrap_or(false)
}
