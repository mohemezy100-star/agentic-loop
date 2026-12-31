//! MCP conformance: spawn the real binary in a temp workspace.
//! Named-host labels here are SIMULATED protocol fixtures only;
//! a named host PASS requires a real host run (docs/COMPATIBILITY.md).
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use agentic_loop::json::{parse, stringify, Value};

static N: AtomicUsize = AtomicUsize::new(0);

fn workspace(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-conf04-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp workspace");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 05\n").expect("state");
    dir
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Server {
    fn spawn(dir: &PathBuf) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_agentic-loop"))
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn real binary");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Server {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }
    fn send_raw(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").expect("write request");
        self.stdin.flush().expect("flush request");
    }
    fn read_response(&mut self) -> Value {
        let mut line = String::new();
        let read = self.stdout.read_line(&mut line).expect("read response");
        assert!(read > 0, "server closed stdout without a response");
        parse(line.trim()).expect("response is JSON")
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let body = Value::Object(vec![
            ("jsonrpc".into(), Value::String("2.0".into())),
            ("id".into(), Value::Number(id as f64)),
            ("method".into(), Value::String(method.into())),
            ("params".into(), params),
        ]);
        self.send_raw(&stringify(&body).expect("request json"));
        let response = self.read_response();
        assert_eq!(
            response.get("id"),
            Some(&Value::Number(id as f64)),
            "response id matches request id"
        );
        response
    }
    fn initialize(&mut self) -> Value {
        let response = self.request(
            "initialize",
            parse(r#"{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"conformance","version":"0"}}"#)
                .expect("init params"),
        );
        assert!(response.get("error").is_none(), "{response:?}");
        self.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        response
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request(
            "tools/call",
            Value::Object(vec![
                ("name".into(), Value::String(name.into())),
                ("arguments".into(), arguments),
            ]),
        )
    }
    fn finish(mut self) {
        drop(self.stdin);
        let status = self.child.wait().expect("wait for server");
        assert!(status.success(), "server exit status {status}");
    }
}

fn tool_text(response: &Value) -> String {
    response
        .get("result")
        .and_then(|result| result.get("content"))
        .and_then(|content| match content {
            Value::Array(items) => items.first().cloned(),
            _ => None,
        })
        .and_then(|item| item.get("text").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

fn is_error(response: &Value) -> bool {
    response
        .get("result")
        .and_then(|result| result.get("isError"))
        == Some(&Value::Bool(true))
}

#[test]
fn protocol_initialize_and_tools_list() {
    let dir = workspace("protocol");
    let mut server = Server::spawn(&dir);
    // Tools before initialize are refused.
    let early = server.request("tools/list", Value::Object(Vec::new()));
    assert!(
        stringify(&early).expect("json").contains("-32002"),
        "{early:?}"
    );
    // Unsupported protocol version is refused, not echoed.
    let bad = server.request(
        "initialize",
        parse(r#"{"protocolVersion":"2099-01-01"}"#).expect("params"),
    );
    assert!(bad.get("error").is_some(), "{bad:?}");
    // Valid initialize, then tools/list = 14 with strict schemas.
    let init = server.initialize();
    let init_text = stringify(&init).expect("json");
    assert!(init_text.contains("agentic-loop"), "{init_text}");
    assert!(init_text.contains(env!("CARGO_PKG_VERSION")), "{init_text}");
    let list = server.request("tools/list", Value::Object(Vec::new()));
    let tools = match list
        .get("result")
        .and_then(|result| result.get("tools"))
        .cloned()
    {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    assert_eq!(tools.len(), 14);
    for tool in &tools {
        let schema = tool.get("inputSchema").expect("inputSchema");
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "{tool:?}"
        );
        let properties = match schema.get("properties") {
            Some(Value::Object(fields)) => fields.clone(),
            _ => Vec::new(),
        };
        if let Some(Value::Array(required)) = schema.get("required") {
            for field in required {
                let name = field.as_str().expect("required name");
                assert!(
                    properties.iter().any(|(key, _)| key == name),
                    "required {name} advertised in properties"
                );
            }
        }
    }
    // Ping works; unknown method and malformed JSON are JSON-RPC errors.
    let ping = server.request("ping", Value::Object(Vec::new()));
    assert!(ping.get("result").is_some(), "{ping:?}");
    let unknown = server.request("nope", Value::Object(Vec::new()));
    assert!(
        stringify(&unknown).expect("json").contains("-32601"),
        "{unknown:?}"
    );
    server.send_raw("not json");
    let malformed = server.read_response();
    assert!(
        stringify(&malformed).expect("json").contains("-32700"),
        "{malformed:?}"
    );
    server.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

fn valid_args(name: &str) -> Value {
    let text = match name {
        "agentic_compress" => r#"{"text":"alpha alpha beta","budget_tokens":50}"#.to_string(),
        "agentic_context" => {
            r#"{"items":[{"kind":"recent","title":"t","body":"hi"}]}"#.to_string()
        }
        "agentic_skeleton" => r#"{"source":"fn main() {}"}"#.to_string(),
        "agentic_index" => {
            r#"{"files":[{"path":"a.rs","source":"fn a(){}"}],"symbol":"a"}"#.to_string()
        }
        "agentic_rag" => {
            r#"{"query":"x","files":[{"path":"a.md","source":"x y"}]}"#.to_string()
        }
        "agentic_prompt" => {
            r#"{"task":"t","input":"i","output":"o","gate":"cargo test"}"#.to_string()
        }
        "agentic_memory_store" => r#"{"text":"conformance memory","tags":["conf"]}"#.to_string(),
        "agentic_memory_recall" => r#"{"query":"conformance"}"#.to_string(),
        "agentic_tool_output" => r#"{"text":"ok\nok\nerror E1"}"#.to_string(),
        "agentic_state_write" => r#"{"text":"work\nNext: 05"}"#.to_string(),
        "agentic_plan" => {
            r#"{"goal":"g","steps":[{"action":"a","gate":"cargo test"}]}"#.to_string()
        }
        "agentic_gate" => {
            r#"{"goal":"g","steps":[{"action":"a","gate":"cargo test"}],"schema_version":2,"verdict":"pass","evidence":[{"kind":"test","summary":"cargo test 84 passed","reference":"STATE.md"}]}"#
                .to_string()
        }
        "agentic_handoff" => {
            r#"{"goal":"g","steps":[{"action":"a","gate":"cargo test"}],"verdict":"pass","next":"05"}"#
                .to_string()
        }
        _ => "{}".to_string(),
    };
    parse(&text).expect("valid args json")
}

#[test]
fn one_valid_and_one_invalid_call_per_tool() {
    let dir = workspace("tools");
    let mut server = Server::spawn(&dir);
    server.initialize();
    let list = server.request("tools/list", Value::Object(Vec::new()));
    let names: Vec<String> = match list
        .get("result")
        .and_then(|result| result.get("tools"))
        .cloned()
    {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Value::as_str).map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    assert_eq!(names.len(), 14);
    for name in &names {
        // Advertised order writes state before gate/handoff.
        let valid = server.call(name, valid_args(name));
        assert!(!is_error(&valid), "{name} valid call: {valid:?}");
        // Schema = parser: an unadvertised field is rejected.
        let mut invalid = valid_args(name);
        if let Value::Object(fields) = &mut invalid {
            fields.push(("bogus".into(), Value::Bool(true)));
        }
        let rejected = server.call(name, invalid);
        assert!(is_error(&rejected), "{name} invalid call: {rejected:?}");
        assert!(
            tool_text(&rejected).contains("unknown field"),
            "{name}: {}",
            tool_text(&rejected)
        );
    }
    server.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn simulated_host_a_writes_host_b_reads_and_handoffs() {
    // SIMULATED named-host fixtures: identical protocol traffic per
    // label, two real binary processes, one shared temp workspace.
    for label in ["codex", "claude", "deepseek", "qoder", "generic"] {
        let dir = workspace(label);
        let steps = r#"[{"action":"a","gate":"cargo test"}]"#;
        {
            let mut host_a = Server::spawn(&dir);
            host_a.initialize();
            let plan = host_a.call(
                "agentic_plan",
                parse(&format!(r#"{{"goal":"g-{label}","steps":{steps}}}"#)).expect("plan"),
            );
            assert!(!is_error(&plan), "{label} plan: {plan:?}");
            let state = host_a.call(
                "agentic_state_write",
                parse(&format!(r#"{{"text":"host-a {label}\nNext: 05"}}"#)).expect("state"),
            );
            assert!(!is_error(&state), "{label} state: {state:?}");
            let memory = host_a.call(
                "agentic_memory_store",
                parse(&format!(
                    r#"{{"text":"continuity {label}","tags":["conf"]}}"#
                ))
                .expect("memory"),
            );
            assert!(!is_error(&memory), "{label} memory: {memory:?}");
            let gate = host_a.call(
                "agentic_gate",
                parse(&format!(
                    r#"{{"goal":"g-{label}","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"cargo test 84 passed","reference":"STATE.md"}}]}}"#
                ))
                .expect("gate"),
            );
            assert!(!is_error(&gate), "{label} gate: {gate:?}");
            host_a.finish();
        }
        {
            let mut host_b = Server::spawn(&dir);
            host_b.initialize();
            let read = host_b.call("agentic_state_read", Value::Object(Vec::new()));
            assert!(!is_error(&read), "{label} read: {read:?}");
            assert!(
                tool_text(&read).contains(&format!("host-a {label}")),
                "{label}: {}",
                tool_text(&read)
            );
            let recall = host_b.call(
                "agentic_memory_recall",
                parse(&format!(r#"{{"query":"continuity {label}"}}"#)).expect("recall"),
            );
            assert!(!is_error(&recall), "{label} recall: {recall:?}");
            assert!(
                tool_text(&recall).contains(&format!("continuity {label}")),
                "{label}: {}",
                tool_text(&recall)
            );
            let handoff = host_b.call(
                "agentic_handoff",
                parse(&format!(
                    r#"{{"goal":"g-{label}","steps":{steps},"verdict":"pass","next":"05"}}"#
                ))
                .expect("handoff"),
            );
            assert!(!is_error(&handoff), "{label} handoff: {handoff:?}");
            assert!(
                tool_text(&handoff).contains("DONE -> NEXT 05"),
                "{label}: {}",
                tool_text(&handoff)
            );
            host_b.finish();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
