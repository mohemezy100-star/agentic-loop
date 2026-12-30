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
    let mut session = Session { initialized: true };
    let response = handle_line_session("not json", &dir, &mut session).unwrap_or_default();
    assert!(response.contains("error"));
}
