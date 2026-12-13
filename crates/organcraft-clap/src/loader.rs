//! Decoding a sample set on a worker thread, so neither the host's main thread (its window,
//! project loading) nor the audio thread waits the 30 s a big set takes.
//!
//! [`Loader::start`] decodes on its own thread and calls `notify` when done; the plug-in asks
//! the host for a main-thread callback there and installs the set with [`Loader::take`]. A newer
//! request supersedes an older one: the older result is dropped, never installed. In offline
//! rendering, `process` waits with [`Loader::wait`] so a bounce never starts with the wrong
//! instrument.

#![forbid(unsafe_code)]

use organcraft_core::engine::{LoadProgress, LoadedOrgan};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// Every loader thread this library started: `clap_entry.deinit` joins them, so no thread is
/// still running code of this library when the host unloads it.
static THREADS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// Join every loader thread (they stop early once cancelled). Called from `clap_entry.deinit`,
/// after the host has destroyed every instance (which cancels their decodes).
pub(crate) fn join_all() {
    let handles = std::mem::take(&mut *THREADS.lock().unwrap_or_else(PoisonError::into_inner));
    for h in handles {
        let _ = h.join();
    }
}

/// Why a set is decoded: it decides what happens when it fails or while it decodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The project's saved set (state or `activate`): silence while it decodes, and its path
    /// stays in the state when it is missing, so the project keeps it.
    Project,
    /// Picked in the editor: the current organ keeps playing until the new one is ready.
    Editor,
}

/// A finished decode.
pub(crate) struct Finished {
    pub path: PathBuf,
    pub rate: u32,
    pub origin: Origin,
    pub result: Result<LoadedOrgan, String>,
}

#[derive(Default)]
struct Inner {
    generation: u64,
    alive: bool,
    loading: Option<(PathBuf, Origin)>,
    /// The rate of the decode in flight.
    loading_rate: u32,
    done: Option<Finished>,
    /// The decode in flight, to cancel it when it is superseded or the plug-in goes away.
    progress: Option<Arc<LoadProgress>>,
    /// Why the last install failed, for the editor (which must not take the engine's lock).
    error: Option<String>,
}

