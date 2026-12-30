//! `play.render`: play a piece into a WAV file instead of the speakers.
//!
//! The same arrangement, registration and engine as live playing, with a [`Console`] of its own
//! and no audio device, faster than real time. A [`RenderJob`] is prepared from the session in
//! a moment and can then run on another thread, so a window keeps drawing.

use crate::arrange::{self, OrganView, Preset};
use crate::engine::{self, Console, Renderer};
use crate::midifile::{self, Piece};
use crate::CoreError;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The loudest sample of the file: 1 dB below full scale.
const FILE_PEAK: f32 = 0.891;
/// Low enough that the engine's limiter never works; the file is brought to level afterwards.
const HEADROOM_GAIN: f32 = 0.02;
/// Longest file. The sound is held in memory until its loudest sample is known.
const MAX_SECONDS: f64 = 30.0 * 60.0;
/// The end of a file fades out over this time, so it never stops in the middle of a wave.
const FADE_S: f64 = 0.02;
const RATE_WITHOUT_ENGINE: u32 = 48_000;

/// Where the organ of a render comes from.
pub enum Instrument {
    /// A copy of what the session plays: organ, registration, tuning, room.
    Playing(Box<Console>, Box<Renderer>),
    /// An organ file, read when the job runs.
    /// The second path is the folder with the saved voicing per organ.
    File(PathBuf, PathBuf),
    /// No organ: the built-in tonewheel voice.
    Tonewheel,
}

/// Everything one render needs.
pub struct RenderJob {
    pub title: String,
    pub music: Vec<u8>,
    pub instrument: Instrument,
    pub preset: Option<Preset>,
    pub tempo: f32,
    /// Sound kept after the last key is released, for the room to die away.
    pub tail_s: f64,
    pub out: PathBuf,
}

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::BadParams(msg.into())
}

/// The file to write: absolute, `.wav`, in a folder that is there, and new.
pub fn check_out(out: &Path) -> Result<(), CoreError> {
    if !out.is_absolute() {
        return Err(bad("'out' must be an absolute path"));
    }
    if !out
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
    {
        return Err(bad("'out' must end in .wav"));
    }
    if !out.parent().is_some_and(Path::is_dir) {
        return Err(bad(format!("the folder of {} is not there", out.display())));
    }
    if out.exists() {
        return Err(bad(format!(
            "{} exists and is not overwritten",
            out.display()
        )));
    }
    Ok(())
}

impl RenderJob {
    /// Render and write the file. Returns what was written.
    pub fn run(self) -> Result<Value, CoreError> {
        check_out(&self.out)?;
        let piece = midifile::parse(&self.music)?;
        let tempo = f64::from(self.tempo);
        let seconds = piece.seconds() / tempo + self.tail_s;
        if seconds > MAX_SECONDS {
            return Err(bad(format!(
                "this would be {:.0} minutes long, the longest file is {:.0}",
                seconds / 60.0,
                MAX_SECONDS / 60.0
            )));
        }
        let (console, mut renderer) = match self.instrument {
            Instrument::Playing(c, r) => (*c, *r),
            Instrument::File(path, voicing_dir) => {
                let (c, r) = Console::headless(RATE_WITHOUT_ENGINE);
                let report = c.install(engine::load_organ(&path, RATE_WITHOUT_ENGINE)?);
                let id = engine::organ_id(&path, &report.church_name);
                let file = engine::per_organ_file(&voicing_dir, &id);
                c.apply_voicing(&engine::read_voicing(&file)?);
                (c, r)
            }
            Instrument::Tonewheel => {
                let (c, r) = Console::headless(RATE_WITHOUT_ENGINE);
                c.set_tonewheel_mode(true);
                (c, r)
            }
        };
        console.set_master_gain(HEADROOM_GAIN);
        let organ = console.organ_copy().map(|o| o.report.church_name);
        let Arranged { events, drawn, .. } = arrangement(&console, &piece, self.preset);
        if events.is_empty() {
            return Err(bad("this piece has no notes the instrument can play"));
        }
        let rate = console.sample_rate();
        let mut sound = play(
            &console,
            &mut renderer,
            &events,
            tempo,
            rate,
            (seconds - self.tail_s, seconds),
        )?;
        let peak = sound.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        if peak < 1e-6 {
            return Err(bad(
                "the piece came out silent, nothing was written (are any stops drawn?)",
            ));
        }
        for s in &mut sound {
            *s *= FILE_PEAK / peak;
        }
        write_wav(&self.out, rate, &sound)?;
        Ok(json!({
            "file": self.out,
            "title": self.title,
            "organ": organ,
            "instrument": if organ.is_some() { "organ" } else { "tonewheel" },
            "seconds": sound.len() as f64 / 2.0 / f64::from(rate),
            "sample_rate": rate,
            "bits": 24,
            "preset": drawn.map_or("keep", |d| d.0.id()),
            "tempo": self.tempo,
        }))
    }
}

