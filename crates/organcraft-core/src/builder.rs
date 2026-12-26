//! End-to-end sample-set production pipeline: analyze recorded pipe WAVs (pitch, release cue,
//! click-free sustain loops), optionally stamp `smpl`/`cue ` RIFF markers, write a GrandOrgue
//! `.organ` ODF, and package the directory into a `.orgue` archive.

use crate::engine::decode_wav;
use crate::CoreError;
use organcraft_odf::riff::{write_sampler_meta, SampleLoop, SamplerWriteSpec};
use organcraft_odf::writer::{write_odf_text, OdfWriteSpec};
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Serializable report of one pipe WAV analysis.
#[derive(Debug, Clone, Serialize)]
pub struct PipeAnalysisReport {
    pub path: PathBuf,
    pub sample_rate: u32,
    pub frames: usize,
    pub target_midi: u8,
    pub f0_hz: Option<f32>,
    pub pitch_correction_cents: f32,
    pub rms_db: f32,
    pub peak_db: f32,
    pub release_frame: Option<usize>,
    pub loops: Vec<LoopReport>,
    pub markers_written: bool,
}

/// Serializable loop candidate.
#[derive(Debug, Clone, Serialize)]
pub struct LoopReport {
    pub start_frame: usize,
    pub end_frame: usize,
    pub score: f32,
}

/// Analyze a pipe WAV file (mono or stereo) for pitch, release onset, and sustain loops.
/// When `write_markers` is true and the file does not yet carry `smpl`/`cue ` chunks, stamps
/// the top loop and release cue directly into the WAV file.
pub fn analyze_pipe_wav(
    path: &Path,
    target_midi: u8,
    release_hint: Option<usize>,
    write_markers: bool,
) -> Result<PipeAnalysisReport, CoreError> {
    let bytes = std::fs::read(path)?;
    let (buf, meta) = decode_wav(&bytes)?;
    let sample_rate = meta.format.as_ref().map_or(48_000, |f| f.sample_rate);
    // Mix stereo i16 down to mono f32 for deterministic analysis.
    let mut mono = Vec::with_capacity(buf.frames);
    for pair in buf.pcm.as_chunks::<2>().0 {
        mono.push((f32::from(pair[0]) + f32::from(pair[1])) / 65_536.0);
    }
    let analysis =
        organcraft_ai::analyze_pipe(&mono, sample_rate as f32, target_midi, release_hint);

    let mut markers_written = false;
    if write_markers {
        let best_loop = analysis.loops.first().map(|l| SampleLoop {
            start_frame: l.start_frame as u32,
            end_frame: l.end_frame as u32,
        });
        let spec = SamplerWriteSpec {
            sample_rate,
            midi_unity_note: u32::from(target_midi),
            pitch_fraction_cents: analysis.pitch_correction_cents,
            sustain_loop: best_loop,
            release_cue_frame: analysis.release_frame.map(|f| f as u32),
        };
        let mut f = OpenOptions::new().read(true).write(true).open(path)?;
        write_sampler_meta(&mut f, &spec)?;
        markers_written = true;
    }

    Ok(PipeAnalysisReport {
        path: path.to_path_buf(),
        sample_rate,
        frames: buf.frames,
        target_midi,
        f0_hz: analysis.f0_hz,
        pitch_correction_cents: analysis.pitch_correction_cents,
        rms_db: analysis.rms_db,
        peak_db: analysis.peak_db,
        release_frame: analysis.release_frame,
        loops: analysis
            .loops
            .into_iter()
            .map(|l| LoopReport {
                start_frame: l.start_frame,
                end_frame: l.end_frame,
                score: l.score,
            })
            .collect(),
        markers_written,
    })
}

/// Write an `.organ` ODF file to `out_path` from `spec` and return its byte length.
pub fn write_odf_file(spec: &OdfWriteSpec, out_path: &Path) -> Result<usize, CoreError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let text = write_odf_text(spec);
    let len = text.len();
    std::fs::write(out_path, text)?;
    Ok(len)
}

