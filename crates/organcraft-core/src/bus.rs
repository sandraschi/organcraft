//! The command registry: one catalog of dotted command ids with JSON parameters, executed
//! against one session. The CLI (`commands`, `describe`, `run --cmd id={json}`), the MCP
//! server (`tools/list`, `tools/call`) and later the app's control port all go through
//! [`Session::execute`], so a command that is not in [`catalog`] does not exist anywhere.
//!
//! Headless plane: a session owns an in-process engine that opens the default audio device
//! and every MIDI input when the first organ is loaded. Live plane: the app window owns the
//! session and runs commands that arrive on its control port (see `control`).

use crate::arrange::{self, Preset};
use crate::catalogue::{self, MutopiaPiece};
use crate::engine::{Engine, LoadReport};
use crate::midi_input::{self, InputRoutes, Route};
use crate::midilib::{EntryUpdate, Library, UNKNOWN_LICENCE};
use crate::player::Player;
use crate::recorder::{self, Recorder};
use crate::render::{Instrument, RenderJob};
use crate::{dispatch, midifile, Command, CoreError};
use organcraft_capture::ledger::{self, Ledger, Stage, Verdict};
use organcraft_capture::CapturePlan;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// One parameter of a command: (name, JSON type, required, description).
type Param = (&'static str, &'static str, bool, &'static str);

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// True when the command needs an organ loaded in this session.
    pub needs_organ: bool,
    params: &'static [Param],
}

impl CommandSpec {
    /// JSON Schema of the parameter object.
    pub fn input_schema(&self) -> Value {
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for (name, ty, req, desc) in self.params {
            props.insert(
                (*name).to_string(),
                json!({ "type": ty, "description": desc }),
            );
            if *req {
                required.push(*name);
            }
        }
        json!({ "type": "object", "properties": props, "required": required })
    }

    /// True when the command only reads: an assistant may run it without asking.
    pub fn read_only(&self) -> bool {
        READ_ONLY.contains(&self.id)
    }

    /// True when the command reaches beyond this machine: downloads, or text sent to a cloud
    /// model or voice. An assistant should say so before running it.
    pub fn open_world(&self) -> bool {
        OPEN_WORLD.contains(&self.id)
    }

    /// True when the command can delete or overwrite something the user made: a library
    /// entry, a block of a sample-set ledger, the MIDI mapping, a stored combination, or an
    /// existing output file.
    pub fn destructive(&self) -> bool {
        DESTRUCTIVE.contains(&self.id)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "label": self.label,
            "needs_organ": self.needs_organ,
            "read_only": self.read_only(),
            "open_world": self.open_world(),
            "destructive": self.destructive(),
            "params": self.input_schema(),
        })
    }
}

/// Commands that reach beyond this machine (see [`CommandSpec::open_world`]).
const OPEN_WORLD: &[&str] = &[
    "music.refresh",
    "music.download",
    "demo.play",
    "organs.install_starter",
    "llm.models",
    "llm.test",
    "speech.say",
    "voice.start",
];

/// Commands that can delete or overwrite (see [`CommandSpec::destructive`]).
const DESTRUCTIVE: &[&str] = &[
    "combo.load_odf",
    "midi.delete",
    "sampleset.remove",
    "midi.map_clear",
    "midi.route",
    "combo.store",
    "capture.build_odf",
    "capture.package",
    "capture.analyze_pipe",
    "capture.slice_take",
    "sheet.export",
];

/// Commands that change nothing: no sound, no files, no settings, no network writes.
const READ_ONLY: &[&str] = &[
    "craft.health",
    "ui.state",
    "organs.installed",
    "organ.info",
    "craft.status",
    "sample.inspect",
    "odf.summary",
    "temperament.table",
    "preset.list",
    "organ.check",
    "package.organs",
    "organ.console",
    "combo.list",
    "combo.odf_list",
    "voicing.list",
    "ranks.list",
    "audio.devices",
    "audio.routing",
    "midi.map_list",
    "midi.monitor",
    "midi.inputs",
    "midi.outputs",
    "tonewheel.state",
    "capture.tiers",
    "capture.plan",
    "capture.inputs",
    "capture.record_status",
    "sampleset.show",
    "sampleset.todo",
    "midi.list",
    "midi.info",
    "player.status",
    "music.catalogue",
    "organs.catalogue",
    "organs.starters",
    "registration.presets",
    "registration.preview",
    "demo.list",
    "melody.list",
    "organcraft.skill_list",
    "organcraft.skill_read",
    "llm.status",
    "llm.models",
    "speech.status",
    "voice.status",
];

const ID: Param = ("id", "integer", true, "Entry id from midi.list.");
const QUERY: Param = (
    "query",
    "string",
    false,
    "Words that must all appear (any order, any case). Empty lists everything.",
);
const PRESET: Param = (
    "preset",
    "string",
    false,
    "Registration: plenum, grand_choeur, festive, foundations, soft, solo_reed, or keep (leave the stops as they are). Default: keep, or plenum when no stop is drawn.",
);
const TEMPO: Param = (
    "tempo",
    "number",
    false,
    "Speed factor, 0.25 to 3.0, default 1.0.",
);

const PATH: Param = (
    "path",
    "string",
    true,
    "Absolute path of the file. An organ inside a package is package.orgue::Organ.organ.",
);
const INDEX: Param = (
    "index",
    "integer",
    true,
    "Position in the list from organ.console, from 0.",
);
const ON: Param = (
    "on",
    "boolean",
    true,
    "true to switch on, false to switch off.",
);
const MANUAL: Param = (
    "manual",
    "integer",
    true,
    "Manual index from organ.console, from 0.",
);
const NOTE: Param = ("note", "integer", true, "MIDI note number, 0 to 127.");
const PAGE: Param = (
    "page",
    "string",
    true,
    "console, library, midi, music, demo, find, llm, score, organ, sample, settings or help (a prefix is enough).",
);
const SKIN: Param = (
    "skin",
    "string",
    true,
    "A skin's name or the start of it (ui.state lists them).",
);
const ZOOM: Param = ("zoom", "number", true, "0.6 to 2.5; 1 is 100 %.");
const PNG_OUT: Param = (
    "path",
    "string",
    true,
    "Where to write the PNG. An existing file is not overwritten; its folder must exist.",
);
const FOLDER: Param = (
    "folder",
    "string",
    false,
    "Another folder to search as well (three folder levels deep).",
);
const LEDGER: Param = (
    "ledger",
    "string",
    true,
    "Absolute path of the sample set ledger (.json).",
);
const BLOCK: Param = ("block", "integer", true, "Block id from sampleset.show.");