type Events = Vec<(u64, usize, u8, bool)>;

/// A piece laid out for a console.
pub(crate) struct Arranged {
    pub view: OrganView,
    pub events: Events,
    /// The preset and what it drew; `None` when the stops were left as they are.
    pub drawn: Option<(Preset, arrange::Registration)>,
    /// The manual of each voice of the piece.
    pub assignment: Vec<usize>,
}

/// Set the registration and lay the voices out on the manuals, for playing and for files.
pub(crate) fn arrangement(console: &Console, piece: &Piece, preset: Option<Preset>) -> Arranged {
    let mut view = arrange::view(console);
    if view.manuals.is_empty() {
        // The tonewheel voice has one keyboard with every key.
        view = OrganView {
            manuals: vec![("Keyboard".into(), false, 0, 127)],
            stops: Vec::new(),
            couplers: Vec::new(),
        };
        let assignment = vec![0; piece.voices.len()];
        return Arranged {
            events: arrange::schedule(piece, &view, &assignment),
            view,
            drawn: None,
            assignment,
        };
    }
    let nothing_drawn = view.stops.iter().all(|s| !s.2);
    let chosen = preset.or(nothing_drawn.then_some(Preset::Plenum));
    let drawn = chosen.map(|p| {
        let registration = arrange::registration(&view, p);
        arrange::apply(console, &registration);
        (p, registration)
    });
    let assignment = arrange::assign_voices(piece, &view, chosen.unwrap_or(Preset::Plenum));
    Arranged {
        events: arrange::schedule(piece, &view, &assignment),
        view,
        drawn,
        assignment,
    }
}

/// Press the keys at their times and collect the sound, interleaved stereo.
fn play(
    console: &Console,
    renderer: &mut Renderer,
    events: &[(u64, usize, u8, bool)],
    tempo: f64,
    rate: u32,
    (music_s, file_s): (f64, f64),
) -> Result<Vec<f32>, CoreError> {
    let frame = |s: f64| (s * f64::from(rate)).round() as usize;
    let frames = frame(file_s);
    let mut sound = vec![0.0f32; frames * 2];
    // Two voices may hold the same key: it sounds until the last one lets go.
    let mut held: HashMap<(usize, u8), u32> = HashMap::new();
    let mut done = 0;
    for &(at_us, manual, note, on) in events {
        let at = (at_us as f64 / 1e6 / tempo * f64::from(rate)) as usize;
        let at = at.clamp(done, frames);
        renderer.render_interleaved(&mut sound[done * 2..at * 2], 2);
        done = at;
        let count = held.entry((manual, note)).or_insert(0);
        let before = *count;
        *count = if on {
            before + 1
        } else {
            before.saturating_sub(1)
        };
        if (before == 0) != (*count == 0) {
            console.key(manual, note, on);
            // Hand the change over at once, so a big chord cannot fill the queue.
            renderer.render_interleaved(&mut [], 2);
        }
    }
    // A key that the piece never lets go is let go at its end.
    let end = frame(music_s).clamp(done, frames);
    renderer.render_interleaved(&mut sound[done * 2..end * 2], 2);
    for (&(manual, note), _) in held.iter().filter(|(_, count)| **count > 0) {
        console.key(manual, note, false);
        renderer.render_interleaved(&mut [], 2);
    }
    renderer.render_interleaved(&mut sound[end * 2..], 2);
    let fade = frame(FADE_S).min(frames);
    for (i, s) in sound.iter_mut().rev().take(fade * 2).enumerate() {
        *s *= (i / 2) as f32 / fade as f32;
    }
    match console.dropped_messages() {
        0 => Ok(sound),
        n => Err(CoreError::Audio(format!(
            "{n} key changes were lost while rendering, nothing was written"
        ))),
    }
}

/// 24-bit stereo. The file must be new; a file that could not be finished is removed.
fn write_wav(out: &Path, rate: u32, sound: &[f32]) -> Result<(), CoreError> {
    let file = std::fs::File::create_new(out)?;
    let write = || -> Result<(), hound::Error> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::new(std::io::BufWriter::new(file), spec)?;
        for s in sound {
            w.write_sample((s * 8_388_607.0) as i32)?;
        }
        w.finalize()
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(out);
        CoreError::Audio(format!("could not write {}: {e}", out.display()))
    })
}

