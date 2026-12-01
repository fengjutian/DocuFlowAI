//! A host for the checks: it speaks the protocol and does nothing else.
//!
//! The editor's checks must not depend on Node being installed, nor on a real
//! extension: this program is a host the way a fake adapter is a debug
//! adapter — the protocol is what is being checked.
//!
//! Two arguments change what it does, and both are for a check that has to see
//! the editor handle a host that misbehaves:
//!
//! * `--die` — the host exits before it says anything;
//! * `--bad-line` — the host writes a line that is not a message first.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--die") {
        return;
    }
    let say = |message: Value| {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{message}");
        let _ = out.flush();
    };
    if arguments.iter().any(|argument| argument == "--bad-line") {
        say(json!("this is not a message"));
    }
    say(json!({
        "jsonrpc": "2.0",
        "method": "log",
        "params": { "level": "info", "message": "fake host ready" },
    }));

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            say(json!({
                "jsonrpc": "2.0",
                "id": 0,
                "error": { "code": -32700, "message": "the editor sent something that is not JSON" },
            }));
            continue;
        };
        let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let answer = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "ok": true, "name": "fake" },
            }),
            "activate" => {
                // The fake host has no extension to load: it says that it is
                // awake, and that the extension brought no commands of its
                // own. The editor's own side is what is being checked.
                let extension = message
                    .get("params")
                    .and_then(|params| params.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "ok": true, "extension": extension, "commands": [] },
                })
            }
            "executeCommand" => {
                let command = message
                    .get("params")
                    .and_then(|params| params.get("command"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "ran": command },
                })
            }
            "shutdown" => {
                say(json!({ "jsonrpc": "2.0", "id": id, "result": { "ok": true } }));
                return;
            }
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("no such method: {other}") },
            }),
        };
        say(answer);
    }
}