const CATALOG: &[CommandSpec] = &[
    CommandSpec { id: "craft.health", label: "Is the server alive, and which version.", needs_organ: false, params: &[] },
    CommandSpec { id: "craft.status", label: "Engine status: audio device, loaded organ, voices, peak level, MIDI ports.", needs_organ: false, params: &[] },
    CommandSpec { id: "sample.inspect", label: "Format, loop points and cue points of one WAV sample.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "odf.summary", label: "Console of a .organ definition file, without loading samples.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "temperament.table", label: "Cent table of a temperament (equal, pythagorean, meantone, werckmeister, vallotti, just).", needs_organ: false, params: &[
        ("name", "string", true, "Temperament name."),
        ("a4_hz", "number", false, "Reference pitch, default 440."),
    ] },
    CommandSpec { id: "preset.list", label: "Built-in instrument presets.", needs_organ: false, params: &[] },
    CommandSpec { id: "organ.check", label: "Read every pipe of an organ into memory and report problems, without sounding it.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "organ.load", label: "Load an organ into the live engine. Opens the audio device and all MIDI inputs on first use.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "package.organs", label: "Organs inside a GrandOrgue package (.orgue), each with the path that loads it.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "organ.console", label: "Manuals, stops, couplers, tremulants and enclosures of the loaded organ, with their state.", needs_organ: true, params: &[] },
    CommandSpec { id: "stop.set", label: "Draw or retire one stop.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "stop.set_all", label: "Draw or retire every stop.", needs_organ: true, params: &[ON] },
    CommandSpec { id: "coupler.set", label: "Switch one coupler.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "coupler.set_all", label: "Switch every coupler on or off (the window's Couplers off).", needs_organ: true, params: &[ON] },
    CommandSpec { id: "tremulant.set_all", label: "Switch every tremulant on or off (the window's Tremulants off).", needs_organ: true, params: &[ON] },
    CommandSpec { id: "tremulant.set", label: "Switch one tremulant.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "switch.set", label: "Toggle one ODF [SwitchNNN] console switch (introductions, appels, logic switches).", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "enclosure.set", label: "Move one swell enclosure.", needs_organ: true, params: &[
        INDEX,
        ("position", "number", true, "0.0 closed to 1.0 open."),
    ] },
    CommandSpec { id: "organ.tuning", label: "Set live temperament, concert pitch (A4 Hz) and semitone transposition.", needs_organ: true, params: &[
        ("temperament", "string", false, "Temperament name (equal, pythagorean, meantone, werckmeister, vallotti, just)."),
        ("a4_hz", "number", false, "Concert pitch for A4 in Hz (350 to 520, default unchanged)."),
        ("transpose", "integer", false, "Semitone transposition (-12 to 12, default unchanged)."),
    ] },
    CommandSpec { id: "organ.reverb", label: "Set built-in stereo church acoustic reverb (preset: dry, chapel, parish, cathedral, or wet/room_size/damping).", needs_organ: true, params: &[
        ("preset", "string", false, "Room preset: dry, chapel, parish, cathedral."),
        ("wet", "number", false, "Wet mix 0.0 (dry) to 1.0."),
        ("room_size", "number", false, "Room decay size 0.1 to 0.98."),
        ("damping", "number", false, "High-frequency stone damping 0.0 to 0.95."),
    ] },
    CommandSpec { id: "organ.ir_load", label: "Load a real church/hall stereo WAV impulse response into the partitioned FFT convolver.", needs_organ: true, params: &[
        PATH,
        ("wet", "number", false, "Wet mix 0.0 to 1.0 (default 0.35)."),
    ] },
    CommandSpec { id: "organ.ir_clear", label: "Clear the loaded convolution impulse response.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.crescendo", label: "Set the progressive Crescendo pedal (0.0 clear to 1.0 full tutti).", needs_organ: true, params: &[
        ("position", "number", true, "Crescendo pedal position 0.0 to 1.0."),
    ] },
    CommandSpec { id: "combo.list", label: "Saved generals, divisionals, stepper cues, and undo/redo state for the loaded organ.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.store", label: "Store the current registration into a general, divisional, or stepper slot and save to disk.", needs_organ: true, params: &[
        ("kind", "string", true, "general, divisional, or stepper."),
        ("slot", "integer", false, "0-based slot (required for general/divisional; omit to append to stepper)."),
        ("manual", "integer", false, "0-based manual index (required when kind is divisional)."),
    ] },
    CommandSpec { id: "combo.recall", label: "Recall a saved general or divisional piston.", needs_organ: true, params: &[
        ("kind", "string", true, "general or divisional."),
        ("slot", "integer", true, "0-based piston slot."),
        ("manual", "integer", false, "0-based manual index (required when kind is divisional)."),
    ] },
    CommandSpec { id: "combo.stepper_next", label: "Advance to the next stepper registration cue.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.stepper_prev", label: "Step back to the previous stepper registration cue.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.odf_list", label: "The generals and divisionals the organ definition itself ships, by name.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.load_odf", label: "Replace the saved generals and divisionals with the organ definition's own. The bank file is backed up first; the stepper stays.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.general_cancel", label: "Clear every drawn stop, coupler, and tremulant (General Cancel).", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.undo", label: "Undo the last registration change.", needs_organ: true, params: &[] },
    CommandSpec { id: "combo.redo", label: "Redo a previously undone registration change.", needs_organ: true, params: &[] },
    CommandSpec { id: "midi.rescan", label: "Re-open all system MIDI inputs (hot-plug rescan).", needs_organ: false, params: &[] },
    CommandSpec { id: "midi.monitor", label: "The latest MIDI messages from the inputs (the last 256 are kept): port, channel, kind, data and what each does. Poll with the last_seq of the previous answer.", needs_organ: false, params: &[
        ("since", "integer", false, "Return only messages with a higher seq. Omit for all that are kept."),
    ] },
    CommandSpec { id: "midi.inputs", label: "Every MIDI input with the routing of its 16 channels, and saved routing of inputs not connected.", needs_organ: false, params: &[] },
    CommandSpec { id: "midi.outputs", label: "List available OS MIDI output ports and the active console-feedback output port and channel.", needs_organ: false, params: &[] },
    CommandSpec { id: "midi.output_set", label: "Connect or disconnect a MIDI output port for hardware console feedback (illuminated stops, couplers, tremulants, switches, swell).", needs_organ: false, params: &[
        ("port", "string", false, "MIDI output port name (exact or substring). Omit or pass empty string to disconnect."),
        ("channel", "integer", false, "MIDI feedback channel 1 to 16 (default 1)."),
    ] },
    CommandSpec { id: "midi.route", label: "Route a MIDI channel of one input to a manual, to the channel plan, or ignore it. Saved per input name.", needs_organ: false, params: &[
        ("port", "string", true, "Input name as midi.inputs lists it."),
        ("channel", "string", true, "1 to 16, or all."),
        ("to", "string", true, "plan, ignore, or a manual name of the organ."),
    ] },
    CommandSpec { id: "audio.devices", label: "List all available system audio output devices.", needs_organ: false, params: &[] },
    CommandSpec { id: "audio.configure", label: "Switch audio output device and/or fixed buffer size in frames (64 to 4096).", needs_organ: false, params: &[
        ("device", "string", false, "Output device name from audio.devices (omit for default)."),
        ("buffer_frames", "integer", false, "Fixed buffer size in frames (64 to 4096; omit for host default)."),
    ] },
    CommandSpec { id: "midi.map_list", label: "List learned MIDI CC bindings (per-box enclosures, stops, couplers, tremulants, reverb, GC).", needs_organ: false, params: &[] },
    CommandSpec { id: "midi.learn", label: "Arm MIDI Learn for a console target (enclosure, stop, coupler, tremulant, reverb, general_cancel), or cancel.", needs_organ: true, params: &[
        ("kind", "string", false, "Target kind: enclosure, stop, coupler, tremulant, reverb, general_cancel."),
        ("index", "integer", false, "0-based target index (required for enclosure, stop, coupler, tremulant)."),
        ("cancel", "boolean", false, "If true, cancel any armed MIDI learn."),
    ] },
    CommandSpec { id: "midi.map_clear", label: "Clear all learned MIDI CC bindings.", needs_organ: false, params: &[] },
    CommandSpec { id: "tonewheel.state", label: "Current state of the built-in tonewheel organ voice and its rotary speaker.", needs_organ: false, params: &[] },
    CommandSpec { id: "tonewheel.key", label: "Press or release a key of the built-in tonewheel voice (no organ needed; switch the voice on with tonewheel.mode).", needs_organ: false, params: &[NOTE, ON] },
    CommandSpec { id: "tonewheel.mode", label: "Switch the built-in tonewheel organ voice with its rotary speaker on or off (works with or without a pipe organ loaded; on at start when no organ is loaded).", needs_organ: false, params: &[ON] },
    CommandSpec { id: "tonewheel.drawbar", label: "Set one tonewheel drawbar (index 0..8 for 16' to 1', position 0..8).", needs_organ: false, params: &[
        INDEX,
        ("position", "integer", true, "Drawbar position 0 (in) to 8 (full out)."),
    ] },
    CommandSpec { id: "tonewheel.rotary", label: "Switch the rotary speaker's speed (fast = true, slow = false).", needs_organ: false, params: &[
        ("fast", "boolean", true, "True for fast tremolo rotor, false for slow chorale."),
    ] },
    CommandSpec { id: "tonewheel.percussion", label: "Configure the tonewheel voice's single-trigger harmonic percussion (2nd or 3rd harmonic, fast or slow decay).", needs_organ: false, params: &[
        ON,
        ("third", "boolean", false, "True for 3rd harmonic, false for 2nd (default false)."),
        ("fast", "boolean", false, "True for fast decay, false for slow (default true)."),
    ] },
    CommandSpec { id: "tonewheel.drive", label: "Set warm tube preamp overdrive (0.0 clean to 1.0 rock saturation).", needs_organ: false, params: &[
        ("drive", "number", true, "Overdrive amount 0.0 to 1.0."),
    ] },
    CommandSpec { id: "tonewheel.vibrato", label: "Select tonewheel scanner vibrato or chorus mode (off, v1, v2, v3, c1, c2, c3).", needs_organ: false, params: &[
        ("mode", "string", true, "Vibrato/chorus mode: off, v1, v2, v3, c1, c2, or c3 (case-insensitive)."),
    ] },
    CommandSpec { id: "tonewheel.demo", label: "Apply a classic tonewheel registration and play a built-in Bach melody on the tonewheel voice (ballad, full, jazz, gospel).", needs_organ: false, params: &[
        ("preset", "string", true, "Demo preset: ballad, full, jazz, or gospel."),
    ] },
    CommandSpec { id: "key.press", label: "Hold a key down until key.release or engine.panic.", needs_organ: true, params: &[MANUAL, NOTE] },
    CommandSpec { id: "key.release", label: "Release a held key.", needs_organ: true, params: &[MANUAL, NOTE] },
    CommandSpec { id: "key.play", label: "Press a key, hold it, release it, and report the level heard while it was held.", needs_organ: true, params: &[
        MANUAL,
        NOTE,
        ("ms", "integer", false, "Hold time in milliseconds, default 1000, at most 10000."),
    ] },
    CommandSpec { id: "engine.panic", label: "Release every key at once.", needs_organ: false, params: &[] },
    CommandSpec { id: "engine.gain", label: "Set the master gain.", needs_organ: true, params: &[
        ("gain", "number", true, "Linear gain, 0.0 to 4.0."),
    ] },
    CommandSpec { id: "engine.polyphony", label: "Get or set the polyphony cap (16 to 2048 active voices before voice stealing).", needs_organ: false, params: &[
        ("max_voices", "integer", false, "Maximum active voices (16 to 2048). Omit to read current cap."),
    ] },
    CommandSpec { id: "engine.wind", label: "Get or set the 2nd-order windchest bellows pressure model depth (0.0 steady / off to 1.0 Baroque wind).", needs_organ: false, params: &[
        ("depth", "number", false, "Wind supply flexibility (0.0 to 1.0). Omit to read current depth."),
    ] },
    CommandSpec { id: "audio.routing", label: "List per-windchest multi-output stereo channel pair assignments and the active output device channel count.", needs_organ: false, params: &[] },
    CommandSpec { id: "audio.route_set", label: "Assign a windchest group to a stereo output pair (0 = Ch 1-2, 1 = Ch 3-4, 2 = Ch 5-6, 3 = Ch 7-8) on multi-channel audio devices.", needs_organ: false, params: &[
        ("group", "integer", true, "0-based windchest group index (0 to 15)."),
        ("pair", "integer", true, "0-based stereo output pair (0 = Ch 1-2, 1 = Ch 3-4, 2 = Ch 5-6, 3 = Ch 7-8)."),
    ] },
    CommandSpec { id: "voicing.list", label: "List every stop of the loaded organ with its live per-stop voicing overrides (gain_db, tuning_cents, pan, brightness_db).", needs_organ: true, params: &[] },
    CommandSpec { id: "voicing.set", label: "Set live per-stop voicing overrides (gain_db -24..12, tuning_cents -100..100, pan -1..1, brightness_db -12..12) for one stop.", needs_organ: true, params: &[
        INDEX,
        ("gain_db", "number", false, "Gain offset in dB (-24.0 to +12.0)."),
        ("tuning_cents", "number", false, "Fine tuning offset in cents (-100.0 to +100.0)."),
        ("pan", "number", false, "Stereo balance pan (-1.0 left, 0.0 center, +1.0 right)."),
        ("brightness_db", "number", false, "High-shelf brightness EQ above 1.5 kHz in dB (-12.0 to +12.0)."),
    ] },
    CommandSpec { id: "voicing.reset", label: "Reset per-stop voicing overrides for one stop (index) or all stops (omit index).", needs_organ: true, params: &[
        ("index", "integer", false, "0-based stop index; omit to reset all stops."),
    ] },
    CommandSpec { id: "ranks.list", label: "List every stop of the loaded organ with its current RAM load state and selective-load exclusion flag.", needs_organ: true, params: &[] },
    CommandSpec { id: "ranks.set", label: "Include or exclude a stop from RAM loading on the next organ load (saves memory on large sample sets).", needs_organ: true, params: &[
        INDEX,
        ("load", "boolean", true, "true to load this stop's samples into RAM, false to skip on next load."),
    ] },
    CommandSpec { id: "capture.tiers", label: "Ways to press keys when sampling a real organ, and what is built for each.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.plan", label: "Timed press and release schedule for sampling one stop across a key range.", needs_organ: false, params: &[
        ("first_note", "integer", true, "Lowest MIDI note."),
        ("last_note", "integer", true, "Highest MIDI note."),
        ("hold_ms", "integer", false, "Time each key is held, default 6000."),
        ("tail_ms", "integer", false, "Silence after release for the room tail, default 8000."),
        ("takes", "integer", false, "Passes over the range, default 1."),
    ] },
    CommandSpec { id: "capture.inputs", label: "Audio inputs (microphones, interfaces) and the format each would record in.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.record_start", label: "Start recording an audio input to a 32-bit float WAV file. One take at a time.", needs_organ: false, params: &[
        ("path", "string", true, "Absolute path of the WAV file to write. An existing file is refused."),
        ("device", "string", false, "Input name from capture.inputs. Default: the system's default input."),
    ] },
    CommandSpec { id: "capture.record_status", label: "Length, peak level and dropped samples of the take being recorded.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.record_stop", label: "Stop the take, finish the file and report what was recorded.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.analyze_pipe", label: "Analyze a recorded pipe WAV for pitch, release onset, and sustain loops; optionally write smpl/cue markers.", needs_organ: false, params: &[
        PATH,
        ("midi_note", "integer", true, "Target MIDI note (0 to 127)."),
        ("release_hint", "integer", false, "Optional expected release frame from a capture timing file."),
        ("write_markers", "boolean", false, "If true, stamp smpl loop and cue release chunks into the WAV (default false)."),
    ] },
    CommandSpec { id: "capture.build_odf", label: "Write a GrandOrgue .organ definition file from a JSON OdfWriteSpec.", needs_organ: false, params: &[
        ("out_path", "string", true, "Output path for the .organ file."),
        ("spec", "object", true, "OdfWriteSpec JSON (church_name, builder, manuals, stops, pipes)."),
    ] },
    CommandSpec { id: "capture.package", label: "Package an organ folder (.organ + WAVs) into a GrandOrgue .orgue archive with organindex.ini.", needs_organ: false, params: &[
        ("organ_dir", "string", true, "Folder containing the .organ file and sample WAVs."),
        ("organ_file", "string", true, "Filename of the .organ definition inside organ_dir."),
        ("out_path", "string", true, "Destination .orgue file path."),
        ("church_name", "string", false, "Church/organ name for organindex.ini."),
        ("builder", "string", false, "Organ builder name for organindex.ini."),
    ] },
    CommandSpec { id: "capture.slice_take", label: "Slice a multi-note take WAV into per-pipe WAVs by RMS silence detection, optionally stamping smpl/cue markers.", needs_organ: false, params: &[
        PATH,
        ("out_dir", "string", true, "Destination directory for per-pipe WAV files (036.wav and so on; files with these names are replaced)."),
        ("first_midi", "integer", true, "MIDI note of the first recorded pipe (0 to 127)."),
        ("threshold", "number", false, "RMS threshold (default 0.01)."),
        ("write_markers", "boolean", false, "Stamp smpl loop and cue release chunks on each sliced pipe (default false)."),
    ] },
    CommandSpec { id: "sampleset.create", label: "Start a sample set ledger: the record of what has been recorded, rejected, edited and reviewed. Never overwrites.", needs_organ: false, params: &[
        LEDGER,
        ("organ", "string", true, "The organ being sampled, e.g. St. Michael, Vienna."),
    ] },
    CommandSpec { id: "sampleset.show", label: "Every block of a sample set ledger with its stage and takes, counts per stage, and take files that are missing on disk.", needs_organ: false, params: &[LEDGER] },
    CommandSpec { id: "sampleset.add", label: "Plan a rank over a range of notes as one block of the sample set.", needs_organ: false, params: &[
        LEDGER,
        ("rank", "string", true, "The stop as written on the console, e.g. Principal 8'."),
        ("division", "string", false, "Manual or pedal, e.g. Hauptwerk."),
        ("first_note", "integer", true, "Lowest MIDI note."),
        ("last_note", "integer", true, "Highest MIDI note."),
    ] },
    CommandSpec { id: "sampleset.remove", label: "Forget a planned block that has nothing recorded.", needs_organ: false, params: &[LEDGER, BLOCK] },
    CommandSpec { id: "sampleset.take", label: "Log a recorded take (WAV file) for a block; the block goes to Recorded.", needs_organ: false, params: &[
        LEDGER,
        BLOCK,
        ("file", "string", true, "Absolute path of the WAV file."),
    ] },
    CommandSpec { id: "sampleset.judge", label: "Accept a take, or mark it for a retake with the reason. A block with no usable take left needs a retake.", needs_organ: false, params: &[
        LEDGER,
        BLOCK,
        ("take", "integer", true, "Take index in the block, from 0."),
        ("verdict", "string", true, "ok or retake."),
        ("reason", "string", false, "Why it must be recorded again: a car, the blower, a key off."),
    ] },
    CommandSpec { id: "sampleset.move", label: "Move a block to a stage: planned, recorded, needs_retake, edited, reviewed or in_odf. Skipping a stage is refused with the reason.", needs_organ: false, params: &[
        LEDGER,
        BLOCK,
        ("stage", "string", true, "planned, recorded, needs_retake, edited, reviewed or in_odf."),
    ] },
    CommandSpec { id: "sampleset.todo", label: "What the next visit has to record: retakes first, then planned blocks, each as a capture plan.", needs_organ: false, params: &[
        LEDGER,
        ("hold_ms", "integer", false, "Time each key is held, default 6000."),
        ("tail_ms", "integer", false, "Silence after release for the room tail, default 8000."),
        ("takes", "integer", false, "Passes over each range, default 1."),
    ] },
    CommandSpec { id: "midi.list", label: "MIDI files in the library, with title, composer, source and licence.", needs_organ: false, params: &[QUERY] },
    CommandSpec { id: "midi.info", label: "Voices, ranges and length of one MIDI file, and which manual each voice goes to on the loaded organ.", needs_organ: false, params: &[ID, PRESET] },
    CommandSpec { id: "midi.import", label: "Add a .mid file, or every .mid in a folder, to the library. Files that do not parse are skipped and listed.", needs_organ: false, params: &[
        ("path", "string", true, "Absolute path of a .mid file or a folder."),
        ("composer", "string", false, "Composer to record for every file."),
        ("licence", "string", false, "Licence to record. Default: unknown (personal use only)."),
    ] },
    CommandSpec { id: "midi.update", label: "Change the title, composer, licence or notes of a library entry.", needs_organ: false, params: &[
        ID,
        ("title", "string", false, "New title."),
        ("composer", "string", false, "New composer."),
        ("licence", "string", false, "New licence."),
        ("notes", "string", false, "New notes."),
    ] },
    CommandSpec { id: "midi.delete", label: "Remove an entry and its file from the library.", needs_organ: false, params: &[ID] },
    CommandSpec { id: "midi.play", label: "Play a library entry on the loaded organ, arranging its voices onto the manuals and pedal; without an organ, on the built-in tonewheel voice when it is on.", needs_organ: false, params: &[ID, PRESET, TEMPO] },
    CommandSpec { id: "play.render", label: "Play a piece into a new WAV file (24-bit stereo) instead of the speakers, faster than real time. Give one of id, path or melody. Uses the loaded organ as it is set, the organ file you name, or the built-in tonewheel voice when there is none.", needs_organ: false, params: &[
        ("out", "string", true, "Absolute path of the .wav file to write. An existing file is refused; its folder must exist."),
        ("id", "integer", false, "Entry id from midi.list."),
        ("path", "string", false, "Absolute path of a MIDI file."),
        ("melody", "string", false, "Melody id from melody.list."),
        ("organ", "string", false, "Organ file or package spec to play it on. Default: the loaded organ."),
        PRESET,
        TEMPO,
        ("tail_s", "number", false, "Seconds of sound kept after the last note, 0 to 30, default 4."),
    ] },
    CommandSpec { id: "player.stop", label: "Stop playback and release the keys the player holds.", needs_organ: false, params: &[] },
    CommandSpec { id: "player.pause", label: "Pause or resume playback.", needs_organ: false, params: &[
        ("paused", "boolean", true, "true to pause, false to resume."),
    ] },
    CommandSpec { id: "player.tempo", label: "Change the playback speed while playing.", needs_organ: false, params: &[
        ("tempo", "number", true, "Speed factor, 0.25 to 3.0."),
    ] },
    CommandSpec { id: "player.status", label: "What is playing, position, length, tempo and keys held.", needs_organ: false, params: &[] },
    CommandSpec { id: "music.catalogue", label: "Free organ music from the Mutopia Project (Public Domain or Creative Commons), searchable.", needs_organ: false, params: &[
        QUERY,
        ("limit", "integer", false, "Most results to return, default 50."),
    ] },
    CommandSpec { id: "music.refresh", label: "Fetch the current organ catalogue from mutopiaproject.org (about 19 pages).", needs_organ: false, params: &[
        ("max_pages", "integer", true, "Most listing pages to fetch, 1 to 40."),
    ] },
    CommandSpec { id: "music.download", label: "Download a Mutopia piece into the MIDI library (a zipped set becomes one entry per movement).", needs_organ: false, params: &[
        ("mutopia_id", "integer", true, "Piece id from music.catalogue."),
    ] },
    CommandSpec { id: "ui.state", label: "The open window's page, skin and zoom, with the pages and skins it has. Window only: start OrganCraft with --control PORT and send this to that port (organcraft-mcp run --connect PORT, or mcp --connect PORT).", needs_organ: false, params: &[] },
    CommandSpec { id: "ui.page", label: "Show one page of the open window (Console, Library, Score, ..., or Welcome for the welcome screen). Window only, as ui.state.", needs_organ: false, params: &[PAGE] },
    CommandSpec { id: "ui.skin", label: "Switch the open window's skin. Window only, as ui.state.", needs_organ: false, params: &[SKIN] },
    CommandSpec { id: "ui.zoom", label: "Set the open window's zoom. Window only, as ui.state.", needs_organ: false, params: &[ZOOM] },
    CommandSpec { id: "ui.screenshot", label: "Photograph the open window as it is drawn into a PNG file; answers with its size. Window only, as ui.state.", needs_organ: false, params: &[PNG_OUT] },
    CommandSpec { id: "organs.installed", label: "Organs installed on this machine: every .organ file and every organ inside a .orgue package in the usual GrandOrgue and OrganCraft folders (and `folder`, if given), with the path organ.load takes and the stop count. The window's Library shows the same list.", needs_organ: false, params: &[FOLDER] },
    CommandSpec { id: "organs.starters", label: "Free starter organs OrganCraft can install with one download (one .orgue package each, from the maker's own server), with licence and whether each is installed.", needs_organ: false, params: &[] },
    CommandSpec { id: "organs.install_starter", label: "Download one starter organ from its maker's server into the GrandOrgue packages folder (several hundred MB to 1 GB; waits until done). Only the listed sets can be installed.", needs_organ: false, params: &[
        ("id", "string", true, "Starter id from organs.starters, e.g. burea-choir."),
    ] },
    CommandSpec { id: "organs.catalogue", label: "Sample sets and where their makers offer them: free, demo, or commercial ODFs. Opens nothing, downloads nothing.", needs_organ: false, params: &[
        QUERY,
        ("kind", "string", false, "free, demo or commercial_odf."),
    ] },
    CommandSpec { id: "registration.presets", label: "Registration presets and what each draws.", needs_organ: false, params: &[] },
    CommandSpec { id: "registration.preview", label: "The stops and couplers a preset would draw on the loaded organ, without drawing them.", needs_organ: true, params: &[
        ("preset", "string", true, "Preset id from registration.presets."),
    ] },
    CommandSpec { id: "registration.apply", label: "Set the loaded organ to a preset: retire all, then draw the preset's stops and couplers.", needs_organ: true, params: &[
        ("preset", "string", true, "Preset id from registration.presets."),
    ] },
    CommandSpec { id: "organcraft.skill_list", label: "Bundled skills: how to use OrganCraft and know-how about organs, registration, repertoire, MIDI, sample sets, building, recording, theatre organ and Hammond.", needs_organ: false, params: &[] },
    CommandSpec { id: "organcraft.skill_read", label: "Read one bundled skill (also served as MCP resource skill://<name>/SKILL.md).", needs_organ: false, params: &[
        ("name", "string", true, "Skill name from organcraft.skill_list, e.g. organcraft-registration."),
    ] },
    CommandSpec { id: "llm.status", label: "Chosen LLM provider and model, every provider with where its key would come from (never the key), and whether chat can send.", needs_organ: false, params: &[] },
    CommandSpec { id: "llm.models", label: "Models the chosen (or named) provider offers. Local providers must answer within 2 s.", needs_organ: false, params: &[
        ("provider", "string", false, "Provider id from llm.status. Default: the chosen one."),
    ] },
    CommandSpec { id: "llm.select", label: "Choose the chat provider and model. Keys are set in the app only.", needs_organ: false, params: &[
        ("provider", "string", true, "Provider id from llm.status."),
        ("model", "string", true, "Model id from llm.models."),
        ("base_url", "string", false, "Different server address; empty for the provider's own."),
    ] },
    CommandSpec { id: "llm.test", label: "Send one short message to the chosen model and report the reply and the time it took.", needs_organ: false, params: &[] },
    CommandSpec { id: "speech.status", label: "Which voice service answers (SpeechCraft first, speech-mcp as fallback; both Gemini 3.8 Flash TTS) and the persona's voice and delivery style.", needs_organ: false, params: &[] },
    CommandSpec { id: "speech.say", label: "Say a text aloud on this computer's speakers, in a persona's voice and delivery style (SpeechCraft) or voice only (speech-mcp). Returns when it has been spoken.", needs_organ: false, params: &[
        ("text", "string", true, "What to say. Markdown and code are left out."),
        ("persona", "string", false, "assistant, bach, widor, kantor, builder or theatre. Default: the chat persona. Johann Sebastian speaks with a deep male voice."),
        ("voice", "string", false, "Gemini voice name (Algenib, Charon, Kore, Puck...) overriding the persona's voice; then no delivery style is sent."),
    ] },
    CommandSpec { id: "speech.stop", label: "Stop speaking.", needs_organ: false, params: &[] },
    CommandSpec { id: "voice.status", label: "Whether SpeechCraft can hold a live conversation with Johann Sebastian, and the running session's mode, audio mode and id.", needs_organ: false, params: &[] },
    CommandSpec { id: "voice.start", label: "Start a live spoken conversation with Johann Sebastian through SpeechCraft (microphone and speakers). speech.say is off while it runs.", needs_organ: false, params: &[
        ("mode", "string", false, "gespraech (look up and explain, play nothing; default) or am_spieltisch (may play and change the console after a clear yes)."),
        ("audio", "string", false, "speaker (mic is gated while he and the organ sound; default) or headphones."),
        ("tool_port", "integer", true, "Port of this app's automation server, where his tool calls are sent. The window fills it in; headless callers must give it."),
        ("state", "string", false, "Short state text for his prompt. Default: the loaded organ and the player."),
    ] },
    CommandSpec { id: "voice.stop", label: "End the live conversation and release the microphone and speakers.", needs_organ: false, params: &[] },
    CommandSpec { id: "voice.mode", label: "Switch the running conversation between gespraech and am_spieltisch, and/or between speaker and headphones.", needs_organ: false, params: &[
        ("mode", "string", false, "gespraech or am_spieltisch."),
        ("audio", "string", false, "speaker or headphones."),
    ] },
    CommandSpec { id: "organ.info", label: "About an organ: church, builder, year, recording, the set's comments (often its licence), the history from its info page, its pictures, and (when loaded) its stops with family and pitch.", needs_organ: false, params: &[
        ("path", "string", false, "Organ file or package spec; default: the loaded organ."),
    ] },
    CommandSpec { id: "sheet.export", label: "Engrave a library entry or a MIDI file as organ sheet music (right hand, left hand, pedal) and write it as SVG.", needs_organ: false, params: &[
        ("id", "integer", false, "Library entry id from midi.list."),
        ("path", "string", false, "A MIDI file instead of a library entry."),
        ("out", "string", true, "Where to write the SVG file (.svg). An SVG file that is there is replaced."),
        ("width", "number", false, "Page width in points (default 1200)."),
        ("staff_space", "number", false, "Space between staff lines in points (default 8)."),
    ] },
    CommandSpec { id: "demo.list", label: "The demo programme: famous organ pieces with a registration for each.", needs_organ: false, params: &[] },
    CommandSpec { id: "demo.play", label: "Play a demo piece on the loaded organ, or on the built-in tonewheel voice when it is on (downloads it from Mutopia the first time).", needs_organ: false, params: &[
        ("id", "string", true, "Demo id from demo.list."),
        TEMPO,
    ] },
    CommandSpec { id: "melody.list", label: "Built-in Bach themes and motifs (Brandenburg Concertos, Air, Jesu Joy, Wachet auf, WTC, B-A-C-H, Toccata) playable offline.", needs_organ: false, params: &[] },
    CommandSpec { id: "melody.play", label: "Play one of the built-in Bach themes on the loaded organ, choosing its suggested registration unless preset is given; without an organ, on the built-in tonewheel voice when it is on.", needs_organ: false, params: &[
        ("id", "string", true, "Melody id from melody.list (e.g. brandenburg_3, air_bwv1068, bach_motif)."),
        PRESET,
        ("tempo_bpm", "integer", false, "Optional tempo override in BPM (30 to 240)."),
    ] },
];

pub fn catalog() -> &'static [CommandSpec] {
    CATALOG
}

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    CATALOG.iter().find(|c| c.id == id)
}

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::BadParams(msg.into())
}

fn p_str<'a>(p: &'a Value, key: &str) -> Result<&'a str, CoreError> {
    p.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("'{key}' (string) is required")))
}

