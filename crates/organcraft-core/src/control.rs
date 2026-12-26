//! The live plane: a control channel into a running OrganCraft window.
//!
//! The app starts [`listen`] when launched with `--control PORT`. A client (the CLI or the MCP
//! server with `--connect PORT`) sends one JSON line per command, `{"command": id, "params":
//! {...}}`, and gets one JSON line back, `{"ok": true, "result": ...}` or `{"ok": false,
//! "error": "..."}`. The listener binds to 127.0.0.1 only and is off unless asked for.
//!
//! An MCP client first sends `{"automation_roots": {"read": [dir], "write": [dir]}}`. The app
//! confirms the folders and from then on refuses files outside them on that connection.
//!
//! The listener never touches the engine. It hands each request to the thread that owns the
//! session (the window's frame loop) over a channel and waits for the answer, so commands from
//! an agent and clicks from the person go through the same `Session::execute`.

use crate::roots::Roots;
use crate::CoreError;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// The control port registered for OrganCraft in the fleet port list.
pub const DEFAULT_PORT: u16 = 14134;

/// How long a client waits for the window to answer one command.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// The same for commands that work through a whole piece.
const LONG_ANSWER_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Longest request line. The largest real one is the plan of a whole organ (`capture.build_odf`).
const MAX_LINE: u64 = 16 << 20;
/// Connections served at the same time; more are turned away.
const MAX_CLIENTS: usize = 64;

fn answer_timeout(command: &str) -> Duration {
    if command == "play.render" {
        LONG_ANSWER_TIMEOUT
    } else {
        ANSWER_TIMEOUT
    }
}

/// One command waiting for the session owner to run it.
pub struct ControlRequest {
    pub command: String,
    pub params: Value,
    reply: Sender<Result<Value, String>>,
}

impl ControlRequest {
    pub fn answer(self, result: Result<Value, String>) {
        // The client may have gone away; that is its business.
        let _ = self.reply.send(result);
    }
}

/// Hand one command to the session owner and wait for its answer.
fn ask_owner(
    command: &str,
    params: Value,
    queue: &Sender<ControlRequest>,
    wake: &(dyn Fn() + Send + Sync),
) -> Result<Value, String> {
    let (tx, rx) = mpsc::channel();
    let request = ControlRequest {
        command: command.to_string(),
        params,
        reply: tx,
    };
    if queue.send(request).is_err() {
        return Err("the app is shutting down".to_string());
    }
    wake();
    rx.recv_timeout(answer_timeout(command))
        .unwrap_or_else(|_| Err("the app did not answer in time".to_string()))
}

