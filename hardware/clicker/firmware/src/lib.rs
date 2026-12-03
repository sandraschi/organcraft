//! Hardware-free logic of the key clicker firmware: the line protocol, the map from key index to
//! carriage position, and the step timing for smooth starts and stops. Tested on the host with
//! `cargo test --lib --target <your host triple>`; `main.rs` drives the pins with it.

#![no_std]
#![forbid(unsafe_code)]

/// Most keys the position table holds (61 covers a 5-octave manual).
pub const MAX_KEYS: usize = 64;
/// Longest position the carriage may be sent to, in 0.01 mm from the end-stop (1 m).
pub const X_LIMIT: i32 = 100_000;
/// Widest octave accepted, in 0.01 mm.
pub const OCTAVE_LIMIT: i32 = 30_000;

/// One command from the host, one ASCII line each. `P`, `R` and `A` are the protocol that
/// OrganCraft's capture session already speaks (`organcraft-capture::PlungerHat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// `P<n>`: move to key n (counted from the first key) and press it.
    Press(u8),
    /// `R<n>`: release key n.
    Release(u8),
    /// `A`: release whatever is down.
    ReleaseAll,
    /// `H`: home the cranks (top dead centre) and the carriage (end-stop).
    Home,
    /// `O <x0> <octave> <pc>`: key 0 at x0 (0.01 mm from home), octave width (0.01 mm),
    /// pitch class of key 0 (0 = C). Rebuilds the whole table.
    Layout { x0: i32, octave: i32, pc: u8 },
    /// `X<n> <x>`: set key n's carriage position (0.01 mm) after teaching it by eye.
    Teach(u8, i32),
    /// `G <x>`: move the carriage to x (0.01 mm) without pressing.
    Go(i32),
    /// `?`: report the state.
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Unknown,
    BadNumber,
    OutOfRange,
}

fn number(s: &str) -> Result<i32, ParseError> {
    s.trim().parse::<i32>().map_err(|_| ParseError::BadNumber)
}

fn position(s: &str) -> Result<i32, ParseError> {
    let x = number(s)?;
    if (0..=X_LIMIT).contains(&x) {
        Ok(x)
    } else {
        Err(ParseError::OutOfRange)
    }
}

fn key(s: &str) -> Result<u8, ParseError> {
    let n = number(s)?;
    if (0..MAX_KEYS as i32).contains(&n) {
        Ok(n as u8)
    } else {
        Err(ParseError::OutOfRange)
    }
}

/// Parse one line (without its newline). Leading and trailing spaces are ignored.
pub fn parse(line: &str) -> Result<Command, ParseError> {
    let line = line.trim();
    let mut chars = line.chars();
    let Some(head) = chars.next() else {
        return Err(ParseError::Empty);
    };
    let rest = chars.as_str().trim();
    match head.to_ascii_uppercase() {
        'P' => Ok(Command::Press(key(rest)?)),
        'R' => Ok(Command::Release(key(rest)?)),
        'A' if rest.is_empty() => Ok(Command::ReleaseAll),
        'H' if rest.is_empty() => Ok(Command::Home),
        '?' if rest.is_empty() => Ok(Command::Status),
        'G' => Ok(Command::Go(position(rest)?)),
        'X' => {
            let mut it = rest.split_whitespace();
            let n = key(it.next().ok_or(ParseError::BadNumber)?)?;
            let x = position(it.next().ok_or(ParseError::BadNumber)?)?;
            Ok(Command::Teach(n, x))
        }
        'O' => {
            let mut it = rest.split_whitespace();
            let x0 = position(it.next().ok_or(ParseError::BadNumber)?)?;
            let octave = number(it.next().ok_or(ParseError::BadNumber)?)?;
            let pc = number(it.next().unwrap_or("0"))?;
            if !(1..=OCTAVE_LIMIT).contains(&octave) || !(0..12).contains(&pc) {
                return Err(ParseError::OutOfRange);
            }
            Ok(Command::Layout {
                x0,
                octave,
                pc: pc as u8,
            })
        }
        _ => Err(ParseError::Unknown),
    }
}

const SHARP: [bool; 12] = [
    false, true, false, true, false, false, true, false, true, false, true, false,
];

/// Where each key is along the carriage axis, and whether the sharp module presses it.
#[derive(Debug, Clone)]
pub struct KeyMap {
    pub x: [i32; MAX_KEYS],
    pub first_pc: u8,
}

impl KeyMap {
    /// Naturals on an even pitch (octave / 7), each sharp half way between its neighbours.
    /// Real manuals group the sharps a little; teach the ones that miss with `X<n> <x>`.
    pub fn layout(x0: i32, octave: i32, first_pc: u8) -> Self {
        let mut x = [0i32; MAX_KEYS];
        // Work in 1/7 of a hundredth of a millimetre so that the pitch stays exact.
        let pitch7 = i64::from(octave); // natural pitch * 7
        let mut nat: i64 = 0;
        for (i, slot) in x.iter_mut().enumerate() {
            let pc = (usize::from(first_pc) + i) % 12;
            let pos7 = if SHARP[pc] {
                nat * pitch7 - pitch7 / 2
            } else {
                let p = nat * pitch7;
                nat += 1;
                p
            };
            *slot = x0 + (pos7 / 7) as i32;
        }
        // Key 0 is a natural only if first_pc is one; a sharp first key sits half a pitch left,
        // so shift everything so that key 0 is exactly at x0.
        let shift = x0 - x[0];
        for slot in x.iter_mut() {
            *slot += shift;
        }
        Self { x, first_pc }
    }