fn p_voice_mode(p: &Value) -> Result<Option<crate::voice::VoiceMode>, CoreError> {
    match p.get("mode") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|_| bad("'mode' must be gespraech or am_spieltisch")),
    }
}

fn p_voice_audio(p: &Value) -> Result<Option<crate::voice::AudioMode>, CoreError> {
    match p.get("audio") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|_| bad("'audio' must be speaker or headphones")),
    }
}

fn p_path(p: &Value) -> Result<PathBuf, CoreError> {
    p_str(p, "path").map(PathBuf::from)
}

fn p_bool(p: &Value, key: &str) -> Result<bool, CoreError> {
    p.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| bad(format!("'{key}' (true or false) is required")))
}

fn p_f64(p: &Value, key: &str) -> Result<f64, CoreError> {
    p.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| bad(format!("'{key}' (number) is required")))
}

fn p_u64(p: &Value, key: &str) -> Result<u64, CoreError> {
    p.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| bad(format!("'{key}' (whole number, 0 or more) is required")))
}

fn p_u64_or(p: &Value, key: &str, default: u64) -> Result<u64, CoreError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => p_u64(p, key),
    }
}

fn p_note(p: &Value, key: &str) -> Result<u8, CoreError> {
    u8::try_from(p_u64(p, key)?)
        .ok()
        .filter(|n| *n <= 127)
        .ok_or_else(|| bad(format!("'{key}' must be a MIDI note, 0 to 127")))
}

fn p_ledger(p: &Value) -> Result<PathBuf, CoreError> {
    let path = PathBuf::from(p_str(p, "ledger")?);
    if !path.is_absolute() {
        return Err(bad("'ledger' must be an absolute path"));
    }
    Ok(path)
}

fn p_block(p: &Value) -> Result<u32, CoreError> {
    u32::try_from(p_u64(p, "block")?).map_err(|_| bad("'block' is not a block id"))
}

fn p_index(p: &Value, key: &str, len: usize, what: &str) -> Result<usize, CoreError> {
    let i = usize::try_from(p_u64(p, key)?).unwrap_or(usize::MAX);
    if i >= len {
        return Err(bad(format!(
            "{what} {i} does not exist; this organ has {len}"
        )));
    }
    Ok(i)
}

