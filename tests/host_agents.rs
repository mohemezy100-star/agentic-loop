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
            r#"{"goal":"g","verdict":"pass","evidence":""}"#
        )
        .0,
        2
    );
    assert_eq!(
        run(
            "gate",
            &dir,
            r#"{"goal":"g","verdict":"pass","evidence":"62 passed"}"#
        )
        .0,
        0
    );
    let (code, out) = run(
        "handoff",
        &dir,
        r#"{"goal":"g","verdict":"fail","next":"97"}"#,
    );
    assert_eq!(code, 2);
    assert!(!out.contains("DONE ->"), "{out}");
    assert_eq!(
        run(
            "handoff",
            &dir,
            r#"{"goal":"g","verdict":"pass","next":"98"}"#
        )
        .0,
        2
    );
    let (code, out) = run(
        "handoff",
        &dir,
        r#"{"goal":"g","verdict":"pass","next":"97"}"#,
    );
    assert_eq!(code, 0);
    assert!(out.contains("DONE -> NEXT 97"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
