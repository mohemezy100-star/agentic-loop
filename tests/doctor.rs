//! Doctor fixtures: correct + broken per host, read-only proof.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use agentic_loop::doctor::{parse_args, run, Options};

static N: AtomicUsize = AtomicUsize::new(0);

fn fixture(host: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-doctor02-{host}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let version = env!("CARGO_PKG_VERSION");
    std::fs::write(
        dir.join("STATE.md"),
        format!("# STATE\nVersion {version}\nNext: 03\n"),
    )
    .expect("state");
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"agentic-loop\"\nversion = \"{version}\"\nedition = \"2021\"\n\n[dependencies]\n"
        ),
    )
    .expect("cargo");
    std::fs::write(dir.join("README.md"), format!("# agentic-loop {version}\n")).expect("readme");
    // Fake installed binary: stat-checked only, never executed.
    let binary_name = if cfg!(windows) {
        "agentic-loop.exe"
    } else {
        "agentic-loop"
    };
    let binary = dir.join(binary_name);
    std::fs::write(&binary, "fake binary").expect("binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let command = binary.display().to_string().replace('\\', "/");
    let wrapper = "Read AGENTS.md and STATE.md before any work.\n";
    let pin = dir
        .canonicalize()
        .expect("canonical fixture")
        .display()
        .to_string()
        .replace('\\', "/");
    let json_config = format!(
        "{{\"mcpServers\":{{\"agentic-loop\":{{\"command\":\"{command}\",\"args\":[\"--workspace\",\"{pin}\"]}}}}}}"
    );
    match host {
        "codex" => {
            std::fs::write(dir.join("AGENTS.md"), wrapper).expect("wrapper");
            std::fs::create_dir_all(dir.join(".codex")).expect("codex dir");
            std::fs::write(
                dir.join(".codex/config.toml"),
                format!(
                    "[mcp_servers.agentic-loop]\ncommand = \"{command}\"\nargs = [\"--workspace\", \"{pin}\"]\n"
                ),
            )
            .expect("codex config");
        }
        "claude" => {
            std::fs::write(dir.join("CLAUDE.md"), wrapper).expect("wrapper");
            std::fs::write(dir.join(".mcp.json"), json_config).expect("claude config");
        }
        "deepseek" => {
            std::fs::create_dir_all(dir.join("agent/configs")).expect("agent dir");
            std::fs::write(dir.join("agent/DEEPSEEK_SYSTEM.md"), wrapper).expect("wrapper");
            std::fs::write(dir.join("agent/configs/generic-mcp.json"), json_config)
                .expect("deepseek config");
        }
        "qoder" => {
            std::fs::create_dir_all(dir.join("agent/configs")).expect("agent dir");
            std::fs::write(dir.join("agent/QODER.md"), wrapper).expect("wrapper");
            std::fs::write(dir.join("agent/configs/generic-mcp.json"), json_config)
                .expect("qoder config");
        }
        _ => {
            std::fs::create_dir_all(dir.join("agent/configs")).expect("agent dir");
            std::fs::write(dir.join("AGENTS.md"), wrapper).expect("wrapper");
            std::fs::write(dir.join("agent/configs/generic-mcp.json"), json_config)
                .expect("generic config");
        }
    }
    dir
}

fn wrapper_rel(host: &str) -> &'static str {
    match host {
        "claude" => "CLAUDE.md",
        "deepseek" => "agent/DEEPSEEK_SYSTEM.md",
        "qoder" => "agent/QODER.md",
        _ => "AGENTS.md",
    }
}

fn options(host: &str) -> Options {
    Options {
        host: Some(host.to_string()),
        config: None,
        workspace: None,
        scan_state: false,
    }
}

#[test]
fn correct_fixture_passes_per_host() {
    for host in ["codex", "claude", "deepseek", "qoder", "generic"] {
        let dir = fixture(host);
        let (code, report) = run(&dir, &options(host));
        assert_eq!(code, 0, "{host}: {report}");
        assert!(!report.contains("FAIL"), "{host}: {report}");
        assert!(report.contains("tools/list = 14"), "{host}: {report}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn broken_bare_entry_fails_per_host() {
    for host in ["codex", "claude", "deepseek", "qoder", "generic"] {
        let dir = fixture(host);
        // Bare entry: config present, wrapper removed.
        std::fs::remove_file(dir.join(wrapper_rel(host))).expect("remove wrapper");
        let (code, report) = run(&dir, &options(host));
        assert_eq!(code, 1, "{host}: {report}");
        assert!(report.contains("FAIL"), "{host}: {report}");
        assert!(report.contains("wrapper missing"), "{host}: {report}");
        assert!(report.contains("insert wrapper"), "{host}: {report}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn broken_entry_args_and_missing_command_fail() {
    let dir = fixture("generic");
    std::fs::write(
        dir.join("agent/configs/generic-mcp.json"),
        "{\"mcpServers\":{\"agentic-loop\":{\"command\":\"/nonexistent/agentic-loop\",\"args\":[\"mcp\"]}}}",
    )
    .expect("broken config");
    let (code, report) = run(&dir, &options("generic"));
    assert_eq!(code, 1, "{report}");
    assert!(
        report.contains("args must be [] or [--workspace, PATH]"),
        "{report}"
    );
    assert!(report.contains("command not found"), "{report}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn snapshot(dir: &Path, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            snapshot(&path, out);
        } else {
            out.push((
                path.display().to_string(),
                std::fs::read_to_string(&path).unwrap_or_default(),
            ));
        }
    }
}

#[test]
fn doctor_is_read_only() {
    let dir = fixture("codex");
    let mut before = Vec::new();
    snapshot(&dir, &mut before);
    let _ = run(&dir, &Options::default());
    let mut after = Vec::new();
    snapshot(&dir, &mut after);
    assert_eq!(before, after);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_args_validated() {
    assert!(parse_args(&["--host".into(), "codex".into()]).is_ok());
    assert!(parse_args(&["--host".into(), "claude-code".into()]).is_ok());
    assert!(parse_args(&["--host".into(), "nope".into()]).is_err());
    assert!(parse_args(&["--config".into(), "x.json".into()]).is_err());
    assert!(parse_args(&["--install".into()]).is_err());
}

#[cfg(unix)]
#[test]
fn state_symlink_fails() {
    let dir = fixture("generic");
    std::fs::remove_file(dir.join("STATE.md")).expect("remove state");
    std::os::unix::fs::symlink("/etc/hostname", dir.join("STATE.md")).expect("symlink");
    let (code, report) = run(&dir, &options("generic"));
    assert_eq!(code, 1, "{report}");
    assert!(report.contains("STATE.md is a symlink"), "{report}");
    let _ = std::fs::remove_dir_all(&dir);
}
