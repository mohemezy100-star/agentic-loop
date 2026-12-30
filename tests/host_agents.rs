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
