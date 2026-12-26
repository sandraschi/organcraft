//! Pieces written to WAV files (`play.render`) on a worker thread, for the Save as WAV button
//! and for the control port.

use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui;
use organcraft_core::control::ControlRequest;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// A file being written.
pub(crate) struct Export {
    title: String,
    task: Task<Value>,
    /// Who asked over the control port; `None` for the button.
    asked: Option<ControlRequest>,
}

/// Where the button writes: `Music\OrganCraft` in the user's folder.
pub(crate) fn default_dir() -> PathBuf {
    organcraft_core::starter::home()
        .unwrap_or_else(std::env::temp_dir)
        .join("Music")
        .join("OrganCraft")
}

/// `title.wav` in `dir`, or `title (2).wav` and so on when that is taken.
fn free_name(dir: &Path, title: &str) -> PathBuf {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_,.()'".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let clean = if clean.is_empty() { "piece" } else { clean };
    let mut path = dir.join(format!("{clean}.wav"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{clean} ({n}).wav"));
        n += 1;
    }
    path
}

fn start(
    app: &mut OrganCraftApp,
    ctx: &egui::Context,
    params: &Value,
) -> Result<(String, Task<Value>), String> {
    let job = app.session.render_job(params).map_err(|e| e.to_string())?;
    let title = job.title.clone();
    let task = Task::spawn(ctx, move || job.run().map_err(|e| e.to_string()));
    Ok((title, task))
}

/// The Save as WAV button: the piece with the registration and tempo chosen on the Music page.
pub(crate) fn save_entry(app: &mut OrganCraftApp, ctx: &egui::Context, id: u64, title: &str) {
    if app.exports.iter().any(|e| e.asked.is_none()) {
        app.music.message = Some("A WAV file is already being written.".into());
        return;
    }
    let dir = app.music.export_dir.clone();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        app.error = Some(format!("Could not create {}: {e}", dir.display()));
        return;
    }
    let params = json!({
        "id": id,
        "out": free_name(&dir, title),
        "preset": app.music.preset,
        "tempo": app.music.tempo,
    });
    match start(app, ctx, &params) {
        Ok((title, task)) => {
            app.music.message = Some(format!("Writing {title} to a WAV file..."));
            app.exports.push(Export {
                title,
                task,
                asked: None,
            });
        }
        Err(e) => app.error = Some(e),
    }
}

/// `play.render` from the control port: answered when the file is there, without stalling the
/// window.
pub(crate) fn for_agent(app: &mut OrganCraftApp, ctx: &egui::Context, request: ControlRequest) {
    match start(app, ctx, &request.params) {
        Ok((title, task)) => app.exports.push(Export {
            title,
            task,
            asked: Some(request),
        }),
        Err(e) => request.answer(Err(e)),
    }
}

/// Called every frame: report the files that are finished.
pub(crate) fn poll(app: &mut OrganCraftApp) {
    let mut waiting = Vec::new();
    for e in std::mem::take(&mut app.exports) {
        match (e.task.poll(), e.asked) {
            (None, asked) => waiting.push(Export { asked, ..e }),
            (Some(result), Some(request)) => request.answer(result),
            (Some(Ok(v)), None) => {
                let path = v["file"].as_str().unwrap_or_default();
                app.music.message = Some(format!("Saved {path}"));
            }
            (Some(Err(why)), None) => {
                app.music.message = Some(format!("{} was not saved: {why}", e.title));
            }
        }
    }
    app.exports = waiting;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::app_harness;
    use crate::Page;
    use egui_kittest::kittest::Queryable;
    use organcraft_core::control::{listen, ControlClient};
    use std::time::{Duration, Instant};

    fn folder(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("organcraft-export-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_title_becomes_a_new_file_name() {
        let dir = folder("names");
        let first = free_name(&dir, r"..\Air: on/the G string?");
        assert_eq!(first.parent(), Some(dir.as_path()));
        std::fs::write(&first, "x").unwrap();
        let second = free_name(&dir, r"..\Air: on/the G string?");
        assert_ne!(first, second);
        assert_eq!(second.parent(), Some(dir.as_path()));
        assert!(free_name(&dir, " .. ").ends_with("piece.wav"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_button_on_a_piece_writes_a_wav_file_without_an_organ() {
        let dir = folder("button");
        let midi = dir.join("tune.mid");
        let bytes = organcraft_core::melodies::to_midi_bytes("bach_motif", None).unwrap();
        std::fs::write(&midi, bytes).unwrap();
        let mut h = app_harness();
        let app = h.state_mut();
        app.session = organcraft_core::bus::Session::new().with_library_dir(dir.join("library"));
        app.exec("midi.import", &json!({ "path": midi })).unwrap();
        app.music.export_dir = dir.join("out");
        app.page = Page::Music;
        h.run();
        h.get_by_label("Save as WAV").click();
        let started = Instant::now();
        while !h
            .state()
            .music
            .message
            .as_deref()
            .is_some_and(|m| m.starts_with("Saved"))
        {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{:?} {:?}",
                h.state().music.message,
                h.state().error
            );
            std::thread::sleep(Duration::from_millis(20));
            h.step();
        }
        let files: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().collect();
        assert_eq!(files.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_control_port_gets_its_answer_when_the_file_is_there() {
        let dir = folder("port");
        let out = dir.join("motif.wav");
        let (port, queue) = listen(0, || {}).unwrap();
        let mut h = app_harness();
        h.state_mut().control = Some((port, queue));
        let params = json!({ "melody": "bach_motif", "out": out });
        let client = std::thread::spawn(move || {
            ControlClient::connect(port)
                .unwrap()
                .execute("play.render", &params)
        });
        while !client.is_finished() {
            h.step();
            std::thread::sleep(Duration::from_millis(10));
        }
        let answer = client.join().unwrap().unwrap();
        assert_eq!(answer["instrument"], "tonewheel");
        assert!(out.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
