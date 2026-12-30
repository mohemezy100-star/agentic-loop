//! Host CLI: existing layer functions for a host agent, JSON in/out.
//!
//! Usage: `agentic-loop host <command>` reads one JSON object from
//! stdin and writes one JSON object to stdout. Commands: compress,
//! context, skeleton, index, rag, prompt, memory-store,
//! memory-recall, state. No network, no API keys; file paths are
//! workspace-relative and confined. Errors are named JSON:
//! `{"error":{"code":"...","message":"..."}}` with exit code 2.
//! The host provides model and execution; this only computes.

use std::io::Read;
use std::path::Path;

use crate::budget::estimate_tokens;
use crate::context::{pack, Item, Kind};
use crate::error::{redact, Error, Result};
use crate::json::{self, Value};
use crate::prompt::PromptSpec;

// ============================ SETTINGS ============================
// Largest stdin JSON accepted from the host.
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
// Default budgets when the host does not pass one.
pub const DEFAULT_COMPRESS_TOKENS: u64 = 500;
// ==================================================================

fn text(value: &str) -> Value {
    Value::String(value.to_string())
}
fn num(value: u64) -> Value {
    Value::Number(value as f64)
}
fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}
fn req_str<'a>(input: &'a Value, name: &str) -> Result<&'a str> {
    input
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid(format!("missing string field: {name}")))
}
fn opt_u64(input: &Value, name: &str, default: u64) -> u64 {
    match input.get(name) {
        Some(Value::Number(value)) if *value >= 0.0 => *value as u64,
        _ => default,
    }
}

/// Read a workspace-confined text file (traversal/symlink-safe).
fn read_workspace(workspace: &Path, path: &str) -> Result<String> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    let candidate = root.join(path);
    let resolved = candidate.canonicalize().map_err(Error::from)?;
    if !resolved.starts_with(&root) {
        return Err(Error::Denied(format!("path escapes workspace: {path}")));
    }
    let bytes = std::fs::read(&resolved).map_err(Error::from)?;
    if bytes.len() > crate::limits::MAX_FILE_BYTES as usize || bytes.contains(&0) {
        return Err(Error::Invalid(format!("file refused: {path}")));
    }
    String::from_utf8(bytes).map_err(|_| Error::Invalid(format!("not UTF-8 text: {path}")))
}

/// Files from `files:[{path,source}]` and/or `paths:[...]` (read
/// inside the workspace). At least one file is required.
fn files(workspace: &Path, input: &Value) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    if let Some(Value::Array(items)) = input.get("files") {
        for item in items {
            out.push((
                req_str(item, "path")?.to_string(),
                req_str(item, "source")?.to_string(),
            ));
        }
    }
    if let Some(Value::Array(paths)) = input.get("paths") {
        for path in paths {
            let path = path
                .as_str()
                .ok_or_else(|| Error::Invalid("paths must be strings".into()))?;
            out.push((path.to_string(), read_workspace(workspace, path)?));
        }
    }
    if out.is_empty() {
        return Err(Error::Invalid("missing files or paths".into()));
    }
    Ok(out)
}

fn kind(name: &str) -> Result<Kind> {
    match name {
        "rules" => Ok(Kind::Rules),
        "state" => Ok(Kind::State),
        "code" => Ok(Kind::Code),
        "recent" => Ok(Kind::RecentMessage),
        "history" => Ok(Kind::OldChat),
        other => Err(Error::Invalid(format!("unknown context kind: {other}"))),
    }
}