impl Inner {
    /// Stop the decode in flight (it ends early and its result is dropped).
    fn stop(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = None;
        self.done = None;
        if let Some(p) = self.progress.take() {
            p.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
struct Shared {
    inner: Mutex<Inner>,
    ready: Condvar,
}

/// One plug-in instance's background loader (cheap to clone; clones share it).
#[derive(Clone)]
pub(crate) struct Loader {
    shared: Arc<Shared>,
}

impl Default for Loader {
    fn default() -> Self {
        let shared = Arc::new(Shared::default());
        lock(&shared.inner).alive = true;
        Self { shared }
    }
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Loader {
    /// Decode `path` at `rate` on a new thread; `notify` runs on that thread when the result
    /// is ready (not when it was superseded, nor after [`Self::shutdown`]).
    ///
    /// Does nothing after [`Self::shutdown`], when the same set is already decoding at that
    /// rate (a host activating twice, or loading the same state again, keeps the progress), or
    /// when a project request meets a set the user picked in the editor (the user's pick
    /// wins; a rate change is caught when it is installed).
    pub fn start(
        &self,
        path: PathBuf,
        rate: u32,
        origin: Origin,
        notify: impl FnOnce() + Send + 'static,
    ) {
        let progress = Arc::new(LoadProgress::default());
        let generation = {
            let mut inner = lock(&self.shared.inner);
            if !inner.alive {
                return;
            }
            if let Some((busy, busy_origin)) = &inner.loading {
                let same = *busy == path && inner.loading_rate == rate;
                if same || (origin == Origin::Project && *busy_origin == Origin::Editor) {
                    return;
                }
            }
            inner.stop();
            inner.loading_rate = rate;
            inner.loading = Some((path.clone(), origin));
            inner.progress = Some(Arc::clone(&progress));
            inner.generation
        };
        let shared = Arc::clone(&self.shared);
        let job_path = path.clone();
        let spawned = std::thread::Builder::new()
            .name("organcraft-load".into())
            .spawn(move || {
                let result =
                    organcraft_core::engine::load_organ_with_progress(&job_path, rate, &progress)
                        .map_err(|e| e.to_string());
                Self::deliver(&shared, generation, job_path, rate, origin, result, notify);
            });
        if let Ok(h) = spawned {
            let mut threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
            // Forget threads that have ended (joining them is immediate), keep the rest.
            let (ended, running): (Vec<_>, Vec<_>) = std::mem::take(&mut *threads)
                .into_iter()
                .partition(JoinHandle::is_finished);
            *threads = running;
            threads.push(h);
            drop(threads);
            for h in ended {
                let _ = h.join();
            }
        } else if let Err(e) = spawned {
            // No thread: report the failure the same way as a failed decode (without notify,
            // which went with the closure; the caller sees it at the next `take`).
            let mut inner = lock(&self.shared.inner);
            if inner.generation == generation {
                inner.loading = None;
                inner.done = Some(Finished {
                    path,
                    rate,
                    origin,
                    result: Err(format!("could not start the loading thread: {e}")),
                });
                self.shared.ready.notify_all();
            }
        }
    }

    fn deliver(
        shared: &Shared,
        generation: u64,
        path: PathBuf,
        rate: u32,
        origin: Origin,
        result: Result<LoadedOrgan, String>,
        notify: impl FnOnce(),
    ) {
        let mut inner = lock(&shared.inner);
        if inner.generation != generation || !inner.alive {
            return;
        }
        inner.loading = None;
        inner.progress = None;
        inner.done = Some(Finished {
            path,
            rate,
            origin,
            result,
        });
        shared.ready.notify_all();
        // Under the lock, so `shutdown` (which takes it) cannot finish between the check above
        // and this call: after `shutdown` returns, no callback reaches the host.
        notify();
    }

    /// The finished decode, if one is waiting to be installed.
    pub fn take(&self) -> Option<Finished> {
        lock(&self.shared.inner).done.take()
    }

    /// The set being decoded now and why.
    pub fn loading(&self) -> Option<(PathBuf, Origin)> {
        lock(&self.shared.inner).loading.clone()
    }

    /// Remember why the last install failed (`None` once a set is in).
    pub fn set_error(&self, error: Option<String>) {
        lock(&self.shared.inner).error = error;
    }

    /// Why the last install failed, if it did.
    pub fn error(&self) -> Option<String> {
        lock(&self.shared.inner).error.clone()
    }

    /// Whether a decode is in flight (no allocation: callable from `process`).
    pub fn is_loading(&self) -> bool {
        lock(&self.shared.inner).loading.is_some()
    }

    /// Forget any decode in flight: its result will be dropped.
    pub fn cancel(&self) {
        lock(&self.shared.inner).stop();
        self.shared.ready.notify_all();
    }

    /// Block until no decode is in flight (or `timeout` passes). For offline rendering only.
    pub fn wait(&self, timeout: Duration) {
        let inner = lock(&self.shared.inner);
        drop(
            self.shared
                .ready
                .wait_timeout_while(inner, timeout, |i| i.loading.is_some()),
        );
    }

    /// The plug-in is going away: no result is delivered and no callback is made after this.
    pub fn shutdown(&self) {
        let mut inner = lock(&self.shared.inner);
        inner.alive = false;
        inner.stop();
        drop(inner);
        self.shared.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_missing_file_fails_and_notifies() {
        let l = Loader::default();
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        l.start(
            PathBuf::from("no/such/set.organ"),
            48_000,
            Origin::Project,
            move || {
                c.fetch_add(1, Ordering::SeqCst);
            },
        );
        l.wait(Duration::from_secs(10));
        let f = l.take().expect("a result");
        assert!(f.result.is_err());
        assert_eq!(f.origin, Origin::Project);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(l.loading().is_none());
    }

    #[test]
    fn a_newer_request_supersedes_and_shutdown_silences() {
        let l = Loader::default();
        let calls = Arc::new(AtomicUsize::new(0));
        for name in ["a.organ", "b.organ"] {
            let c = Arc::clone(&calls);
            l.start(PathBuf::from(name), 48_000, Origin::Editor, move || {
                c.fetch_add(1, Ordering::SeqCst);
            });
        }
        l.wait(Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(200));
        let f = l.take().expect("the newer result");
        assert_eq!(f.path, PathBuf::from("b.organ"));
        // The older one may have finished before the newer started; it is never what is taken.
        let before = calls.load(Ordering::SeqCst);
        assert!((1..=2).contains(&before));
        l.shutdown();
        let c = Arc::clone(&calls);
        l.start(
            PathBuf::from("c.organ"),
            48_000,
            Origin::Editor,
            move || {
                c.fetch_add(1, Ordering::SeqCst);
            },
        );
        std::thread::sleep(Duration::from_millis(300));
        assert!(l.take().is_none());
        assert_eq!(calls.load(Ordering::SeqCst), before);
    }
}
