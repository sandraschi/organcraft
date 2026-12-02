//! Plays a scheduled piece on the organ from its own thread.
//!
//! The player presses and releases keys through a [`KeySink`] (the engine's [`KeyHandle`] in the
//! app). Two voices that land on the same key of the same manual are counted, so the key only
//! lifts when both have let go. Stop releases every key the player is holding and nothing else,
//! so a person playing along keeps their notes.

use crate::engine::KeyHandle;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Something that can press and release organ keys.
pub trait KeySink: Send + 'static {
    fn key(&self, manual: usize, note: u8, down: bool);
}

impl KeySink for KeyHandle {
    fn key(&self, manual: usize, note: u8, down: bool) {
        KeyHandle::key(self, manual, note, down);
    }
}

/// One event: time in microseconds from the start, manual index, MIDI key, pressed.
pub type Event = (u64, usize, u8, bool);

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct PlayerStatus {
    pub playing: bool,
    pub paused: bool,
    pub title: String,
    pub position_s: f64,
    pub duration_s: f64,
    pub tempo: f32,
    pub keys_held: usize,
}

struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    /// Tempo factor as f32 bits (1.0 = as written).
    tempo: AtomicU32,
    status: Mutex<PlayerStatus>,
}

fn lock(m: &Mutex<PlayerStatus>) -> MutexGuard<'_, PlayerStatus> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Player {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                stop: AtomicBool::new(false),
                paused: AtomicBool::new(false),
                tempo: AtomicU32::new(1.0f32.to_bits()),
                status: Mutex::new(PlayerStatus {
                    tempo: 1.0,
                    ..PlayerStatus::default()
                }),
            }),
            thread: None,
        }
    }

    /// Start playing, stopping whatever was playing first.
    pub fn play<S: KeySink>(&mut self, sink: S, title: &str, events: Vec<Event>, duration_us: u64) {
        self.stop();
        self.shared.stop.store(false, Ordering::SeqCst);
        self.shared.paused.store(false, Ordering::SeqCst);
        {
            let mut s = lock(&self.shared.status);
            s.playing = true;
            s.paused = false;
            s.title = title.to_owned();
            s.position_s = 0.0;
            s.duration_s = duration_us as f64 / 1e6;
            s.keys_held = 0;
        }
        let shared = Arc::clone(&self.shared);
        self.thread = Some(std::thread::spawn(move || {
            run(&shared, &sink, &events, duration_us)
        }));
    }

    /// Stop and release every key the player holds. Waits for the thread.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let mut s = lock(&self.shared.status);
        s.playing = false;
        s.paused = false;
        s.keys_held = 0;
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::SeqCst);
        lock(&self.shared.status).paused = paused;
    }

    /// Tempo factor, clamped to 0.25 to 3.0.
    pub fn set_tempo(&self, factor: f32) {
        let f = if factor.is_finite() {
            factor.clamp(0.25, 3.0)
        } else {
            1.0
        };
        self.shared.tempo.store(f.to_bits(), Ordering::SeqCst);
        lock(&self.shared.status).tempo = f;
    }

    pub fn status(&self) -> PlayerStatus {
        lock(&self.shared.status).clone()
    }

    pub fn is_playing(&self) -> bool {
        lock(&self.shared.status).playing
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run<S: KeySink>(shared: &Shared, sink: &S, events: &[Event], duration_us: u64) {
    let mut held: HashMap<(usize, u8), u32> = HashMap::new();
    // Piece time advances with the wall clock times the tempo, and not while paused.
    let mut piece_us: f64 = 0.0;
    let mut last = Instant::now();
    let mut next = 0usize;
    let mut last_report = Instant::now();
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64() * 1e6;
        last = now;
        if !shared.paused.load(Ordering::SeqCst) {
            piece_us += dt * f64::from(f32::from_bits(shared.tempo.load(Ordering::SeqCst)));
        }
        while next < events.len() && (events[next].0 as f64) <= piece_us {
            let (_, m, k, on) = events[next];
            let count = held.entry((m, k)).or_insert(0);
            if on {
                *count += 1;
                if *count == 1 {
                    sink.key(m, k, true);
                }
            } else if *count > 0 {
                *count -= 1;
                if *count == 0 {
                    sink.key(m, k, false);
                }
            }
            next += 1;
        }
        if now.duration_since(last_report) >= Duration::from_millis(50) || next >= events.len() {
            let mut s = lock(&shared.status);
            s.position_s = piece_us.min(duration_us as f64) / 1e6;
            s.keys_held = held.values().filter(|c| **c > 0).count();
            last_report = now;
        }
        if next >= events.len() && piece_us >= duration_us as f64 {
            break;
        }
        // Sleep most of the way to the next event, then check often: about 1 ms jitter.
        let wait_us = events
            .get(next)
            .map_or(2_000.0, |e| (e.0 as f64 - piece_us).max(0.0));
        if wait_us > 3_000.0 {
            std::thread::sleep(Duration::from_millis(2));
        } else if wait_us > 300.0 {
            std::thread::sleep(Duration::from_micros(200));
        } else {
            std::thread::yield_now();
        }
    }
    for ((m, k), c) in &held {
        if *c > 0 {
            sink.key(*m, *k, false);
        }
    }
    let mut s = lock(&shared.status);
    s.playing = false;
    s.paused = false;
    s.keys_held = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<(usize, u8, bool)>>>);

    impl KeySink for Recorder {
        fn key(&self, manual: usize, note: u8, down: bool) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((manual, note, down));
        }
    }

    fn wait_done(p: &Player) {
        let t = Instant::now();
        while p.is_playing() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn shared_keys_are_counted_and_the_piece_finishes() {
        let rec = Recorder::default();
        let mut p = Player::new();
        p.set_tempo(2.0);
        // Two voices on the same key: one press, one release, at the last release.
        let ev = vec![
            (0, 1, 60, true),
            (10_000, 1, 60, true),
            (20_000, 1, 60, false),
            (40_000, 1, 60, false),
            (40_000, 0, 36, true),
            (60_000, 0, 36, false),
        ];
        p.play(rec.clone(), "test", ev, 60_000);
        wait_done(&p);
        let got = rec.0.lock().unwrap().clone();
        assert_eq!(
            got,
            vec![(1, 60, true), (1, 60, false), (0, 36, true), (0, 36, false)]
        );
        assert!(!p.is_playing());
    }

    #[test]
    fn stop_releases_only_what_the_player_holds() {
        let rec = Recorder::default();
        let mut p = Player::new();
        let ev = vec![(0, 1, 64, true), (5_000_000, 1, 64, false)];
        p.play(rec.clone(), "long", ev, 5_000_000);
        let t = Instant::now();
        while rec.0.lock().unwrap().is_empty() && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(2));
        }
        p.stop();
        assert_eq!(
            rec.0.lock().unwrap().clone(),
            vec![(1, 64, true), (1, 64, false)]
        );
        assert_eq!(p.status().keys_held, 0);
    }
}
