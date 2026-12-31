//! Safe install command: list/print only, never writes.
use std::path::{Path, PathBuf};

use agentic_loop::doctor::host_statuses;
use agentic_loop::install::{config_block, render, HOST_IDS};

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

#[test]
fn list_matches_doctor_status() {
    let (code, stdout, stderr) = render(&args(&["--list"]), None);
    assert_eq!(code, 0);
    assert!(stderr.is_empty());
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 5);
    for (line, host) in lines.iter().zip(HOST_IDS) {
        assert!(line.starts_with(host), "{line}");
    }
    for (id, status, _) in host_statuses() {
        let host = match id {
            "claude" => "claude-code",
            "generic" => "generic-mcp",
            other => other,
        };
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with(host) && l.contains(status)),
            "{host} {status}: {stdout}"
        );
    }
}

#[test]
fn print_all_hosts_clean_stdout_warnings_stderr() {
    let exe = Path::new("/opt/agentic-loop");
    for host in HOST_IDS {
        let (code, stdout, stderr) = render(&args(&[host, "--print"]), Some(exe));
        assert_eq!(code, 0, "{host}");
        assert!(!stdout.contains("```"), "{host}: {stdout}");
        assert!(!stdout.contains("UNVERIFIED"), "{host}: {stdout}");
        assert!(!stdout.contains("VERIFIED"), "{host}: {stdout}");
        assert!(stdout.contains("/opt/agentic-loop"), "{host}: {stdout}");
        assert!(stderr.contains(host), "{host}: {stderr}");
        if host == "generic-mcp" {
            assert!(stderr.contains("verified transport only"), "{stderr}");
            assert!(stderr.contains("not named host compatibility"), "{stderr}");
        } else {
            assert!(stderr.contains("UNVERIFIED"), "{host}: {stderr}");
            assert!(stderr.contains("not tested in the real host"), "{stderr}");
        }
    }
}

#[test]
fn invalid_missing_extra_and_write_rejected() {
    for bad in [
        args(&["nope", "--print"]),
        args(&["codex"]),
        args(&["codex", "--print", "extra"]),
        args(&["--list", "extra"]),
        args(&[]),
    ] {
        let (code, stdout, stderr) = render(&bad, None);
        assert_ne!(code, 0, "{bad:?}");
        assert!(stdout.is_empty(), "{bad:?}");
        assert!(stderr.contains("usage:"), "{bad:?}: {stderr}");
    }
    // --write writes nothing: temp dir unchanged.
    let dir = std::env::temp_dir().join(format!("agentic-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("keep.txt"), "keep").expect("keep");
    for host in HOST_IDS {
        let (code, stdout, stderr) = render(&args(&[host, "--write"]), None);
        assert_ne!(code, 0, "{host}");
        assert!(stdout.is_empty(), "{host}");
        assert!(stderr.contains("refused"), "{host}: {stderr}");
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read dir")
        .map(|e| e.expect("entry").path())
        .collect();
    assert_eq!(entries.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn path_escaping_spaces_and_backslashes() {
    let exe = Path::new(r"C:\Program Files\agentic-loop\agentic-loop.exe");
    let json = config_block("generic-mcp", &exe.display().to_string()).expect("json");
    assert!(
        json.contains(r"C:\\Program Files\\agentic-loop\\agentic-loop.exe"),
        "{json}"
    );
    let toml = config_block("codex", &exe.display().to_string()).expect("toml");
    assert!(
        toml.contains(r"C:\\Program Files\\agentic-loop\\agentic-loop.exe"),
        "{toml}"
    );
    // Unresolved executable keeps placeholder and warns.
    let (code, stdout, stderr) = render(&args(&["codex", "--print"]), None);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("/absolute/path/to/agentic-loop"),
        "{stdout}"
    );
    assert!(stderr.contains("placeholder"), "{stderr}");
}