fn serve_client(
    stream: TcpStream,
    queue: &Sender<ControlRequest>,
    wake: &(dyn Fn() + Send + Sync),
) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut out = stream;
    // An agent names its folders first; from then on this connection is held to them.
    let mut roots: Option<Roots> = None;
    let mut reader = BufReader::new(read_half);
    loop {
        let mut line = String::new();
        match reader.by_ref().take(MAX_LINE).read_line(&mut line) {
            Ok(1..) => {}
            _ => break,
        }
        if line.len() as u64 == MAX_LINE && !line.ends_with('\n') {
            let _ = writeln!(
                out,
                "{}",
                json!({ "ok": false, "error": "the request is too long" })
            );
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<Value>(&line);
        // Whoever talks something else (a browser talks HTTP) gets no second line read.
        let mut hang_up = parsed.is_err();
        let answer = match parsed {
            Err(e) => Err(format!("request is not JSON: {e}")),
            Ok(msg) if msg.get("automation_roots").is_some() => {
                if roots.is_some() {
                    Err("the folders of this connection are already set".to_string())
                } else {
                    let asked = Roots::from_json(&msg["automation_roots"]);
                    // Whoever asked for limits must not go on without them.
                    hang_up = asked.is_err();
                    asked
                        .map(|r| json!({ "automation_roots": roots.insert(r).to_json() }))
                        .map_err(|e| e.to_string())
                }
            }
            Ok(msg) => match msg.get("command").and_then(Value::as_str) {
                None => Err("request needs a \"command\" string".to_string()),
                Some(command) => {
                    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                    match &roots {
                        Some(r) => r.guard(command, &params),
                        None => Ok(params),
                    }
                    .and_then(|params| ask_owner(command, params, queue, wake))
                }
            },
        };
        let reply = match answer {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() || hang_up {
            break;
        }
    }
}

/// Start listening on 127.0.0.1:`port` (0 picks a free port). Returns the port actually bound
/// and the queue of requests; the session owner must drain the queue and answer each one.
/// `wake` is called whenever a request is queued, so a sleeping frame loop can be woken.
pub fn listen(
    port: u16,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<(u16, Receiver<ControlRequest>), CoreError> {
    listen_until(port, wake, Arc::new(AtomicBool::new(false)))
}

/// Stops a listener started with [`listen_closable`].
pub struct ControlCloser {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl ControlCloser {
    /// Stop accepting connections and free the port. Connections already open stay until
    /// their client hangs up; once the request queue is dropped they get an error answer.
    pub fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // The accept loop waits in `accept`; one local connection wakes it to see the flag.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_millis(500),
        );
    }
}

/// Like [`listen`], but the port can be closed again with the returned [`ControlCloser`]
/// (the window opens one just for a voice conversation and closes it at the end).
pub fn listen_closable(
    port: u16,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<(u16, Receiver<ControlRequest>, ControlCloser), CoreError> {
    let stop = Arc::new(AtomicBool::new(false));
    let (bound, queue) = listen_until(port, wake, Arc::clone(&stop))?;
    Ok((bound, queue, ControlCloser { port: bound, stop }))
}

fn listen_until(
    port: u16,
    wake: impl Fn() + Send + Sync + 'static,
    stop: Arc<AtomicBool>,
) -> Result<(u16, Receiver<ControlRequest>), CoreError> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
    let bound = listener.local_addr()?.port();
    let (tx, rx) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
    std::thread::Builder::new()
        .name("organcraft-control".into())
        .spawn(move || {
            // Every running client holds a copy.
            let slots = Arc::new(());
            for stream in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                if Arc::strong_count(&slots) > MAX_CLIENTS {
                    let _ = writeln!(
                        stream,
                        "{}",
                        json!({ "ok": false, "error": "too many connections" })
                    );
                    // Closing with an unread request would reset the connection, and the client
                    // would lose the answer.
                    let _ = stream.shutdown(Shutdown::Write);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                    let _ = stream.read(&mut [0; 4096]);
                    continue;
                }
                let (tx, wake, slot) = (tx.clone(), Arc::clone(&wake), Arc::clone(&slots));
                let _ = std::thread::Builder::new()
                    .name("organcraft-control-client".into())
                    .spawn(move || {
                        let _slot = slot;
                        serve_client(stream, &tx, wake.as_ref());
                    });
            }
        })?;
    Ok((bound, rx))
}

/// A connection to a running app's control port.
pub struct ControlClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    port: u16,
}

