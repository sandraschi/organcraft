//! WAV RIFF chunk walker and sampler metadata: `smpl` loops and `cue ` points.
//!
//! Chunks are found by walking the RIFF chunk list, never by searching for magic bytes,
//! because the bytes "smpl" can occur inside audio data. The writer appends chunks and
//! patches the RIFF size so the file stays valid.

use serde::Serialize;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WavFormat {
    pub format_tag: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub data_frames: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SampleLoop {
    pub start_frame: u32,
    pub end_frame: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SamplerMeta {
    pub format: Option<WavFormat>,
    pub midi_unity_note: Option<u32>,
    /// Fraction of a semitone above the unity note, in cents (0.0 to under 100.0).
    pub pitch_fraction_cents: Option<f64>,
    pub loops: Vec<SampleLoop>,
    /// Cue point positions in sample frames (GrandOrgue-style sets mark the release here).
    pub cue_frames: Vec<u32>,
    /// Every chunk in file order: (four-character id, size in bytes).
    pub chunks: Vec<(String, u32)>,
    /// Byte offset of the audio data inside the file, and its length in bytes.
    pub data_offset: Option<u64>,
    pub data_bytes: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum RiffError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a RIFF/WAVE file")]
    NotRiffWave,
    #[error("malformed WAV: {0}")]
    Malformed(&'static str),
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

const MAX_META_CHUNK: u32 = 1 << 20;

/// Read format, loops and cue points by walking the chunk list.
pub fn read_sampler_meta<R: Read + Seek>(r: &mut R) -> Result<SamplerMeta, RiffError> {
    r.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; 12];
    r.read_exact(&mut head)
        .map_err(|_| RiffError::NotRiffWave)?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return Err(RiffError::NotRiffWave);
    }
    let mut meta = SamplerMeta::default();
    let mut block_align = 0u16;
    let mut data_size: Option<u32> = None;
    loop {
        let mut ch = [0u8; 8];
        match r.read_exact(&mut ch) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        }
        let id = [ch[0], ch[1], ch[2], ch[3]];
        let size = u32le(&ch, 4);
        let body_start = r.stream_position()?;
        match &id {
            b"fmt " => {
                if size < 16 {
                    return Err(RiffError::Malformed("fmt chunk shorter than 16 bytes"));
                }
                let mut b = [0u8; 16];
                r.read_exact(&mut b)?;
                block_align = u16le(&b, 12);
                meta.format = Some(WavFormat {
                    format_tag: u16le(&b, 0),
                    channels: u16le(&b, 2),
                    sample_rate: u32le(&b, 4),
                    bits_per_sample: u16le(&b, 14),
                    data_frames: 0,
                });
            }
            b"smpl" => {
                if !(36..=MAX_META_CHUNK).contains(&size) {
                    return Err(RiffError::Malformed("smpl chunk has an impossible size"));
                }
                let mut b = vec![0u8; size as usize];
                r.read_exact(&mut b)?;
                meta.midi_unity_note = Some(u32le(&b, 12));
                meta.pitch_fraction_cents =
                    Some(f64::from(u32le(&b, 16)) / 4_294_967_296.0 * 100.0);
                let n = u32le(&b, 28) as usize;
                for i in 0..n {
                    let o = 36 + i * 24;
                    if o + 24 > b.len() {
                        return Err(RiffError::Malformed("smpl loop count exceeds chunk size"));
                    }
                    meta.loops.push(SampleLoop {
                        start_frame: u32le(&b, o + 8),
                        end_frame: u32le(&b, o + 12),
                    });
                }
            }
            b"cue " => {
                if !(4..=MAX_META_CHUNK).contains(&size) {
                    return Err(RiffError::Malformed("cue chunk has an impossible size"));
                }
                let mut b = vec![0u8; size as usize];
                r.read_exact(&mut b)?;
                let n = u32le(&b, 0) as usize;
                for i in 0..n {
                    let o = 4 + i * 24;
                    if o + 24 > b.len() {
                        return Err(RiffError::Malformed("cue point count exceeds chunk size"));
                    }
                    meta.cue_frames.push(u32le(&b, o + 20));
                }
            }
            b"data" => {
                data_size = Some(size);
                meta.data_offset = Some(body_start);
                meta.data_bytes = size;
            }
            _ => {}
        }
        meta.chunks
            .push((String::from_utf8_lossy(&id).into_owned(), size));
        r.seek(SeekFrom::Start(
            body_start + u64::from(size) + u64::from(size & 1),
        ))?;
    }
    if let (Some(fmt), Some(ds)) = (meta.format.as_mut(), data_size) {
        if block_align > 0 {
            fmt.data_frames = ds / u32::from(block_align);
        }
    }
    Ok(meta)
}

#[derive(Debug, Clone, PartialEq)]
pub struct SamplerWriteSpec {
    pub sample_rate: u32,
    pub midi_unity_note: u32,
    pub pitch_fraction_cents: f32,
    pub sustain_loop: Option<SampleLoop>,
    pub release_cue_frame: Option<u32>,
}

/// Append a `smpl` chunk (and a `cue ` chunk if a release marker is given) to a WAV that has
/// neither yet, then patch the RIFF size.
pub fn write_sampler_meta<F: Read + Write + Seek>(
    f: &mut F,
    spec: &SamplerWriteSpec,
) -> Result<(), RiffError> {
    let existing = read_sampler_meta(f)?;
    if existing
        .chunks
        .iter()
        .any(|(id, _)| id == "smpl" || id == "cue ")
    {
        return Err(RiffError::Malformed("file already has a smpl or cue chunk"));
    }
    if let Some(l) = spec.sustain_loop {
        if l.end_frame <= l.start_frame {
            return Err(RiffError::Malformed("loop end must be after loop start"));
        }
    }
    let mut end = f.seek(SeekFrom::End(0))?;
    if end & 1 == 1 {
        f.write_all(&[0])?;
        end += 1;
    }
    let period = if spec.sample_rate > 0 {
        (1.0e9 / f64::from(spec.sample_rate)).round() as u32
    } else {
        0
    };
    let cents = f64::from(spec.pitch_fraction_cents).clamp(0.0, 99.999_999);
    let fraction = (cents / 100.0 * 4_294_967_296.0) as u32;
    let n_loops = u32::from(spec.sustain_loop.is_some());
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"smpl");
    out.extend_from_slice(&(36 + 24 * n_loops).to_le_bytes());
    for v in [
        0u32,
        0,
        period,
        spec.midi_unity_note,
        fraction,
        0,
        0,
        n_loops,
        0,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    if let Some(l) = spec.sustain_loop {
        for v in [0u32, 0, l.start_frame, l.end_frame, 0, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    if let Some(cue) = spec.release_cue_frame {
        out.extend_from_slice(b"cue ");
        out.extend_from_slice(&28u32.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&cue.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&cue.to_le_bytes());
    }
    f.write_all(&out)?;
    let total = end + out.len() as u64;
    let riff_size =
        u32::try_from(total - 8).map_err(|_| RiffError::Malformed("file too large for RIFF"))?;
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&riff_size.to_le_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn minimal_wav(data: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data.len() + (data.len() & 1)) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&44_100u32.to_le_bytes());
        v.extend_from_slice(&88_200u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        if data.len() & 1 == 1 {
            v.push(0);
        }
        v
    }

    fn spec() -> SamplerWriteSpec {
        SamplerWriteSpec {
            sample_rate: 44_100,
            midi_unity_note: 60,
            pitch_fraction_cents: 14.25,
            sustain_loop: Some(SampleLoop {
                start_frame: 4_410,
                end_frame: 44_100,
            }),
            release_cue_frame: Some(48_000),
        }
    }

    #[test]
    fn smpl_and_cue_roundtrip_preserves_metadata() {
        let mut c = Cursor::new(minimal_wav(&[0u8; 16]));
        write_sampler_meta(&mut c, &spec()).unwrap();
        let m = read_sampler_meta(&mut c).unwrap();
        assert_eq!(m.midi_unity_note, Some(60));
        assert_eq!(
            m.loops,
            vec![SampleLoop {
                start_frame: 4_410,
                end_frame: 44_100
            }]
        );
        assert_eq!(m.cue_frames, vec![48_000]);
        assert!((m.pitch_fraction_cents.unwrap() - 14.25).abs() < 0.001);
        let fmt = m.format.unwrap();
        assert_eq!(
            (
                fmt.channels,
                fmt.sample_rate,
                fmt.bits_per_sample,
                fmt.data_frames
            ),
            (1, 44_100, 16, 8)
        );
    }

    #[test]
    fn writer_keeps_riff_size_valid() {
        let mut c = Cursor::new(minimal_wav(&[0u8; 7]));
        write_sampler_meta(&mut c, &spec()).unwrap();
        let bytes = c.into_inner();
        assert_eq!(u32le(&bytes, 4) as usize, bytes.len() - 8);
    }

    #[test]
    fn magic_bytes_inside_audio_data_are_not_a_chunk() {
        let mut c = Cursor::new(minimal_wav(b"smplcue smplcue "));
        let m = read_sampler_meta(&mut c).unwrap();
        assert!(m.loops.is_empty());
        assert_eq!(m.midi_unity_note, None);
        assert_eq!(
            m.chunks
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            vec!["fmt ", "data"]
        );
    }

    #[test]
    fn second_write_is_refused_and_non_wav_is_rejected() {
        let mut c = Cursor::new(minimal_wav(&[0u8; 4]));
        write_sampler_meta(&mut c, &spec()).unwrap();
        assert!(write_sampler_meta(&mut c, &spec()).is_err());
        let mut junk = Cursor::new(b"not a wav file at all".to_vec());
        assert!(matches!(
            read_sampler_meta(&mut junk),
            Err(RiffError::NotRiffWave)
        ));
    }
}