/// Package an organ folder (`organ_dir`, containing `organ_file` and its WAVs) into a
/// GrandOrgue-compatible `.orgue` ZIP archive with `organindex.ini`.
pub fn package_orgue(
    organ_dir: &Path,
    organ_file: &str,
    church_name: &str,
    builder: &str,
    out_orgue: &Path,
) -> Result<(usize, u64), CoreError> {
    let organ_path = organ_dir.join(organ_file);
    if !organ_path.is_file() {
        return Err(CoreError::BadParams(format!(
            "organ definition not found: {}",
            organ_path.display()
        )));
    }
    if let Some(parent) = out_orgue.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    // Collected first: a folder that cannot be packed leaves an older package as it is.
    let mut files = Vec::new();
    collect_files(organ_dir, organ_dir, &mut files)?;
    let file = std::fs::File::create(out_orgue)?;
    let own = out_orgue.canonicalize()?;
    files.retain(|(_, full)| full.canonicalize().map_or(true, |f| f != own));
    files.sort();
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    // 1. Write organindex.ini so GrandOrgue and OrganCraft discover the organ inside the package.
    let index = format!(
        "[General]\nOrganCount=1\n\n[Organ001]\nFilename={organ_file}\nChurchName={church_name}\nOrganBuilder={builder}\n"
    );
    zip.start_file("organindex.ini", opts)
        .map_err(|e| CoreError::BadParams(format!("zip error: {e}")))?;
    zip.write_all(index.as_bytes())?;

    // 2. Every file inside `organ_dir`, with relative `/` paths.
    for (rel, full) in &files {
        if rel.eq_ignore_ascii_case("organindex.ini") {
            continue;
        }
        let data = std::fs::read(full)?;
        zip.start_file(rel, opts)
            .map_err(|e| CoreError::BadParams(format!("zip error: {e}")))?;
        zip.write_all(&data)?;
    }
    zip.finish()
        .map_err(|e| CoreError::BadParams(format!("zip finish error: {e}")))?;
    let bytes = std::fs::metadata(out_orgue)?.len();
    Ok((files.len() + 1, bytes))
}

/// Slice a continuous multi-note take WAV into per-pipe stereo 16-bit WAV files (`036.wav`, ...)
/// by RMS region detection, optionally stamping `smpl` loop and `cue ` release markers on each.
pub fn slice_take_wav(
    take_path: &Path,
    out_dir: &Path,
    first_midi: u8,
    threshold: f32,
    write_markers: bool,
) -> Result<Vec<PipeAnalysisReport>, CoreError> {
    let bytes = std::fs::read(take_path)?;
    let (buf, meta) = decode_wav(&bytes)?;
    let sr = meta.format.as_ref().map_or(48_000, |f| f.sample_rate);
    let mut mono = Vec::with_capacity(buf.frames);
    for pair in buf.pcm.as_chunks::<2>().0 {
        mono.push((f32::from(pair[0]) + f32::from(pair[1])) / 65_536.0);
    }
    let win = ((0.025 * sr as f32).round() as usize).max(128);
    let regions = organcraft_ai::slice_by_rms(&mono, win, threshold.max(1e-4));
    std::fs::create_dir_all(out_dir)?;
    let pad = ((0.05 * sr as f32).round() as usize).max(64);
    let mut reports = Vec::with_capacity(regions.len());
    for (i, (start, end)) in regions.into_iter().enumerate() {
        let midi = first_midi.saturating_add(i as u8).min(127);
        let lo = start.saturating_sub(pad);
        let hi = (end + pad).min(buf.frames);
        if hi <= lo + 256 {
            continue;
        }
        let pipe_path = out_dir.join(format!("{midi:03}.wav"));
        // Writing through a link would replace a file somewhere else.
        if pipe_path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err(CoreError::BadParams(format!(
                "{} is a link; nothing was written through it",
                pipe_path.display()
            )));
        }
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&pipe_path, spec)
            .map_err(|e| CoreError::BadParams(format!("wav write: {e}")))?;
        for frame in lo..hi {
            let idx = frame * 2;
            w.write_sample(buf.pcm[idx])
                .map_err(|e| CoreError::BadParams(format!("wav sample: {e}")))?;
            w.write_sample(buf.pcm[idx + 1])
                .map_err(|e| CoreError::BadParams(format!("wav sample: {e}")))?;
        }
        w.finalize()
            .map_err(|e| CoreError::BadParams(format!("wav finalize: {e}")))?;
        let rep = analyze_pipe_wav(&pipe_path, midi, None, write_markers)?;
        reports.push(rep);
    }
    Ok(reports)
}

fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), CoreError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        // A link could bring in files from anywhere, and leaving it out would break the organ.
        if entry.file_type()?.is_symlink() {
            return Err(CoreError::BadParams(format!(
                "{} is a link; put the files themselves into the folder to package it",
                path.display()
            )));
        }
        if path.is_dir() {
            collect_files(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::load_organ;
    use organcraft_dsp::sampler::Sampler;
    use organcraft_odf::writer::{ManualWriteSpec, PipeWriteSpec, StopWriteSpec};
    use std::f32::consts::TAU;

    fn write_synthetic_pipe_wav(path: &Path, hz: f32, sr: u32, total_s: f32, rel_s: f32) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let total = (total_s * sr as f32) as usize;
        let rel = (rel_s * sr as f32) as usize;
        let attack = (0.06 * sr as f32) as usize;
        for i in 0..total {
            let env = if i < attack {
                i as f32 / attack as f32
            } else if i < rel {
                1.0
            } else {
                let dt = (i - rel) as f32 / sr as f32;
                (-dt / 0.15).exp()
            };
            let t = i as f32 / sr as f32;
            let sample = ((TAU * hz * t).sin() * 0.45 + (TAU * 2.0 * hz * t).sin() * 0.12) * env;
            let q = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            w.write_sample(q).unwrap();
            w.write_sample(q).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn a_pipe_file_that_is_a_link_is_not_written_through() {
        let root = std::env::temp_dir().join(format!("organcraft-slice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("out")).unwrap();
        let (take, mine) = (root.join("take.wav"), root.join("mine.wav"));
        write_synthetic_pipe_wav(&take, 261.6, 48_000, 1.8, 1.1);
        std::fs::write(&mine, "my recording").unwrap();
        let link = root.join("out").join("060.wav");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&mine, &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&mine, &link);
        // Windows needs developer mode or administrator rights for a file link.
        if made.is_err() {
            eprintln!("not checked: this account cannot make file links");
            return;
        }
        assert!(slice_take_wav(&take, &root.join("out"), 60, 0.01, false).is_err());
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "my recording");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn end_to_end_analyze_stamp_odf_package_load_and_play() {
        let root = std::env::temp_dir().join("organcraft_track_c_e2e");
        let _ = std::fs::remove_dir_all(&root);
        let pipe_dir = root.join("Principal");
        std::fs::create_dir_all(&pipe_dir).unwrap();

        let notes = [
            (60u8, 261.6256f32, "060-C.wav"),
            (64u8, 329.6276f32, "064-E.wav"),
        ];
        let mut pipes = Vec::new();
        for (midi, hz, name) in notes {
            let wav_path = pipe_dir.join(name);
            write_synthetic_pipe_wav(&wav_path, hz, 48_000, 1.8, 1.1);
            let rep = analyze_pipe_wav(&wav_path, midi, None, true).unwrap();
            assert!(rep.markers_written);
            assert!(rep.release_frame.is_some());
            assert!(!rep.loops.is_empty());
            pipes.push(PipeWriteSpec {
                path: format!("Principal/{name}"),
                gain_db: 0.0,
                pitch_correction_cents: rep.pitch_correction_cents,
                releases: Vec::new(),
            });
        }

        let odf_spec = OdfWriteSpec {
            church_name: "Track C Test Organ".into(),
            church_address: String::new(),
            builder: "OrganCraft".into(),
            recording_details: "Synthetic 48 kHz".into(),
            comments: String::new(),
            manuals: vec![ManualWriteSpec {
                name: "Great".into(),
                is_pedal: false,
                first_midi_note: 60,
                keys: 2,
                stops: vec![StopWriteSpec {
                    name: "Principal 8'".into(),
                    windchest_group: 1,
                    first_key_number: 1,
                    gain_db: 0.0,
                    pitch_correction_cents: 0.0,
                    pipes,
                }],
            }],
        };
        write_odf_file(&odf_spec, &root.join("TestOrgan.organ")).unwrap();

        let orgue_path = root.join("TestOrgan.orgue");
        let (entries, bytes) = package_orgue(
            &root,
            "TestOrgan.organ",
            "Track C Test Organ",
            "OrganCraft",
            &orgue_path,
        )
        .unwrap();
        assert!(entries >= 4 && bytes > 10_000);

        // Load the freshly built `.orgue` package back through the real OrganCraft loader!
        let spec_path = PathBuf::from(format!("{}::TestOrgan.organ", orgue_path.display()));
        let loaded = load_organ(&spec_path, 48_000).expect("packaged .orgue loads cleanly");
        assert_eq!(loaded.report.pipes_loaded, 2);
        assert_eq!(loaded.report.pipes_silent, 0);

        // Play the stamped pipe in Sampler: sustain loops + release tail + clean finish.
        let pipe = loaded.stops[0].pipe(60).expect("pipe 60 loaded").clone();
        assert!(
            !pipe.loops.is_empty(),
            "smpl loop round-tripped into Sampler"
        );
        assert!(
            !pipe.releases.is_empty(),
            "cue release round-tripped into Sampler"
        );
        let mut sampler = Sampler::new(8, 48_000.0);
        sampler.note_on(1, pipe);
        let mut mix = vec![0.0f32; 48_000 * 2];
        let active = sampler.process(&mut mix);
        assert_eq!(active, 1);
        let peak = mix.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.2, "packaged organ sounded, peak={peak}");
        sampler.note_off(1);
        for _ in 0..3 {
            mix.fill(0.0);
            sampler.process(&mut mix);
        }
        assert_eq!(sampler.active_voices(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