fn console(e: &Engine) -> Value {
    let keys = e.keys_down();
    json!({
        "manuals": e.manuals().iter().enumerate().map(|(i, (name, pedal, first, count))| json!({
            "index": i, "name": name, "pedal": pedal, "first_note": first, "keys": count,
            "keys_down": keys.get(i).cloned().unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "stops": e.stops().iter().enumerate().map(|(i, (label, manual, on))| json!({
            "index": i, "label": label, "manual": manual, "on": on,
        })).collect::<Vec<_>>(),
        "couplers": e.couplers().iter().enumerate().map(|(i, (name, on))| json!({
            "index": i, "name": name, "on": on,
        })).collect::<Vec<_>>(),
        "tremulants": e.tremulants().iter().enumerate().map(|(i, (name, on))| json!({
            "index": i, "name": name, "on": on,
        })).collect::<Vec<_>>(),
        "enclosures": e.enclosures().iter().enumerate().map(|(i, (name, position))| json!({
            "index": i, "name": name, "position": position,
        })).collect::<Vec<_>>(),
    })
}

fn capture_tiers() -> Value {
    json!([
        {
            "tier": "human",
            "what": "A person at the console presses each key when prompted.",
            "needs": "Nothing beyond the microphones.",
            "status": "Built: organcraft-mcp capture records one take while prompting each key. Never tried on a real organ.",
        },
        {
            "tier": "plunger_hat",
            "what": "A DIY frame resting on the manual with one soft-tipped plunger per key.",
            "needs": "The hat, a microcontroller and a serial link.",
            "status": "Line protocol (P<n>, R<n>, A) built and tested in memory. No firmware, never run on hardware.",
        },
        {
            "tier": "robot_arm",
            "what": "A robot arm (Nori A3 or saschirob) taught a few key positions, interpolating the rest.",
            "needs": "The robot and its MCP server.",
            "status": "Keybed calibration maths built. Robot transport returns not_implemented.",
        },
    ])
}

fn preset_param(p: &Value) -> Result<Option<Preset>, CoreError> {
    match p.get("preset").and_then(Value::as_str) {
        None | Some("keep") | Some("") => Ok(None),
        Some(id) => Preset::from_id(id)
            .map(Some)
            .ok_or_else(|| bad(format!("unknown preset '{id}'; see registration.presets"))),
    }
}

fn tempo_param(p: &Value) -> Result<f32, CoreError> {
    match p.get("tempo") {
        None | Some(Value::Null) => Ok(1.0),
        Some(_) => {
            let t = p_f64(p, "tempo")?;
            if !(0.25..=3.0).contains(&t) {
                return Err(bad("'tempo' must be between 0.25 and 3.0"));
            }
            Ok(t as f32)
        }
    }
}

fn registration_json(view: &arrange::OrganView, reg: &arrange::Registration) -> Value {
    json!({
        "stops": reg.stops.iter().map(|i| json!({
            "index": i,
            "label": view.stops.get(*i).map(|s| s.0.clone()),
            "manual": view.stops.get(*i).and_then(|s| view.manuals.get(s.1)).map(|m| m.0.clone()),
        })).collect::<Vec<_>>(),
        "couplers": reg.couplers,
        "enclosure": reg.enclosure,
    })
}

fn presets_json() -> Value {
    Value::Array(
        Preset::ALL
            .iter()
            .map(|p| json!({ "id": p.id(), "label": p.label() }))
            .collect(),
    )
}

/// How long the window's check of SpeechCraft answers `voice.status` (the window repeats it
/// every 5 s, and every successful poll of a running conversation renews it).
const VOICE_CHECK_FRESH: Duration = Duration::from_secs(10);

/// One headless session: at most one engine, created when the first organ is loaded.
#[derive(Default)]
pub struct Session {
    engine: Option<Engine>,
    last_load: Option<(PathBuf, LoadReport)>,
    recorder: Option<Recorder>,
    /// None: the default folder under %LOCALAPPDATA%.
    library_dir: Option<PathBuf>,
    /// Where `midi.route` saves while no engine runs; None: the default file.
    midi_inputs_path: Option<PathBuf>,
    library: Option<Library>,
    player: Player,
    mutopia: Option<Vec<MutopiaPiece>>,
    /// What the player was last started with, and how many times it has been started.
    now_playing: Option<(String, Arc<Vec<u8>>)>,
    plays: u64,
    /// The live voice session with Johann Sebastian, while one runs.
    voice: Option<crate::voice::VoiceSession>,
    /// SpeechCraft base URL override (tests); None: the setting, then the default.
    speechcraft_base: Option<String>,
    /// The window's last background check of SpeechCraft (answered, when); see
    /// `set_voice_available`.
    voice_available: Option<(bool, std::time::Instant)>,
    /// Saved combinations (generals, divisionals, stepper) for the loaded organ.
    combos: Option<crate::combinations::CombinationBank>,
    /// The combinations the loaded organ's definition ships.
    odf_combos: crate::combinations::OdfBank,
    /// Folder of the bank files (tests); None: `CombinationBank::default_path`.
    combos_dir: Option<PathBuf>,
    /// Folder of per-organ voicing JSON files (tests); None: `%LOCALAPPDATA%\organcraft\voicing`.
    voicing_dir: Option<PathBuf>,
    /// Organ id of the currently loaded organ (for saving per-organ voicing).
    voicing_organ_id: Option<String>,
    /// Registration undo/redo history for the loaded organ.
    undo: crate::combinations::UndoStack,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// Talk to SpeechCraft at `base` instead of the configured address (tests).
    pub fn with_speechcraft_base(mut self, base: &str) -> Self {
        self.speechcraft_base = Some(base.to_owned());
        self
    }

    /// The running voice session, if any.
    pub fn voice(&self) -> Option<&crate::voice::VoiceSession> {
        self.voice.as_ref()
    }

    /// The running voice session, to advance its event cursor or keep its mic gate in step.
    pub fn voice_mut(&mut self) -> Option<&mut crate::voice::VoiceSession> {
        self.voice.as_mut()
    }

    /// Take over a voice session the window started on a worker thread (the same end state
    /// as `voice.start`), or forget the running one once it has ended.
    pub fn set_voice(&mut self, voice: Option<crate::voice::VoiceSession>) {
        self.voice = voice;
    }

    /// Remember whether SpeechCraft answered the window's background check, and when.
    /// `voice.status` answers from it while it is younger than `VOICE_CHECK_FRESH`, so it
    /// never waits for SpeechCraft on the window thread; with no fresh check (the headless
    /// plane, where no window keeps it) it asks SpeechCraft itself.
    pub fn set_voice_available(&mut self, available: bool, at: std::time::Instant) {
        self.voice_available = Some((available, at));
    }

    /// A client for SpeechCraft's live endpoints at the configured address.
    pub fn live_client(&self) -> crate::voice::LiveClient {
        let base = self
            .speechcraft_base
            .clone()
            .unwrap_or_else(|| crate::speech::speechcraft(&crate::llm::LlmSettings::load()));
        crate::voice::LiveClient::new(&base)
    }

    /// The short state text for the spoken persona when no window supplies one.
    fn voice_state(&self) -> String {
        let mut out = Vec::new();
        match &self.last_load {
            Some((_, r)) if self.engine.is_some() => {
                out.push(format!(
                    "Organ loaded: {} ({} stops).",
                    r.church_name, r.stops
                ));
            }
            _ => out.push("No organ is loaded.".to_owned()),
        }
        let p = self.player.status();
        if p.playing {
            out.push(format!(
                "Playing: {} at {:.0} of {:.0} s{}.",
                p.title,
                p.position_s,
                p.duration_s,
                if p.paused { " (paused)" } else { "" }
            ));
        }
        out.join("\n")
    }

    /// A session around an engine that is already running (the app starts its engine early so
    /// the window can show audio and MIDI status before any organ is loaded).
    pub fn with_engine(engine: Engine) -> Self {
        Self {
            engine: Some(engine),
            ..Self::default()
        }
    }

    /// Keep the combination bank files in `dir` (tests).
    pub fn with_combinations_dir(mut self, dir: PathBuf) -> Self {
        self.combos_dir = Some(dir);
        self
    }

    /// Keep per-organ voicing files in `dir` (tests).
    pub fn with_voicing_dir(mut self, dir: PathBuf) -> Self {
        self.voicing_dir = Some(dir);
        self
    }

    fn voicing_path(&self, organ_id: &str) -> PathBuf {
        let slug: String = organ_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let file = format!("{}.json", if slug.is_empty() { "organ" } else { &slug });
        match &self.voicing_dir {
            Some(dir) => dir.join(file),
            None => std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("organcraft")
                .join("voicing")
                .join(file),
        }
    }

    fn load_voicing(&mut self, organ_id: &str) {
        self.voicing_organ_id = Some(organ_id.to_owned());
        let path = self.voicing_path(organ_id);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(saved) = serde_json::from_str::<
            std::collections::BTreeMap<String, crate::engine::StopVoicingParams>,
        >(&text) else {
            return;
        };
        let Some(e) = &self.engine else {
            return;
        };
        for (i, group, _, _) in e.voicing_list() {
            if let Some(v) = saved.get(&group) {
                e.set_stop_voicing(
                    i,
                    Some(v.gain_db),
                    Some(v.tuning_cents),
                    Some(v.pan),
                    Some(v.brightness_db),
                );
            }
        }
    }

    fn save_voicing(&self) {
        let (Some(organ_id), Some(e)) = (&self.voicing_organ_id, &self.engine) else {
            return;
        };
        let map: std::collections::BTreeMap<String, crate::engine::StopVoicingParams> = e
            .voicing_list()
            .into_iter()
            .filter(|(_, _, _, v)| !v.is_neutral())
            .map(|(_, group, _, v)| (group, v))
            .collect();
        let path = self.voicing_path(organ_id);
        if map.is_empty() {
            let _ = std::fs::remove_file(&path);
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&map) {
            let _ = std::fs::write(&path, json);
        }
    }

    fn combos_path(&self, organ_id: &str) -> PathBuf {
        match &self.combos_dir {
            Some(dir) => crate::combinations::CombinationBank::path_in(dir, organ_id),
            None => crate::combinations::CombinationBank::default_path(organ_id),
        }
    }

    /// Take up the bank of a freshly loaded organ. Without a bank file, one is made from the
    /// definition's own combinations, if it has any. An existing file is never written here.
    /// Returns what the person should be told.
    fn load_combinations(
        &mut self,
        organ_id: &str,
        odf: crate::combinations::OdfBank,
    ) -> Vec<String> {
        let path = self.combos_path(organ_id);
        // When in doubt whether the file exists, leave it alone.
        let exists = path.try_exists().unwrap_or(true);
        let mut bank = crate::combinations::CombinationBank::load_or_new(&path, organ_id);
        let mut problems = odf.warnings.clone();
        if !exists && !odf.is_empty() {
            bank.replace_from_odf(&odf);
            if let Err(e) = bank.save(&path) {
                problems.push(format!(
                    "the organ's combinations could not be saved to {}: {e}",
                    path.display()
                ));
            }
        }
        self.combos = Some(bank);
        self.odf_combos = odf;
        self.undo.clear();
        problems
    }

    /// Names of the general slots that still hold what the organ definition put there.
    pub fn odf_general_names(&self) -> std::collections::BTreeMap<usize, String> {
        let Some(bank) = &self.combos else {
            return Default::default();
        };
        self.odf_combos
            .generals
            .iter()
            .filter(|p| !p.is_empty() && bank.recall_general(p.slot) == Some(&p.registration))
            .map(|p| (p.slot, p.name.clone()))
            .collect()
    }

    /// Filled divisional slots (0-based) per manual index.
    pub fn divisional_slots(&self) -> std::collections::BTreeMap<usize, Vec<usize>> {
        let Some(bank) = &self.combos else {
            return Default::default();
        };
        bank.divisionals
            .iter()
            .filter_map(|(&manual, slots)| {
                let filled: Vec<usize> = slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| s.is_some().then_some(i))
                    .collect();
                (!filled.is_empty()).then_some((manual, filled))
            })
            .collect()
    }

    /// Whether the loaded organ's definition ships a general or divisional that turns
    /// something on.
    pub fn has_odf_combinations(&self) -> bool {
        !self.odf_combos.is_empty()
    }

    fn combo_odf_list(&self) -> Result<Value, CoreError> {
        if self.combos.is_none() {
            return Err(bad(
                "no organ is loaded in this session; run organ.load first",
            ));
        }
        let entry = |p: &crate::combinations::OdfPiston| {
            json!({
                "slot": p.slot,
                "name": p.name,
                "stops": p.registration.stops,
                "couplers": p.registration.couplers,
                "tremulants": p.registration.tremulants,
                "switches": p.registration.switches,
                "governs": p.registration.governs,
                "empty": p.is_empty(),
            })
        };
        let odf = &self.odf_combos;
        let divisionals: Vec<Value> = odf
            .divisionals
            .iter()
            .flat_map(|(manual, list)| {
                list.iter().map(move |p| {
                    let mut v = entry(p);
                    v["manual"] = json!(manual);
                    v
                })
            })
            .collect();
        Ok(json!({
            "generals": odf.generals.iter().map(entry).collect::<Vec<_>>(),
            "divisionals": divisionals,
            "warnings": odf.warnings,
        }))
    }

    fn combo_load_odf(&mut self) -> Result<Value, CoreError> {
        let Some(current) = &self.combos else {
            return Err(bad(
                "no organ is loaded in this session; run organ.load first",
            ));
        };
        if self.odf_combos.is_empty() {
            return Err(bad(
                "this organ's definition has no generals or divisionals of its own",
            ));
        }
        let mut bank = current.clone();
        bank.replace_from_odf(&self.odf_combos);
        let path = self.combos_path(&bank.organ_id);
        let backup = if path
            .try_exists()
            .map_err(|e| bad(format!("cannot look at {}: {e}", path.display())))?
        {
            Some(
                crate::combinations::CombinationBank::backup(&path).map_err(|e| {
                    bad(format!(
                        "nothing changed: the bank could not be backed up: {e}"
                    ))
                })?,
            )
        } else {
            None
        };
        bank.save(&path)
            .map_err(|e| bad(format!("the bank could not be saved: {e}")))?;
        self.combos = Some(bank);
        Ok(json!({
            "generals": self.odf_combos.general_count(),
            "divisionals": self.odf_combos.divisional_count(),
            "saved": path,
            "backup": backup,
            "warnings": self.odf_combos.warnings,
        }))
    }

    /// Read and save per-input MIDI routes at `path` while no engine runs (tests).
    pub fn with_midi_inputs_path(mut self, path: PathBuf) -> Self {
        self.midi_inputs_path = Some(path);
        self
    }

    fn midi_inputs_file(&self) -> PathBuf {
        self.midi_inputs_path
            .clone()
            .unwrap_or_else(InputRoutes::default_path)
    }

    fn midi_monitor(&self, p: &Value) -> Result<Value, CoreError> {
        let since = match p.get("since") {
            None | Some(Value::Null) => 0,
            Some(v) => v
                .as_u64()
                .ok_or_else(|| bad("'since' must be a seq number"))?,
        };
        let Some(e) = &self.engine else {
            return Ok(json!({ "engine_started": false, "events": [], "last_seq": 0 }));
        };
        let (mut events, last_seq) = e.midi_log_since(since);
        if since > last_seq {
            // A new engine (another audio device) counts from the start again.
            events = e.midi_log_since(0).0;
        }
        let events: Vec<Value> = events
            .iter()
            .map(|m| {
                let kind = midi_input::describe(m.bytes());
                json!({
                    "seq": m.seq,
                    "t_ms": m.t_ms,
                    "port": &*m.port_name,
                    "port_index": m.port,
                    "channel": kind.channel(),
                    "kind": kind.id(),
                    "data": m.bytes().get(1..).unwrap_or(&[]),
                    "reading": e.midi_reading(&m.port_name, m.bytes()),
                })
            })
            .collect();
        Ok(json!({ "engine_started": true, "events": events, "last_seq": last_seq }))
    }

    fn midi_inputs(&self) -> Value {
        let (routes, mut names, manuals) = match &self.engine {
            Some(e) => (
                e.midi_routes(),
                e.midi_port_names(),
                e.manuals().into_iter().map(|m| m.0).collect::<Vec<_>>(),
            ),
            None => (
                InputRoutes::load_or_default(&self.midi_inputs_file()),
                Vec::new(),
                Vec::new(),
            ),
        };
        let connected = names.len();
        for saved in routes.ports.keys() {
            if !names.contains(saved) {
                names.push(saved.clone());
            }
        }
        let words = |r: &Route| match r {
            Route::Plan => "channel plan".to_owned(),
            Route::Ignore => "ignore".to_owned(),
            Route::Manual(name)
                if !manuals.is_empty() && !manuals.iter().any(|m| m.eq_ignore_ascii_case(name)) =>
            {
                format!("manual {name} (not on this organ: channel plan)")
            }
            Route::Manual(name) => format!("manual {name}"),
        };
        let inputs: Vec<Value> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let channels: Vec<Value> = routes
                    .of(name)
                    .iter()
                    .enumerate()
                    .map(|(c, r)| json!({ "channel": c + 1, "to": words(r) }))
                    .collect();
                json!({ "port": name, "connected": i < connected, "routes": channels })
            })
            .collect();
        json!({ "engine_started": self.engine.is_some(), "inputs": inputs })
    }

    fn midi_route(&mut self, p: &Value) -> Result<Value, CoreError> {
        let port = p_str(p, "port")?;
        if port.is_empty() {
            return Err(bad("'port' must not be empty"));
        }
        let wrong = || bad("'channel' must be 1 to 16 or \"all\"");
        let channel = match p.get("channel") {
            Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("all") => None,
            Some(Value::String(s)) => Some(s.trim().parse::<u64>().map_err(|_| wrong())?),
            Some(v) => Some(v.as_u64().ok_or_else(wrong)?),
            None => return Err(wrong()),
        };
        if channel.is_some_and(|c| !(1..=16).contains(&c)) {
            return Err(wrong());
        }
        let index = channel.map(|c| (c - 1) as u8);
        let to = p_str(p, "to")?.trim();
        if to.is_empty() {
            return Err(bad("'to' must be plan, ignore or a manual name"));
        }
        let route = Route::parse(to);
        let (connected, checked) = match &self.engine {
            Some(e) => {
                e.set_midi_route(port, index, route)?;
                (
                    e.midi_port_names().iter().any(|n| n == port),
                    e.organ_name().is_some(),
                )
            }
            None => {
                let path = self.midi_inputs_file();
                let mut routes = InputRoutes::load_or_default(&path);
                routes.set(port, index, route);
                routes
                    .save(&path)
                    .map_err(|e| bad(format!("could not save the routes: {e}")))?;
                (false, false)
            }
        };
        Ok(json!({
            "port": port,
            "channel": channel.map_or_else(|| json!("all"), |c| json!(c)),
            "to": to,
            "connected": connected,
            "manual_checked_against_organ": checked,
        }))
    }

    /// The running engine for the window's hot-plug poll.
    pub fn engine_mut(&mut self) -> Option<&mut Engine> {
        self.engine.as_mut()
    }

    /// Keep the MIDI library in `dir` instead of the default folder (tests, portable installs).
    pub fn with_library_dir(mut self, dir: PathBuf) -> Self {
        self.library_dir = Some(dir);
        self.library = None;
        self
    }

    /// The MIDI library, opened on first use.
    pub fn library(&mut self) -> Result<&mut Library, CoreError> {
        let lib = match self.library.take() {
            Some(l) => l,
            None => Library::open(
                &self
                    .library_dir
                    .clone()
                    .unwrap_or_else(Library::default_dir),
            )?,
        };
        Ok(self.library.insert(lib))
    }

    /// The Mutopia organ catalogue: the bundled snapshot until music.refresh replaces it.
    pub fn mutopia(&mut self) -> Result<&[MutopiaPiece], CoreError> {
        if self.mutopia.is_none() {
            self.mutopia = Some(catalogue::mutopia_snapshot()?);
        }
        Ok(self.mutopia.as_deref().unwrap_or(&[]))
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    /// The MIDI file the player was last started with: (start count, title, bytes). The count
    /// changes with every start, so a score view knows when to follow a new piece.
    pub fn now_playing(&self) -> Option<(u64, &str, Arc<Vec<u8>>)> {
        self.now_playing
            .as_ref()
            .map(|(t, b)| (self.plays, t.as_str(), Arc::clone(b)))
    }

    /// Arrange a MIDI file for the loaded organ (or the built-in voice), set the registration
    /// and start playing.
    fn play_bytes(
        &mut self,
        bytes: &[u8],
        title: &str,
        preset: Option<Preset>,
        tempo: f32,
    ) -> Result<Value, CoreError> {
        let piece = midifile::parse(bytes)?;
        let (keys, events, summary) = {
            let e = self.instrument()?;
            let crate::render::Arranged {
                view,
                events,
                drawn,
                assignment,
            } = crate::render::arrangement(e, &piece, preset);
            let registration = drawn.as_ref().map(|(_, reg)| registration_json(&view, reg));
            let summary = json!({
                "title": title,
                "seconds": piece.seconds(),
                "tempo": tempo,
                "preset": drawn.as_ref().map_or("keep", |d| d.0.id()),
                "registration": registration,
                "voices": piece.voices.iter().zip(&assignment).filter(|(v, _)| v.notes > 0).map(|(v, m)| json!({
                    "name": v.name, "notes": v.notes, "lowest": v.lowest, "highest": v.highest,
                    "manual": view.manuals.get(*m).map(|x| x.0.clone()),
                })).collect::<Vec<_>>(),
            });
            (e.keys(), events, summary)
        };
        self.player.set_tempo(tempo);
        self.player.play(keys, title, events, piece.duration_us);
        self.now_playing = Some((title.to_owned(), Arc::new(bytes.to_vec())));
        self.plays += 1;
        Ok(summary)
    }

    /// Prepare `play.render`. The job does not need the session any more, so a window can run
    /// it on another thread.
    pub fn render_job(&mut self, p: &Value) -> Result<RenderJob, CoreError> {
        let given = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
        if ["id", "path", "melody"].iter().filter(|k| given(k)).count() != 1 {
            return Err(bad("give one of id, path or melody"));
        }
        let out = PathBuf::from(p_str(p, "out")?);
        crate::render::check_out(&out)?;
        let mut preset = preset_param(p)?;
        let tempo = tempo_param(p)?;
        let tail_s = if given("tail_s") {
            p_f64(p, "tail_s")?
        } else {
            4.0
        };
        if !(0.0..=30.0).contains(&tail_s) {
            return Err(bad("'tail_s' must be between 0 and 30"));
        }
        let (title, music) = if given("id") {
            let id = p_u64(p, "id")?;
            let music = self.library()?.read(id)?;
            let entry = self.library()?.get(id);
            (entry.map(|e| e.title.clone()).unwrap_or_default(), music)
        } else if given("melody") {
            let id = p_str(p, "melody")?;
            let info = crate::melodies::get(id)
                .ok_or_else(|| bad(format!("no melody '{id}'; see melody.list")))?;
            let music = crate::melodies::to_midi_bytes(id, None)
                .ok_or_else(|| bad(format!("could not synthesize melody '{id}'")))?;
            preset = preset.or_else(|| Preset::from_id(info.suggested_preset));
            (info.title.to_owned(), music)
        } else {
            let path = p_path(p)?;
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned());
            (name.unwrap_or_default(), std::fs::read(&path)?)
        };
        let instrument = if given("organ") {
            let organ = PathBuf::from(p_str(p, "organ")?);
            if !crate::source::exists(&organ) {
                return Err(bad(format!("no such file: {}", organ.display())));
            }
            Instrument::File(organ)
        } else {
            match &self.engine {
                Some(e) if e.status().organ.is_some() || e.tonewheel_state().enabled => {
                    let (console, renderer) = e.twin()?;
                    Instrument::Playing(Box::new(console), Box::new(renderer))
                }
                _ => Instrument::Tonewheel,
            }
        };
        Ok(RenderJob {
            title,
            music,
            instrument,
            preset,
            tempo,
            tail_s,
            out,
        })
    }

    /// Read access for drawing. Changes go through [`Session::execute`].
    pub fn engine(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    /// Install an organ the caller loaded itself, so a window can load on a worker thread and
    /// show progress. Same end state as `organ.load`. Needs a running engine.
    pub fn install_loaded(
        &mut self,
        path: PathBuf,
        organ: crate::engine::LoadedOrgan,
    ) -> Result<LoadReport, CoreError> {
        let e = self
            .engine
            .as_mut()
            .ok_or_else(|| CoreError::Audio("no audio engine is running".into()))?;
        let mut report = e.install(organ);
        let odf = e.odf_bank();
        let organ_id = if report.church_name.is_empty() {
            path.display().to_string()
        } else {
            report.church_name.clone()
        };
        report
            .problems
            .extend(self.load_combinations(&organ_id, odf));
        self.load_voicing(&organ_id);
        self.last_load = Some((path, report.clone()));
        Ok(report)
    }

    /// Path and load report of the organ most recently loaded in this session.
    pub fn last_load(&self) -> Option<&(PathBuf, LoadReport)> {
        self.last_load.as_ref()
    }

    /// Snapshot of combination piston state for the console UI:
    /// `(populated_generals, stepper_index, stepper_count, can_undo, can_redo)`.
    pub fn combo_summary(&self) -> (Vec<usize>, usize, usize, bool, bool) {
        let (generals, step_idx, step_len) = match &self.combos {
            Some(b) => (
                b.generals
                    .iter()
                    .enumerate()
                    .filter_map(|(i, r)| r.as_ref().map(|_| i))
                    .collect(),
                b.stepper_index,
                b.stepper.len(),
            ),
            None => (Vec::new(), 0, 0),
        };
        (
            generals,
            step_idx,
            step_len,
            self.undo.can_undo(),
            self.undo.can_redo(),
        )
    }

    fn start_engine(&mut self) -> Result<&mut Engine, CoreError> {
        let engine = match self.engine.take() {
            Some(e) => e,
            None => {
                let mut e = Engine::start()?;
                e.open_midi();
                e
            }
        };
        Ok(self.engine.insert(engine))
    }

    fn organ(&self) -> Result<&Engine, CoreError> {
        self.engine
            .as_ref()
            .filter(|e| e.status().organ.is_some())
            .ok_or_else(|| bad("no organ is loaded in this session; run organ.load first"))
    }

    /// What a piece can be played on: the loaded organ, or the built-in tonewheel voice.
    fn instrument(&self) -> Result<&Engine, CoreError> {
        self.engine
            .as_ref()
            .filter(|e| e.status().organ.is_some() || e.tonewheel_state().enabled)
            .ok_or_else(|| {
                bad("nothing to play on in this session; run organ.load, or tonewheel.mode {\"on\": true} for the built-in voice")
            })
    }

    /// Run one command. Parameters are checked before anything is changed.
    pub fn execute(&mut self, id: &str, p: &Value) -> Result<Value, CoreError> {
        if find(id).is_none() {
            return Err(CoreError::UnknownCommand(id.to_string()));
        }
        match id {
            "craft.health" => Ok(json!({
                "ok": self.engine.as_ref().and_then(Engine::sound_problem).is_none(),
                "name": "organcraft",
                "version": env!("CARGO_PKG_VERSION"),
                "engine_started": self.engine.is_some(),
                "sound_problem": self.engine.as_ref().and_then(Engine::sound_problem),
            })),
            "craft.status" => match &self.engine {
                Some(e) => Ok(json!({ "engine_started": true, "status": e.status() })),
                None => {
                    Ok(json!({ "engine_started": false, "hint": "organ.load starts the engine" }))
                }
            },
            "sample.inspect" => dispatch(Command::InspectWav { path: p_path(p)? }),
            "odf.summary" => dispatch(Command::OdfSummary { path: p_path(p)? }),
            "temperament.table" => dispatch(Command::Temperament {
                name: p_str(p, "name")?.to_string(),
                a4_hz: match p.get("a4_hz") {
                    None | Some(Value::Null) => 440.0,
                    Some(_) => p_f64(p, "a4_hz")?,
                },
            }),
            "preset.list" => dispatch(Command::Presets),
            "organ.check" => dispatch(Command::LoadOrgan { path: p_path(p)? }),
            "organ.load" => {
                let path = p_path(p)?;
                if !crate::source::exists(Path::new(&path)) {
                    return Err(bad(format!("no such file: {}", path.display())));
                }
                let e = self.start_engine()?;
                let mut report = e.load(&path)?;
                let odf = e.odf_bank();
                let organ_id = if report.church_name.is_empty() {
                    path.display().to_string()
                } else {
                    report.church_name.clone()
                };
                report
                    .problems
                    .extend(self.load_combinations(&organ_id, odf));
                self.load_voicing(&organ_id);
                let e = self.organ()?;
                let out = json!({ "loaded": &report, "console": console(e), "status": e.status() });
                self.last_load = Some((path, report));
                Ok(out)
            }
            "package.organs" => Ok(serde_json::to_value(crate::source::package_organs(
                &p_path(p)?,
            )?)?),
            "organ.console" => Ok(console(self.organ()?)),
            "organ.info" => {
                let path = match p.get("path").and_then(Value::as_str) {
                    Some(s) => PathBuf::from(s),
                    None => self
                        .last_load
                        .as_ref()
                        .map(|l| l.0.clone())
                        .ok_or_else(|| bad("no organ is loaded; give 'path'"))?,
                };
                let info = crate::organ_info::read(&path)?;
                let same = |a: &Path, b: &Path| {
                    let n = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
                    n(a) == n(b)
                };
                let loaded = self.last_load.as_ref().is_some_and(|l| same(&l.0, &path));
                let stops = if loaded {
                    self.organ().ok().map(|e| {
                        let view = arrange::view(e);
                        view.stops
                            .iter()
                            .map(|(label, m, on)| {
                                json!({
                                    "division": view.manuals.get(*m).map(|x| x.0.clone()),
                                    "stop": label,
                                    "family": arrange::family(label),
                                    "feet": arrange::footage(label),
                                    "drawn": on,
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                } else {
                    None
                };
                let mut v = serde_json::to_value(info)?;
                v["path"] = json!(path);
                v["stops"] = json!(stops);
                Ok(v)
            }
            "stop.set" => {
                let (before, i, on, label) = {
                    let e = self.organ()?;
                    let i = p_index(p, "index", e.stops().len(), "stop")?;
                    let on = p_bool(p, "on")?;
                    let before = e.registration();
                    e.set_stop(i, on);
                    (before, i, on, e.stops().get(i).map(|s| s.0.clone()))
                };
                self.undo.push(before);
                Ok(json!({ "stop": i, "label": label, "on": on }))
            }
            "stop.set_all" => {
                let (before, count, on) = {
                    let e = self.organ()?;
                    let on = p_bool(p, "on")?;
                    let before = e.registration();
                    e.set_all_stops(on);
                    (before, e.stops().len(), on)
                };
                self.undo.push(before);
                Ok(json!({ "stops": count, "on": on }))
            }
            "coupler.set" => {
                let (before, i, on) = {
                    let e = self.organ()?;
                    let i = p_index(p, "index", e.couplers().len(), "coupler")?;
                    let on = p_bool(p, "on")?;
                    let before = e.registration();
                    e.set_coupler(i, on);
                    (before, i, on)
                };
                self.undo.push(before);
                Ok(json!({ "coupler": i, "on": on }))
            }
            "tremulant.set" => {
                let (before, i, on) = {
                    let e = self.organ()?;
                    let i = p_index(p, "index", e.tremulants().len(), "tremulant")?;
                    let on = p_bool(p, "on")?;
                    let before = e.registration();
                    e.set_tremulant(i, on);
                    (before, i, on)
                };
                self.undo.push(before);
                Ok(json!({ "tremulant": i, "on": on }))
            }
            "switch.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.switches().len(), "switch")?;
                let on = p_bool(p, "on")?;
                e.set_switch(i, on);
                Ok(json!({ "switch": i, "on": on }))
            }
            "enclosure.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.enclosures().len(), "enclosure")?;
                let position = p_f64(p, "position")?;
                if !(0.0..=1.0).contains(&position) {
                    return Err(bad("'position' must be between 0.0 and 1.0"));
                }
                e.set_enclosure(i, position as f32);
                Ok(json!({ "enclosure": i, "position": position }))
            }
            "organ.tuning" => {
                let e = self.organ()?;
                let (cur_temp, cur_a4, cur_tr) = e.tuning();
                let temp = match p.get("temperament").and_then(Value::as_str) {
                    Some(name) => organcraft_odf::temperament::Temperament::from_name(name)
                        .ok_or_else(|| CoreError::UnknownTemperament(name.to_owned()))?,
                    None => cur_temp,
                };
                let a4_hz = p.get("a4_hz").and_then(Value::as_f64).unwrap_or(cur_a4);
                if !(350.0..=520.0).contains(&a4_hz) {
                    return Err(bad("'a4_hz' must be between 350 and 520"));
                }
                let transpose = match p.get("transpose").and_then(Value::as_i64) {
                    Some(v) if (-12..=12).contains(&v) => v as i8,
                    Some(_) => return Err(bad("'transpose' must be between -12 and 12")),
                    None => cur_tr,
                };
                e.set_tuning(temp, a4_hz, transpose);
                Ok(json!({
                    "temperament": temp,
                    "a4_hz": a4_hz,
                    "transpose": transpose,
                }))
            }
            "organ.reverb" => {
                let e = self.organ()?;
                let (mut wet, mut room, mut damp) = e.reverb();
                if let Some(name) = p.get("preset").and_then(Value::as_str) {
                    let preset = organcraft_dsp::reverb::ReverbPreset::from_name(name)
                        .ok_or_else(|| bad(format!("unknown reverb preset '{name}' (use dry, chapel, parish, cathedral)")))?;
                    (wet, room, damp) = preset.params();
                }
                if let Some(w) = p.get("wet").and_then(Value::as_f64) {
                    wet = (w as f32).clamp(0.0, 1.0);
                }
                if let Some(r) = p.get("room_size").and_then(Value::as_f64) {
                    room = (r as f32).clamp(0.1, 0.98);
                }
                if let Some(d) = p.get("damping").and_then(Value::as_f64) {
                    damp = (d as f32).clamp(0.0, 0.95);
                }
                e.set_reverb(wet, room, damp);
                Ok(json!({ "wet": wet, "room_size": room, "damping": damp }))
            }
            "organ.ir_load" => {
                let e = self.organ()?;
                let path = p_path(p)?;
                let wet = p
                    .get("wet")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.35)
                    .clamp(0.0, 1.0) as f32;
                let (frames, partitions) = e.load_ir(&path, wet)?;
                Ok(json!({ "path": path, "wet": wet, "frames": frames, "partitions": partitions }))
            }
            "organ.ir_clear" => {
                let e = self.organ()?;
                e.clear_ir();
                Ok(json!({ "cleared": true }))
            }
            "combo.crescendo" => {
                let pos = p_f64(p, "position")?;
                if !(0.0..=1.0).contains(&pos) {
                    return Err(bad("'position' must be between 0.0 and 1.0"));
                }
                let before = self.organ()?.registration();
                self.undo.push(before);
                let drawn = self.organ()?.set_crescendo(pos as f32);
                Ok(json!({ "position": pos, "stops_drawn": drawn }))
            }
            "combo.list" => {
                let _ = self.organ()?;
                let bank = self
                    .combos
                    .as_ref()
                    .ok_or_else(|| bad("no combination bank loaded"))?;
                Ok(json!({
                    "organ_id": bank.organ_id,
                    "generals_set": bank.generals.iter().enumerate().filter_map(|(i, r)| r.as_ref().map(|_| i)).collect::<Vec<_>>(),
                    "generals_capacity": bank.generals.len(),
                    "divisionals": bank.divisionals.iter().map(|(m, v)| (m.to_string(), json!(v.iter().enumerate().filter_map(|(i, r)| r.as_ref().map(|_| i)).collect::<Vec<_>>()))).collect::<serde_json::Map<String, Value>>(),
                    "stepper_count": bank.stepper.len(),
                    "stepper_index": bank.stepper_index,
                    "can_undo": self.undo.can_undo(),
                    "can_redo": self.undo.can_redo(),
                }))
            }
            "combo.odf_list" => self.combo_odf_list(),
            "combo.load_odf" => self.combo_load_odf(),
            "combo.store" => {
                let reg = self.organ()?.registration();
                let kind = p_str(p, "kind")?;
                let slot = p.get("slot").and_then(Value::as_u64).map(|v| v as usize);
                let manual = p.get("manual").and_then(Value::as_u64).map(|v| v as usize);
                let bank = self
                    .combos
                    .as_mut()
                    .ok_or_else(|| bad("no combination bank loaded"))?;
                let stored_slot = match kind {
                    "general" => {
                        let s = slot.ok_or_else(|| bad("'slot' is required for general"))?;
                        bank.store_general(s, reg).map_err(bad)?;
                        s
                    }
                    "divisional" => {
                        let s = slot.ok_or_else(|| bad("'slot' is required for divisional"))?;
                        let m = manual.ok_or_else(|| bad("'manual' is required for divisional"))?;
                        bank.store_divisional(m, s, reg).map_err(bad)?;
                        s
                    }
                    "stepper" => bank.store_stepper(slot, reg),
                    _ => return Err(bad("'kind' must be general, divisional, or stepper")),
                };
                let save_path = match &self.combos_dir {
                    Some(dir) => crate::combinations::CombinationBank::path_in(dir, &bank.organ_id),
                    None => crate::combinations::CombinationBank::default_path(&bank.organ_id),
                };
                bank.save(&save_path)
                    .map_err(|e| bad(format!("stored, but not saved: {e}")))?;
                Ok(json!({ "kind": kind, "slot": stored_slot, "saved": save_path }))
            }
            "combo.recall" => {
                let kind = p_str(p, "kind")?;
                let slot = p
                    .get("slot")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("'slot' is required"))? as usize;
                let manual = p.get("manual").and_then(Value::as_u64).map(|v| v as usize);
                let reg = {
                    let bank = self
                        .combos
                        .as_ref()
                        .ok_or_else(|| bad("no combination bank loaded"))?;
                    match kind {
                        "general" => bank
                            .recall_general(slot)
                            .cloned()
                            .ok_or_else(|| bad(format!("general slot {slot} is empty")))?,
                        "divisional" => {
                            let m =
                                manual.ok_or_else(|| bad("'manual' is required for divisional"))?;
                            bank.recall_divisional(m, slot).cloned().ok_or_else(|| {
                                bad(format!("divisional slot {slot} on manual {m} is empty"))
                            })?
                        }
                        _ => return Err(bad("'kind' must be general or divisional")),
                    }
                };
                let before = self.organ()?.registration();
                self.undo.push(before);
                let e = self.organ()?;
                match (kind, manual) {
                    ("divisional", Some(m)) => e.apply_manual_registration(m, &reg),
                    _ => e.apply_registration(&reg),
                }
                Ok(json!({ "kind": kind, "slot": slot, "stops_drawn": reg.stops.len() }))
            }
            "combo.stepper_next" | "combo.stepper_prev" => {
                let (idx, reg) = {
                    let bank = self
                        .combos
                        .as_mut()
                        .ok_or_else(|| bad("no combination bank loaded"))?;
                    let res = if id == "combo.stepper_next" {
                        bank.stepper_next()
                    } else {
                        bank.stepper_prev()
                    };
                    let (i, r) = res.ok_or_else(|| bad("stepper is empty"))?;
                    (i, r.clone())
                };
                let before = self.organ()?.registration();
                self.undo.push(before);
                self.organ()?.apply_registration(&reg);
                Ok(json!({ "stepper_index": idx, "stops_drawn": reg.stops.len() }))
            }
            "combo.general_cancel" => {
                let before = self.organ()?.registration();
                self.undo.push(before);
                self.organ()?.general_cancel();
                Ok(json!({ "cleared": true }))
            }
            "combo.undo" => {
                let current = self.organ()?.registration();
                let prev = self
                    .undo
                    .undo(current)
                    .ok_or_else(|| bad("nothing to undo"))?;
                self.organ()?.apply_registration(&prev);
                Ok(
                    json!({ "undone": true, "stops_drawn": prev.stops.len(), "can_undo": self.undo.can_undo(), "can_redo": self.undo.can_redo() }),
                )
            }
            "combo.redo" => {
                let current = self.organ()?.registration();
                let next = self
                    .undo
                    .redo(current)
                    .ok_or_else(|| bad("nothing to redo"))?;
                self.organ()?.apply_registration(&next);
                Ok(
                    json!({ "redone": true, "stops_drawn": next.stops.len(), "can_undo": self.undo.can_undo(), "can_redo": self.undo.can_redo() }),
                )
            }
            "midi.rescan" => match &mut self.engine {
                Some(e) => {
                    let ports = e.rescan_midi();
                    Ok(json!({ "engine_started": true, "midi_ports": ports }))
                }
                None => Ok(json!({ "engine_started": false, "midi_ports": [] })),
            },
            "midi.monitor" => self.midi_monitor(p),
            "midi.inputs" => Ok(self.midi_inputs()),
            "midi.outputs" => {
                let ports = crate::midi_out::list_outputs();
                let (connected, channel, sent) = self
                    .engine
                    .as_ref()
                    .map_or((None, 1, 0), |e| e.midi_output_status());
                Ok(json!({
                    "outputs": ports,
                    "connected": connected,
                    "channel": channel,
                    "sent": sent,
                }))
            }
            "midi.output_set" => {
                let channel = match p.get("channel") {
                    None | Some(Value::Null) => 1u8,
                    Some(v) => {
                        let ch = v
                            .as_u64()
                            .ok_or_else(|| bad("'channel' must be an integer (1 to 16)"))?;
                        if !(1..=16).contains(&ch) {
                            return Err(bad("'channel' must be between 1 and 16"));
                        }
                        ch as u8
                    }
                };
                let port = p
                    .get("port")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if port.is_none() && self.engine.is_none() {
                    return Ok(json!({
                        "connected": Value::Null,
                        "channel": channel,
                        "sent": 0,
                    }));
                }
                let e = self.start_engine()?;
                let resolved = e.set_midi_output(port, channel)?;
                let (_, ch, sent) = e.midi_output_status();
                Ok(json!({
                    "connected": resolved,
                    "channel": ch,
                    "sent": sent,
                }))
            }
            "midi.route" => self.midi_route(p),
            "audio.devices" => Ok(serde_json::to_value(Engine::audio_devices())?),
            "audio.configure" => {
                let device = p.get("device").and_then(Value::as_str);
                let buffer_frames = p
                    .get("buffer_frames")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32);
                if device.is_none() && buffer_frames.is_none() {
                    return Err(bad("provide 'device' and/or 'buffer_frames'"));
                }
                let mut e = Engine::start_with(device, buffer_frames)?;
                e.open_midi();
                let status = e.status();
                let latency_ms = buffer_frames
                    .map(|f| f64::from(f) * 1000.0 / f64::from(status.sample_rate.max(1)));
                self.engine = Some(e);
                Ok(json!({
                    "device": status.audio_device,
                    "sample_rate": status.sample_rate,
                    "channels": status.channels,
                    "buffer_frames": buffer_frames,
                    "buffer_latency_ms": latency_ms,
                }))
            }
            "midi.map_list" => match &self.engine {
                Some(e) => {
                    let (map, learn) = e.midi_map();
                    Ok(json!({ "bindings": map.bindings, "learning": learn }))
                }
                None => {
                    let map = crate::midi_map::MidiMap::load_or_default(
                        &crate::midi_map::MidiMap::default_path(),
                    );
                    Ok(json!({ "bindings": map.bindings, "learning": null }))
                }
            },
            "midi.learn" => {
                let e = self.organ()?;
                if p.get("cancel").and_then(Value::as_bool).unwrap_or(false) {
                    e.cancel_midi_learn();
                    return Ok(json!({ "learning": null }));
                }
                let kind = p_str(p, "kind")?;
                let idx = p.get("index").and_then(Value::as_u64).map(|v| v as usize);
                let target = match kind {
                    "enclosure" => crate::midi_map::MidiTarget::Enclosure {
                        index: idx.ok_or_else(|| bad("'index' required for enclosure"))?,
                    },
                    "stop" => crate::midi_map::MidiTarget::Stop {
                        index: idx.ok_or_else(|| bad("'index' required for stop"))?,
                    },
                    "coupler" => crate::midi_map::MidiTarget::Coupler {
                        index: idx.ok_or_else(|| bad("'index' required for coupler"))?,
                    },
                    "tremulant" => crate::midi_map::MidiTarget::Tremulant {
                        index: idx.ok_or_else(|| bad("'index' required for tremulant"))?,
                    },
                    "reverb" => crate::midi_map::MidiTarget::ReverbWet,
                    "general_cancel" => crate::midi_map::MidiTarget::GeneralCancel,
                    _ => return Err(bad("unknown target 'kind'")),
                };
                e.arm_midi_learn(target);
                Ok(json!({ "learning": target }))
            }
            "midi.map_clear" => {
                if let Some(e) = &self.engine {
                    e.clear_midi_map();
                } else {
                    let empty = crate::midi_map::MidiMap::default();
                    let _ = empty.save(&crate::midi_map::MidiMap::default_path());
                }
                Ok(json!({ "cleared": true }))
            }
            "tonewheel.state" => {
                let st = self
                    .engine
                    .as_ref()
                    .map(|e| e.tonewheel_state())
                    .unwrap_or_default();
                Ok(serde_json::to_value(st)?)
            }
            "tonewheel.key" => {
                let note = p_note(p, "note")?;
                let down = p_bool(p, "on")?;
                let e = self.start_engine()?;
                // Channel 1 note on or off: with no organ only the tonewheel voice answers.
                e.midi(&[
                    if down { 0x90 } else { 0x80 },
                    note,
                    if down { 100 } else { 0 },
                ]);
                Ok(json!({ "note": note, "down": down, "tonewheel": e.tonewheel_state().enabled }))
            }
            "tonewheel.mode" => {
                let on = p_bool(p, "on")?;
                let e = self.start_engine()?;
                e.set_tonewheel_mode(on);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.drawbar" => {
                let i = p_index(p, "index", 9, "drawbar")?;
                let pos = p
                    .get("position")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("missing 'position'"))?;
                if pos > 8 {
                    return Err(bad("'position' must be 0 to 8"));
                }
                let e = self.start_engine()?;
                e.set_tonewheel_drawbar(i, pos as u8);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.rotary" => {
                let fast = p_bool(p, "fast")?;
                let e = self.start_engine()?;
                e.set_tonewheel_rotary(fast);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.percussion" => {
                let on = p_bool(p, "on")?;
                let third = p.get("third").and_then(Value::as_bool).unwrap_or(false);
                let fast = p.get("fast").and_then(Value::as_bool).unwrap_or(true);
                let e = self.start_engine()?;
                e.set_tonewheel_percussion(on, third, fast);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.drive" => {
                let drive = p_f64(p, "drive")?;
                if !(0.0..=1.0).contains(&drive) {
                    return Err(bad("'drive' must be between 0.0 and 1.0"));
                }
                let e = self.start_engine()?;
                e.set_tonewheel_drive(drive as f32);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.vibrato" => {
                let raw = p_str(p, "mode")?;
                let mode = crate::engine::Vibrato::parse(raw).ok_or_else(|| {
                    bad(format!(
                        "unknown vibrato mode '{raw}'; use off, v1, v2, v3, c1, c2, or c3"
                    ))
                })?;
                let e = self.start_engine()?;
                e.set_tonewheel_vibrato(mode);
                Ok(serde_json::to_value(e.tonewheel_state())?)
            }
            "tonewheel.demo" => {
                let raw = p_str(p, "preset")?;
                let preset_id = raw.trim().to_ascii_lowercase();
                struct TwDemo {
                    id: &'static str,
                    drawbars: [u8; 9],
                    vibrato: &'static str,
                    rotary_fast: bool,
                    perc_on: bool,
                    perc_third: bool,
                    perc_fast: bool,
                    drive: f64,
                    melody: &'static str,
                }
                let demo = match preset_id.as_str() {
                    "ballad" => TwDemo {
                        id: "ballad",
                        drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
                        vibrato: "c3",
                        rotary_fast: false,
                        perc_on: false,
                        perc_third: false,
                        perc_fast: true,
                        drive: 0.10,
                        melody: "air_bwv1068",
                    },
                    "full" => TwDemo {
                        id: "full",
                        drawbars: [8, 8, 8, 8, 8, 8, 8, 8, 8],
                        vibrato: "off",
                        rotary_fast: true,
                        perc_on: false,
                        perc_third: false,
                        perc_fast: true,
                        drive: 0.25,
                        melody: "toccata_565",
                    },
                    "jazz" => TwDemo {
                        id: "jazz",
                        drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 0],
                        vibrato: "off",
                        rotary_fast: false,
                        perc_on: true,
                        perc_third: true,
                        perc_fast: true,
                        drive: 0.05,
                        melody: "brandenburg_3",
                    },
                    "gospel" => TwDemo {
                        id: "gospel",
                        drawbars: [8, 0, 0, 0, 0, 0, 0, 0, 8],
                        vibrato: "v3",
                        rotary_fast: false,
                        perc_on: false,
                        perc_third: false,
                        perc_fast: true,
                        drive: 0.15,
                        melody: "jesu_joy",
                    },
                    _ => {
                        return Err(bad(format!(
                            "unknown tonewheel demo preset '{raw}'; use ballad, full, jazz, or gospel"
                        )));
                    }
                };
                let had_organ = self.organ().is_ok();
                self.execute("tonewheel.mode", &json!({ "on": true }))?;
                for (i, pos) in demo.drawbars.into_iter().enumerate() {
                    self.execute("tonewheel.drawbar", &json!({ "index": i, "position": pos }))?;
                }
                self.execute("tonewheel.vibrato", &json!({ "mode": demo.vibrato }))?;
                self.execute("tonewheel.rotary", &json!({ "fast": demo.rotary_fast }))?;
                self.execute(
                    "tonewheel.percussion",
                    &json!({
                        "on": demo.perc_on,
                        "third": demo.perc_third,
                        "fast": demo.perc_fast,
                    }),
                )?;
                let tw = self.execute("tonewheel.drive", &json!({ "drive": demo.drive }))?;
                let mut res = self.execute("melody.play", &json!({ "id": demo.melody }))?;
                res["preset"] = json!(demo.id);
                res["tonewheel"] = tw;
                if had_organ {
                    res["note"] = json!(
                        "Tonewheel voice switched on alongside the loaded organ for this demo."
                    );
                }
                Ok(res)
            }
            "key.press" | "key.release" => {
                let e = self.organ()?;
                let m = p_index(p, "manual", e.manuals().len(), "manual")?;
                let note = p_note(p, "note")?;
                let down = id == "key.press";
                e.key(m, note, down);
                Ok(json!({ "manual": m, "note": note, "down": down }))
            }
            "key.play" => {
                let e = self.organ()?;
                let m = p_index(p, "manual", e.manuals().len(), "manual")?;
                let note = p_note(p, "note")?;
                let ms = p_u64_or(p, "ms", 1_000)?.clamp(200, 10_000);
                e.key(m, note, true);
                std::thread::sleep(Duration::from_millis(150));
                e.status();
                std::thread::sleep(Duration::from_millis(ms - 150));
                let held = e.status();
                e.key(m, note, false);
                Ok(json!({
                    "manual": m, "note": note, "held_ms": ms,
                    "voices_while_held": held.voices, "peak_while_held": held.peak,
                    "silent": held.voices == 0,
                }))
            }
            "engine.panic" => {
                if let Some(e) = &self.engine {
                    e.panic();
                }
                Ok(json!({ "released": true, "engine_started": self.engine.is_some() }))
            }
            "engine.gain" => {
                let e = self.organ()?;
                let gain = p_f64(p, "gain")?;
                if !(0.0..=4.0).contains(&gain) {
                    return Err(bad("'gain' must be between 0.0 and 4.0"));
                }
                e.set_master_gain(gain as f32);
                Ok(json!({ "gain": gain }))
            }
            "engine.polyphony" => {
                if let Some(v) = p.get("max_voices") {
                    let cap = v
                        .as_u64()
                        .ok_or_else(|| bad("'max_voices' must be an integer (16 to 2048)"))?;
                    if !(16..=2048).contains(&cap) {
                        return Err(bad("'max_voices' must be between 16 and 2048"));
                    }
                    let e = self.start_engine()?;
                    e.set_max_voices(cap as usize);
                }
                let (max_voices, voices) = self
                    .engine
                    .as_ref()
                    .map_or((2048, 0), |e| (e.max_voices(), e.voices()));
                Ok(json!({
                    "max_voices": max_voices,
                    "voices": voices,
                }))
            }
            "engine.wind" => {
                if let Some(v) = p.get("depth") {
                    let d = v
                        .as_f64()
                        .ok_or_else(|| bad("'depth' must be a number (0.0 to 1.0)"))?;
                    if !(0.0..=1.0).contains(&d) {
                        return Err(bad("'depth' must be between 0.0 and 1.0"));
                    }
                    let e = self.start_engine()?;
                    e.set_wind_depth(d as f32);
                }
                let depth = self.engine.as_ref().map_or(0.0, |e| e.wind_depth());
                Ok(json!({ "depth": depth }))
            }
            "audio.routing" => {
                let (channels, routes) = self.engine.as_ref().map_or_else(
                    || {
                        (
                            2u16,
                            (0..4)
                                .map(|g| (g, format!("Windchest {}", g + 1), 0u8))
                                .collect(),
                        )
                    },
                    |e| (e.status().channels, e.audio_routing()),
                );
                let items: Vec<Value> = routes
                    .into_iter()
                    .map(|(group, name, pair)| {
                        json!({
                            "group": group,
                            "name": name,
                            "pair": pair,
                            "channels": format!("{}-{}", pair * 2 + 1, pair * 2 + 2),
                        })
                    })
                    .collect();
                Ok(json!({
                    "device_channels": channels,
                    "output_pairs": (usize::from(channels) / 2).clamp(1, 4),
                    "routes": items,
                }))
            }
            "audio.route_set" => {
                let group = p
                    .get("group")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("'group' must be an integer (0 to 15)"))?;
                if group > 15 {
                    return Err(bad("'group' must be between 0 and 15"));
                }
                let pair = p
                    .get("pair")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("'pair' must be an integer (0 to 3)"))?;
                if pair > 3 {
                    return Err(bad("'pair' must be between 0 and 3"));
                }
                let e = self.start_engine()?;
                let applied = e.set_audio_route(group as usize, pair as u8);
                Ok(json!({
                    "group": group,
                    "pair": applied,
                    "channels": format!("{}-{}", applied * 2 + 1, applied * 2 + 2),
                }))
            }
            "voicing.list" => {
                let e = self.organ()?;
                let stops: Vec<Value> = e
                    .voicing_list()
                    .into_iter()
                    .map(|(index, group, label, v)| {
                        json!({
                            "index": index,
                            "group": group,
                            "label": label,
                            "gain_db": v.gain_db,
                            "tuning_cents": v.tuning_cents,
                            "pan": v.pan,
                            "brightness_db": v.brightness_db,
                        })
                    })
                    .collect();
                Ok(json!({ "stops": stops }))
            }
            "voicing.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.stops().len(), "stop")?;
                let gain_db = match p.get("gain_db") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let g = v
                            .as_f64()
                            .ok_or_else(|| bad("'gain_db' must be a number (-24 to 12)"))?;
                        if !(-24.0..=12.0).contains(&g) {
                            return Err(bad("'gain_db' must be between -24.0 and 12.0"));
                        }
                        Some(g as f32)
                    }
                };
                let tuning_cents = match p.get("tuning_cents") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let t = v
                            .as_f64()
                            .ok_or_else(|| bad("'tuning_cents' must be a number (-100 to 100)"))?;
                        if !(-100.0..=100.0).contains(&t) {
                            return Err(bad("'tuning_cents' must be between -100.0 and 100.0"));
                        }
                        Some(t as f32)
                    }
                };
                let pan = match p.get("pan") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let pv = v
                            .as_f64()
                            .ok_or_else(|| bad("'pan' must be a number (-1.0 to 1.0)"))?;
                        if !(-1.0..=1.0).contains(&pv) {
                            return Err(bad("'pan' must be between -1.0 and 1.0"));
                        }
                        Some(pv as f32)
                    }
                };
                let brightness_db = match p.get("brightness_db") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let bv = v
                            .as_f64()
                            .ok_or_else(|| bad("'brightness_db' must be a number (-12 to 12)"))?;
                        if !(-12.0..=12.0).contains(&bv) {
                            return Err(bad("'brightness_db' must be between -12.0 and 12.0"));
                        }
                        Some(bv as f32)
                    }
                };
                let updated = e
                    .set_stop_voicing(i, gain_db, tuning_cents, pan, brightness_db)
                    .ok_or_else(|| bad("stop index out of range"))?;
                self.save_voicing();
                Ok(json!({
                    "index": i,
                    "gain_db": updated.gain_db,
                    "tuning_cents": updated.tuning_cents,
                    "pan": updated.pan,
                    "brightness_db": updated.brightness_db,
                }))
            }
            "voicing.reset" => {
                let e = self.organ()?;
                let idx = match p.get("index") {
                    None | Some(Value::Null) => None,
                    Some(_) => Some(p_index(p, "index", e.stops().len(), "stop")?),
                };
                e.reset_stop_voicing(idx);
                self.save_voicing();
                Ok(json!({ "reset": idx.map_or_else(|| json!("all"), |i| json!(i)) }))
            }
            "ranks.list" => {
                let e = self.organ()?;
                let organ_id = self
                    .voicing_organ_id
                    .clone()
                    .unwrap_or_else(|| "organ".to_owned());
                let excluded = crate::engine::load_rank_exclusions(&organ_id);
                let stops: Vec<Value> = e
                    .rank_load_status()
                    .into_iter()
                    .map(|(index, manual, group, label, loaded, pipes)| {
                        let excluded_next = excluded.contains(&group);
                        json!({
                            "index": index,
                            "manual": manual,
                            "group": group,
                            "label": label,
                            "loaded": loaded,
                            "pipes": pipes,
                            "excluded_next_load": excluded_next,
                        })
                    })
                    .collect();
                Ok(json!({ "stops": stops }))
            }
            "ranks.set" => {
                let e = self.organ()?;
                let list = e.rank_load_status();
                let i = p_index(p, "index", list.len(), "stop")?;
                let load = p
                    .get("load")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("'load' must be a boolean"))?;
                let (_, _, group, label, loaded_now, _) = &list[i];
                let organ_id = self
                    .voicing_organ_id
                    .clone()
                    .unwrap_or_else(|| "organ".to_owned());
                let mut excluded = crate::engine::load_rank_exclusions(&organ_id);
                if load {
                    excluded.remove(group);
                } else {
                    excluded.insert(group.clone());
                }
                crate::engine::save_rank_exclusions(&organ_id, &excluded)?;
                Ok(json!({
                    "index": i,
                    "group": group,
                    "label": label,
                    "load": load,
                    "loaded_now": *loaded_now,
                    "needs_reload": *loaded_now != load,
                }))
            }
            "capture.inputs" => Ok(serde_json::to_value(recorder::inputs()?)?),
            "capture.analyze_pipe" => {
                let path = p_path(p)?;
                let midi = p_note(p, "midi_note")?;
                let hint = p
                    .get("release_hint")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let write_markers = p
                    .get("write_markers")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let rep = crate::builder::analyze_pipe_wav(&path, midi, hint, write_markers)?;
                Ok(serde_json::to_value(rep)?)
            }
            "capture.build_odf" => {
                let out_path = PathBuf::from(p_str(p, "out_path")?);
                let spec_val = p.get("spec").ok_or_else(|| bad("missing 'spec'"))?;
                let spec: organcraft_odf::writer::OdfWriteSpec =
                    serde_json::from_value(spec_val.clone())
                        .map_err(|e| bad(format!("invalid ODF spec: {e}")))?;
                let bytes = crate::builder::write_odf_file(&spec, &out_path)?;
                Ok(json!({ "out_path": out_path, "bytes": bytes }))
            }
            "capture.package" => {
                let organ_dir = PathBuf::from(p_str(p, "organ_dir")?);
                let organ_file = p_str(p, "organ_file")?;
                let out_path = PathBuf::from(p_str(p, "out_path")?);
                let church = p
                    .get("church_name")
                    .and_then(Value::as_str)
                    .unwrap_or("OrganCraft Organ");
                let builder = p
                    .get("builder")
                    .and_then(Value::as_str)
                    .unwrap_or("OrganCraft");
                let (entries, bytes) = crate::builder::package_orgue(
                    &organ_dir, organ_file, church, builder, &out_path,
                )?;
                Ok(json!({ "out_path": out_path, "entries": entries, "bytes": bytes }))
            }
            "capture.slice_take" => {
                let path = p_path(p)?;
                let out_dir = PathBuf::from(p_str(p, "out_dir")?);
                let first_midi = p_note(p, "first_midi")?;
                let threshold = p.get("threshold").and_then(Value::as_f64).unwrap_or(0.01) as f32;
                let write_markers = p
                    .get("write_markers")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let pipes = crate::builder::slice_take_wav(
                    &path,
                    &out_dir,
                    first_midi,
                    threshold,
                    write_markers,
                )?;
                Ok(json!({ "pipes_sliced": pipes.len(), "pipes": pipes }))
            }
            "capture.record_start" => {
                let path = p_path(p)?;
                if self.recorder.is_some() {
                    return Err(bad(
                        "a take is already being recorded; run capture.record_stop first",
                    ));
                }
                if path.exists() {
                    return Err(bad(format!(
                        "{} already exists; recordings are never overwritten",
                        path.display()
                    )));
                }
                let device = match p.get("device") {
                    None | Some(Value::Null) => None,
                    Some(_) => Some(p_str(p, "device")?),
                };
                let rec = Recorder::start(&path, device)?;
                let report = rec.report();
                self.recorder = Some(rec);
                Ok(serde_json::to_value(report)?)
            }
            "capture.record_status" => match &self.recorder {
                Some(rec) => Ok(serde_json::to_value(rec.report())?),
                None => Ok(json!({ "running": false })),
            },
            "capture.record_stop" => match self.recorder.take() {
                Some(rec) => {
                    let report = rec.stop()?;
                    let warning = if report.peak == 0.0 {
                        Some("digital silence: the input delivered no signal (muted, unplugged or blocked by privacy settings)")
                    } else if report.peak >= 0.999 {
                        Some("the take reached full scale and is probably clipped; lower the input gain")
                    } else if report.dropped_samples > 0 {
                        Some("samples were dropped; the take has gaps")
                    } else {
                        None
                    };
                    let mut v = serde_json::to_value(report)?;
                    v["warning"] = json!(warning);
                    Ok(v)
                }
                None => Err(bad("no take is being recorded")),
            },
            "sampleset.create" => {
                let path = p_ledger(p)?;
                let ledger = Ledger::create(&path, p_str(p, "organ")?)?;
                Ok(json!({ "ledger": path, "organ": ledger.organ }))
            }
            "sampleset.show" => {
                let path = p_ledger(p)?;
                let ledger = Ledger::load(&path)?;
                let base = path.parent().unwrap_or_else(|| Path::new(""));
                let missing: Vec<Value> = ledger
                    .missing_files(base)
                    .into_iter()
                    .map(|(block, file)| json!({ "block": block, "file": file }))
                    .collect();
                let counts: serde_json::Map<String, Value> = ledger
                    .counts()
                    .into_iter()
                    .map(|(s, n)| (s.id().to_string(), json!(n)))
                    .collect();
                Ok(
                    json!({ "ledger": path, "organ": ledger.organ, "counts": counts, "missing_files": missing, "blocks": ledger.blocks }),
                )
            }
            "sampleset.add" => {
                let path = p_ledger(p)?;
                let mut ledger = Ledger::load(&path)?;
                let division = p.get("division").and_then(Value::as_str).unwrap_or("");
                let id = ledger.add_block(
                    p_str(p, "rank")?,
                    division,
                    p_note(p, "first_note")?,
                    p_note(p, "last_note")?,
                )?;
                ledger.save(&path)?;
                Ok(json!({ "block": ledger.block(id)? }))
            }
            "sampleset.remove" => {
                let path = p_ledger(p)?;
                let mut ledger = Ledger::load(&path)?;
                let id = p_block(p)?;
                ledger.remove_block(id)?;
                ledger.save(&path)?;
                Ok(json!({ "removed": id }))
            }
            "sampleset.take" => {
                let path = p_ledger(p)?;
                let mut ledger = Ledger::load(&path)?;
                let id = p_block(p)?;
                let file = PathBuf::from(p_str(p, "file")?);
                if !file.is_absolute() {
                    return Err(bad("'file' must be an absolute path"));
                }
                if !file.is_file() {
                    return Err(bad(format!("{} does not exist", file.display())));
                }
                let take = ledger.log_take(id, &ledger::take_name(&path, &file))?;
                ledger.save(&path)?;
                Ok(json!({ "take": take, "block": ledger.block(id)? }))
            }
            "sampleset.judge" => {
                let path = p_ledger(p)?;
                let mut ledger = Ledger::load(&path)?;
                let id = p_block(p)?;
                let take = usize::try_from(p_u64(p, "take")?).unwrap_or(usize::MAX);
                let verdict = match p_str(p, "verdict")? {
                    "ok" => Verdict::Ok,
                    "retake" => Verdict::Retake,
                    other => return Err(bad(format!("verdict '{other}': use ok or retake"))),
                };
                let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");
                ledger.judge(id, take, verdict, reason)?;
                ledger.save(&path)?;
                Ok(json!({ "block": ledger.block(id)? }))
            }
            "sampleset.move" => {
                let path = p_ledger(p)?;
                let mut ledger = Ledger::load(&path)?;
                let id = p_block(p)?;
                let name = p_str(p, "stage")?;
                let stage = Stage::parse(name).ok_or_else(|| {
                    bad(format!("stage '{name}': use planned, recorded, needs_retake, edited, reviewed or in_odf"))
                })?;
                ledger.move_to(id, stage)?;
                ledger.save(&path)?;
                Ok(json!({ "block": ledger.block(id)? }))
            }
            "sampleset.todo" => {
                let ledger = Ledger::load(&p_ledger(p)?)?;
                let takes = u8::try_from(p_u64_or(p, "takes", 1)?)
                    .map_err(|_| bad("'takes' must be 1 to 255"))?;
                let todo = ledger.todo(
                    p_u64_or(p, "hold_ms", 6_000)?,
                    p_u64_or(p, "tail_ms", 8_000)?,
                    takes,
                )?;
                let seconds: u64 = todo.iter().map(|t| t.plan.total_ms()).sum::<u64>() / 1000;
                Ok(json!({ "blocks": todo.len(), "total_seconds": seconds, "todo": todo }))
            }
            "capture.tiers" => Ok(capture_tiers()),
            "capture.plan" => {
                let plan = CapturePlan {
                    first_note: p_note(p, "first_note")?,
                    last_note: p_note(p, "last_note")?,
                    hold_ms: p_u64_or(p, "hold_ms", 6_000)?,
                    tail_ms: p_u64_or(p, "tail_ms", 8_000)?,
                    takes: u8::try_from(p_u64_or(p, "takes", 1)?)
                        .map_err(|_| bad("'takes' must be 1 to 255"))?,
                };
                let steps = plan.steps()?;
                Ok(json!({
                    "plan": plan,
                    "notes": u32::from(plan.last_note - plan.first_note) + 1,
                    "total_seconds": plan.total_ms() as f64 / 1000.0,
                    "steps": steps,
                    "recording": "this is the key schedule only; organcraft-mcp capture runs it against a recording",
                }))
            }
            "midi.list" => {
                let q = p
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let lib = self.library()?;
                let found = lib.search(&q);
                Ok(json!({ "folder": lib.dir(), "count": found.len(), "entries": found }))
            }
            "midi.info" => {
                let id = p_u64(p, "id")?;
                let preset = preset_param(p)?.unwrap_or(Preset::Plenum);
                let bytes = self.library()?.read(id)?;
                let entry = self.library()?.get(id).cloned();
                let piece = midifile::parse(&bytes)?;
                let on_organ = self.organ().ok().map(|e| {
                    let view = arrange::view(e);
                    let a = arrange::assign_voices(&piece, &view, preset);
                    a.iter()
                        .map(|m| view.manuals.get(*m).map(|x| x.0.clone()))
                        .collect::<Vec<_>>()
                });
                Ok(json!({
                    "entry": entry,
                    "seconds": piece.seconds(),
                    "voices": piece.voices,
                    "manual_per_voice": on_organ,
                }))
            }
            "midi.import" => {
                let path = p_path(p)?;
                if !path.exists() {
                    return Err(bad(format!("no such file or folder: {}", path.display())));
                }
                let composer = p
                    .get("composer")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let licence = p
                    .get("licence")
                    .and_then(Value::as_str)
                    .unwrap_or(UNKNOWN_LICENCE)
                    .to_owned();
                let report = self.library()?.import_path(&path, &composer, &licence)?;
                if report.added.is_empty() {
                    return Err(bad(if report.skipped.is_empty() {
                        format!("no .mid files in {}", path.display())
                    } else {
                        format!("nothing was added: {}", report.skipped.join("; "))
                    }));
                }
                Ok(
                    json!({ "added": report.added.len(), "skipped": report.skipped, "entries": report.added }),
                )
            }
            "midi.update" => {
                let id = p_u64(p, "id")?;
                let s = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
                let u = EntryUpdate {
                    title: s("title"),
                    composer: s("composer"),
                    licence: s("licence"),
                    notes: s("notes"),
                };
                Ok(serde_json::to_value(self.library()?.update(id, &u)?)?)
            }
            "midi.delete" => {
                let id = p_u64(p, "id")?;
                Ok(json!({ "deleted": self.library()?.delete(id)? }))
            }
            "midi.play" => {
                let id = p_u64(p, "id")?;
                let preset = preset_param(p)?;
                let tempo = tempo_param(p)?;
                self.instrument()?;
                let bytes = self.library()?.read(id)?;
                let title = self
                    .library()?
                    .get(id)
                    .map(|e| e.title.clone())
                    .unwrap_or_default();
                self.play_bytes(&bytes, &title, preset, tempo)
            }
            "play.render" => self.render_job(p)?.run(),
            "player.stop" => {
                self.player.stop();
                Ok(serde_json::to_value(self.player.status())?)
            }
            "player.pause" => {
                let paused = p_bool(p, "paused")?;
                self.player.set_paused(paused);
                Ok(serde_json::to_value(self.player.status())?)
            }
            "player.tempo" => {
                let t = p_f64(p, "tempo")?;
                if !(0.25..=3.0).contains(&t) {
                    return Err(bad("'tempo' must be between 0.25 and 3.0"));
                }
                self.player.set_tempo(t as f32);
                Ok(serde_json::to_value(self.player.status())?)
            }
            "player.status" => Ok(serde_json::to_value(self.player.status())?),
            "music.catalogue" => {
                let q = p
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let limit = usize::try_from(p_u64_or(p, "limit", 50)?).unwrap_or(50);
                let all = self.mutopia()?;
                let found = catalogue::search(all, &q);
                Ok(json!({
                    "source": "The Mutopia Project (mutopiaproject.org): free sheet music, Public Domain or Creative Commons",
                    "total": all.len(),
                    "matches": found.len(),
                    "pieces": found.into_iter().take(limit).map(|x| {
                        let mut v = json!(x);
                        v["info_url"] = json!(x.info_url());
                        v
                    }).collect::<Vec<_>>(),
                }))
            }
            "music.refresh" => {
                let pages = usize::try_from(p_u64(p, "max_pages")?).unwrap_or(0);
                if !(1..=40).contains(&pages) {
                    return Err(bad("'max_pages' must be 1 to 40"));
                }
                let fresh = catalogue::refresh_mutopia(pages)?;
                let n = fresh.len();
                self.mutopia = Some(fresh);
                Ok(json!({ "pieces": n }))
            }
            "music.download" => {
                let mid = u32::try_from(p_u64(p, "mutopia_id")?)
                    .map_err(|_| bad("'mutopia_id' is too large"))?;
                let piece = self
                    .mutopia()?
                    .iter()
                    .find(|x| x.id == mid)
                    .cloned()
                    .ok_or_else(|| {
                        bad(format!("Mutopia piece {mid} is not in the organ catalogue"))
                    })?;
                let added = self.library()?.add_mutopia(&piece)?;
                Ok(json!({ "piece": piece, "entries": added }))
            }
            "organs.catalogue" => {
                let q = p.get("query").and_then(Value::as_str).unwrap_or("");
                let kind = p.get("kind").and_then(Value::as_str);
                let cat = catalogue::organ_catalogue()?;
                let found = catalogue::search_organs(&cat, q, kind);
                Ok(
                    json!({ "source": cat.source, "policy": cat.policy, "matches": found.len(), "sets": found }),
                )
            }
            "coupler.set_all" | "tremulant.set_all" => {
                let couplers = id == "coupler.set_all";
                let (before, count, on) = {
                    let e = self.organ()?;
                    let on = p_bool(p, "on")?;
                    let before = e.registration();
                    let count = if couplers {
                        e.coupler_count()
                    } else {
                        e.tremulants().len()
                    };
                    for i in 0..count {
                        if couplers {
                            e.set_coupler(i, on);
                        } else {
                            e.set_tremulant(i, on);
                        }
                    }
                    (before, count, on)
                };
                self.undo.push(before);
                Ok(json!({ "count": count, "on": on }))
            }
            "ui.state" | "ui.page" | "ui.skin" | "ui.zoom" | "ui.screenshot" => Err(bad(
                "this needs the open OrganCraft window: start it with --control PORT and send the \
                 command to that port (organcraft-mcp run --connect PORT, or mcp --connect PORT)",
            )),
            "organs.installed" => {
                let extra: Vec<PathBuf> = p
                    .get("folder")
                    .and_then(Value::as_str)
                    .map(|f| vec![PathBuf::from(f)])
                    .unwrap_or_default();
                let organs: Vec<Value> = crate::library::scan_all(&extra)
                    .into_iter()
                    .map(|e| json!({ "name": e.name, "path": e.path, "stops": e.stops }))
                    .collect();
                Ok(json!({ "count": organs.len(), "organs": organs }))
            }
            "organs.starters" => Ok(json!({
                "folder": crate::starter::packages_dir().ok(),
                "starters": crate::starter::STARTERS.iter().map(|s| json!({
                    "id": s.id,
                    "name": s.name,
                    "maker": s.maker,
                    "licence": s.licence,
                    "page": s.page,
                    "megabytes": s.megabytes,
                    "about": s.about,
                    "installed": crate::starter::installed(s),
                })).collect::<Vec<_>>(),
            })),
            "organs.install_starter" => {
                use std::sync::atomic::{AtomicBool, AtomicU64};
                let id = p_str(p, "id")?;
                let (done, total, cancel) =
                    (AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false));
                let path = crate::starter::install(id, &done, &total, &cancel)?;
                Ok(json!({ "installed": path, "bytes": done.into_inner() }))
            }
            "registration.presets" => Ok(presets_json()),
            "organcraft.skill_list" => Ok(serde_json::to_value(crate::skills::all())?),
            "llm.status" => Ok(crate::llm::status(&crate::llm::LlmSettings::load())),
            "speech.status" => crate::speech::status(&crate::llm::LlmSettings::load()),
            "speech.say" => {
                if self.voice.is_some() {
                    return Err(bad(
                        "a conversation with Johann Sebastian is running; speech.say is off until it ends",
                    ));
                }
                let text = p_str(p, "text")?;
                let voice = p.get("voice").and_then(Value::as_str);
                let mut settings = crate::llm::LlmSettings::load();
                if let Some(persona) = p.get("persona").and_then(Value::as_str) {
                    settings.persona = persona.to_owned();
                }
                crate::speech::say(&settings, text, voice)
            }
            "speech.stop" => crate::speech::stop(&crate::llm::LlmSettings::load()),
            "voice.status" => {
                let available = match self.voice_available {
                    Some((a, at)) if at.elapsed() < VOICE_CHECK_FRESH => a,
                    _ => self.live_client().available(),
                };
                let v = self.voice.as_ref();
                Ok(json!({
                    "available": available,
                    "active": v.is_some(),
                    "mode": v.map(|v| v.mode),
                    "audio": v.map(|v| v.audio),
                    "session_id": v.map(|v| v.id.clone()),
                }))
            }
            "voice.start" => {
                if self.voice.is_some() {
                    return Err(bad(
                        "A voice session is already running; voice.stop ends it.",
                    ));
                }
                let port = p
                    .get("tool_port")
                    .and_then(Value::as_u64)
                    .and_then(|n| u16::try_from(n).ok())
                    .filter(|n| *n != 0)
                    .ok_or_else(|| {
                        bad("'tool_port' (integer) is required: the port of this app's automation server, which the window fills in itself")
                    })?;
                let mode = p_voice_mode(p)?.unwrap_or(crate::voice::VoiceMode::Gespraech);
                let audio = p_voice_audio(p)?.unwrap_or(crate::voice::AudioMode::Speaker);
                let state = p
                    .get("state")
                    .and_then(Value::as_str)
                    .map_or_else(|| self.voice_state(), str::to_owned);
                // SpeechCraft answers at once and connects afterwards; its events from `since`
                // on show `session started` or the error that ended it.
                let started = self
                    .live_client()
                    .start(port, &state, mode, audio)
                    .map_err(CoreError::Control)?;
                let mut v = crate::voice::VoiceSession::new(started.id.clone(), mode, audio);
                v.since = started.since;
                self.voice = Some(v);
                Ok(json!({
                    "session_id": started.id, "since": started.since,
                    "mode": mode, "audio": audio,
                }))
            }
            "voice.stop" => {
                self.live_client().stop();
                let was = self.voice.take().is_some();
                Ok(json!({ "stopped": was }))
            }
            "voice.mode" => {
                let mode = p_voice_mode(p)?;
                let audio = p_voice_audio(p)?;
                if mode.is_none() && audio.is_none() {
                    return Err(bad("give 'mode' and/or 'audio'"));
                }
                if self.voice.is_none() {
                    return Err(bad("No voice session is running; voice.start begins one."));
                }
                let client = self.live_client();
                if let Some(m) = mode {
                    client.set_mode(m).map_err(CoreError::Control)?;
                    if let Some(v) = self.voice.as_mut() {
                        v.mode = m;
                    }
                }
                if let Some(a) = audio {
                    client.set_audio(a).map_err(CoreError::Control)?;
                    if let Some(v) = self.voice.as_mut() {
                        v.audio = a;
                    }
                }
                let v = self.voice.as_ref();
                Ok(json!({ "mode": v.map(|v| v.mode), "audio": v.map(|v| v.audio) }))
            }
            "sheet.export" => {
                let (bytes, title) = match p.get("id").and_then(Value::as_u64) {
                    Some(id) => {
                        let bytes = self.library()?.read(id)?;
                        let title = self
                            .library()?
                            .get(id)
                            .map(|e| e.title.clone())
                            .unwrap_or_default();
                        (bytes, title)
                    }
                    None => {
                        let path = p_path(p).map_err(|_| bad("give 'id' or 'path'"))?;
                        let bytes = std::fs::read(&path)
                            .map_err(|e| bad(format!("cannot read {}: {e}", path.display())))?;
                        let title = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        (bytes, title)
                    }
                };
                let out = PathBuf::from(p_str(p, "out")?);
                if !out
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("svg"))
                {
                    return Err(bad("'out' must end in .svg"));
                }
                let width = p.get("width").and_then(Value::as_f64).unwrap_or(1200.0) as f32;
                let sp = p.get("staff_space").and_then(Value::as_f64).unwrap_or(8.0) as f32;
                let sheet = crate::sheet::Sheet::from_midi(&bytes, &title)?;
                let e = sheet.engrave(width, sp)?;
                std::fs::write(&out, &e.svg)
                    .map_err(|err| bad(format!("cannot write {}: {err}", out.display())))?;
                Ok(json!({
                    "svg": out, "title": title, "width": e.width, "height": e.height,
                    "staves": sheet.staves.iter().map(|s| crate::sheet::STAFF_NAMES[*s]).collect::<Vec<_>>(),
                    "bars": sheet.bar_count(), "lines": e.rows.len(), "columns": e.columns.len(),
                    "bars_matched": e.bars_matched, "bars_with_notes": e.bars_with_notes,
                    "grid_ticks": sheet.grid, "ticks_per_quarter": sheet.tpq,
                }))
            }
            "llm.models" => {
                let mut s = crate::llm::LlmSettings::load();
                if let Some(pid) = p.get("provider").and_then(Value::as_str) {
                    if crate::llm::provider(pid).is_none() {
                        return Err(bad(format!("unknown provider '{pid}'; see llm.status")));
                    }
                    if pid != s.provider {
                        s.base_url.clear();
                    }
                    s.provider = pid.to_owned();
                }
                let models = crate::llm::list_models(&s)?;
                let loaded = if s.provider == "ollama" {
                    crate::llm::ollama_loaded(&s)
                } else {
                    Vec::new()
                };
                Ok(json!({ "provider": s.provider, "models": models, "loaded_now": loaded }))
            }
            "llm.select" => {
                let pid = p_str(p, "provider")?;
                let prov = crate::llm::provider(pid)
                    .ok_or_else(|| bad(format!("unknown provider '{pid}'; see llm.status")))?;
                let model = p_str(p, "model")?.trim().to_owned();
                if model.is_empty() {
                    return Err(bad("'model' must name a model from llm.models"));
                }
                let mut s = crate::llm::LlmSettings::load();
                if s.provider != prov.id {
                    s.base_url.clear();
                }
                s.provider = prov.id.to_owned();
                s.model = model;
                if let Some(u) = p.get("base_url").and_then(Value::as_str) {
                    s.base_url = u.trim().to_owned();
                }
                s.save()?;
                Ok(crate::llm::status(&s))
            }
            "llm.test" => {
                let s = crate::llm::LlmSettings::load();
                let started = std::time::Instant::now();
                let mut seq = 0;
                let turn = crate::llm::send(
                    &s,
                    "You are a connection test. Answer in at most five words.",
                    &[crate::llm::Msg::User {
                        text: "Say hello to the organ.".into(),
                    }],
                    &[],
                    &mut seq,
                )?;
                Ok(json!({
                    "provider": s.provider, "model": s.model, "reply": turn.text,
                    "seconds": started.elapsed().as_secs_f64(),
                    "input_tokens": turn.input_tokens, "output_tokens": turn.output_tokens,
                }))
            }
            "organcraft.skill_read" => {
                let name = p_str(p, "name")?;
                let s = crate::skills::get(name)
                    .ok_or_else(|| bad(format!("no skill '{name}'; see organcraft.skill_list")))?;
                Ok(json!({ "name": s.name, "uri": s.uri, "text": s.text }))
            }
            "registration.preview" | "registration.apply" => {
                let id_s = p_str(p, "preset")?;
                let preset = Preset::from_id(id_s).ok_or_else(|| {
                    bad(format!("unknown preset '{id_s}'; see registration.presets"))
                })?;
                let e = self.organ()?;
                let view = arrange::view(e);
                let reg = arrange::registration(&view, preset);
                if id == "registration.apply" {
                    arrange::apply(e, &reg);
                }
                Ok(
                    json!({ "preset": preset.id(), "applied": id == "registration.apply", "registration": registration_json(&view, &reg) }),
                )
            }
            "demo.list" => {
                let demos = catalogue::demos()?;
                let pieces = self.mutopia()?.to_vec();
                Ok(Value::Array(
                    demos
                        .iter()
                        .map(|d| {
                            let m = pieces.iter().find(|x| x.id == d.mutopia_id);
                            json!({
                                "demo": d,
                                "licence": m.map(|x| x.licence.clone()),
                                "info_url": m.map(MutopiaPiece::info_url),
                            })
                        })
                        .collect(),
                ))
            }
            "demo.play" => {
                let did = p_str(p, "id")?.to_owned();
                let tempo_given = p.get("tempo").is_some_and(|v| !v.is_null());
                let tempo = tempo_param(p)?;
                let demo = catalogue::demos()?
                    .into_iter()
                    .find(|d| d.id == did)
                    .ok_or_else(|| bad(format!("no demo '{did}'; see demo.list")))?;
                self.instrument()?;
                let piece = self
                    .mutopia()?
                    .iter()
                    .find(|x| x.id == demo.mutopia_id)
                    .cloned()
                    .ok_or_else(|| {
                        bad(format!(
                            "demo points at missing Mutopia piece {}",
                            demo.mutopia_id
                        ))
                    })?;
                let entries = self.library()?.add_mutopia(&piece)?;
                let entry = entries
                    .iter()
                    .find(|e| demo.movement.is_empty() || e.title.contains(&demo.movement))
                    .or_else(|| entries.first())
                    .cloned()
                    .ok_or_else(|| bad("the download held no playable file"))?;
                let bytes = self.library()?.read(entry.id)?;
                let preset = Preset::from_id(&demo.preset);
                let mut v = self.play_bytes(
                    &bytes,
                    &format!("{}: {}", demo.composer, demo.title),
                    preset,
                    if tempo_given { tempo } else { demo.tempo },
                )?;
                v["demo"] = json!(demo);
                v["licence"] = json!(piece.licence);
                Ok(v)
            }
            "melody.list" => Ok(json!({ "melodies": crate::melodies::all() })),
            "melody.play" => {
                let mid = p_str(p, "id")?.to_owned();
                let preset_override = preset_param(p)?;
                let bpm_override = match p.get("tempo_bpm") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let b = v
                            .as_u64()
                            .ok_or_else(|| bad("'tempo_bpm' must be an integer (30 to 240)"))?;
                        if !(30..=240).contains(&b) {
                            return Err(bad("'tempo_bpm' must be between 30 and 240"));
                        }
                        Some(b as u16)
                    }
                };
                let info = crate::melodies::get(&mid)
                    .ok_or_else(|| bad(format!("no melody '{mid}'; see melody.list")))?;
                self.instrument()?;
                let bytes = crate::melodies::to_midi_bytes(&mid, bpm_override)
                    .ok_or_else(|| bad(format!("could not synthesize melody '{mid}'")))?;
                let preset = preset_override.or_else(|| Preset::from_id(info.suggested_preset));
                let title = format!("J. S. Bach: {} ({})", info.title, info.bwv);
                let mut v = self.play_bytes(&bytes, &title, preset, 1.0)?;
                v["melody"] = json!(info);
                Ok(v)
            }
            other => Err(CoreError::UnknownCommand(other.to_string())),
        }
    }
}

