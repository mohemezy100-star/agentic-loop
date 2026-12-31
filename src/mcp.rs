//! MCP server over stdio: host helper functions as MCP tools.
//!
//! Usage: `agentic-loop mcp` speaks newline-delimited JSON-RPC 2.0
//! on stdin/stdout: `initialize`, `tools/list`, `tools/call`, and
//! `ping`. Stdout carries protocol messages only; logs go to stderr.
//! Tools delegate to `host_cli` (same workspace confinement, named
//! errors, no network or API keys). The host provides model and
//! execution; these tools only compute layer functions.

use std::io::{Read, Write};
use std::path::Path;

use crate::json::{self, Value};

// ============================ SETTINGS ============================
// Protocol version offered when the client does not name one.
pub const PROTOCOL_VERSION: &str = "2024-11-05";
// Server identity reported in the initialize handshake.
pub const SERVER_NAME: &str = "agentic-loop";
// ==================================================================

fn text(value: &str) -> Value {
    Value::String(value.to_string())
}
fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// MCP tool name -> host_cli command. One table, no duplicated logic.
const TOOLS: [(&str, &str, &str); 14] = [
    (
        "agentic_compress",
        "compress",
        "Compress text to a token budget",
    ),
    (
        "agentic_context",
        "context",
        "Pack context items by priority",
    ),
    ("agentic_skeleton", "skeleton", "Extract a code skeleton"),
    ("agentic_index", "index", "Index files and find symbols"),
    ("agentic_rag", "rag", "BM25 search over supplied files"),
    ("agentic_prompt", "prompt", "Build a quality-gated prompt"),
    (
        "agentic_memory_store",
        "memory-store",
        "Store a memory record",
    ),
    (
        "agentic_memory_recall",
        "memory-recall",
        "Recall memory records",
    ),
    ("agentic_tool_output", "tool-output", "Compress tool output"),
    (
        "agentic_state_write",
        "state-write",
        "Write compressed state",
    ),
    (
        "agentic_plan",
        "plan",
        "Validate plan: goal plus steps with action and gate",
    ),
    (
        "agentic_gate",
        "gate",
        "Validate gate verdict with evidence",
    ),
    (
        "agentic_handoff",
        "handoff",
        "Handoff only on gate pass, next must match persisted",
    ),
    (
        "agentic_state_read",
        "state",
        "Read STATE.md and next steps",
    ),
];

fn schema(properties: Vec<(&str, &str)>, required: &[&str]) -> Value {
    obj(vec![
        ("type", text("object")),
        (
            "properties",
            Value::Object(
                properties
                    .into_iter()
                    .map(|(name, kind)| (name.to_string(), obj(vec![("type", text(kind))])))
                    .collect(),
            ),
        ),
        (
            "required",
            Value::Array(required.iter().map(|name| text(name)).collect()),
        ),
        ("additionalProperties", Value::Bool(false)),
    ])
}

fn tool_schema(command: &str) -> Value {
    match command {
        "compress" => schema(
            vec![("text", "string"), ("budget_tokens", "number")],
            &["text"],
        ),
        "context" => schema(
            vec![("items", "array"), ("budget_tokens", "number")],
            &["items"],
        ),
        "skeleton" => schema(vec![("source", "string"), ("path", "string")], &[]),
        "index" => schema(
            vec![("files", "array"), ("paths", "array"), ("symbol", "string")],
            &[],
        ),
        "rag" => schema(
            vec![("query", "string"), ("files", "array"), ("paths", "array")],
            &["query"],
        ),
        "prompt" => schema(
            vec![
                ("task", "string"),
                ("input", "string"),
                ("output", "string"),
                ("gate", "string"),
                ("context", "string"),
            ],
            &["task", "input", "output", "gate"],
        ),
        "memory-store" => schema(vec![("text", "string"), ("tags", "array")], &["text"]),
        "memory-recall" => schema(vec![("query", "string")], &["query"]),
        "state" => schema(vec![], &[]),
        "tool-output" => schema(vec![("text", "string")], &["text"]),
        "state-write" => schema(vec![("text", "string")], &["text"]),
        "plan" => schema(
            vec![("goal", "string"), ("steps", "array")],
            &["goal", "steps"],
        ),
        "gate" => schema(
            vec![
                ("schema_version", "integer"),
                ("goal", "string"),
                ("steps", "array"),
                ("verdict", "string"),
                ("evidence", "array"),
                ("reason", "string"),
                ("next_action", "string"),
            ],
            &["schema_version", "goal", "steps", "verdict", "evidence"],
        ),
        "handoff" => schema(
            vec![
                ("goal", "string"),
                ("steps", "array"),
                ("verdict", "string"),
                ("next", "string"),
            ],
            &["goal", "steps", "verdict", "next"],
        ),
        _ => schema(vec![], &[]),
    }
}

