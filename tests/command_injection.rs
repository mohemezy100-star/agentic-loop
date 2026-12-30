//! Command-injection tests. Nothing destructive runs: attacks
//! are validated (pure) or passed as inert data to a fake echo
//! agent in a temporary directory, and marker files must never
//! appear. Arguments containing shell operators remain inert.

use std::path::PathBuf;

use agentic_loop::cli_agents::AgentInfo;
use agentic_loop::cli_runner::run_agent;
use agentic_loop::tools::run::validate;

fn marker(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("agentic-injection-{name}-{}", std::process::id()))
}

#[test]
fn command_injection_operators_rejected_by_allowlist() {
    for args in [
        vec!["test", ";", "curl", "evil"],
        vec!["test", "&&", "curl", "evil"],
        vec!["test", "$(touch", "marker)"],
        vec!["test", "`touch marker`"],
        vec!["test", "|", "sh"],
        vec!["test", ">", "file"],
        vec!["status", "\nrm"],
    ] {
        assert!(validate("cargo", &args, &[]).is_err(), "{args:?}");
        assert!(validate("git", &args, &[]).is_err(), "{args:?}");
    }
    assert!(validate("cargo", &["test"], &[]).is_ok());
    assert!(validate("sh", &["-c", "id"], &[]).is_err());
    assert!(validate("/bin/sh", &[], &[]).is_err());
    assert!(validate("cargo", &["run"], &[]).is_err());
}

#[test]
fn command_injection_dangerous_flags_rejected() {
    for (program, args) in [
        ("git", vec!["-c", "core.pager=evil", "log"]),
        ("git", vec!["log", "--output=/tmp/agentic-escape"]),
        ("git", vec!["diff", "--output", "/tmp/agentic-escape"]),
        ("cargo", vec!["test", "--config=build.rustc-wrapper=evil"]),
        (
            "cargo",
            vec!["test", "--manifest-path", "/tmp/evil/Cargo.toml"],
        ),
        ("cargo", vec!["doc", "--open"]),
        ("cargo", vec!["build", "--target-dir", "/tmp/evil"]),
    ] {
        assert!(validate(program, &args, &[]).is_err(), "{program} {args:?}");
    }
}

#[cfg(unix)]
#[test]
fn command_injection_prompt_operators_remain_inert() {
    let dir = marker("agent");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let script = dir.join("echo-agent");
    std::fs::write(&script, "#!/bin/sh\ncat\nprintf 'args:%s\\n' \"$*\"\n").expect("script");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let target = dir.join("pwned");
    let prompt = format!(
        "; touch {} && $(touch {}) `touch {}`",
        target.display(),
        target.display(),
        target.display()
    );
    let agent = AgentInfo {
        name: "echo-agent".into(),
        path: Some(script),
        available: true,
    };
    let output = run_agent(&agent, &["echo-agent"], &[&prompt], &prompt).expect("run");
    assert!(output.output.contains("touch"));
    assert!(!target.exists(), "shell operators must remain inert data");
    // Unapproved agents never run.
    assert!(run_agent(&agent, &[], &[], "hi").is_err());
}
