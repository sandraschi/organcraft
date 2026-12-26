//! `play.render`: a piece becomes a WAV file, without a sound card. Also the level of the
//! built-in tonewheel voice and what `midi.import` says about files that are not MIDI.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use organcraft_core::bus::Session;
use organcraft_core::engine::Console;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("organcraft-render-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One track, one note held for `quarters` quarter notes at 120 per minute.
fn one_note(note: u8, quarters: u8) -> Vec<u8> {
    let ticks = u16::from(quarters) * 96;
    let mut track = vec![0x00, 0x90, note, 100];
    track.extend([0x80 | (ticks >> 7) as u8, (ticks & 0x7F) as u8]);
    track.extend([0x80, note, 0, 0x00, 0xFF, 0x2F, 0x00]);
    let mut v = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    v.extend((track.len() as u32).to_be_bytes());
    v.extend(track);
    v
}

/// (sample rate, left channel, right channel), as fractions of full scale.
fn read(path: &Path) -> (u32, Vec<f32>, Vec<f32>) {
    let mut r = hound::WavReader::open(path).unwrap();
    let spec = r.spec();
    assert_eq!((spec.channels, spec.bits_per_sample), (2, 24));
    let all: Vec<f32> = r
        .samples::<i32>()
        .map(|s| s.unwrap() as f32 / 8_388_608.0)
        .collect();
    let side = |k: usize| all.iter().skip(k).step_by(2).copied().collect();
    (spec.sample_rate, side(0), side(1))
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, b| a.max(b.abs()))
}

/// Strength of one frequency in a stretch of sound (Goertzel).
fn tone(x: &[f32], rate: u32, hz: f64) -> f64 {
    let w = std::f64::consts::TAU * hz / f64::from(rate);
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in x.iter().enumerate() {
        re += f64::from(*s) * (w * i as f64).cos();
        im += f64::from(*s) * (w * i as f64).sin();
    }
    (re * re + im * im).sqrt() / x.len() as f64
}

fn render(p: &Value) -> Result<Value, String> {
    Session::new()
        .execute("play.render", p)
        .map_err(|e| e.to_string())
}

