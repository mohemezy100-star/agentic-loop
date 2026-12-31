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
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::prompt::PromptSpec;
use crate::redact::{contains_private_key, redact};

// ============================ SETTINGS ============================
// Largest stdin JSON accepted from the host.
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
// Default budgets when the host does not pass one.
pub const DEFAULT_COMPRESS_TOKENS: u64 = 500;
/// Gate evidence schema version. The pre-0.4.0 unversioned
/// schema (command/exit_code/output_sha256/git_head/summary)
/// is implicit version 1 and is rejected.
pub const GATE_SCHEMA_VERSION: u64 = 2;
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
fn canonical(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        Value::Object(fields) => {
            let mut sorted: Vec<(String, Value)> = fields
                .iter()
                .map(|(key, item)| (key.clone(), canonical(item)))
                .collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(sorted)
        }
        other => other.clone(),
    }
}
/// FNV-1a fingerprint of goal + canonical steps. Non-cryptographic:
/// identity check only, never proof of execution or integrity.
fn fingerprint(goal: &str, input: &Value) -> String {
    let steps = input
        .get("steps")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    let body = json::stringify(&canonical(&steps)).unwrap_or_default();
    format!(
        "fnv1a64:{:016x}",
        crate::error::action_hash(&format!("{goal}\n{body}"))
    )
}
fn validate_steps(input: &Value) -> Result<usize> {
    let steps = match input.get("steps") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Err(Error::Invalid("steps must be a non-empty array".into())),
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
    Ok(steps.len())
}
fn generic_text(text: &str) -> bool {
    let normalized = text
        .trim()
        .trim_end_matches(['.', '!'])
        .to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "done"
            | "ok"
            | "okay"
            | "pass"
            | "passed"
            | "success"
            | "complete"
            | "completed"
            | "fine"
            | "good"
            | "works"
            | "verified"
    ) || normalized.split_whitespace().count() < 3
        || normalized.len() < 12
}
fn validate_reference(workspace: &Path, reference: &str) -> Result<String> {
    let normalized = reference.trim().replace('\\', "/");
    let drive = normalized.len() > 1
        && normalized.as_bytes()[1] == b':'
        && normalized.as_bytes()[0].is_ascii_alphabetic();
    if normalized.is_empty() || normalized.starts_with('/') || drive {
        return Err(Error::Invalid(format!(
            "evidence reference must be workspace-relative: {reference}"
        )));
    }
    let root = workspace.canonicalize().map_err(Error::from)?;
    let mut candidate = root.clone();
    for component in normalized.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            return Err(Error::Denied(format!(
                "evidence reference escapes workspace: {reference}"
            )));
        }
        candidate.push(component);
        if candidate.is_symlink() {
            return Err(Error::Denied(format!(
                "evidence reference symlink refused: {reference}"
            )));
        }
    }
    let resolved = candidate
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("evidence reference not found: {reference}")))?;
    if !resolved.starts_with(&root) || !resolved.is_file() {
        return Err(Error::Denied(format!(
            "evidence reference escapes workspace: {reference}"
        )));
    }
    Ok(normalized.trim_start_matches("./").to_string())
}
fn validate_schema_version(input: &Value) -> Result<()> {
    match input.get("schema_version") {
        None => Err(Error::Invalid(format!(
            "gate schema_version missing: send schema_version {GATE_SCHEMA_VERSION} (evidence array kind/summary/reference); unversioned schema 1 is rejected"
        ))),
        Some(Value::Number(value)) if *value == GATE_SCHEMA_VERSION as f64 => Ok(()),
        Some(Value::Number(value)) => Err(Error::Invalid(format!(
            "gate schema_version {} unsupported: only schema_version {GATE_SCHEMA_VERSION} accepted",
            *value as i64
        ))),
        Some(_) => Err(Error::Invalid(format!(
            "gate schema_version must be the number {GATE_SCHEMA_VERSION}"
        ))),
    }
}
fn validate_evidence(workspace: &Path, input: &Value) -> Result<Vec<String>> {
    validate_schema_version(input)?;
    let items = match input.get("evidence") {
        Some(Value::Array(items)) => items,
        _ => {
            return Err(Error::Invalid(
                "gate evidence must be an array of kind/summary/reference".into(),
            ))
        }
    };
    if items.is_empty() {
        return Err(Error::Invalid(
            "gate evidence must be a non-empty array".into(),
        ));
    }
    let mut rendered = Vec::new();
    for item in items {
        let fields = match item {
            Value::Object(fields) => fields,
            _ => return Err(Error::Invalid("evidence item must be an object".into())),
        };
        if fields.len() != 3
            || !fields
                .iter()
                .all(|(key, _)| matches!(key.as_str(), "kind" | "summary" | "reference"))
        {
            return Err(Error::Invalid(
                "evidence item needs exactly kind, summary, reference".into(),
            ));
        }
        let kind = req_str(item, "kind")?;
        if kind.trim().is_empty() {
            return Err(Error::Invalid("evidence kind empty".into()));
        }
        if !matches!(kind, "test" | "build" | "lint" | "file" | "log" | "review") {
            return Err(Error::Invalid(format!(
                "evidence kind must be test|build|lint|file|log|review: {kind}"
            )));
        }
        let summary = req_str(item, "summary")?;
        if summary.trim().is_empty() {
            return Err(Error::Invalid("evidence summary empty".into()));
        }
        if generic_text(summary) {
            return Err(Error::Invalid(format!(
                "evidence summary too generic: {summary}"
            )));
        }
        let reference_raw = req_str(item, "reference")?;
        if reference_raw.trim().is_empty() {
            return Err(Error::Invalid("evidence reference empty".into()));
        }
        let reference = validate_reference(workspace, reference_raw)?;
        rendered.push(format!("{kind}: {summary} [{reference}]"));
    }
    Ok(rendered)
}
fn dispatch(
    command: &str,
    workspace: &Path,
    input: &Value,
    asserted_host: Option<&str>,
) -> Result<Value> {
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
                let _lock =
                    crate::safe_write::acquire_lock(workspace, &workspace.join(".agentic"))?;
                let tags: Vec<&str> = match input.get("tags") {
                    Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
                    _ => Vec::new(),
                };
                let outcome = memory.store(req_str(input, "text")?, &tags)?;
                Ok(obj(vec![
                    ("stored", Value::Bool(outcome.stored)),
                    ("rotated", Value::Bool(outcome.rotated)),
                ]))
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
            let mut asserted_host = String::new();
            let (state, source, divergence, corrupt) = match store.load() {
                Ok(snap) if !snap.state_text.is_empty() => {
                    asserted_host = snap.asserted_host.clone();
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
            let state = redact(&state);
            Ok(obj(vec![
                ("text", text(&state)),
                ("tokens", num(estimate_tokens(&state))),
                ("next", Value::Array(next)),
                ("source", text(source)),
                ("divergence", Value::Bool(divergence)),
                ("corrupt_json", Value::Bool(corrupt)),
                ("asserted_host", text(&asserted_host)),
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
            if contains_private_key(raw) {
                return Err(Error::Denied("private keys are never stored".into()));
            }
            let _lock = crate::safe_write::acquire_lock(workspace, &workspace.join(".agentic"))?;
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let mut snap = store.load()?;
            if let Some(host) = asserted_host {
                snap.asserted_host = host.to_string();
            }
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
            let steps = validate_steps(input)?;
            Ok(obj(vec![
                ("command", text("plan")),
                ("goal", text(goal)),
                ("steps", num(steps as u64)),
                ("host_executes", Value::Bool(true)),
            ]))
        }
        "gate" => {
            let goal = req_str(input, "goal")?;
            let verdict = req_str(input, "verdict")?;
            if goal.trim().is_empty() {
                return Err(Error::Invalid("gate goal empty".into()));
            }
            validate_steps(input)?;
            if contains_private_key(&json::stringify(input).unwrap_or_default()) {
                return Err(Error::Denied("private keys are never stored".into()));
            }
            let evidence = validate_evidence(workspace, input)?;
            let reason = input.get("reason").and_then(Value::as_str).unwrap_or("");
            let next_action = input
                .get("next_action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let verdict_ok = match verdict {
                "pass" => !evidence.is_empty(),
                "fail" | "blocked" => {
                    reason.trim().len() >= 8
                        && next_action.trim().len() >= 8
                        && !generic_text(reason)
                        && !generic_text(next_action)
                }
                _ => false,
            };
            if !verdict_ok {
                return Err(Error::Invalid(
                    "gate PASS needs 1+ evidence kind/summary/reference; FAIL/BLOCKED need specific reason and next_action"
                        .into(),
                ));
            }
            let _lock = crate::safe_write::acquire_lock(workspace, &workspace.join(".agentic"))?;
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let mut snap = store.load()?;
            let print = fingerprint(goal, input);
            let attempts = if snap.gate_fingerprint == print {
                snap.gate_attempts + 1
            } else {
                1
            };
            if attempts > 3 {
                return Err(Error::Blocked(
                    "gate blocked: maximum 3 attempts for this goal/steps".into(),
                ));
            }
            if let Some(host) = asserted_host {
                snap.asserted_host = host.to_string();
            }
            snap.gate_verdict = verdict.to_string();
            snap.gate_evidence = redact(&format!(
                "asserted_by_host evidence=[{}] reason={} next_action={}",
                evidence.join("; "),
                reason,
                next_action
            ))
            .chars()
            .take(500)
            .collect();
            snap.gate_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            snap.gate_fingerprint = print.clone();
            snap.gate_attempts = attempts;
            store.save(&snap)?;
            Ok(obj(vec![
                ("command", text("gate")),
                ("goal", text(goal)),
                ("verdict", text(verdict)),
                ("evidence_count", num(evidence.len() as u64)),
                ("schema_version", num(GATE_SCHEMA_VERSION)),
                ("fingerprint", text(&print)),
                ("fingerprint_kind", text("fnv1a64-non-cryptographic")),
                ("attempts", num(attempts)),
                ("record", text("asserted_by_host")),
            ]))
        }
        "handoff" => {
            let goal = req_str(input, "goal")?;
            let verdict = req_str(input, "verdict")?;
            let next = req_str(input, "next")?;
            validate_steps(input)?;
            if verdict != "pass" {
                return Err(Error::Blocked(format!(
                    "handoff blocked: gate verdict {verdict}, no DONE marker"
                )));
            }
            let store = crate::persist::Store::open(workspace, ".agentic")?;
            let snap = store.load()?;
            if snap.gate_verdict.is_empty() {
                return Err(Error::Blocked("handoff blocked: no recorded gate".into()));
            }
            if snap.gate_verdict != "pass" {
                return Err(Error::Blocked(format!(
                    "handoff blocked: recorded gate {}",
                    snap.gate_verdict
                )));
            }
            if !snap.gate_fingerprint.starts_with("fnv1a64:") {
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
                ("fingerprint", text(&snap.gate_fingerprint)),
                ("fingerprint_kind", text("fnv1a64-non-cryptographic")),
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
            "schema_version",
            "goal",
            "steps",
            "verdict",
            "evidence",
            "reason",
            "next_action",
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
            "budget_tokens" | "schema_version" => {
                matches!(value, Value::Number(n) if *n >= 0.0)
            }
            "items" | "files" | "paths" | "tags" | "steps" | "evidence" => {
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
/// Mask every string in a result value with the shared redactor,
/// before JSON encoding, so line/header semantics stay intact.
fn redact_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(redact(text)),
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, item)| (redact(key), redact_value(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}
pub fn run(command: &str, workspace: &Path, input_json: &str) -> (i32, String) {
    run_with_host(command, workspace, input_json, None)
}
pub fn run_with_host(
    command: &str,
    workspace: &Path,
    input_json: &str,
    asserted_host: Option<&str>,
) -> (i32, String) {
    if input_json.len() > MAX_INPUT_BYTES {
        return (
            2,
            "{\"error\":{\"code\":\"invalid\",\"message\":\"oversized input\"}}".into(),
        );
    }
    let result = json::parse(input_json).and_then(|input| {
        validate(command, &input)?;
        dispatch(command, workspace, &input, asserted_host)
    });
    match result {
        Ok(value) => (
            0,
            json::stringify(&redact_value(&value)).unwrap_or_else(|_| "{}".into()),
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