fn render_state(state_text: &str) -> String {
    format!("# STATE\n\n{}\n", state_text.trim())
}
fn write_state_md(workspace: &Path, rendered: &str) -> Result<()> {
    crate::safe_write::write_atomic(workspace, &workspace.join("STATE.md"), rendered)
}
fn fingerprint(goal: &str, input: &Value) -> String {
    let steps = input
        .get("steps")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    let body = json::stringify(&steps).unwrap_or_default();
    format!(
        "sha256:{}",
        crate::sha256::sha256_hex(
            format!(
                "{goal}
{body}"
            )
            .as_bytes()
        )
    )
}
fn dispatch(command: &str, workspace: &Path, input: &Value) -> Result<Value> {
    match command {
        "compress" => {
            let budget = opt_u64(input, "budget_tokens", DEFAULT_COMPRESS_TOKENS);
            let done = crate::compress::compress(req_str(input, "text")?, budget);
            Ok(obj(vec![
                ("text", text(&done.text)),
                ("before_tokens", num(done.before_tokens)),
                ("after_tokens", num(done.after_tokens)),
                ("kept_percent", num(done.kept_percent)),
            ]))
        }
        "context" => {
            let raw = match input.get("items") {
                Some(Value::Array(items)) => items,
                _ => return Err(Error::Invalid("missing array field: items".into())),
            };
            let mut items = Vec::new();
            for item in raw {
                let parsed = Item::new(
                    kind(req_str(item, "kind")?)?,
                    req_str(item, "title")?,
                    req_str(item, "body")?,
                )
                .aged(opt_u64(item, "age", 0) as u32);
                items.push(parsed);
            }
            let budget = opt_u64(
                input,
                "budget_tokens",
                crate::context::DEFAULT_BUDGET_TOKENS,
            );
            let packed = pack(&items, budget);
            Ok(obj(vec![
                ("text", text(&packed.text)),
                ("tokens_used", num(packed.tokens_used)),
                ("included", num(packed.included as u64)),
                ("truncated", num(packed.truncated as u64)),
                (
                    "dropped",
                    Value::Array(packed.dropped.iter().map(|d| text(d)).collect()),
                ),
            ]))
        }
        "skeleton" => {
            let source = match input.get("source").and_then(Value::as_str) {
                Some(source) => source.to_string(),
                None => read_workspace(workspace, req_str(input, "path")?)?,
            };
            let skeleton = crate::skeleton::extract(&source);
            Ok(obj(vec![
                ("text", text(&skeleton.text)),
                ("before_tokens", num(skeleton.before_tokens)),
                ("after_tokens", num(skeleton.after_tokens)),
                ("reduction_percent", num(skeleton.reduction_percent)),
            ]))
        }
        "index" => {
            let mut index = crate::index::Index::new();
            let parsed = index.update_all(&files(workspace, input)?);
            let symbol = input.get("symbol").and_then(Value::as_str).unwrap_or("");
            let paths: Vec<Value> = if symbol.is_empty() {
                Vec::new()
            } else {
                index.find_symbol(symbol).iter().map(|p| text(p)).collect()
            };
            Ok(obj(vec![
                ("parsed", num(parsed as u64)),
                ("symbol", text(symbol)),
                ("paths", Value::Array(paths)),
            ]))
        }
        "rag" => {
            let mut rag = crate::rag::Rag::new();
            for (path, source) in files(workspace, input)? {
                rag.add_file(&path, &source);
            }
            let hits = rag.search(req_str(input, "query")?);
            Ok(obj(vec![(
                "hits",
                Value::Array(
                    hits.iter()
                        .map(|hit| {
                            obj(vec![
                                ("path", text(&hit.chunk.path)),
                                ("start_line", num(hit.chunk.start_line as u64)),
                                ("score", Value::Number(hit.score)),
                                ("text", text(&hit.chunk.text)),
                            ])
                        })
                        .collect(),
                ),
            )]))
        }
        "prompt" => {
            let mut spec = PromptSpec::coding(
                req_str(input, "task")?,
                req_str(input, "input")?,
                req_str(input, "output")?,
                req_str(input, "gate")?,
            );
            if let Some(context) = input.get("context").and_then(Value::as_str) {
                spec.context = context.to_string();
            }
            let built = spec.build()?;
            Ok(obj(vec![
                ("prompt", text(&built)),
                ("tokens", num(estimate_tokens(&built))),
            ]))
        }
        "memory-store" | "memory-recall" => {
            let memory = crate::memory::Memory::new(&workspace.join(crate::memory::DEFAULT_FILE));
            if command == "memory-store" {
                let tags: Vec<&str> = match input.get("tags") {
                    Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
                    _ => Vec::new(),
                };
                let stored = memory.store(req_str(input, "text")?, &tags)?;
                Ok(obj(vec![("stored", Value::Bool(stored))]))
            } else {
                let records = memory.recall(req_str(input, "query")?)?;
                Ok(obj(vec![(
                    "records",
                    Value::Array(
                        records
                            .iter()
                            .map(|record| {
                                obj(vec![
                                    ("hash", text(&record.hash)),
                                    ("text", text(&record.text)),
                                    (
                                        "tags",
                                        Value::Array(record.tags.iter().map(|t| text(t)).collect()),
                                    ),
                                ])
                            })
                            .collect(),
                    ),
                )]))
            }
        }
        "state" => {
            let legacy = read_workspace(workspace, "STATE.md").unwrap_or_default();
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let (state, source, divergence, corrupt) = match store.load() {
                Ok(snap) if !snap.state_text.is_empty() => {
                    let rendered = render_state(&snap.state_text);
                    let divergence = !snap.rendered_hash.is_empty()
                        && format!("{:016x}", crate::error::action_hash(&legacy))
                            != snap.rendered_hash;
                    let _ = rendered;
                    (snap.state_text, "persisted", divergence, false)
                }
                Ok(_) => (legacy.clone(), "legacy", false, false),
                Err(_) => (legacy.clone(), "legacy-corrupt-json", false, true),
            };
            if state.is_empty() {
                return Err(Error::Invalid("no state available".into()));
            }
            let next: Vec<Value> = state
                .lines()
                .filter(|line| line.starts_with("Next:"))
                .map(text)
                .collect();
            Ok(obj(vec![
                ("text", text(&state)),
                ("tokens", num(estimate_tokens(&state))),
                ("next", Value::Array(next)),
                ("source", text(source)),
                ("divergence", Value::Bool(divergence)),
                ("corrupt_json", Value::Bool(corrupt)),
            ]))
        }
        "tool-output" => {
            let out = crate::tool_output::compress_log(req_str(input, "text")?);
            Ok(obj(vec![
                ("text", text(&out.text)),
                ("total_lines", num(out.total_lines as u64)),
                ("shown_lines", num(out.shown_lines as u64)),
            ]))
        }
        "state-write" => {
            let raw = req_str(input, "text")?;
            if raw.trim().is_empty() || raw.len() > crate::persist::MAX_STATE_BYTES {
                return Err(Error::Invalid("invalid state text".into()));
            }
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let mut snap = store.load().unwrap_or_default();
            snap.state_text = redact(raw);
            let rendered = render_state(&snap.state_text);
            snap.rendered_hash = format!("{:016x}", crate::error::action_hash(&rendered));
            store.save(&snap)?;
            write_state_md(workspace, &rendered)?;
            Ok(obj(vec![("stored", Value::Bool(true))]))
        }
        "plan" => {
            let goal = req_str(input, "goal")?;
            if goal.trim().is_empty() {
                return Err(Error::Invalid("plan goal empty".into()));
            }
            let steps = match input.get("steps") {
                Some(Value::Array(items)) if !items.is_empty() => items,
                _ => return Err(Error::Invalid("plan steps empty".into())),
            };
            let mut ids = Vec::new();
            for step in steps {
                let action = step.get("action").and_then(Value::as_str).unwrap_or("");
                let gate = step.get("gate").and_then(Value::as_str).unwrap_or("");
                if action.trim().is_empty() || gate.trim().is_empty() {
                    return Err(Error::Invalid("step needs action and gate".into()));
                }
                if let Some(id) = step.get("id").and_then(Value::as_str) {
                    if ids.contains(&id) {
                        return Err(Error::Invalid("duplicate step id".into()));
                    }
                    ids.push(id);
                }
            }
            Ok(obj(vec![
                ("command", text("plan")),
                ("goal", text(goal)),
                ("steps", num(steps.len() as u64)),
                ("host_executes", Value::Bool(true)),
            ]))
        }
        "gate" => {
            let goal = req_str(input, "goal")?;
            let verdict = req_str(input, "verdict")?;
            let evidence = input.get("evidence").and_then(Value::as_str).unwrap_or("");
            let command = input.get("command").and_then(Value::as_str).unwrap_or("");
            let exit_code = match input.get("exit_code") {
                Some(Value::Number(n)) => Some(*n as i64),
                _ => None,
            };
            let output_sha = input
                .get("output_sha256")
                .and_then(Value::as_str)
                .unwrap_or("");
            let reason = input.get("reason").and_then(Value::as_str).unwrap_or("");
            let structured_ok = !command.trim().is_empty()
                && exit_code.is_some()
                && output_sha.len() == 64
                && output_sha.chars().all(|c| c.is_ascii_hexdigit());
            let verdict_ok = match verdict {
                "pass" => exit_code == Some(0),
                "fail" => matches!(exit_code, Some(code) if code != 0),
                "blocked" => !reason.trim().is_empty(),
                _ => false,
            };
            if goal.trim().is_empty() || evidence.trim().is_empty() || !structured_ok || !verdict_ok
            {
                return Err(Error::Invalid(
                    "gate needs structured asserted_by_host evidence: command, exit_code matching verdict, output_sha256, evidence; blocked needs reason"
                        .into(),
                ));
            }
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let mut snap = store.load().unwrap_or_default();
            snap.gate_verdict = verdict.to_string();
            snap.gate_evidence = redact(&format!(
                "asserted_by_host command={} exit_code={} output_sha256={} git_head={} summary={}",
                command,
                exit_code.unwrap_or(-1),
                output_sha,
                input.get("git_head").and_then(Value::as_str).unwrap_or(""),
                evidence
            ))
            .chars()
            .take(500)
            .collect();
            snap.gate_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            snap.gate_fingerprint = fingerprint(goal, input);
            store.save(&snap)?;
            Ok(obj(vec![
                ("command", text("gate")),
                ("goal", text(goal)),
                ("verdict", text(verdict)),
                ("evidence", text(evidence)),
                ("record", text("asserted_by_host")),
            ]))
        }
        "handoff" => {
            let goal = req_str(input, "goal")?;
            let verdict = req_str(input, "verdict")?;
            let next = req_str(input, "next")?;
            if verdict != "pass" {
                return Err(Error::Blocked(format!(
                    "handoff blocked: gate verdict {verdict}, no DONE marker"
                )));
            }
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let snap = store.load().unwrap_or_default();
            if snap.gate_verdict.is_empty() {
                return Err(Error::Blocked("handoff blocked: no recorded gate".into()));
            }
            if snap.gate_verdict != "pass" {
                return Err(Error::Blocked(format!(
                    "handoff blocked: recorded gate {}",
                    snap.gate_verdict
                )));
            }
            if !snap.gate_fingerprint.starts_with("sha256:") {
                return Err(Error::Blocked(
                    "handoff blocked: old fingerprint record, rerun gate".into(),
                ));
            }
            if snap.gate_fingerprint != fingerprint(goal, input) {
                return Err(Error::Blocked(
                    "handoff blocked: goal or steps changed since gate".into(),
                ));
            }
            {
                let snap = &snap;
                if !snap.state_text.is_empty() {
                    let persisted_next = snap
                        .state_text
                        .lines()
                        .find(|l| l.starts_with("Next:"))
                        .map(|l| l.trim_start_matches("Next:").trim());
                    if let Some(persisted) = persisted_next {
                        if persisted != next.trim() {
                            return Err(Error::Invalid(format!(
                                "handoff next mismatch: persisted {persisted}"
                            )));
                        }
                    }
                }
            }
            Ok(obj(vec![
                ("command", text("handoff")),
                ("goal", text(goal)),
                ("marker", text(&format!("DONE -> NEXT {next}"))),
                ("record", text("asserted_by_host")),
                ("next", text(next)),
            ]))
        }
        other => Err(Error::Invalid(format!("unknown host command: {other}"))),
    }
}

