//! Room reverb from storytold `craft-audio-dsp`, placed on the rank sum.
//!
//! Delay lines are allocated in [`StorytoldRoom::new`]. [`StorytoldRoom::process_interleaved`]
//! deinterleaves on the stack in chunks of 128 frames and does not allocate.

use craft_audio_dsp::{create_effect, AudioEffect};

/// Algorithmic room in front of the church reverb or the convolution stage.
pub struct StorytoldRoom {
    reverb: Option<Box<dyn AudioEffect>>,
}

impl StorytoldRoom {
    /// Build the room at `sample_rate`. This allocates the delay lines.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(1_000.0);
        let mut reverb = create_effect("reverb", sr, 2);
        if let Some(rv) = reverb.as_mut() {
            let _ = rv.set_param("mix", 18.0);
            let _ = rv.set_param("decay", 1.8);
            let _ = rv.set_param("size", 62.0);
            let _ = rv.set_param("damping", 55.0);
            let _ = rv.set_param("predelay", 12.0);
        }
        Self { reverb }
    }

    /// Stereo interleaved `frames`. Does not allocate.
    pub fn process_interleaved(&mut self, frames: &mut [f32]) {
        let Some(reverb) = self.reverb.as_mut() else {
            return;
        };
        let mut left = [0.0f32; 128];
        let mut right = [0.0f32; 128];
        let mut i = 0;
        while i + 1 < frames.len() {
            let n = ((frames.len() - i) / 2).min(128);
            for k in 0..n {
                left[k] = frames[i + k * 2];
                right[k] = frames[i + k * 2 + 1];
            }
            reverb.process(&mut [&mut left[..n], &mut right[..n]]);
            for k in 0..n {
                frames[i + k * 2] = left[k];
                frames[i + k * 2 + 1] = right[k];
            }
            i += n * 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StorytoldRoom;

    #[test]
    fn silence_stays_near_silence() {
        let mut room = StorytoldRoom::new(48_000.0);
        let mut frames = [0.0f32; 256];
        room.process_interleaved(&mut frames);
        for s in frames {
            assert!(s.abs() < 1.0e-5);
        }
    }

    #[test]
    fn reverb_keeps_a_tail() {
        let mut room = StorytoldRoom::new(48_000.0);
        let mut frames = [0.0f32; 19_200];
        frames[0] = 1.0;
        frames[1] = 1.0;
        room.process_interleaved(&mut frames);
        let mut tail = 0.0f32;
        for s in frames.iter().skip(9_600) {
            tail += s.abs();
            assert!(s.is_finite());
        }
        assert!(tail > 0.01);
    }
}
