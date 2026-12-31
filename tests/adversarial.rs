//! Step 93 host-only adversarial: no standalone surfaces remain.
use agentic_loop::mcp::{handle_line_session, terminal_refusal, Session};
use std::path::PathBuf;

#[test]
fn terminal_launch_refused() {
    assert!(terminal_refusal(true, false).is_some());
    assert!(terminal_refusal(false, true).is_some());
    assert!(terminal_refusal(false, false).is_none());
}
#[test]
fn initialize_required_before_tools() {
    let dir = PathBuf::from(".");
    let mut session = Session::default();
    let early = handle_line_session(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        &dir,
        &mut session,
    )
    .unwrap_or_default();
    assert!(early.contains("initialize required"), "{early}");
    let init = handle_line_session(
        r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#,
        &dir,
        &mut session,
    )
    .unwrap_or_default();
    assert!(init.contains("2024-11-05"));
    let list = handle_line_session(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
        &dir,
        &mut session,
    )
    .unwrap_or_default();
    assert!(list.contains("agentic_state_read") && list.contains("agentic_compress"));
}
#[test]
fn no_operational_surfaces_in_source() {
    let main = include_str!("../src/main.rs");
    for forbidden in ["\"serve\"", "dashboard", "\"bench\"", "curl", "TcpListener"] {
        assert!(!main.contains(forbidden), "main contains {forbidden}");
    }
    let lib = include_str!("../src/lib.rs");
    for module in [
        "api",
        "auth",
        "server",
        "ssrf",
        "provider",
        "cli_runner",
        "frontend",
    ] {
        assert!(
            !lib.contains(&format!("pub mod {module};")),
            "module {module}"
        );
    }
}
#[test]
fn mcp_malformed_bounded() {
    let dir = PathBuf::from(".");
    let mut session = Session {
        initialized: true,
        asserted_host: None,
    };
    let response = handle_line_session("not json", &dir, &mut session).unwrap_or_default();
    assert!(response.contains("error"));
}

#[test]
fn schemas_14_tools_and_invalid_args_no_mutation() {
    use agentic_loop::host_cli::run;
    let dir = std::env::temp_dir().join(format!("agentic-schema95-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("STATE.md"), "# STATE\nKEEP\n").expect("state");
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
    for name in [
        "agentic_compress",
        "agentic_context",
        "agentic_skeleton",
        "agentic_index",
        "agentic_rag",
        "agentic_prompt",
        "agentic_memory_store",
        "agentic_memory_recall",
        "agentic_tool_output",
        "agentic_state_write",
        "agentic_plan",
        "agentic_gate",
        "agentic_handoff",
        "agentic_state_read",
    ] {
        assert!(list.contains(name), "{name}");
    }
    assert_eq!(list.matches("inputSchema").count(), 14);
    assert!(list.contains("\"additionalProperties\":false"));
    for (command, input) in [
        ("tool-output", "{}"),
        ("state-write", r#"{"text":"x","unknown":1}"#),
        ("plan", r#"{"goal":123}"#),
        ("gate", "{}"),
        ("handoff", r#"{"goal":"g","bogus":true}"#),
    ] {
        let (code, _) = run(command, &dir, input);
        assert_eq!(code, 2, "{command}");
    }
    let big = format!(r#"{{"text":"{}"}}"#, "x".repeat(4 * 1024 * 1024 + 1));
    assert_eq!(run("state-write", &dir, &big).0, 2);
    assert_eq!(
        std::fs::read_to_string(dir.join("STATE.md")).expect("keep"),
        "# STATE\nKEEP\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redaction_all_families_absent() {
    use agentic_loop::redact::redact;
    let tail = ["FAKE", "EXAMPLE", "0123456789abcdef0123456789"].join("");
    let cases: Vec<String> = [
        format!("sk-{tail}"),
        format!("sk-proj-{tail}"),
        format!("github_pat_{tail}"),
        format!("ghp_{tail}"),
        format!("gho_{tail}"),
        format!("glpat-{tail}"),
        format!("npm_{tail}"),
        format!("AIza{tail}"),
        format!("AKIA{}", &tail[..16]),
        format!("ASIA{}", &tail[..16]),
        format!("xoxb-{tail}"),
        format!("xoxp-{tail}"),
        format!("Bearer {tail}"),
        format!("eyJ{tail}.eyJ{tail}.{tail}"),
        format!("postgres://user:{tail}@host/db"),
        format!("password={tail}"),
        format!("passwd: {tail}"),
        format!("pwd={tail}"),
        format!("secret={tail}"),
        format!("token={tail}"),
        format!("api_key={tail}"),
        format!("access_token: {tail}"),
        format!("private_key={tail}"),
        format!("{{\"password\":\"{tail}\"}}"),
    ]
    .into_iter()
    .collect();
    for case in &cases {
        let out = redact(case);
        assert!(!out.contains("FAKEEXAMPLE"), "{case} -> {out}");
        assert!(out.contains("[REDACTED]"), "{case} -> {out}");
    }
    let key = format!("-----BEGIN PRIVATE KEY-----\n{tail}\n-----END PRIVATE KEY-----");
    assert!(!redact(&key).contains("FAKEEXAMPLE"));
    let json = format!("{{\"password\":\"{tail}\"}}");
    assert_eq!(redact(&json), "{\"password\":\"[REDACTED]\"}");
    assert_eq!(redact("token count is 42"), "token count is 42");
    assert_eq!(redact("password"), "password");
    assert_eq!(redact("password: "), "password: ");
}

#[cfg(unix)]
#[test]
fn symlink_writes_refused() {
    use agentic_loop::host_cli::run;
    let base = std::env::temp_dir().join(format!("agentic-sym951-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let ws = base.join("ws");
    std::fs::create_dir_all(ws.join(".agentic")).expect("ws");
    let outside = base.join("outside.txt");
    std::fs::write(&outside, "ORIGINAL").expect("outside");
    // memory symlink
    std::os::unix::fs::symlink(&outside, ws.join(".agentic/memory.jsonl")).expect("link");
    assert_eq!(run("memory-store", &ws, r#"{"text":"hello memory"}"#).0, 2);
    // state JSON symlink
    std::os::unix::fs::symlink(&outside, ws.join(".agentic/state.json")).expect("link2");
    assert_eq!(run("state-write", &ws, r#"{"text":"S\nNext: x"}"#).0, 2);
    std::fs::remove_file(ws.join(".agentic/state.json")).expect("rm");
    // STATE.md.tmp symlink
    std::os::unix::fs::symlink(&outside, ws.join("STATE.md.tmp")).expect("link3");
    assert_eq!(run("state-write", &ws, r#"{"text":"S\nNext: x"}"#).0, 2);
    assert_eq!(std::fs::read_to_string(&outside).expect("read"), "ORIGINAL");
    // Escaping parent
    let esc = base.join("esc");
    std::fs::create_dir_all(&esc).expect("esc");
    assert!(agentic_loop::safe_write::write_atomic(&ws, &esc.join("f.txt"), "x").is_err());
    // Normal write
    std::fs::remove_file(ws.join("STATE.md.tmp")).expect("rm2");
    assert_eq!(run("state-write", &ws, r#"{"text":"S\nNext: x"}"#).0, 0);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn sha256_known_answers() {
    use agentic_loop::sha256::sha256_hex;
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}
