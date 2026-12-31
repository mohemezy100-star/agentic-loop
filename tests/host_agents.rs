//! Host-only MCP smoke.
use agentic_loop::mcp::{handle_line_session, Session};
#[test]
fn host_smoke_state_and_compress() {
    let dir = std::env::temp_dir().join(format!("agentic-host93-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: COMPLETE.\n").expect("state");
    let mut session = Session::default();
    for line in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"agentic_state_read","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agentic_compress","arguments":{"text":"alpha alpha beta","budget_tokens":50}}}"#,
    ] {
        let response = handle_line_session(line, &dir, &mut session).unwrap_or_default();
        assert!(!response.contains("\"error\""), "{response}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn state_roundtrip_legacy_corrupt_divergence_redaction() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-rt94-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nLEGACY\nNext: x\n").expect("legacy");
    let (code, out) = run("state", &dir, "{}");
    assert_eq!(code, 0);
    assert!(out.contains("LEGACY") && out.contains("legacy"), "{out}");
    let secret = ["sk", "fakesecret1234567890"].join("-");
    let input = format!(r#"{{"text":"REVIEW-MARKER {secret}\nNext: 95"}}"#);
    let (code, _) = run("state-write", &dir, &input);
    assert_eq!(code, 0);
    let (code, out) = run("state", &dir, "{}");
    assert_eq!(code, 0);
    assert!(
        out.contains("REVIEW-MARKER") && !out.contains(&secret),
        "{out}"
    );
    assert!(std::fs::read_to_string(dir.join("STATE.md"))
        .expect("md")
        .contains("REVIEW-MARKER"));
    // Invalid write does not mutate.
    let before = std::fs::read_to_string(dir.join("STATE.md")).expect("before");
    let (code, _) = run("state-write", &dir, r#"{"text":"  "}"#);
    assert_eq!(code, 2);
    assert_eq!(
        std::fs::read_to_string(dir.join("STATE.md")).expect("after"),
        before
    );
    // External edit divergence.
    std::fs::write(dir.join("STATE.md"), "# STATE\nEXTERNAL\n").expect("external");
    let (_, out) = run("state", &dir, "{}");
    assert!(out.contains("\"divergence\":true"), "{out}");
    // Corrupt JSON falls back to STATE.md, does not hide it.
    std::fs::write(dir.join(".agentic/state.json"), "{bad").expect("corrupt");
    let (code, out) = run("state", &dir, "{}");
    assert_eq!(code, 0);
    assert!(out.contains("EXTERNAL") && out.contains("corrupt"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plan_gate_handoff_enforcement() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-pgh96-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 97\n").expect("state");
    assert_eq!(
        run("state-write", &dir, r#"{"text":"work\nNext: 97"}"#).0,
        0
    );
    assert_eq!(
        run(
            "plan",
            &dir,
            r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"cargo test"}]}"#
        )
        .0,
        0
    );
    assert_eq!(
        run("plan", &dir, r#"{"goal":"g","steps":[{"action":"a"}]}"#).0,
        2
    );
    assert_eq!(run("plan", &dir, r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"g"},{"id":"1","action":"b","gate":"g"}]}"#).0, 2);
    assert_eq!(
        run(
            "gate",
            &dir,
            r#"{"goal":"g","steps":[{"action":"a","gate":"t"}],"schema_version":2,"verdict":"pass","evidence":[]}"#
        )
        .0,
        2
    );
    assert_eq!(
        run(
            "gate",
            &dir,
            r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"cargo test"}],"schema_version":2,"verdict":"pass","evidence":[{"kind":"test","summary":"cargo test 62 passed","reference":"STATE.md"}]}"#
        )
        .0,
        0
    );
    let (code, out) = run(
        "handoff",
        &dir,
        r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"cargo test"}],"verdict":"fail","next":"97"}"#,
    );
    assert_eq!(code, 2);
    assert!(!out.contains("DONE ->"), "{out}");
    assert_eq!(
        run(
            "handoff",
            &dir,
            r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"cargo test"}],"verdict":"pass","next":"98"}"#
        )
        .0,
        2
    );
    let (code, out) = run(
        "handoff",
        &dir,
        r#"{"goal":"g","steps":[{"id":"1","action":"a","gate":"cargo test"}],"verdict":"pass","next":"97"}"#,
    );
    assert_eq!(code, 0);
    assert!(out.contains("DONE -> NEXT 97"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn schema_contract_all_14_tools() {
    use agentic_loop::json::{parse, Value};
    let dir = std::env::temp_dir().join(format!("agentic-contract941-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 94.2\n").expect("state");
    let mut session = Session::default();
    let _ = handle_line_session(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        &dir,
        &mut session,
    );
    let list = handle_line_session(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        &dir,
        &mut session,
    )
    .unwrap_or_default();
    let parsed = parse(&list).expect("list json");
    let tools = match parsed.get("result").and_then(|r| r.get("tools")) {
        Some(Value::Array(tools)) => tools.clone(),
        _ => panic!("no tools"),
    };
    assert_eq!(tools.len(), 14);
    // Advertised field sets must equal accepted field sets (host_cli allowed_fields).
    let expected: [(&str, &[&str]); 14] = [
        ("agentic_compress", &["budget_tokens", "text"]),
        ("agentic_context", &["budget_tokens", "items"]),
        ("agentic_skeleton", &["path", "source"]),
        ("agentic_index", &["files", "paths", "symbol"]),
        ("agentic_rag", &["files", "paths", "query"]),
        (
            "agentic_prompt",
            &["context", "gate", "input", "output", "task"],
        ),
        ("agentic_memory_store", &["tags", "text"]),
        ("agentic_memory_recall", &["query"]),
        ("agentic_tool_output", &["text"]),
        ("agentic_state_write", &["text"]),
        ("agentic_plan", &["goal", "steps"]),
        (
            "agentic_gate",
            &[
                "evidence",
                "goal",
                "next_action",
                "reason",
                "schema_version",
                "steps",
                "verdict",
            ],
        ),
        ("agentic_handoff", &["goal", "next", "steps", "verdict"]),
        ("agentic_state_read", &[]),
    ];
    for (name, fields) in expected {
        let tool = tools
            .iter()
            .find(|t| t.get("name").and_then(Value::as_str) == Some(name))
            .expect(name);
        let schema = tool.get("inputSchema").expect("schema");
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&Value::Bool(false))
        );
        let mut advertised: Vec<&str> = match schema.get("properties") {
            Some(Value::Object(props)) => props.iter().map(|(k, _)| k.as_str()).collect(),
            _ => panic!("props {name}"),
        };
        advertised.sort_unstable();
        assert_eq!(advertised, fields, "{name}");
    }
    // One minimal valid call per tool; none may fail with unknown field.
    let calls: [(&str, &str); 14] = [
        ("agentic_compress", r#"{"text":"a a b"}"#),
        (
            "agentic_context",
            r#"{"items":[{"kind":"recent","title":"t","body":"hi"}]}"#,
        ),
        ("agentic_skeleton", r#"{"source":"fn main() {}"}"#),
        (
            "agentic_index",
            r#"{"files":[{"path":"a.rs","source":"fn a(){}"}]}"#,
        ),
        (
            "agentic_rag",
            r#"{"query":"x","files":[{"path":"a.md","source":"x y"}]}"#,
        ),
        (
            "agentic_prompt",
            r#"{"task":"t","input":"i","output":"o","gate":"g"}"#,
        ),
        ("agentic_memory_store", r#"{"text":"contract memory"}"#),
        ("agentic_memory_recall", r#"{"query":"contract"}"#),
        ("agentic_tool_output", r#"{"text":"ok"}"#),
        ("agentic_state_write", r#"{"text":"S\nNext: 94.2"}"#),
        (
            "agentic_plan",
            r#"{"goal":"g","steps":[{"action":"a","gate":"t"}]}"#,
        ),
        (
            "agentic_gate",
            r#"{"goal":"g","steps":[{"action":"a","gate":"t"}],"schema_version":2,"verdict":"pass","evidence":[{"kind":"test","summary":"cargo test 84 passed","reference":"STATE.md"}]}"#,
        ),
        (
            "agentic_handoff",
            r#"{"goal":"g","steps":[{"action":"a","gate":"t"}],"verdict":"pass","next":"94.2"}"#,
        ),
        ("agentic_state_read", "{}"),
    ];
    for (name, args) in calls {
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
        );
        let response = handle_line_session(&line, &dir, &mut session).unwrap_or_default();
        assert!(!response.contains("unknown field"), "{name}: {response}");
        assert!(response.contains("\"isError\":false"), "{name}: {response}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recorded_gate_enforcement() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-gate943-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 94.4\n").expect("state");
    let steps = r#"[{"action":"a","gate":"t"}]"#;
    let handoff = format!(r#"{{"goal":"g","steps":{steps},"verdict":"pass","next":"94.4"}}"#);
    // No gate recorded.
    assert_eq!(run("handoff", &dir, &handoff).0, 2);
    // Failed gate recorded.
    let gate_fail = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"fail","evidence":[{{"kind":"log","summary":"cargo test failed as recorded","reference":"STATE.md"}}],"reason":"cargo test 1 failed in gate","next_action":"fix the failing gate test"}}"#
    );
    assert_eq!(run("gate", &dir, &gate_fail).0, 0);
    assert_eq!(run("handoff", &dir, &handoff).0, 2);
    // Recorded pass, unchanged.
    let gate_pass = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"cargo test passed password=FAKEEXAMPLE123","reference":"STATE.md"}}]}}"#
    );
    assert_eq!(run("gate", &dir, &gate_pass).0, 0);
    let (code, out) = run("handoff", &dir, &handoff);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("DONE -> NEXT 94.4"));
    // Changed steps.
    let changed =
        r#"{"goal":"g","steps":[{"action":"b","gate":"t"}],"verdict":"pass","next":"94.4"}"#;
    assert_eq!(run("handoff", &dir, changed).0, 2);
    // Evidence redacted, only in state.json.
    let stored = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("state.json");
    assert!(!stored.contains("FAKEEXAMPLE123"));
    assert!(stored.contains("gate_fingerprint"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn protocol_version_supported_only() {
    let dir = std::env::temp_dir();
    let mut s = Session::default();
    let ok = handle_line_session(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#, &dir, &mut s).unwrap_or_default();
    assert!(ok.contains("2024-11-05") && !ok.contains("error"), "{ok}");
    let mut s = Session::default();
    let bad = handle_line_session(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}"#, &dir, &mut s).unwrap_or_default();
    assert!(bad.contains("unsupported protocolVersion"), "{bad}");
    assert!(!bad.contains("\"protocolVersion\":\"2099-01-01\""), "{bad}");
}

#[test]
fn bounded_framing_cases() {
    use agentic_loop::mcp::{read_frame, Frame, MAX_FRAME_BYTES};
    // Exact limit accepted.
    let exact = format!("{}\n", "x".repeat(MAX_FRAME_BYTES));
    assert!(
        matches!(read_frame(&mut exact.as_bytes()), Frame::Line(l) if l.len() == MAX_FRAME_BYTES)
    );
    // Oversized rejected, next request usable.
    let mut input = format!("{}\n{{\"ok\":1}}\n", "x".repeat(MAX_FRAME_BYTES * 2));
    let mut reader = input.as_bytes();
    assert!(matches!(read_frame(&mut reader), Frame::Oversized));
    assert!(matches!(read_frame(&mut reader), Frame::Line(l) if l == "{\"ok\":1}"));
    input.clear();
    // Invalid UTF-8.
    let bad: &[u8] = &[0xff, 0xfe, b'\n'];
    assert!(matches!(read_frame(&mut &bad[..]), Frame::InvalidUtf8));
    // EOF without newline, and empty EOF.
    assert!(matches!(read_frame(&mut "partial".as_bytes()), Frame::Line(l) if l == "partial"));
    assert!(matches!(read_frame(&mut "".as_bytes()), Frame::Eof));
}

#[test]
fn structured_gate_evidence() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-gate05-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tests")).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 06\n").expect("state");
    std::fs::write(dir.join("tests/gate.rs"), "// evidence\n").expect("evidence file");
    let steps = r#"[{"action":"a","gate":"cargo test"}]"#;
    let pass = |summary: &str, reference: &str| {
        format!(
            r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"{summary}","reference":"{reference}"}}]}}"#
        )
    };
    // Generic summaries and empty evidence are rejected.
    assert_eq!(run("gate", &dir, &pass("done", "tests/gate.rs")).0, 2);
    assert_eq!(run("gate", &dir, &pass("ok", "tests/gate.rs")).0, 2);
    let empty = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[]}}"#
    );
    assert_eq!(run("gate", &dir, &empty).0, 2);
    // Missing, escaping, and absolute references are rejected.
    assert_eq!(
        run(
            "gate",
            &dir,
            &pass("cargo test 42 passed", "tests/missing.rs")
        )
        .0,
        2
    );
    assert_eq!(
        run("gate", &dir, &pass("cargo test 42 passed", "../outside.rs")).0,
        2
    );
    assert_eq!(
        run("gate", &dir, &pass("cargo test 42 passed", "/etc/hostname")).0,
        2
    );
    // Windows separators resolve inside the workspace.
    let (code, out) = run(
        "gate",
        &dir,
        &pass("cargo test 42 passed", "tests\\\\gate.rs"),
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("fnv1a64-non-cryptographic"), "{out}");
    assert!(out.contains("asserted_by_host"), "{out}");
    // FAIL/BLOCKED need specific reason and next_action.
    let fail = |extra: &str| {
        format!(
            r#"{{"goal":"g2","steps":{steps},"schema_version":2,"verdict":"fail","evidence":[{{"kind":"log","summary":"cargo test failed as recorded","reference":"STATE.md"}}] {extra}}}"#
        )
    };
    assert_eq!(run("gate", &dir, &fail("")).0, 2);
    assert_eq!(
        run(
            "gate",
            &dir,
            &fail(r#","reason":"cargo test 1 failed in gate""#)
        )
        .0,
        2
    );
    assert_eq!(
        run(
            "gate",
            &dir,
            &fail(
                r#","reason":"cargo test 1 failed in gate","next_action":"fix the failing gate test""#
            )
        )
        .0,
        0
    );
    // Attempts cap: same goal/steps, fourth gate record is blocked.
    for _ in 0..3 {
        assert_eq!(
            run("gate", &dir, &pass("cargo test 42 passed", "tests/gate.rs")).0,
            0
        );
    }
    assert_eq!(
        run("gate", &dir, &pass("cargo test 42 passed", "tests/gate.rs")).0,
        2
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn gate_reference_symlink_escape_rejected() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-gate05-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::os::unix::fs::symlink("/etc/hostname", dir.join("evidence.txt")).expect("symlink");
    let gate = r#"{"goal":"g","steps":[{"action":"a","gate":"t"}],"schema_version":2,"verdict":"pass","evidence":[{"kind":"file","summary":"evidence file reviewed fully","reference":"evidence.txt"}]}"#;
    assert_eq!(run("gate", &dir, gate).0, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gate_schema_version_enforced() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 12\n").expect("state");
    let steps = r#"[{"action":"a","gate":"cargo test"}]"#;
    let evidence = r#"[{"kind":"test","summary":"cargo test 92 passed","reference":"STATE.md"}]"#;
    let gate = |extra: &str, evidence: &str| {
        format!(r#"{{"goal":"g","steps":{steps},{extra}"verdict":"pass","evidence":{evidence}}}"#)
    };
    // Current schema accepted.
    let (code, out) = run("gate", &dir, &gate(r#""schema_version":2,"#, evidence));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\"schema_version\":2"), "{out}");
    // Missing version rejected.
    let (code, out) = run("gate", &dir, &gate("", evidence));
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("schema_version missing"), "{out}");
    // Old implicit version 1 rejected.
    let (code, out) = run("gate", &dir, &gate(r#""schema_version":1,"#, evidence));
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("unsupported"), "{out}");
    // Unknown version rejected.
    let (code, out) = run("gate", &dir, &gate(r#""schema_version":99,"#, evidence));
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("unsupported"), "{out}");
    // Empty evidence rejected.
    let (code, out) = run("gate", &dir, &gate(r#""schema_version":2,"#, "[]"));
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("non-empty"), "{out}");
    // Empty kind, summary, or reference rejected.
    for item in [
        r#"[{"kind":"","summary":"cargo test 92 passed","reference":"STATE.md"}]"#,
        r#"[{"kind":"test","summary":"","reference":"STATE.md"}]"#,
        r#"[{"kind":"test","summary":"cargo test 92 passed","reference":""}]"#,
    ] {
        let (code, out) = run("gate", &dir, &gate(r#""schema_version":2,"#, item));
        assert_eq!(code, 2, "{item}: {out}");
        assert!(out.contains("empty"), "{item}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
