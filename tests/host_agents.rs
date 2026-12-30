//! Host-layer integration tests: installer, adapters, CLI, MCP,
//! and text-only hosts. Temporary projects only; no network, no keys.

use std::path::PathBuf;

use agentic_loop::{host_cli, host_doctor, host_install, mcp};

fn project(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("agentic-host-agents-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    dir
}

fn agents(list: &[&str]) -> Vec<String> {
    list.iter().map(|agent| agent.to_string()).collect()
}

#[test]
fn host_agents_install_preserves_state_and_is_idempotent() {
    let dir = project("install");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: mine.\n").expect("state");
    std::fs::write(dir.join("CLAUDE.md"), "old\n").expect("adapter");
    let selected = agents(&["codex", "claude", "gemini", "deepseek", "qoder"]);
    host_install::install(&dir, &selected, false).expect("install");
    assert_eq!(
        std::fs::read_to_string(dir.join("STATE.md")).expect("state"),
        "# STATE\nNext: mine.\n"
    );
    assert!(
        dir.join("CLAUDE.md.bak").exists(),
        "replaced adapter backed up"
    );
    assert!(dir.join("agent/DEEPSEEK_SYSTEM.md").exists());
    assert!(dir.join("agent/QODER.md").exists());
    let second = host_install::install(&dir, &selected, false).expect("reinstall");
    assert!(
        second
            .actions
            .iter()
            .all(|a| a.starts_with("unchanged") || a.starts_with("preserve")),
        "{:?}",
        second.actions
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_agents_doctor_detects_adapter_drift() {
    let dir = project("drift");
    host_install::install(&dir, &agents(&["claude"]), false).expect("install");
    std::fs::create_dir_all(dir.join("target/release")).expect("release");
    std::fs::write(dir.join("target/release/agentic-loop"), "fake").expect("helper");
    let (ok, report) = host_doctor::report_json(&dir);
    assert!(ok, "{report}");
    std::fs::write(dir.join("CLAUDE.md"), "drifted\n").expect("drift");
    let (ok, report) = host_doctor::report_json(&dir);
    assert!(!ok);
    assert!(report.contains("stale adapter"), "{report}");
    assert!(report.contains("agentic-loop install"), "{report}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_agents_mcp_initialize_list_call() {
    let dir = project("mcp");
    host_install::install(&dir, &agents(&["claude"]), false).expect("install");
    let init = mcp::handle_line(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        &dir,
    )
    .expect("init");
    assert!(init.contains("agentic-loop"), "{init}");
    assert!(mcp::handle_line(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &dir
    )
    .is_none());
    let list =
        mcp::handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &dir).expect("list");
    for tool in [
        "agentic_compress",
        "agentic_state_read",
        "agentic_memory_recall",
    ] {
        assert!(list.contains(tool), "{list}");
    }
    assert!(list.contains("additionalProperties"), "{list}");
    let call = mcp::handle_line(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agentic_compress","arguments":{"text":"error at src/x.rs:1","budget_tokens":20}}}"#,
        &dir,
    )
    .expect("call");
    assert!(call.contains("before_tokens"), "{call}");
    assert!(call.contains("\"isError\":false"), "{call}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_agents_cli_json_errors_are_named() {
    let dir = project("cli");
    let (code, out) = host_cli::run("compress", &dir, "not json");
    assert_eq!(code, 2);
    assert!(out.contains("\"error\""), "{out}");
    assert!(out.contains("\"code\""), "{out}");
    let (code, out) = host_cli::run("skeleton", &dir, r#"{"path":"../outside.rs"}"#);
    assert_eq!(code, 2);
    assert!(out.contains("\"code\""), "{out}");
    let (code, out) = host_cli::run("nope", &dir, "{}");
    assert_eq!(code, 2);
    assert!(out.contains("unknown host command"), "{out}");
    let (code, out) = host_cli::run(
        "compress",
        &dir,
        r#"{"text":"error at src/x.rs:1","budget_tokens":20}"#,
    );
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_agents_deepseek_text_only_entry_markers() {
    let dir = project("deepseek");
    host_install::install(&dir, &agents(&["deepseek"]), false).expect("install");
    let entry =
        std::fs::read_to_string(dir.join("agent/DEEPSEEK_SYSTEM.md")).expect("deepseek entry");
    for marker in ["AGENTS.md", "STATE.md", "text-only", "agentic-loop mcp"] {
        assert!(entry.contains(marker), "missing {marker}: {entry}");
    }
    // Thin pointer: no duplicated rule blocks.
    assert!(entry.lines().count() <= 12, "{entry}");
    let _ = std::fs::remove_dir_all(&dir);
}