impl Console {
    /// A second console that plays what this one plays, with no audio device: the same organ
    /// (its samples are shared, not copied), registration, swell, tuning and room.
    pub fn twin(&self) -> Result<(Console, Renderer), CoreError> {
        let (twin, renderer) = Console::headless(self.sample_rate());
        let mut renderer = renderer;
        if let Some(organ) = self.organ_copy() {
            twin.install(organ);
            twin.apply_registration(&self.registration());
            for (i, (_, position)) in self.enclosures().into_iter().enumerate() {
                twin.set_enclosure(i, position);
            }
            twin.apply_voicing(&self.voicing());
            twin.set_wind_depth(self.wind_depth());
            twin.set_max_voices(self.max_voices());
            renderer.render_interleaved(&mut [], 2);
        }
        let tw = self.tonewheel_state();
        twin.set_tonewheel_mode(tw.enabled);
        for (i, position) in tw.drawbars.into_iter().enumerate() {
            twin.set_tonewheel_drawbar(i, position);
        }
        twin.set_tonewheel_rotary(tw.rotary_fast);
        twin.set_tonewheel_percussion(tw.perc_on, tw.perc_third, tw.perc_fast);
        twin.set_tonewheel_drive(tw.drive);
        if let Some(v) = crate::engine::Vibrato::parse(tw.vibrato) {
            twin.set_tonewheel_vibrato(v);
        }
        let (temperament, a4_hz, transpose) = self.tuning();
        twin.set_tuning(temperament, a4_hz, transpose);
        let (wet, room, damping) = self.reverb();
        twin.set_reverb(wet, room, damping);
        if let (Some(path), wet) = self.ir_status() {
            twin.load_ir(&path, wet)?;
        }
        renderer.render_interleaved(&mut [], 2);
        Ok((twin, renderer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_twin_has_the_organs_settings() {
        let (console, _r) = Console::headless(44_100);
        console.set_tonewheel_mode(true);
        console.set_tonewheel_drawbar(4, 7);
        console.set_reverb(0.4, 0.7, 0.2);
        let (twin, _r2) = console.twin().unwrap();
        assert_eq!(twin.sample_rate(), 44_100);
        assert_eq!(twin.tonewheel_state().drawbars[4], 7);
        assert!(twin.tonewheel_state().enabled);
        assert_eq!(twin.reverb(), console.reverb());
        assert!(twin.organ_copy().is_none());
    }

    /// What the player set for the sound is in the file too, not only in the loudspeakers.
    #[test]
    fn a_twin_keeps_voicing_wind_and_polyphony() {
        let dir = std::env::temp_dir().join(format!("organcraft-twin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("twin.organ");
        std::fs::write(
            &path,
            "[Organ]\nChurchName=Twin\nNumberOfManuals=1\n[Manual001]\nName=Great\n\
NumberOfStops=2\nStop001=001\nStop002=002\n[Stop001]\nName=Principal 8\n\
[Stop002]\nName=Octave 4\n",
        )
        .unwrap();
        let (console, _r) = Console::headless(44_100);
        console.load(&path).unwrap();
        console.set_stop_voicing(1, Some(-6.0), Some(12.0), Some(0.5), Some(3.0));
        console.set_wind_depth(0.5);
        console.set_max_voices(256);
        let (twin, _r2) = console.twin().unwrap();
        assert_eq!(twin.voicing_list(), console.voicing_list());
        assert!(!twin.voicing_list()[1].3.is_neutral());
        assert_eq!(twin.wind_depth(), console.wind_depth());
        assert_eq!(twin.max_voices(), console.max_voices());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `midi.play` without an organ: the player's thread presses the built-in voice's keys.
    #[test]
    fn a_piece_sounds_on_the_built_in_voice_when_no_organ_is_loaded() {
        let (console, mut renderer) = Console::headless(44_100);
        console.set_tonewheel_mode(true);
        let bytes = crate::melodies::to_midi_bytes("air_bwv1068", None).unwrap();
        let piece = midifile::parse(&bytes).unwrap();
        let a = arrangement(&console, &piece, Some(Preset::Plenum));
        assert!(a.drawn.is_none(), "there are no stops to draw");
        let mut player = crate::player::Player::default();
        player.play(console.keys(), "Air", a.events, piece.duration_us);
        let started = std::time::Instant::now();
        let mut peak = 0.0f32;
        while peak < 1e-3 {
            assert!(started.elapsed().as_secs() < 10, "silent");
            let mut sound = [0.0f32; 1024];
            renderer.render_interleaved(&mut sound, 2);
            peak = sound.iter().fold(peak, |p, s| p.max(s.abs()));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