fn tools_list() -> Value {
    obj(vec![(
        "tools",
        Value::Array(
            TOOLS
                .iter()
                .map(|(name, command, description)| {
                    obj(vec![
                        ("name", text(name)),
                        ("description", text(description)),
                        ("inputSchema", tool_schema(command)),
                    ])
                })
                .collect(),
        ),
    )])
}

fn result(id: Value, value: Value) -> String {
    let body = obj(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("result", value),
    ]);
    json::stringify(&body).unwrap_or_else(|_| "{}".into())
}

fn error(id: Value, code: i64, message: &str) -> String {
    let body = obj(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        (
            "error",
            obj(vec![
                ("code", Value::Number(code as f64)),
                ("message", text(message)),
            ]),
        ),
    ]);
    json::stringify(&body).unwrap_or_else(|_| "{}".into())
}

fn call_tool(
    workspace: &Path,
    params: &Value,
    asserted_host: Option<&str>,
) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("missing tool name")?;
    let command = TOOLS
        .iter()
        .find(|(tool, _, _)| *tool == name)
        .map(|(_, command, _)| *command)
        .ok_or_else(|| format!("unknown tool: {name}"))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or(Value::Object(Vec::new()));
    let input = json::stringify(&arguments).map_err(|e| format!("{e}"))?;
    let (code, output) = crate::host_cli::run_with_host(command, workspace, &input, asserted_host);
    Ok(obj(vec![
        (
            "content",
            Value::Array(vec![obj(vec![
                ("type", text("text")),
                ("text", text(&output)),
            ])]),
        ),
        ("isError", Value::Bool(code != 0)),
    ]))
}

/// Handle one newline JSON-RPC message. Notifications (no id)
/// return `None`: stdout stays protocol-only.
pub fn terminal_refusal(stdin_tty: bool, stdout_tty: bool) -> Option<&'static str> {
    if stdin_tty || stdout_tty {
        Some("agentic-loop works only inside an MCP host agent; launch it from your host, not standalone.")
    } else {
        None
    }
}
#[derive(Default)]
pub struct Session {
    pub initialized: bool,
    /// initialize clientInfo name/version, recorded as
    /// asserted_host. Never used for authorization.
    pub asserted_host: Option<String>,
}
pub fn handle_line_session(line: &str, workspace: &Path, session: &mut Session) -> Option<String> {
    let method = json::parse(line)
        .ok()
        .and_then(|v| v.get("method").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    if method == "initialize" {
        let version = json::parse(line)
            .ok()
            .and_then(|v| {
                v.get("params")
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| PROTOCOL_VERSION.to_string());
        session.initialized =
            matches!(version.as_str(), "2024-11-05" | "2025-03-26" | "2025-06-18");
        if session.initialized {
            let info = json::parse(line)
                .ok()
                .and_then(|v| v.get("params").and_then(|p| p.get("clientInfo")).cloned());
            if let Some(info) = info {
                let name = info.get("name").and_then(Value::as_str).unwrap_or("");
                let client_version = info.get("version").and_then(Value::as_str).unwrap_or("");
                if !name.trim().is_empty() {
                    let raw = format!("{name}/{client_version}");
                    session.asserted_host =
                        Some(crate::redact::redact(&raw).chars().take(128).collect());
                }
            }
        }
    } else if !session.initialized && method != "notifications/initialized" {
        let id = json::parse(line)
            .ok()
            .and_then(|v| v.get("id").cloned())
            .unwrap_or(Value::Null);
        return Some(error(id, -32002, "initialize required before tools"));
    }
    handle_line_with_host(line, workspace, session.asserted_host.as_deref())
}
pub fn handle_line(line: &str, workspace: &Path) -> Option<String> {
    handle_line_with_host(line, workspace, None)
}
pub fn handle_line_with_host(
    line: &str,
    workspace: &Path,
    asserted_host: Option<&str>,
) -> Option<String> {
    let request = match json::parse(line) {
        Ok(request) => request,
        Err(_) => return Some(error(Value::Null, -32700, "parse error")),
    };
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request
        .get("params")
        .cloned()
        .unwrap_or(Value::Object(Vec::new()));
    let id = match id {
        Some(id) => id,
        None => {
            eprintln!("mcp notification: {method}");
            return None;
        }
    };
    Some(match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            if !matches!(requested, "2024-11-05" | "2025-03-26" | "2025-06-18") {
                return Some(error(
                    id,
                    -32602,
                    "unsupported protocolVersion; supported: 2024-11-05, 2025-03-26, 2025-06-18",
                ));
            }
            let version = requested;
            result(
                id,
                obj(vec![
                    ("protocolVersion", text(version)),
                    (
                        "capabilities",
                        obj(vec![(
                            "tools",
                            obj(vec![("listChanged", Value::Bool(false))]),
                        )]),
                    ),
                    (
                        "serverInfo",
                        obj(vec![
                            ("name", text(SERVER_NAME)),
                            ("version", text(env!("CARGO_PKG_VERSION"))),
                        ]),
                    ),
                ]),
            )
        }
        "tools/list" => result(id, tools_list()),
        "tools/call" => match call_tool(workspace, &params, asserted_host) {
            Ok(value) => result(id, value),
            Err(message) => error(id, -32602, &message),
        },
        "ping" => result(id, obj(vec![])),
        other => error(id, -32601, &format!("method not found: {other}")),
    })
}

