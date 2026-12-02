//! Work that must not stall the window (downloads, model lists, chat requests) runs on a thread;
//! the page polls its `Task` every frame.

use eframe::egui;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

pub(crate) struct Task<T>(Receiver<Result<T, String>>);

impl<T: Send + 'static> Task<T> {
    pub(crate) fn spawn(
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("organcraft-task".into())
            .spawn(move || {
                let _ = tx.send(work());
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            let (tx, rx) = channel();
            let _ = tx.send(Err(format!("could not start a worker: {e}")));
            return Self(rx);
        }
        Self(rx)
    }

    /// The result once it is there. A worker that died counts as an error.
    pub(crate) fn poll(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("the worker stopped without a result".into()))
            }
        }
    }
}