#[test]
fn a_midi_file_becomes_a_wav_of_the_right_length_pitch_and_level() {
    let dir = folder("note");
    let (mid, out) = (dir.join("a4.mid"), dir.join("a4.wav"));
    std::fs::write(&mid, one_note(69, 4)).unwrap();
    let v = render(&json!({ "path": mid, "out": out, "tail_s": 1.0 })).unwrap();

    let (rate, left, right) = read(&out);
    let seconds = left.len() as f64 / f64::from(rate);
    assert!(
        (seconds - 3.0).abs() < 0.05,
        "2 s of music, 1 s of tail: {seconds}"
    );
    assert!(
        (v["seconds"].as_f64().unwrap() - seconds).abs() < 0.01,
        "{v}"
    );
    for side in [&left, &right] {
        assert!((0.85..=0.95).contains(&peak(side).max(peak(&left).max(peak(&right)))));
    }
    let middle = &left[rate as usize / 2..rate as usize * 3 / 2];
    let (a4, b_flat) = (tone(middle, rate, 440.0), tone(middle, rate, 466.16));
    assert!(a4 > 20.0 * b_flat, "A4 {a4}, B flat {b_flat}");
    // The key is let go after two seconds.
    assert!(peak(&left[left.len() - rate as usize / 10..]) < 0.01);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files exist whose last note is never let go, and a tail of nothing leaves no time to die away.
#[test]
fn a_file_ends_in_silence_even_when_a_note_is_never_released() {
    let dir = folder("ending");
    let mut endless = one_note(69, 4);
    // The note off becomes a harmless pressure message: the key stays down.
    let off = endless.iter().rposition(|b| *b == 0x80).unwrap();
    endless[off] = 0xA0;
    for (name, music, tail) in [("endless", endless, 1.0), ("cut", one_note(69, 4), 0.0)] {
        let (mid, out) = (dir.join("m.mid"), dir.join(format!("{name}.wav")));
        std::fs::write(&mid, music).unwrap();
        render(&json!({ "path": mid, "out": out, "tail_s": tail })).unwrap();
        let (_, left, _) = read(&out);
        let end = peak(&left[left.len() - 48..]);
        assert!(peak(&left) > 0.3 && end < 0.05, "{name}: {end}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sheet_replaces_only_a_sheet() {
    let dir = folder("sheet");
    let mid = dir.join("m.mid");
    std::fs::write(&mid, one_note(69, 4)).unwrap();
    let mut s = Session::new();
    let e = s.execute("sheet.export", &json!({ "path": mid, "out": mid }));
    assert!(e.unwrap_err().to_string().contains(".svg"));
    assert_eq!(std::fs::read(&mid).unwrap(), one_note(69, 4));
    let out = dir.join("m.svg");
    s.execute("sheet.export", &json!({ "path": mid, "out": out }))
        .unwrap();
    assert!(out.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tempo_shortens_the_file_and_a_built_in_melody_needs_no_file() {
    let dir = folder("melody");
    let length = |tempo: f64| {
        let out = dir.join(format!("bach_{tempo}.wav"));
        render(&json!({ "melody": "bach_motif", "out": out, "tempo": tempo, "tail_s": 0.0 }))
            .unwrap();
        let (rate, left, _) = read(&out);
        assert!(peak(&left) > 0.3);
        left.len() as f64 / f64::from(rate)
    };
    let (slow, fast) = (length(1.0), length(2.0));
    assert!((slow / fast - 2.0).abs() < 0.05, "{slow} s and {fast} s");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_there_is_never_overwritten() {
    let dir = folder("keep");
    let out = dir.join("mine.wav");
    std::fs::write(&out, "my recording").unwrap();
    let e = render(&json!({ "melody": "bach_motif", "out": out })).unwrap_err();
    assert!(e.contains("exists"), "{e}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "my recording");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wrong_requests_are_errors_and_leave_no_file() {
    let dir = folder("wrong");
    let out = dir.join("x.wav");
    let text = dir.join("x.mid");
    std::fs::write(&text, "not music").unwrap();
    for (p, says) in [
        (json!({ "out": out }), "one of"),
        (
            json!({ "out": out, "melody": "bach_motif", "id": 1 }),
            "one of",
        ),
        (json!({ "out": out, "melody": "no_such" }), "no_such"),
        (json!({ "out": out, "path": text }), "MIDI"),
        (
            json!({ "out": out, "melody": "bach_motif", "tail_s": 99 }),
            "tail_s",
        ),
        (
            json!({ "out": "x.wav", "melody": "bach_motif" }),
            "absolute",
        ),
        (
            json!({ "out": dir.join("x.mp3"), "melody": "bach_motif" }),
            ".wav",
        ),
        (json!({ "melody": "bach_motif" }), "out"),
    ] {
        let e = render(&p).unwrap_err();
        assert!(e.contains(says), "{p}: {e}");
    }
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// One manual, one stop, twelve keys from C4, all with the same 441 Hz recording.
fn small_organ(dir: &Path) -> PathBuf {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(dir.join("p.wav"), spec).unwrap();
    for i in 0..44_100 {
        let x = (std::f64::consts::TAU * 441.0 * f64::from(i) / 44_100.0).sin();
        w.write_sample((x * 12_000.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let pipes: String = (1..=12).map(|n| format!("Pipe{n:03}=p.wav\n")).collect();
    let path = dir.join("Small.organ");
    std::fs::write(
        &path,
        format!(
            "[Organ]\nChurchName=Small\nNumberOfManuals=1\nHasPedals=N\n\
             [Manual001]\nName=Great\nNumberOfLogicalKeys=12\n\
             FirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
             NumberOfAccessibleKeys=12\nNumberOfStops=1\nStop001=001\n\
             [Stop001]\nName=Principal 8\nNumberOfLogicalPipes=12\n\
             FirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=12\n{pipes}"
        ),
    )
    .unwrap();
    path
}

#[test]
fn an_organ_can_be_named_and_its_own_pipes_are_heard() {
    let dir = folder("organ");
    let organ = small_organ(&dir);
    let (mid, out) = (dir.join("n.mid"), dir.join("n.wav"));
    std::fs::write(&mid, one_note(69, 1)).unwrap();
    let v = render(&json!({ "path": mid, "organ": organ, "out": out, "tail_s": 0.0 })).unwrap();
    assert_eq!(v["organ"], "Small", "{v}");
    let (rate, left, _) = read(&out);
    let part = &left[rate as usize / 10..rate as usize * 4 / 10];
    let (pipe, octave_below) = (tone(part, rate, 441.0), tone(part, rate, 220.0));
    // The tonewheel voice has a strong 220 Hz tone on this key, the pipe has none.
    assert!(pipe > 20.0 * octave_below, "{pipe} and {octave_below}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn tonewheel_peak(keys: &[u8]) -> f32 {
    let (console, mut renderer) = Console::headless(48_000);
    console.set_tonewheel_mode(true);
    for k in keys {
        console.key(0, *k, true);
    }
    let mut sound = vec![0.0f32; 96_000];
    renderer.render_interleaved(&mut sound, 2);
    peak(&sound)
}

#[test]
fn the_built_in_voice_is_loud_enough_and_never_clips() {
    let one = tonewheel_peak(&[69]);
    assert!((0.2..0.5).contains(&one), "one key: {one}");
    let many = tonewheel_peak(&[36, 43, 48, 52, 55, 60, 64, 67, 72, 76]);
    assert!(many < 1.0, "ten keys: {many}");
}

#[test]
fn importing_something_that_is_not_midi_is_an_error() {
    let dir = folder("import");
    let mut s = Session::new().with_library_dir(dir.join("library"));
    let (text, music) = (dir.join("a.mid"), dir.join("b.mid"));
    std::fs::write(&text, "not music").unwrap();
    let e = s
        .execute("midi.import", &json!({ "path": text }))
        .unwrap_err();
    assert!(e.to_string().contains("a.mid"), "{e}");
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(s.execute("midi.import", &json!({ "path": empty })).is_err());
    // One good file among bad ones is a success that names what was skipped.
    std::fs::write(&music, one_note(60, 1)).unwrap();
    let v = s.execute("midi.import", &json!({ "path": dir })).unwrap();
    assert_eq!(
        (v["added"].as_u64(), v["skipped"].as_array().unwrap().len()),
        (Some(1), 1)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