pub const MAX_FRAME_BYTES: usize = crate::host_cli::MAX_INPUT_BYTES;

pub enum Frame {
    Line(String),
    Oversized,
    InvalidUtf8,
    Eof,
}

/// Incremental bounded framing: never buffers past the limit,
/// discards the rest of an oversized line in bounded chunks.
pub fn read_frame<R: Read>(reader: &mut R) -> Frame {
    let mut buf: Vec<u8> = Vec::new();
    let mut oversized = false;
    loop {
        // Byte-wise over the caller BufReader: bounded, no line crossing.
        let mut byte = [0u8; 1];
        match reader.read(&mut byte) {
            Ok(0) => {
                if oversized {
                    return Frame::Oversized;
                }
                if buf.is_empty() {
                    return Frame::Eof;
                }
                return match String::from_utf8(buf) {
                    Ok(line) => Frame::Line(line),
                    Err(_) => Frame::InvalidUtf8,
                };
            }
            Ok(_) => {
                if byte[0] == b'\n' {
                    if oversized {
                        return Frame::Oversized;
                    }
                    return match String::from_utf8(buf) {
                        Ok(line) => Frame::Line(line),
                        Err(_) => Frame::InvalidUtf8,
                    };
                }
                if !oversized {
                    if buf.len() >= MAX_FRAME_BYTES {
                        oversized = true;
                        buf.clear();
                        buf.shrink_to_fit();
                    } else {
                        buf.push(byte[0]);
                    }
                }
            }
            Err(_) => return Frame::Eof,
        }
    }
}

/// Stdio loop. Stdout: protocol only.
pub fn run_stdio(workspace: &Path) -> i32 {
    eprintln!("{SERVER_NAME} mcp server on stdio");
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut stdout = std::io::stdout();
    let mut session = Session::default();
    loop {
        let response = match read_frame(&mut reader) {
            Frame::Eof => break,
            Frame::Oversized => Some(error(
                Value::Null,
                -32600,
                "request exceeds maximum frame size",
            )),
            Frame::InvalidUtf8 => Some(error(Value::Null, -32700, "invalid utf-8")),
            Frame::Line(line) => {
                if line.trim().is_empty() {
                    continue;
                }
                handle_line_session(&line, workspace, &mut session)
            }
        };
        if let Some(response) = response {
            if writeln!(stdout, "{response}").is_err() || stdout.flush().is_err() {
                return 1;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agentic-mcp-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 84 — persistence.\n");
        dir
    }

    #[test]
    fn handshake_list_and_call_pass() {
        let dir = workspace("handshake");
        let init = handle_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
            &dir,
        )
        .expect("init response");
        let parsed = json::parse(&init).expect("protocol json only");
        assert_eq!(
            parsed
                .get("result")
                .and_then(|r| r.get("serverInfo"))
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str),
            Some("agentic-loop")
        );
        assert!(handle_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &dir
        )
        .is_none());
        let list = handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &dir)
            .expect("list response");
        assert!(list.contains("agentic_state_read"), "{list}");
        assert!(list.contains("agentic_compress"), "{list}");
        assert!(list.contains("additionalProperties"), "{list}");
        let call = handle_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agentic_state_read","arguments":{}}}"#,
            &dir,
        )
        .expect("call response");
        assert!(call.contains("84"), "{call}");
        assert!(call.contains("\"isError\":false"), "{call}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_method_and_tool_are_json_rpc_errors() {
        let dir = workspace("errors");
        let out = handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"nope"}"#, &dir)
            .expect("error response");
        assert!(out.contains("-32601"), "{out}");
        let out = handle_line(
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            &dir,
        )
        .expect("error response");
        assert!(out.contains("-32602"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