impl ControlClient {
    /// Connect once. No app on the port is an error, not a retry loop.
    pub fn connect(port: u16) -> Result<Self, CoreError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| {
            CoreError::Control(format!(
                "can't reach the OrganCraft app at {addr}: {e} (start it with organcraft --control {port})"
            ))
        })?;
        Ok(Self {
            reader: BufReader::new(stream.try_clone()?),
            writer: stream,
            port,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Hold this connection to an agent's folders. An app that does not confirm exactly these
    /// folders is an error: it would open any file it is told to.
    pub fn confine(&mut self, roots: &Roots) -> Result<(), CoreError> {
        let want = roots.to_json();
        let answer = self
            .request(&json!({ "automation_roots": want }), ANSWER_TIMEOUT)
            .map_err(CoreError::Control)?;
        if answer["automation_roots"] == want {
            Ok(())
        } else {
            Err(CoreError::Control(format!(
                "the program on port {} did not confirm the folders an agent may use; update OrganCraft",
                self.port
            )))
        }
    }

    /// Run one command in the app. An error from the command comes back as `Err(message)`.
    pub fn execute(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        self.request(
            &json!({ "command": command, "params": params }),
            answer_timeout(command),
        )
    }

    fn request(&mut self, message: &Value, patience: Duration) -> Result<Value, String> {
        let lost =
            |e: std::io::Error| format!("lost the OrganCraft app on port {}: {e}", self.port);
        self.writer
            .set_read_timeout(Some(patience + Duration::from_secs(5)))
            .map_err(lost)?;
        // In one piece: an app that refuses the connection reads only once.
        self.writer
            .write_all(format!("{message}\n").as_bytes())
            .and_then(|()| self.writer.flush())
            .map_err(lost)?;
        let mut line = String::new();
        if self.reader.read_line(&mut line).map_err(lost)? == 0 {
            return Err(format!(
                "the OrganCraft app on port {} closed the connection",
                self.port
            ));
        }
        let reply: Value = serde_json::from_str(&line)
            .map_err(|e| format!("the app sent a reply that is not JSON: {e}"))?;
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(reply.get("result").cloned().unwrap_or(Value::Null))
        } else {
            Err(reply
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("the app reported an error without a message")
                .to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Session;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn a_client_drives_a_session_owned_by_another_thread() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let w = Arc::clone(&wakes);
        let (port, queue) = listen(0, move || {
            w.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
        // Stands in for the window's frame loop: owns the session, answers three requests.
        let owner = std::thread::spawn(move || {
            let mut session = Session::new();
            for _ in 0..3 {
                let req = queue.recv_timeout(Duration::from_secs(10)).unwrap();
                let result = session
                    .execute(&req.command, &req.params)
                    .map_err(|e| e.to_string());
                req.answer(result);
            }
        });
        let mut client = ControlClient::connect(port).unwrap();
        assert_eq!(
            client.execute("craft.health", &json!({})).unwrap()["ok"],
            true
        );
        let plan = client
            .execute(
                "capture.plan",
                &json!({ "first_note": 60, "last_note": 62 }),
            )
            .unwrap();
        assert_eq!(plan["notes"], 3);
        let err = client
            .execute("stop.set", &json!({ "index": 0, "on": true }))
            .unwrap_err();
        assert!(err.contains("organ.load"), "{err}");
        owner.join().unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn no_app_on_the_port_fails_fast_and_says_how_to_start_it() {
        // Bind then drop, so the port is very likely free.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let Err(e) = ControlClient::connect(port) else {
            panic!("connected to a port nobody listens on");
        };
        assert!(e.to_string().contains("--control"), "{e}");
    }

    #[test]
    fn a_closable_listener_frees_its_port_when_closed() {
        let (port, _queue, closer) = listen_closable(0, || {}).unwrap();
        assert!(ControlClient::connect(port).is_ok());
        closer.close();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while ControlClient::connect(port).is_ok() {
            assert!(
                std::time::Instant::now() < deadline,
                "port {port} still open"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn malformed_requests_get_an_error_line_not_a_hang() {
        let (port, _queue) = listen(0, || {}).unwrap();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        writeln!(s, "{{\"params\":{{}}}}").unwrap();
        writeln!(s, "not json").unwrap();
        let mut r = BufReader::new(s);
        for _ in 0..2 {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(v["ok"], false);
        }
    }

    /// Without a limit one endless line fills the memory of the window.
    #[test]
    fn an_endless_line_ends_the_connection() {
        let (port, _queue) = listen(0, || {}).unwrap();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
        let part = vec![b' '; 1 << 20];
        let cut_off = (0..64).any(|_| s.write_all(&part).is_err());
        assert!(cut_off, "64 MB without a line end were taken");
    }

    #[test]
    fn a_client_over_the_limit_is_told_so() {
        let (port, _queue) = listen(0, || {}).unwrap();
        let all: Vec<_> = (0..MAX_CLIENTS)
            .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap())
            .collect();
        for _ in 0..5 {
            let mut late = ControlClient::connect(port).unwrap();
            let e = late.execute("craft.health", &json!({})).unwrap_err();
            assert!(e.contains("too many connections"), "{e}");
        }
        drop(all);
    }

    /// Any web page can make the browser send a request to a local port, with a body the page
    /// chose. Its first line is not JSON, so the connection ends before the body is read.
    #[test]
    fn a_web_request_cannot_carry_a_command() {
        let (port, queue) = listen(0, || {}).unwrap();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = "{\"command\":\"engine.panic\",\"params\":{}}\n";
        let _ = write!(
            s,
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        assert!(
            queue.recv_timeout(Duration::from_millis(700)).is_err(),
            "the body of a web request ran as a command"
        );
    }
}