/// Run one host command on a JSON string. Returns (exit code, JSON).
fn allowed_fields(command: &str) -> Option<&'static [&'static str]> {
    Some(match command {
        "compress" => &["text", "budget_tokens"],
        "context" => &["items", "budget_tokens"],
        "skeleton" => &["source", "path"],
        "index" => &["files", "paths", "symbol"],
        "rag" => &["query", "files", "paths"],
        "prompt" => &["task", "input", "output", "gate", "context"],
        "memory-store" => &["text", "tags"],
        "memory-recall" => &["query"],
        "state" => &[],
        "tool-output" | "state-write" => &["text"],
        "plan" => &["goal", "steps"],
        "gate" => &[
            "goal",
            "steps",
            "verdict",
            "evidence",
            "command",
            "exit_code",
            "output_sha256",
            "reason",
            "git_head",
        ],
        "handoff" => &["goal", "steps", "verdict", "next"],
        _ => return None,
    })
}
fn validate(command: &str, input: &Value) -> Result<()> {
    let allowed = allowed_fields(command)
        .ok_or_else(|| Error::Invalid(format!("unknown host command: {command}")))?;
    let fields = match input {
        Value::Object(fields) => fields,
        _ => return Err(Error::Invalid("arguments must be object".into())),
    };
    for (name, value) in fields {
        if !allowed.contains(&name.as_str()) {
            return Err(Error::Invalid(format!("unknown field: {name}")));
        }
        let ok = match name.as_str() {
            "budget_tokens" | "exit_code" => matches!(value, Value::Number(n) if *n >= 0.0),
            "items" | "files" | "paths" | "tags" | "steps" => {
                matches!(value, Value::Array(_))
            }
            _ => matches!(value, Value::String(_)),
        };
        if !ok {
            return Err(Error::Invalid(format!("wrong type: {name}")));
        }
        if let Value::String(text) = value {
            if text.len() > MAX_INPUT_BYTES {
                return Err(Error::Invalid(format!("oversized field: {name}")));
            }
        }
    }
    Ok(())
}
pub fn run(command: &str, workspace: &Path, input_json: &str) -> (i32, String) {
    if input_json.len() > MAX_INPUT_BYTES {
        return (
            2,
            "{\"error\":{\"code\":\"invalid\",\"message\":\"oversized input\"}}".into(),
        );
    }
    let result = json::parse(input_json).and_then(|input| {
        validate(command, &input)?;
        dispatch(command, workspace, &input)
    });
    match result {
        Ok(value) => (
            0,
            redact(&json::stringify(&value).unwrap_or_else(|_| "{}".into())),
        ),
        Err(error) => {
            let code = match &error {
                Error::Denied(_) => "denied",
                Error::Invalid(_) => "invalid",
                Error::Blocked(_) => "blocked",
                _ => "error",
            };
            let body = obj(vec![(
                "error",
                obj(vec![
                    ("code", text(code)),
                    ("message", text(&redact(&format!("{error}")))),
                ]),
            )]);
            (2, json::stringify(&body).unwrap_or_else(|_| "{}".into()))
        }
    }
}

