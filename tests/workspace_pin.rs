//! Workspace pinning + asserted_host: real binary, cross-process.
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-pin10-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.canonicalize().expect("canonical temp")
}

fn session(cwd: &PathBuf, pin: &PathBuf, client: &str, calls: &[String]) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentic-loop"))
        .current_dir(cwd)
        .arg("--workspace")
        .arg(pin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn binary");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2024-11-05","capabilities":{{}},"clientInfo":{{"name":"{client}","version":"1.0"}}}}}}"#
    )
    .expect("initialize");
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .expect("initialized");
    for call in calls {
        writeln!(stdin, "{call}").expect("tool call");
    }
    stdin.flush().expect("flush");
    let mut responses = Vec::new();
    let mut line = String::new();
    while responses.len() < calls.len() + 1 {
        line.clear();
        let read = stdout.read_line(&mut line).expect("read response");
        assert!(read > 0, "binary closed stdout early");
        responses.push(line.trim().to_string());
    }
    drop(stdin);
    assert!(child.wait().expect("wait").success());
    responses
}

fn call(id: u64, name: &str, arguments: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#
    )
}

#[test]
fn same_pin_different_cwd_continuity_and_asserted_host() {
    let workspace = temp("ws");
    let cwd_a = temp("cwd-a");
    let cwd_b = temp("cwd-b");
    std::fs::write(workspace.join("STATE.md"), "# STATE\nNext: 11\n").expect("state");
    let steps = r#"[{"action":"a","gate":"cargo test"}]"#;
    let a = session(
        &cwd_a,
        &workspace,
        "host-a",
        &[
            call(
                2,
                "agentic_state_write",
                r#"{"text":"pinned work\nNext: 11"}"#,
            ),
            call(
                3,
                "agentic_gate",
                &format!(
                    r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"cargo test 90 passed","reference":"STATE.md"}}]}}"#
                ),
            ),
        ],
    );
    assert!(
        a.iter().all(|line| !line.contains("\"isError\":true")),
        "{a:?}"
    );
    // Different cwd, same pin, different asserted host: accepted.
    let b = session(
        &cwd_b,
        &workspace,
        "host-b",
        &[
            call(2, "agentic_state_read", "{}"),
            call(
                3,
                "agentic_handoff",
                &format!(r#"{{"goal":"g","steps":{steps},"verdict":"pass","next":"11"}}"#),
            ),
        ],
    );
    let joined = b.join("\n");
    assert!(joined.contains("pinned work"), "{joined}");
    assert!(joined.contains("host-a/1.0"), "{joined}");
    assert!(joined.contains("DONE -> NEXT 11"), "{joined}");
    // Different pin: no state, handoff rejected.
    let other = temp("other");
    std::fs::write(other.join("STATE.md"), "# STATE\nNext: 11\n").expect("state");
    let c = session(
        &cwd_b,
        &other,
        "host-b",
        &[call(
            2,
            "agentic_handoff",
            &format!(r#"{{"goal":"g","steps":{steps},"verdict":"pass","next":"11"}}"#),
        )],
    );
    assert!(c.join("\n").contains("\"isError\":true"), "{c:?}");
    for dir in [workspace, cwd_a, cwd_b, other] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn arg_env_pin_mismatch_rejected() {
    let workspace = temp("mismatch-ws");
    let other = temp("mismatch-other");
    let output = Command::new(env!("CARGO_BIN_EXE_agentic-loop"))
        .arg("--workspace")
        .arg(&workspace)
        .env("AGENTIC_LOOP_WORKSPACE", &other)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run binary");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("workspace pin mismatch"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = std::fs::remove_dir_all(workspace);
    let _ = std::fs::remove_dir_all(other);
}
