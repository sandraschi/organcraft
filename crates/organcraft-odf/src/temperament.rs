//! Historical temperaments, built from their definitions (chains of fifths or just ratios)
//! instead of hand-typed cent tables, so every number is derivable and tested.

use serde::{Deserialize, Serialize};

const PURE_FIFTH: f64 = 701.955_000_865_387_4;
/// Pythagorean comma: twelve pure fifths minus seven octaves.
const PYTH_COMMA: f64 = 23.460_010_384_649_0;
/// Syntonic comma (81/80).
const SYNT_COMMA: f64 = 21.506_289_596_714_7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Temperament {
    Equal,
    Pythagorean,
    QuarterCommaMeantone,
    WerckmeisterIII,
    Vallotti,
    FiveLimitJust,
}

impl Temperament {
    pub const ALL: [Temperament; 6] = [
        Temperament::Equal,
        Temperament::Pythagorean,
        Temperament::QuarterCommaMeantone,
        Temperament::WerckmeisterIII,
        Temperament::Vallotti,
        Temperament::FiveLimitJust,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        let n: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match n.as_str() {
            "equal" | "et" => Some(Self::Equal),
            "pythagorean" => Some(Self::Pythagorean),
            "meantone" | "quartercommameantone" => Some(Self::QuarterCommaMeantone),
            "werckmeister" | "werckmeisteriii" | "werckmeister3" => Some(Self::WerckmeisterIII),
            "vallotti" => Some(Self::Vallotti),
            "just" | "fivelimitjust" | "5limitjust" => Some(Self::FiveLimitJust),
            _ => None,
        }
    }
}

/// Pitch classes reached by going up in fifths from C: G D A E B F# C# G# D# A# F.
const UP: [usize; 11] = [7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
/// Pitch classes reached by going down in fifths from C: F Bb Eb.
const DOWN: [usize; 3] = [5, 10, 3];

fn from_fifths(up: &[f64], down: &[f64]) -> [f64; 12] {
    let mut c = [0.0f64; 12];
    let mut acc = 0.0;
    for (i, f) in up.iter().enumerate() {
        acc += f;
        c[UP[i]] = acc.rem_euclid(1200.0);
    }
    acc = 0.0;
    for (i, f) in down.iter().enumerate() {
        acc -= f;
        c[DOWN[i]] = acc.rem_euclid(1200.0);
    }
    c
}

/// Cents above C for each of the twelve pitch classes (C = 0).
pub fn cents_above_c(t: Temperament) -> [f64; 12] {
    match t {
        Temperament::Equal => {
            let mut c = [0.0; 12];
            for (i, v) in c.iter_mut().enumerate() {
                *v = 100.0 * i as f64;
            }
            c
        }
        // Chain Eb..G#, all fifths pure, wolf between G# and Eb.
        Temperament::Pythagorean => from_fifths(&[PURE_FIFTH; 8], &[PURE_FIFTH; 3]),
        // Same chain, every fifth narrowed by a quarter of the syntonic comma.
        Temperament::QuarterCommaMeantone => {
            let f = PURE_FIFTH - SYNT_COMMA / 4.0;
            from_fifths(&[f; 8], &[f; 3])
        }
        // C-G, G-D, D-A and B-F# narrowed by a quarter Pythagorean comma, the rest pure.
        Temperament::WerckmeisterIII => {
            let t = PURE_FIFTH - PYTH_COMMA / 4.0;
            let p = PURE_FIFTH;
            from_fifths(&[t, t, t, p, p, t, p, p, p, p, p], &[])
        }
        // F-C-G-D-A-E-B narrowed by a sixth Pythagorean comma, the rest pure
        // (the F-C fifth closes the circle and comes out tempered by construction).
        Temperament::Vallotti => {
            let t = PURE_FIFTH - PYTH_COMMA / 6.0;
            let p = PURE_FIFTH;
            from_fifths(&[t, t, t, t, t, p, p, p, p, p, p], &[])
        }
        Temperament::FiveLimitJust => {
            let r: [(f64, f64); 12] = [
                (1.0, 1.0),
                (16.0, 15.0),
                (9.0, 8.0),
                (6.0, 5.0),
                (5.0, 4.0),
                (4.0, 3.0),
                (45.0, 32.0),
                (3.0, 2.0),
                (8.0, 5.0),
                (5.0, 3.0),
                (9.0, 5.0),
                (15.0, 8.0),
            ];
            let mut c = [0.0; 12];
            for (i, (n, d)) in r.iter().enumerate() {
                c[i] = 1200.0 * (n / d).log2();
            }
            c
        }
    }
}

/// Deviation from equal temperament per pitch class, in cents, with C as the reference.
pub fn offsets_cents(t: Temperament) -> [f64; 12] {
    let mut c = cents_above_c(t);
    for (i, v) in c.iter_mut().enumerate() {
        *v -= 100.0 * i as f64;
    }
    c
}

/// Frequency of a MIDI note with A4 (MIDI 69) fixed at `a4_hz`.
pub fn frequency_hz(t: Temperament, a4_hz: f64, midi_note: u8) -> f64 {
    let c = cents_above_c(t);
    let n = i32::from(midi_note);
    let abs = 1200.0 * f64::from(n.div_euclid(12)) + c[n.rem_euclid(12) as usize];
    let a4 = 1200.0 * 5.0 + c[9];
    a4_hz * ((abs - a4) / 1200.0).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    #[test]
    fn werckmeister_iii_matches_its_definition() {
        let c = cents_above_c(Temperament::WerckmeisterIII);
        let want = [
            0.0, 90.225, 192.18, 294.135, 390.225, 498.045, 588.27, 696.09, 792.18, 888.27, 996.09,
            1092.18,
        ];
        for i in 0..12 {
            assert!(
                close(c[i], want[i], 0.01),
                "pitch class {i}: {} vs {}",
                c[i],
                want[i]
            );
        }
    }

    #[test]
    fn vallotti_circle_closes_with_a_tempered_f_c_fifth() {
        let c = cents_above_c(Temperament::Vallotti);
        assert!(close(1200.0 - c[5], PURE_FIFTH - PYTH_COMMA / 6.0, 0.001));
        assert!(close(c[7], 698.045, 0.01));
    }

    #[test]
    fn meantone_has_pure_major_thirds_and_just_has_pure_fifths() {
        let m = cents_above_c(Temperament::QuarterCommaMeantone);
        assert!(close(m[4], 386.314, 0.01));
        let j = frequency_hz(Temperament::FiveLimitJust, 440.0, 67)
            / frequency_hz(Temperament::FiveLimitJust, 440.0, 60);
        assert!(close(j, 1.5, 1e-9));
    }

    #[test]
    fn equal_temperament_reference_pitches() {
        assert!(close(
            frequency_hz(Temperament::Equal, 440.0, 69),
            440.0,
            1e-9
        ));
        assert!(close(
            frequency_hz(Temperament::Equal, 440.0, 60),
            261.6256,
            0.001
        ));
        assert!(close(
            frequency_hz(Temperament::WerckmeisterIII, 415.0, 69),
            415.0,
            1e-9
        ));
        assert_eq!(
            Temperament::from_name("Werckmeister III"),
            Some(Temperament::WerckmeisterIII)
        );
    }
}
