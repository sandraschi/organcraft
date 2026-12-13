//! OrganCraft as a CLAP 1.2.2 instrument plug-in for DAWs (SoundCraft, REAPER, Bitwig, etc.).
//!
//! Exports the standard `clap_entry` symbol (`dev.sandraschi.organcraft`). Features:
//! - Stereo audio output (`Main Out`)
//! - Note input supporting both CLAP note events and raw MIDI (channels 1-3 manuals, channel 4
//!   pedal, CC 7/11 swell expression, CC 1 rotary fast/slow, CC 120/123 all notes off,
//!   Program Change for generals and registrations)
//! - The app's own organ engine: couplers, switches and tremulants of the sample set, stop and
//!   coupler changes that reach keys already held
//! - 16 automatable parameters (Master Volume, Swell, Tremulant, Rate, Depth, Rotary Fast,
//!   Registration, and 9 Tonewheel Drawbars `16'`..`1'`)
//! - JSON state save/load (parameters, the `.organ`/`.orgue` sample-set path, drawn stops,
//!   couplers and tremulants)
//! - An editor window on Windows (stop jambs with drawknobs, couplers, registrations, swell,
//!   drawbars). macOS and Linux hosts get no editor yet.
//!
//! Zero-config playback: when no GrandOrgue sample set is configured, OrganCraft plays its
//! built-in 9-drawbar tonewheel and rotary-cabinet voice immediately. A set is loaded from the
//! editor, from `ORGANCRAFT_ORGAN=/path/to/set.organ` on `activate`, or from a DAW project whose
//! saved state references it.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::undocumented_unsafe_blocks
    )
)]

mod editor;
mod engine;
mod ext;
#[cfg(windows)]
mod gui;
mod loader;
mod params;
mod plugin;

pub use plugin::{create_for_test, ENTRY_ID};

use clap_sys::entry::clap_plugin_entry;
use clap_sys::version::CLAP_VERSION;
use std::ffi::{c_char, c_void, CStr};

/// Standard CLAP 1.2.2 entry symbol discovered by DAW hosts.
#[no_mangle]
#[used]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(entry_init),
    deinit: Some(entry_deinit),
    get_factory: Some(entry_get_factory),
};

unsafe extern "C" fn entry_init(_plugin_path: *const c_char) -> bool {
    true
}

unsafe extern "C" fn entry_deinit() {
    // No loader thread may outlive the library: the host may unload it next.
    let _ = std::panic::catch_unwind(loader::join_all);
}

unsafe extern "C" fn entry_get_factory(factory_id: *const c_char) -> *const c_void {
    if factory_id.is_null() {
        return std::ptr::null();
    }
    // SAFETY: host passes a NUL-terminated factory id; null checked above.
    let id = unsafe { CStr::from_ptr(factory_id) };
    if id == clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID {
        std::ptr::from_ref(&plugin::FACTORY).cast()
    } else {
        std::ptr::null()
    }
}