    pub fn is_sharp(&self, key: u8) -> bool {
        SHARP[(usize::from(self.first_pc) + usize::from(key)) % 12]
    }
}

/// Step intervals for a trapezoidal move (D. Austin, "Generate stepper-motor speed profiles in
/// real time", 2005): integer-only, so no floating point is needed on the RP2040. The interval is
/// kept in 1/256 us so that the small corrections near cruise speed do not round away.
#[derive(Debug, Clone)]
pub struct Ramp {
    total: u32,
    done: u32,
    accel_steps: u32,
    c: u64,
    c_min: u64,
    n: u32,
}

const FP: u32 = 8;

impl Ramp {
    /// `c0`: first interval (us), `c_min`: cruise interval (us), `accel_steps`: most steps spent
    /// accelerating. Short moves accelerate for half the way and decelerate for the other half.
    pub fn new(total: u32, c0: u32, c_min: u32, accel_steps: u32) -> Self {
        Self {
            total,
            done: 0,
            accel_steps: accel_steps.min(total / 2).max(1),
            c: u64::from(c0.max(c_min)) << FP,
            c_min: u64::from(c_min) << FP,
            n: 0,
        }
    }
}

impl Iterator for Ramp {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.done >= self.total {
            return None;
        }
        let interval = (self.c >> FP) as u32;
        self.done += 1;
        let left = self.total - self.done;
        if left < self.n {
            // Decelerate: run the recurrence backwards, one step per remaining step.
            let n = u64::from(self.n.max(1));
            self.c += (2 * self.c) / (4 * n - 1);
            self.n -= 1;
        } else if self.n < self.accel_steps && self.c > self.c_min {
            self.n += 1;
            let n = u64::from(self.n);
            self.c = (self.c - (2 * self.c) / (4 * n + 1)).max(self.c_min);
        }
        Some(interval)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    #[test]
    fn parses_the_capture_protocol_and_the_setup_commands() {
        assert_eq!(parse("P0"), Ok(Command::Press(0)));
        assert_eq!(parse(" r12 "), Ok(Command::Release(12)));
        assert_eq!(parse("A"), Ok(Command::ReleaseAll));
        assert_eq!(parse("H"), Ok(Command::Home));
        assert_eq!(parse("?"), Ok(Command::Status));
        assert_eq!(parse("G 12345"), Ok(Command::Go(12345)));
        assert_eq!(parse("X3 4100"), Ok(Command::Teach(3, 4100)));
        assert_eq!(
            parse("O 3000 16400 0"),
            Ok(Command::Layout {
                x0: 3000,
                octave: 16400,
                pc: 0
            })
        );
        assert_eq!(
            parse("O 3000 16400"),
            Ok(Command::Layout {
                x0: 3000,
                octave: 16400,
                pc: 0
            })
        );
        assert_eq!(parse(""), Err(ParseError::Empty));
        assert_eq!(parse("Q"), Err(ParseError::Unknown));
        assert_eq!(parse("P64"), Err(ParseError::OutOfRange));
        assert_eq!(parse("Px"), Err(ParseError::BadNumber));
        assert_eq!(parse("A1"), Err(ParseError::Unknown));
        assert_eq!(parse("O 0 -5"), Err(ParseError::OutOfRange));
        assert_eq!(parse("G -1"), Err(ParseError::OutOfRange));
        assert_eq!(parse("G 100001"), Err(ParseError::OutOfRange));
        assert_eq!(parse("X3 2000000"), Err(ParseError::OutOfRange));
        assert_eq!(parse("O 0 30001"), Err(ParseError::OutOfRange));
        assert_eq!(parse("G 99999999999"), Err(ParseError::BadNumber));
    }

    #[test]
    fn layout_spaces_naturals_evenly_and_puts_sharps_between() {
        let m = KeyMap::layout(3000, 16400, 0); // 164 mm octave: natural pitch 23.43 mm
        assert_eq!(m.x[0], 3000); // C
        assert_eq!(m.x[2] - m.x[0], 2342); // D, one natural pitch (integer mm/100)
        assert_eq!(m.x[1], 3000 + 1171); // C#, half way
        assert_eq!(m.x[12] - m.x[0], 16400); // c one octave up
        assert!(m.is_sharp(1) && !m.is_sharp(4) && m.is_sharp(10) && !m.is_sharp(11));
        let a = KeyMap::layout(1000, 16400, 9); // starting on A
        assert_eq!(a.x[0], 1000);
        assert!(a.is_sharp(1)); // A#
        assert!(!a.is_sharp(3)); // C
        let s = KeyMap::layout(1000, 16400, 1); // starting on a sharp
        assert_eq!(s.x[0], 1000);
        assert!(s.x[1] > s.x[0]);
    }

    #[test]
    fn ramp_is_symmetric_reaches_cruise_and_counts_every_step() {
        let r: Vec<u32> = Ramp::new(2000, 1500, 100, 300).collect();
        assert_eq!(r.len(), 2000);
        assert_eq!(*r.iter().min().unwrap(), 100);
        assert!(r[0] > r[100] && r[100] > r[299]);
        assert!(r[1999] > r[1700]);
        let short: Vec<u32> = Ramp::new(10, 1500, 100, 300).collect();
        assert_eq!(short.len(), 10);
        assert!(short.iter().all(|&c| c >= 100));
        assert_eq!(Ramp::new(0, 1500, 100, 300).count(), 0);
    }
}
