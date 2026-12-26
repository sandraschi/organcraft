//! The folders an agent may use: `--automation-read-root` and `--automation-write-root`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use organcraft_core::bus::{self, Session};
use organcraft_core::control::{listen, ControlClient};
use organcraft_core::roots::{Roots, FILE_PARAMS};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::slice::from_ref;
use std::time::Duration;

struct Folders {
    base: PathBuf,
    read: PathBuf,
    write: PathBuf,
    outside: PathBuf,
}

fn folders(tag: &str) -> Folders {
    let base = std::env::temp_dir().join(format!("organcraft-roots-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let [read, write, outside] = ["read", "write", "read-other"].map(|n| {
        let d = base.join(n);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.mid"), "x").unwrap();
        d
    });
    Folders {
        base,
        read,
        write,
        outside,
    }
}

fn roots(f: &Folders) -> Roots {
    Roots::new(from_ref(&f.read), from_ref(&f.write)).unwrap()
}

fn import(path: impl AsRef<Path>) -> Value {
    json!({ "path": path.as_ref() })
}

#[test]
fn both_folders_must_be_named_and_be_there() {
    let f = folders("start");
    let there = from_ref(&f.read);
    assert!(Roots::new(&[], &[]).is_err());
    let e = Roots::new(there, &[]).unwrap_err().to_string();
    assert!(e.contains("--automation-write-root"), "{e}");
    let e = Roots::new(&[], there).unwrap_err().to_string();
    assert!(e.contains("--automation-read-root"), "{e}");
    assert!(Roots::new(&[f.base.join("missing")], there).is_err());
    assert!(
        Roots::new(there, &[f.read.join("a.mid")]).is_err(),
        "a file is no folder"
    );
    assert!(Roots::new(there, there).is_ok());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn reading_stays_inside_both_folders_and_writing_inside_the_write_folder() {
    let f = folders("inside");
    let r = roots(&f);
    assert!(r
        .guard("midi.import", &import(f.read.join("a.mid")))
        .is_ok());
    assert!(r
        .guard("midi.import", &import(f.write.join("a.mid")))
        .is_ok());
    for path in [
        f.outside.join("a.mid"),
        f.read.join("..").join("read-other").join("a.mid"),
        f.read.join("..").join("not-there").join("a.mid"),
    ] {
        let e = r.guard("midi.import", &import(&path)).unwrap_err();
        assert!(e.contains("read") && e.contains("a.mid"), "{e}");
        assert!(
            e.contains(f.write.file_name().unwrap().to_str().unwrap()),
            "names the folders: {e}"
        );
    }

    let shot = |p: PathBuf| r.guard("ui.screenshot", &import(p));
    assert!(shot(f.write.join("new.png")).is_ok());
    assert!(shot(f.write.join("new").join("deeper.png")).is_ok());
    assert!(shot(f.read.join("new.png")).unwrap_err().contains("write"));
    assert!(shot(f.outside.join("new.png")).is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_relative_path_belongs_to_the_write_folder() {
    let f = folders("relative");
    let v = roots(&f)
        .guard("ui.screenshot", &json!({ "path": "shot.png" }))
        .unwrap();
    let path = PathBuf::from(v["path"].as_str().unwrap());
    assert_eq!(
        path.parent().unwrap().canonicalize().unwrap(),
        f.write.canonicalize().unwrap()
    );
    let e = roots(&f).guard(
        "ui.screenshot",
        &json!({ "path": "../read-other/shot.png" }),
    );
    assert!(e.is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn network_and_device_paths_are_refused_before_they_are_touched() {
    let f = folders("devices");
    let r = roots(&f);
    let inside = |n: &str| f.write.join(n).display().to_string();
    let mut wrong = vec![
        r"\\server\share\a.mid".to_owned(),
        "//server/share/a.mid".to_owned(),
        r"\\.\pipe\x".to_owned(),
        r"\\?\GLOBALROOT\Device\x".to_owned(),
        r"\??\C:\x".to_owned(),
    ];
    wrong.extend(["NUL", "con.mid", "COM1 .mid", "NUL:x", "lpt9", "CONOUT$"].map(inside));
    if cfg!(windows) {
        wrong.push(inside("a.mid:hidden"));
    }
    for path in wrong {
        assert!(
            r.guard("midi.import", &json!({ "path": path })).is_err(),
            "{path}"
        );
    }
    assert!(r
        .guard("ui.screenshot", &import(inside("console.png")))
        .is_ok());
    let _ = std::fs::remove_dir_all(&f.base);
}

/// A junction needs no special rights on Windows.
#[cfg(windows)]
fn link_folder(at: &Path, to: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(to)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(unix)]
fn link_folder(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

/// The organ lies inside, its samples behind a link lie outside.
#[test]
fn a_link_below_an_organ_or_a_packed_folder_does_not_lead_outside() {
    let f = folders("organlink");
    let r = roots(&f);
    let link = f.read.join("great");
    link_folder(&link, &f.outside);
    let organ = f.read.join("x.organ");
    std::fs::write(&organ, "[Organ]\n[Rank001]\nPipe001=great\\a.mid\n").unwrap();
    let e = r.guard("organ.load", &import(&organ)).unwrap_err();
    assert!(e.contains("outside"), "{e}");
    let out = f.write.join("x.orgue");
    let e = Session::new()
        .execute(
            "capture.package",
            &json!({ "organ_dir": f.read, "organ_file": "x.organ", "out_path": out }),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("great") && !out.exists(), "{e}");
    std::fs::remove_dir(&link)
        .or_else(|_| std::fs::remove_file(&link))
        .unwrap();
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_ledger_does_not_tell_which_files_exist_outside() {
    let f = folders("ledger");
    let r = roots(&f);
    let ledger = f.read.join("set.json");
    let mut session = Session::new();
    let run = |s: &mut Session, id: &str, p: Value| s.execute(id, &p).unwrap();
    run(
        &mut session,
        "sampleset.create",
        json!({ "ledger": ledger, "organ": "Test" }),
    );
    run(
        &mut session,
        "sampleset.add",
        json!({ "ledger": ledger, "rank": "Principal", "first_note": 60, "last_note": 61 }),
    );
    let show = json!({ "ledger": ledger });
    assert!(r.guard("sampleset.show", &show).is_ok());
    run(
        &mut session,
        "sampleset.take",
        json!({ "ledger": ledger, "block": 1, "file": f.outside.join("a.mid") }),
    );
    assert!(r.guard("sampleset.show", &show).is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn markers_are_written_only_in_a_write_folder() {
    let f = folders("markers");
    let r = roots(&f);
    let p = |dir: &Path, write: bool| json!({ "path": dir.join("a.mid"), "midi_note": 60, "write_markers": write });
    assert!(r.guard("capture.analyze_pipe", &p(&f.read, false)).is_ok());
    assert!(r.guard("capture.analyze_pipe", &p(&f.read, true)).is_err());
    assert!(r.guard("capture.analyze_pipe", &p(&f.write, true)).is_ok());
    let _ = std::fs::remove_dir_all(&f.base);
}

/// A hard link is a second name of the same file; its path says nothing about the first one.
#[test]
fn a_file_with_a_second_name_outside_is_refused() {
    let f = folders("hardlink");
    let r = roots(&f);
    for dir in [&f.read, &f.write] {
        let twin = dir.join("twin.mid");
        std::fs::hard_link(f.outside.join("a.mid"), &twin).unwrap();
        let e = r.guard("midi.import", &import(&twin)).unwrap_err();
        assert!(e.contains("hard link"), "{e}");
    }
    let onto = import(f.write.join("twin.mid"));
    assert!(r.guard("ui.screenshot", &onto).is_err());
    assert!(r
        .guard("midi.import", &import(f.read.join("a.mid")))
        .is_ok());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[cfg(windows)]
#[test]
fn a_junction_that_leads_outside_is_refused() {
    let f = folders("junction");
    link_folder(&f.write.join("out"), &f.outside);
    let r = roots(&f);
    assert!(r
        .guard("midi.import", &import(f.write.join("out").join("a.mid")))
        .is_err());
    assert!(r
        .guard(
            "ui.screenshot",
            &import(f.write.join("out").join("new.png"))
        )
        .is_err());
    std::fs::remove_dir(f.write.join("out")).unwrap();
    let _ = std::fs::remove_dir_all(&f.base);
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_outside_is_refused() {
    let f = folders("links");
    std::os::unix::fs::symlink(&f.outside, f.write.join("out")).unwrap();
    std::os::unix::fs::symlink(f.outside.join("gone"), f.write.join("dangling")).unwrap();
    let r = roots(&f);
    assert!(r
        .guard("midi.import", &import(f.write.join("out/a.mid")))
        .is_err());
    assert!(r
        .guard("ui.screenshot", &import(f.write.join("out/new.png")))
        .is_err());
    assert!(r
        .guard("ui.screenshot", &import(f.write.join("dangling")))
        .is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn an_organ_inside_a_package_is_judged_by_the_package() {
    let f = folders("package");
    let r = roots(&f);
    std::fs::write(f.read.join("Set.orgue"), "x").unwrap();
    std::fs::write(f.outside.join("Set.orgue"), "x").unwrap();
    let spec =
        |d: &Path| json!({ "path": format!("{}::Great.organ", d.join("Set.orgue").display()) });
    let v = r.guard("organ.load", &spec(&f.read)).unwrap();
    assert!(
        v["path"].as_str().unwrap().ends_with("::Great.organ"),
        "{v}"
    );
    assert!(r.guard("organ.load", &spec(&f.outside)).is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn an_organ_definition_cannot_lead_to_samples_outside() {
    let f = folders("samples");
    let r = roots(&f);
    let organ = f.read.join("x.organ");
    for (line, fine) in [
        (r"Pipe001=great\c.wav", true),
        ("Comments=", true),
        ("OrganComments=A: B", true),
        ("ChurchAddress=...", true),
        ("churchaddress=...", true),
        ("Comments=.", true),
        (r"Pipe001=..\read-other\c.wav", false),
        (r"Pipe001=C:\Users\c.wav", false),
        ("Pipe001=/etc/c.wav", false),
        ("InfoFilename=../read-other/info.html", false),
        (r"Pipe001=.\C:\Users\c.wav", false),
        ("Pipe001=./C:/Users/c.wav", false),
        ("Pipe001=.//etc/c.wav", false),
        (r"Pipe001=.\\\server\share\c.wav", false),
        ("Pipe001=././../read-other/c.wav", false),
        (r"Pipe001=great\.. \..\read-other\c.wav", false),
        (r"Pipe001=.\great\c.wav", true),
    ] {
        std::fs::write(
            &organ,
            format!("[Organ]\nChurchName=A.. B\n[Rank001]\n{line}\n"),
        )
        .unwrap();
        for id in ["organ.load", "organ.check", "organ.info"] {
            assert_eq!(r.guard(id, &import(&organ)).is_ok(), fine, "{id}: {line}");
        }
        // Only a package has members: a suffix must not hide the file from the check. Windows
        // refuses the name; elsewhere it is the name of another file, which is not there.
        let suffixed = json!({ "path": format!("{}::x", organ.display()) });
        let opened = r.guard("organ.check", &suffixed).and_then(|p| {
            Session::default()
                .execute("organ.check", &p)
                .map_err(|e| e.to_string())
        });
        assert!(opened.is_err(), "{line}");
        if cfg!(windows) {
            assert!(r.guard("organ.load", &suffixed).is_err(), "{line}");
        }
        let p = json!({ "melody": "bach_motif", "organ": organ, "out": f.write.join("x.wav") });
        assert_eq!(
            r.guard("play.render", &p).is_ok(),
            fine,
            "play.render: {line}"
        );
    }
    let pack = |file: &str| json!({ "organ_dir": f.read, "organ_file": file, "out_path": f.write.join("x.orgue") });
    std::fs::write(&organ, "[Organ]\n").unwrap();
    assert!(r.guard("capture.package", &pack("x.organ")).is_ok());
    assert!(r
        .guard("capture.package", &pack("../read-other/a.mid"))
        .is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn what_an_agent_must_not_change_stays_with_the_person() {
    let f = folders("person");
    let r = roots(&f);
    // The key of the chosen provider would go to the new address.
    let p = json!({ "provider": "openai", "model": "m", "base_url": "http://example.com" });
    assert!(r.guard("llm.select", &p).is_err());
    assert!(r
        .guard("llm.select", &json!({ "provider": "openai", "model": "m" }))
        .is_ok());
    // The starter organs go to a folder of their own, which this agent was not given.
    assert!(r
        .guard("organs.install_starter", &json!({ "id": "burea-choir" }))
        .is_err());
    let _ = std::fs::remove_dir_all(&f.base);
}

/// A new command with a file parameter must be added to the table, or an agent gets around it.
#[test]
fn every_parameter_that_names_a_file_is_guarded() {
    let not_files = [
        ("midi.import", "composer"),
        ("llm.select", "base_url"),
        ("capture.package", "organ_file"),
    ];
    for c in bus::catalog() {
        let schema = c.input_schema();
        for (name, p) in schema["properties"].as_object().unwrap() {
            let says = p["description"].as_str().unwrap().to_ascii_lowercase();
            let a_file = p["type"] == "string"
                && ["path", "file", "folder", "director", "wav"]
                    .iter()
                    .any(|w| says.contains(w));
            if a_file && !not_files.contains(&(c.id, name.as_str())) {
                assert!(
                    FILE_PARAMS
                        .iter()
                        .any(|(id, key, _)| *id == c.id && *key == name),
                    "{} {name} is not guarded",
                    c.id
                );
            }
        }
    }
    for (id, key, _) in FILE_PARAMS {
        let spec = bus::find(id).unwrap_or_else(|| panic!("no command {id}"));
        assert!(
            spec.input_schema()["properties"].get(key).is_some(),
            "{id} has no {key}"
        );
    }
}

#[test]
fn a_window_holds_a_connection_to_the_folders_it_named() {
    let f = folders("window");
    let (port, queue) = listen(0, || {}).unwrap();
    let owner = std::thread::spawn(move || {
        let mut ran = Vec::new();
        let mut session = Session::new();
        while let Ok(req) = queue.recv_timeout(Duration::from_secs(2)) {
            ran.push(req.command.clone());
            let result = session.execute(&req.command, &req.params);
            req.answer(result.map_err(|e| e.to_string()));
        }
        ran
    });
    // A request for folders that is refused ends the connection instead of leaving it free.
    {
        use std::io::{BufRead, BufReader, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = write!(
            s,
            "{{\"automation_roots\":{{}}}}\n{{\"command\":\"craft.status\",\"params\":{{}}}}\n"
        );
        let mut first = String::new();
        BufReader::new(s).read_line(&mut first).unwrap();
        assert!(first.contains("\"ok\":false"), "{first}");
    }
    let mut agent = ControlClient::connect(port).unwrap();
    agent.confine(&roots(&f)).unwrap();
    let e = agent
        .execute("sample.inspect", &import(f.outside.join("a.mid")))
        .unwrap_err();
    assert!(e.contains("outside"), "{e}");
    // The folders of a connection cannot be changed afterwards.
    let all = Roots::new(from_ref(&f.base), from_ref(&f.base)).unwrap();
    assert!(agent.confine(&all).is_err());
    assert!(agent
        .execute("sample.inspect", &import(f.outside.join("a.mid")))
        .is_err());
    assert!(agent.execute("craft.health", &json!({})).is_ok());
    // Another connection, a person's own script or SpeechCraft, is as free as before.
    let mut person = ControlClient::connect(port).unwrap();
    let e = person
        .execute("sample.inspect", &import(f.outside.join("a.mid")))
        .unwrap_err();
    assert!(!e.contains("outside"), "{e}");
    drop((agent, person));
    assert_eq!(owner.join().unwrap(), ["craft.health", "sample.inspect"]);
    let _ = std::fs::remove_dir_all(&f.base);
}

/// An older window, or another program on the port, that says "ok" without naming the folders.
#[test]
fn a_window_that_does_not_confirm_the_folders_is_refused() {
    use std::io::{BufRead, BufReader, Write};
    let f = folders("stub");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stub = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(s.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let _ = writeln!(s, "{{\"ok\":true,\"result\":{{}}}}");
    });
    let mut agent = ControlClient::connect(port).unwrap();
    let e = agent.confine(&roots(&f)).unwrap_err().to_string();
    assert!(e.contains("folders"), "{e}");
    stub.join().unwrap();
    let _ = std::fs::remove_dir_all(&f.base);
}
