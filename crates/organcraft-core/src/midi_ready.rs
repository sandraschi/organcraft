//! Whether the system's MIDI answers at all.
//!
//! Windows waits without a limit for its MIDI service. When that service does not start, the
//! first question about MIDI never returns, and the window would never open.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How long the first question may take.
const PATIENCE: Duration = Duration::from_secs(4);

/// What the port list and errors say while there is no answer.
pub(crate) const NO_ANSWER: &str =
    "the system's MIDI service does not answer; MIDI keyboards work once it does";

/// One question, asked on a thread of its own that may never come back.
struct Question {
    answer: Mutex<Option<Receiver<()>>>,
    answered: AtomicBool,
}

impl Question {
    const fn new() -> Self {
        Self {
            answer: Mutex::new(None),
            answered: AtomicBool::new(false),
        }
    }

    /// True once `ask` has returned. Only the first call waits, `patience` at most.
    fn answered(&self, patience: Duration, ask: impl FnOnce() + Send + 'static) -> bool {
        if self.answered.load(Ordering::Acquire) {
            return true;
        }
        let mut answer = self.answer.lock().unwrap_or_else(PoisonError::into_inner);
        let wait = if answer.is_none() {
            patience
        } else {
            Duration::ZERO
        };
        let waiting = answer.get_or_insert_with(|| {
            let (tx, rx) = channel();
            // Without a thread the sender is dropped, which counts as an answer below.
            let _ = std::thread::Builder::new()
                .name("midi-question".into())
                .spawn(move || {
                    ask();
                    let _ = tx.send(());
                });
            rx
        });
        let done = waiting.recv_timeout(wait) != Err(RecvTimeoutError::Timeout);
        self.answered.store(done, Ordering::Release);
        done
    }
}

/// Ask this before any other question about MIDI.
pub(crate) fn midi_answers() -> bool {
    static MIDI: Question = Question::new();
    MIDI.answered(PATIENCE, || {
        if let Ok(probe) = midir::MidiInput::new("organcraft-question") {
            let _ = probe.port_count();
        }
        if let Ok(probe) = midir::MidiOutput::new("organcraft-question") {
            let _ = probe.port_count();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_silent_midi_system_is_noticed_and_a_late_answer_too() {
        let question = Question::new();
        let (release, held) = channel::<()>();
        let ask = move || {
            let _ = held.recv();
        };
        assert!(!question.answered(Duration::from_millis(50), ask));
        // Nobody waits a second time, however patient they are.
        let again = Instant::now();
        assert!(!question.answered(Duration::from_secs(60), || {}));
        assert!(again.elapsed() < Duration::from_secs(30));
        release.send(()).unwrap();
        let started = Instant::now();
        while !question.answered(Duration::ZERO, || {}) {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