/// stdin/stdout entry for `agentic-loop host <command>`.
pub fn run_stdio(command: &str, workspace: &Path) -> i32 {
    let mut input = String::new();
    let read = std::io::stdin()
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_string(&mut input);
    if read.is_err() || input.len() > MAX_INPUT_BYTES {
        println!("{}", run(command, workspace, "").1);
        return 2;
    }
    let (code, output) = run(command, workspace, &input);
    println!("{output}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "agentic-host-cli-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 84 — persistence.\n");
        dir
    }

    #[test]
    fn compress_and_state_return_json() {
        let dir = workspace();
        let (code, out) = run(
            "compress",
            &dir,
            r#"{"text":"line one\nline one\nerror E1 at src/a.rs:3","budget_tokens":50}"#,
        );
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("before_tokens"), "{out}");
        let (code, out) = run("state", &dir, "{}");
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("84"), "{out}");
    }

    #[test]
    fn errors_are_named_json_and_paths_confined() {
        let dir = workspace();
        let (code, out) = run("skeleton", &dir, r#"{"path":"../secret.rs"}"#);
        assert_eq!(code, 2);
        assert!(out.contains("\"code\""), "{out}");
        let (code, out) = run("nope", &dir, "{}");
        assert_eq!(code, 2);
        assert!(out.contains("unknown host command"), "{out}");
        let (code, _) = run("compress", &dir, "not json");
        assert_eq!(code, 2);
    }

    #[test]
    fn prompt_index_rag_memory_roundtrip() {
        let dir = workspace();
        let (code, out) = run(
            "prompt",
            &dir,
            r#"{"task":"x","input":"i","output":"o","gate":"cargo test"}"#,
        );
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("You are"), "{out}");
        let files =
            r#"{"files":[{"path":"src/a.rs","source":"pub fn alpha() {}\n"}],"symbol":"alpha"}"#;
        let (code, out) = run("index", &dir, files);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("src/a.rs"), "{out}");
        let rag_files =
            r#"{"files":[{"path":"src/a.rs","source":"pub fn alpha() {}\n"}],"query":"alpha"}"#;
        let (code, out) = run("rag", &dir, rag_files);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("hits"), "{out}");
        let (code, _) = run(
            "memory-store",
            &dir,
            r#"{"text":"host layer keeps state small","tags":["host"]}"#,
        );
        assert_eq!(code, 0);
        let (code, out) = run("memory-recall", &dir, r#"{"query":"host"}"#);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("state small"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
