//! When `organcraft-mcp mcp` starts, and when it refuses to: the seven checks of craft-contrib
//! RFC-0090, run against the built program.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// (exit was a success, what it answered on stdout) for one `initialize` request.
fn start(args: &[&str]) -> (bool, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_organcraft-mcp"))
        .arg("mcp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ask = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    // A program that refused may be gone already.
    let _ = writeln!(child.stdin.take().unwrap(), "{ask}");
    let out = child.wait_with_output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn an_agent_starts_only_with_both_folders() {
    let base: PathBuf =
        std::env::temp_dir().join(format!("organcraft-start-{}", std::process::id()));
    let (read, write) = (base.join("read"), base.join("write"));
    std::fs::create_dir_all(&read).unwrap();
    std::fs::create_dir_all(&write).unwrap();
    let gone = base.join("gone").display().to_string();
    let (read, write) = (read.display().to_string(), write.display().to_string());
    let (r, w) = ("--automation-read-root", "--automation-write-root");

    for args in [
        &[][..],
        &[r, &read],
        &[w, &write],
        &[r, &gone, w, &write],
        &[r, &read, w, &gone],
    ] {
        let (ok, said) = start(args);
        assert!(!ok && said.is_empty(), "{args:?} started: {said}");
    }
    let (ok, said) = start(&[r, &read, w, &write]);
    let answer: serde_json::Value = serde_json::from_str(said.trim()).unwrap();
    assert!(
        ok && answer["id"] == 1 && answer["result"].is_object(),
        "{said}"
    );

    // A window that says yes to everything but does not hold itself to the folders.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.unwrap();
            for _ in BufReader::new(s.try_clone().unwrap()).lines() {
                let _ = writeln!(s, r#"{{"id":1,"ok":true,"result":{{}}}}"#);
            }
        }
    });
    let (ok, said) = start(&[r, &read, w, &write, "--connect", &port]);
    assert!(!ok && said.is_empty(), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Claude Desktop shows the bundle's own list; it had fallen 60 tools behind.
#[test]
fn the_bundle_lists_every_tool_and_asks_for_the_folders() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../mcpb/manifest.json")).unwrap();
    let listed: Vec<&str> = manifest["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for c in organcraft_core::bus::catalog() {
        let name = c.id.replace('.', "_");
        assert!(listed.contains(&name.as_str()), "{name} is missing");
    }
    let args = manifest["server"]["mcp_config"]["args"].to_string();
    for root in ["--automation-read-root", "--automation-write-root"] {
        assert!(args.contains(root), "{args}");
    }
}