#[cfg(test)]
#[path = "bus_combination_tests.rs"]
mod combination_tests;

#[cfg(test)]
mod tests {

    #[test]
    fn window_commands_need_the_window_and_say_how_to_reach_it() {
        let mut s = Session::new();
        for id in ["ui.state", "ui.page", "ui.skin", "ui.zoom", "ui.screenshot"] {
            let e = s.execute(id, &json!({})).unwrap_err().to_string();
            assert!(e.contains("--control"), "{id}: {e}");
        }
        assert!(catalog()
            .iter()
            .any(|c| c.id == "ui.state" && c.read_only()));
    }

    #[test]
    fn all_couplers_and_tremulants_need_an_organ() {
        let mut s = Session::new();
        for id in ["coupler.set_all", "tremulant.set_all"] {
            let e = s
                .execute(id, &json!({ "on": false }))
                .unwrap_err()
                .to_string();
            assert!(e.contains("organ.load"), "{id}: {e}");
        }
    }

    #[test]
    fn hints_name_existing_commands() {
        for id in OPEN_WORLD.iter().chain(DESTRUCTIVE).chain(READ_ONLY) {
            assert!(
                catalog().iter().any(|c| c.id == *id),
                "{id} is not a command"
            );
        }
    }

    use super::*;

    #[test]
    fn every_catalog_command_is_handled_and_ids_are_unique() {
        let dir = std::env::temp_dir().join(format!("organcraft-bus-{}", std::process::id()));
        let mut s = Session::new().with_library_dir(dir.clone());
        for (i, spec) in catalog().iter().enumerate() {
            assert!(
                catalog().iter().skip(i + 1).all(|o| o.id != spec.id),
                "duplicate id {}",
                spec.id
            );
            // These talk to local servers (Ollama, speech-mcp) with the user's real settings;
            // their logic is tested in llm and speech without a network.
            if spec.id.starts_with("llm.")
                || spec.id.starts_with("speech.")
                || spec.id.starts_with("voice.")
            {
                continue;
            }
            // Empty parameters must never reach the "unknown" arm, and must never start audio.
            let r = s.execute(spec.id, &json!({}));
            assert!(
                !matches!(r, Err(CoreError::UnknownCommand(_))),
                "{} is in the catalog but not handled",
                spec.id
            );
            assert!(s.engine.is_none(), "{} started the engine", spec.id);
        }
        assert!(matches!(
            s.execute("nope.nothing", &json!({})),
            Err(CoreError::UnknownCommand(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn midi_route_saves_by_port_name_and_midi_inputs_lists_it() {
        let dir = std::env::temp_dir().join(format!("organcraft-midiroute-{}", std::process::id()));
        let path = dir.join("midi_inputs.json");
        let _ = std::fs::remove_file(&path);
        let mut s = Session::new().with_midi_inputs_path(path.clone());
        for bad_params in [
            json!({ "port": "Keys", "channel": 0, "to": "ignore" }),
            json!({ "port": "Keys", "channel": "17", "to": "ignore" }),
            json!({ "port": "Keys", "to": "ignore" }),
        ] {
            assert!(s.execute("midi.route", &bad_params).is_err());
        }
        assert!(!path.exists(), "a refused call saves nothing");
        s.execute(
            "midi.route",
            &json!({ "port": "Keys", "channel": "2", "to": "Swell" }),
        )
        .unwrap();
        let list = s.execute("midi.inputs", &json!({})).unwrap();
        assert_eq!(list["inputs"][0]["port"], "Keys");
        assert_eq!(list["inputs"][0]["connected"], false);
        assert_eq!(list["inputs"][0]["routes"][1]["to"], "manual Swell");
        assert_eq!(list["inputs"][0]["routes"][0]["to"], "channel plan");
        s.execute(
            "midi.route",
            &json!({ "port": "Keys", "channel": "all", "to": "plan" }),
        )
        .unwrap();
        let list = s.execute("midi.inputs", &json!({})).unwrap();
        assert_eq!(list["inputs"].as_array().map(Vec::len), Some(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_commands_exist_and_are_never_offered_to_the_model() {
        for id in ["voice.status", "voice.start", "voice.stop", "voice.mode"] {
            assert!(catalog().iter().any(|c| c.id == id), "missing {id}");
            assert!(
                crate::voice::voice_tools()
                    .iter()
                    .all(|t| t["command"] != id),
                "{id} offered over voice"
            );
        }
        let status = catalog().iter().find(|c| c.id == "voice.status").unwrap();
        assert!(status.read_only());
        let start = catalog().iter().find(|c| c.id == "voice.start").unwrap();
        assert!(!start.read_only());
    }

    #[test]
    fn speech_say_is_refused_while_a_voice_session_runs() {
        let mut s = Session::new();
        s.voice = Some(crate::voice::VoiceSession::new(
            "s1".into(),
            crate::voice::VoiceMode::Gespraech,
            crate::voice::AudioMode::Speaker,
        ));
        let e = s
            .execute("speech.say", &json!({ "text": "Guten Tag" }))
            .unwrap_err();
        assert!(e.to_string().contains(
            "a conversation with Johann Sebastian is running; speech.say is off until it ends"
        ));
    }

    #[test]
    fn voice_status_answers_from_a_fresh_window_check_without_calling_speechcraft() {
        let (base, seen) =
            crate::voice::tests::fake(200, r#"{"endpoints":["/api/v1/live/start"]}"#, false);
        let mut s = Session::new().with_speechcraft_base(&base);
        s.set_voice_available(false, std::time::Instant::now());
        let st = s.execute("voice.status", &json!({})).unwrap();
        assert_eq!(st["available"], false, "the window's fresh check answers");
        assert!(seen.lock().unwrap().is_empty(), "SpeechCraft was called");
        // A stale check (and none at all, in the headless plane) asks SpeechCraft.
        let old = std::time::Instant::now()
            .checked_sub(Duration::from_secs(11))
            .unwrap();
        s.set_voice_available(false, old);
        let st = s.execute("voice.status", &json!({})).unwrap();
        assert_eq!(st["available"], true);
        assert!(!seen.lock().unwrap().is_empty(), "a stale check must ask");
    }

    #[test]
    fn voice_start_needs_a_tool_port_in_the_headless_plane() {
        let mut s = Session::new().with_speechcraft_base("http://127.0.0.1:9");
        let e = s.execute("voice.start", &json!({})).unwrap_err();
        assert!(e.to_string().contains("tool_port"), "{e}");
        assert!(s.voice.is_none());
    }

    #[test]
    fn voice_start_mode_stop_round_trip_against_a_fake_speechcraft() {
        let (base, seen) = crate::voice::tests::fake(
            200,
            r#"{"success":true,"session_id":"s9","endpoints":["/api/v1/live/start"]}"#,
            false,
        );
        let mut s = Session::new().with_speechcraft_base(&base);
        let r = s
            .execute(
                "voice.start",
                &json!({ "tool_port": 4242, "audio": "headphones", "state": "Organ loaded: X" }),
            )
            .unwrap();
        assert_eq!(r["session_id"], "s9");
        assert_eq!(r["mode"], "gespraech");
        assert_eq!(r["audio"], "headphones");
        {
            let seen = seen.lock().unwrap();
            assert_eq!(seen[0].1["tool_port"], 4242);
            assert!(seen[0].1["system_instruction"]
                .as_str()
                .unwrap()
                .contains("Organ loaded: X"));
        }
        assert!(s
            .execute("voice.start", &json!({ "tool_port": 1 }))
            .is_err());
        let st = s.execute("voice.status", &json!({})).unwrap();
        assert_eq!(st["active"], true);
        assert_eq!(st["available"], true);
        assert_eq!(st["session_id"], "s9");
        s.execute("voice.mode", &json!({ "mode": "am_spieltisch" }))
            .unwrap();
        assert_eq!(
            s.voice.as_ref().unwrap().mode,
            crate::voice::VoiceMode::AmSpieltisch
        );
        assert!(s.execute("voice.mode", &json!({})).is_err());
        s.execute("voice.stop", &json!({})).unwrap();
        assert!(s.voice.is_none());
        let st = s.execute("voice.status", &json!({})).unwrap();
        assert_eq!(st["active"], false);
        assert!(s
            .execute("voice.mode", &json!({ "mode": "gespraech" }))
            .is_err());
    }

    #[test]
    fn a_sample_set_goes_through_the_bus_from_plan_to_odf() {
        let dir = std::env::temp_dir().join(format!("organcraft-set-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("takes")).unwrap();
        let ledger = dir.join("set.json");
        let _ = std::fs::remove_file(&ledger);
        let l = ledger.to_string_lossy().into_owned();
        let mut s = Session::new();
        let run = |s: &mut Session, id: &str, p: Value| s.execute(id, &p);
        assert!(matches!(
            run(
                &mut s,
                "sampleset.create",
                json!({ "ledger": "set.json", "organ": "x" })
            ),
            Err(CoreError::BadParams(_))
        ));
        run(
            &mut s,
            "sampleset.create",
            json!({ "ledger": l, "organ": "Test church" }),
        )
        .unwrap();
        assert!(run(
            &mut s,
            "sampleset.create",
            json!({ "ledger": l, "organ": "x" })
        )
        .is_err());
        let b = run(
            &mut s,
            "sampleset.add",
            json!({ "ledger": l, "rank": "Principal 8'", "division": "HW", "first_note": 36, "last_note": 67 }),
        )
        .unwrap();
        assert_eq!(b["block"]["id"], 1);
        assert_eq!(b["block"]["stage"], "planned");
        let take = dir.join("takes").join("p8.wav");
        std::fs::write(&take, b"RIFF").unwrap();
        assert!(run(
            &mut s,
            "sampleset.take",
            json!({ "ledger": l, "block": 1, "file": dir.join("nope.wav") })
        )
        .is_err());
        let t = run(
            &mut s,
            "sampleset.take",
            json!({ "ledger": l, "block": 1, "file": take }),
        )
        .unwrap();
        assert_eq!(t["block"]["takes"][0]["file"], "takes/p8.wav");
        let refused = run(
            &mut s,
            "sampleset.move",
            json!({ "ledger": l, "block": 1, "stage": "in_odf" }),
        )
        .unwrap_err();
        assert!(refused.to_string().contains("review it first"), "{refused}");
        let j = run(
            &mut s,
            "sampleset.judge",
            json!({ "ledger": l, "block": 1, "take": 0, "verdict": "retake", "reason": "tram" }),
        )
        .unwrap();
        assert_eq!(j["block"]["stage"], "needs_retake");
        let todo = run(&mut s, "sampleset.todo", json!({ "ledger": l })).unwrap();
        assert_eq!(todo["todo"][0]["reason"], "tram");
        assert_eq!(todo["todo"][0]["plan"]["first_note"], 36);
        run(
            &mut s,
            "sampleset.judge",
            json!({ "ledger": l, "block": 1, "take": 0, "verdict": "ok" }),
        )
        .unwrap();
        for stage in ["edited", "reviewed", "in_odf"] {
            run(
                &mut s,
                "sampleset.move",
                json!({ "ledger": l, "block": 1, "stage": stage }),
            )
            .unwrap();
        }
        assert!(run(
            &mut s,
            "sampleset.move",
            json!({ "ledger": l, "block": 1, "stage": "done" })
        )
        .is_err());
        assert!(run(
            &mut s,
            "sampleset.remove",
            json!({ "ledger": l, "block": 1 })
        )
        .is_err());
        std::fs::remove_file(&take).unwrap();
        let show = run(&mut s, "sampleset.show", json!({ "ledger": l })).unwrap();
        assert_eq!(show["counts"]["in_odf"], 1);
        assert_eq!(show["missing_files"][0]["file"], "takes/p8.wav");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn organ_commands_refuse_without_an_organ_and_say_why() {
        let mut s = Session::new();
        let e = s
            .execute("stop.set", &json!({ "index": 0, "on": true }))
            .unwrap_err();
        assert!(e.to_string().contains("organ.load"), "{e}");
        assert!(matches!(
            s.execute("organ.load", &json!({ "path": "no/such.organ" })),
            Err(CoreError::BadParams(_))
        ));
        assert_eq!(
            s.execute("engine.panic", &json!({})).unwrap()["engine_started"],
            false
        );
    }

    #[test]
    fn capture_plan_and_schema_come_through_the_bus() {
        let mut s = Session::new();
        let v = s
            .execute(
                "capture.plan",
                &json!({ "first_note": 36, "last_note": 96, "takes": 2 }),
            )
            .unwrap();
        assert_eq!(v["notes"], 61);
        assert_eq!(v["steps"].as_array().unwrap().len(), 244);
        assert_eq!(v["total_seconds"], 1708.0);
        assert!(matches!(
            s.execute(
                "capture.plan",
                &json!({ "first_note": 60, "last_note": 36 })
            ),
            Err(CoreError::Capture(_))
        ));
        assert_eq!(
            s.execute("capture.tiers", &json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        let schema = find("enclosure.set").unwrap().input_schema();
        assert_eq!(schema["required"], json!(["index", "position"]));
        assert_eq!(schema["properties"]["position"]["type"], "number");
    }

    #[test]
    fn tonewheel_vibrato_round_trips_and_demo_rejects_unknown_preset() {
        // Headless console always tests state + renderer message path (even without an audio device).
        let (console, mut renderer) = crate::engine::Console::headless(48_000);
        console.set_tonewheel_vibrato(crate::engine::Vibrato::C3);
        assert_eq!(console.tonewheel_state().vibrato, "c3");
        renderer.render_interleaved(&mut [0.0; 64], 2);
        console.set_tonewheel_vibrato(crate::engine::Vibrato::Off);
        assert_eq!(console.tonewheel_state().vibrato, "off");

        // Bus validation always runs before audio startup.
        let mut s = Session::new();
        assert!(s
            .execute("tonewheel.vibrato", &json!({ "mode": "v9" }))
            .is_err());
        let err = s
            .execute("tonewheel.demo", &json!({ "preset": "nonexistent" }))
            .unwrap_err()
            .to_string();
        assert!(err.contains("ballad"), "unexpected error: {err}");

        // Full bus round-trip when the host has an audio output device.
        match s.execute("tonewheel.vibrato", &json!({ "mode": "C3" })) {
            Ok(v) => {
                assert_eq!(v["vibrato"], "c3");
                let st = s.execute("tonewheel.state", &json!({})).unwrap();
                assert_eq!(st["vibrato"], "c3");
                let v_off = s
                    .execute("tonewheel.vibrato", &json!({ "mode": "off" }))
                    .unwrap();
                assert_eq!(v_off["vibrato"], "off");
            }
            Err(CoreError::Audio(_)) => {}
            Err(e) => panic!("unexpected error from tonewheel.vibrato: {e}"),
        }
    }
}
