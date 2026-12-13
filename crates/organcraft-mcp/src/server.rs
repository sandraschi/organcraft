//! MCP stdio server: newline-delimited JSON-RPC 2.0 on stdin and stdout, logs on stderr only.
//! The tool list is the command catalog, one tool per command: `stop.set` is the tool
//! `stop_set`. Nothing here knows about organs; it only carries calls to an executor, which is
//! either an in-process session (headless) or a running app's control port (live).

use organcraft_core::bus::catalog;
use organcraft_core::skills;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

/// Protocol revision answered when the client does not name one.
const DEFAULT_PROTOCOL: &str = "2024-11-05";

/// Runs one catalog command and returns its result or an error message.
pub type Exec<'a> = dyn FnMut(&str, &Value) -> Result<Value, String> + 'a;

pub fn tool_name(id: &str) -> String {
    id.replace('.', "_")
}

fn tools() -> Value {
    Value::Array(
        catalog()
            .iter()
            .map(|c| {
                json!({
                    "name": tool_name(c.id),
                    "description": c.label,
                    "inputSchema": c.input_schema(),
                    "annotations": {
                        "readOnlyHint": c.read_only(),
                        "destructiveHint": c.id == "midi.delete",
                        "openWorldHint": matches!(c.id, "music.refresh" | "music.download" | "demo.play" | "organs.install_starter"),
                    },
                })
            })
            .collect(),
    )
}

fn resources() -> Value {
    Value::Array(
        skills::all()
            .iter()
            .map(|s| {
                json!({
                    "uri": s.uri,
                    "name": s.name,
                    "description": s.description,
                    "mimeType": "text/markdown",
                })
            })
            .collect(),
    )
}

/// `resources/read`: the skill text, or the error code MCP uses for an unknown resource.
fn read_resource(params: &Value) -> Result<Value, Value> {
    let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
    skills::name_from_uri(uri)
        .and_then(skills::get)
        .map(|s| json!({ "contents": [{ "uri": s.uri, "mimeType": "text/markdown", "text": s.text }] }))
        .ok_or_else(|| json!({ "code": -32002, "message": format!("resource not found: {uri}"), "data": { "uri": uri } }))
}

fn call(exec: &mut Exec, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty);
    let outcome = match catalog().iter().find(|c| tool_name(c.id) == name) {
        Some(spec) => exec(spec.id, args),
        None => Err(format!("unknown tool '{name}'")),
    };
    match outcome {
        Ok(v) => json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()) }],
            "structuredContent": if v.is_object() { v } else { json!({ "result": v }) },
            "isError": false,
        }),
        Err(e) => json!({
            "content": [{ "type": "text", "text": json!({ "success": false, "error": e }).to_string() }],
            "isError": true,
        }),
    }
}

/// Answer one message. Notifications (no id) get no answer.
pub fn handle(exec: &mut Exec, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let empty = json!({});
    let params = msg.get("params").unwrap_or(&empty);
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(DEFAULT_PROTOCOL),
            "capabilities": { "tools": {}, "resources": {} },
            "serverInfo": { "name": "organcraft", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => call(exec, params),
        "resources/list" => json!({ "resources": resources() }),
        "resources/templates/list" => json!({ "resourceTemplates": [] }),
        "resources/read" => match read_resource(params) {
            Ok(v) => v,
            Err(error) => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": error })),
        },
        other => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {other}") },
            }))
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serve until stdin closes. Returns the number of messages answered.
pub fn serve(
    input: impl BufRead,
    mut output: impl Write,
    exec: &mut Exec,
    plane: &str,
) -> std::io::Result<u64> {
    let mut answered = 0u64;
    eprintln!(
        "organcraft-mcp: MCP stdio server ready ({} tools, {plane})",
        catalog().len()
    );
    for line in input.lines() {
        let line = line?;
        let trimmed = line.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(trimmed) {
            Ok(msg) => handle(exec, &msg),
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("parse error: {e}") },
            })),
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?;
            answered += 1;
        }
    }
    Ok(answered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use organcraft_core::bus::Session;

    fn rpc(session: &mut Session, method: &str, params: Value) -> Value {
        handle(
            &mut |id, p| session.execute(id, p).map_err(|e| e.to_string()),
            &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
        )
        .unwrap()
    }

    #[test]
    fn initialize_lists_one_tool_per_command_and_ignores_notifications() {
        let mut s = Session::new();
        let init = rpc(
            &mut s,
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
        );
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            rpc(&mut s, "initialize", json!({}))["result"]["protocolVersion"],
            DEFAULT_PROTOCOL
        );
        let list = rpc(&mut s, "tools/list", json!({}));
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), catalog().len());
        assert!(tools.iter().any(|t| t["name"] == "organ_load"));
        assert!(tools
            .iter()
            .all(|t| !t["name"].as_str().unwrap().contains('.')));
        assert!(handle(
            &mut |_, _| Ok(Value::Null),
            &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
        )
        .is_none());
        assert_eq!(rpc(&mut s, "nope", json!({}))["error"]["code"], -32601);
    }

    #[test]
    fn tool_calls_return_results_and_honest_errors() {
        let mut s = Session::new();
        let ok = rpc(
            &mut s,
            "tools/call",
            json!({ "name": "craft_health", "arguments": {} }),
        );
        assert_eq!(ok["result"]["isError"], false);
        assert_eq!(ok["result"]["structuredContent"]["ok"], true);
        let no_organ = rpc(
            &mut s,
            "tools/call",
            json!({ "name": "key_play", "arguments": { "manual": 0, "note": 60 } }),
        );
        assert_eq!(no_organ["result"]["isError"], true);
        assert!(no_organ["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("organ.load"));
        let unknown = rpc(&mut s, "tools/call", json!({ "name": "make_coffee" }));
        assert_eq!(unknown["result"]["isError"], true);
    }

    #[test]
    fn skills_are_resources_and_tools_carry_safety_hints() {
        let mut s = Session::new();
        let init = rpc(&mut s, "initialize", json!({}));
        assert!(init["result"]["capabilities"]["resources"].is_object());
        let list = rpc(&mut s, "resources/list", json!({}));
        let res = list["result"]["resources"].as_array().unwrap();
        assert_eq!(res.len(), organcraft_core::skills::all().len());
        assert!(res
            .iter()
            .all(|r| r["uri"].as_str().unwrap().starts_with("skill://")));
        let read = rpc(
            &mut s,
            "resources/read",
            json!({ "uri": "skill://organcraft-registration/SKILL.md" }),
        );
        assert!(read["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("plenum"));
        let missing = rpc(
            &mut s,
            "resources/read",
            json!({ "uri": "skill://nope/SKILL.md" }),
        );
        assert_eq!(missing["error"]["code"], -32002);
        let tools = rpc(&mut s, "tools/list", json!({}));
        let by_name = |n: &str| {
            tools["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == n)
                .cloned()
                .unwrap()
        };
        assert_eq!(
            by_name("organcraft_skill_read")["annotations"]["readOnlyHint"],
            true
        );
        assert_eq!(
            by_name("midi_delete")["annotations"]["destructiveHint"],
            true
        );
        assert_eq!(by_name("stop_set")["annotations"]["readOnlyHint"], false);
    }

    #[test]
    fn serve_speaks_one_json_line_per_request() {
        let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\nnot json\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
        let mut out = Vec::new();
        assert_eq!(
            serve(&input[..], &mut out, &mut |_, _| Ok(Value::Null), "test").unwrap(),
            2
        );
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["error"]["code"], -32700);
    }
}
