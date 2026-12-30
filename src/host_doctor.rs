//! Doctor: validate host integration in a target project.
//!
//! Usage: `agentic-loop doctor [target]` prints JSON checks and
//! exits 0 when all pass, 2 otherwise. It never modifies files.
//! Each failure names the check and one exact fix command.

use std::path::Path;

use crate::budget::estimate_tokens;
use crate::json::{self, Value};

// ============================ SETTINGS ============================
// STATE.md budget in estimated tokens (canonical protocol).
pub const MAX_STATE_TOKENS: u64 = 700;
// Helper binary the MCP configs launch, relative to the target.
pub const HELPER_BINARY: &str = "target/release/agentic-loop";
// ==================================================================

#[derive(Debug)]
struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
    fix: String,
}

fn read(target: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(target.join(path)).ok()
}

fn install_fix(target: &Path) -> String {
    format!("agentic-loop install {}", target.display())
}

/// Run all checks against `target`. Read-only.
fn checks(target: &Path) -> Vec<Check> {
    let mut out = Vec::new();
    // AGENTS.md: present and current (stale = differs from embedded).
    let agents = read(target, "AGENTS.md");
    out.push(Check {
        name: "agents_md",
        ok: agents.as_deref() == Some(include_str!("../AGENTS.md")),
        detail: match &agents {
            None => "AGENTS.md missing".into(),
            Some(_) if agents.as_deref() != Some(include_str!("../AGENTS.md")) => {
                "AGENTS.md stale (differs from canonical)".into()
            }
            Some(_) => "AGENTS.md current".into(),
        },
        fix: install_fix(target),
    });
    // STATE.md: present, has a Next line, within budget.
    let state = read(target, "STATE.md");
    let (state_ok, state_detail) = match &state {
        None => (false, "STATE.md missing".to_string()),
        Some(text) if !text.lines().any(|line| line.starts_with("Next:")) => {
            (false, "STATE.md has no Next: line".to_string())
        }
        Some(text) if estimate_tokens(text) > MAX_STATE_TOKENS => (
            false,
            format!(
                "STATE.md {} tokens over {MAX_STATE_TOKENS} budget",
                estimate_tokens(text)
            ),
        ),
        Some(_) => (true, "STATE.md valid".to_string()),
    };
    out.push(Check {
        name: "state_md",
        ok: state_ok,
        detail: state_detail,
        fix: if state.is_none() {
            install_fix(target)
        } else {
            format!(
                "compress STATE.md to <= {MAX_STATE_TOKENS} tokens with a Next: line, then rerun doctor"
            )
        },
    });
    // MCP config: at least one known config launching our server.
    let configs = [".mcp.json", ".codex/config.toml", ".gemini/settings.json"];
    let mcp_ok = configs.iter().any(|path| {
        read(target, path)
            .map(|text| text.contains("agentic-loop") && text.contains("mcp"))
            .unwrap_or(false)
    });
    out.push(Check {
        name: "mcp_config",
        ok: mcp_ok,
        detail: if mcp_ok {
            "MCP config launches agentic-loop mcp".into()
        } else {
            "no MCP config launching agentic-loop mcp".into()
        },
        fix: install_fix(target),
    });
    // Adapters: at least one present; present ones must be current.
    let adapters: [(&str, &str); 5] = [
        ("CLAUDE.md", include_str!("../CLAUDE.md")),
        ("GEMINI.md", include_str!("../GEMINI.md")),
        (
            ".github/muse-instructions.md",
            include_str!("../.github/muse-instructions.md"),
        ),
        (
            ".cursor/rules/agentic-loop.mdc",
            include_str!("../.cursor/rules/agentic-loop.mdc"),
        ),
        ("agent/SYSTEM.md", include_str!("../agent/SYSTEM.md")),
    ];
    let mut present = 0;
    let mut stale: Vec<&str> = Vec::new();
    for (path, expected) in adapters {
        if let Some(current) = read(target, path) {
            present += 1;
            if current != expected {
                stale.push(path);
            }
        }
    }
    out.push(Check {
        name: "adapters",
        ok: present > 0 && stale.is_empty(),
        detail: if present == 0 {
            "no host adapter present".into()
        } else if stale.is_empty() {
            format!("{present} adapter(s) current")
        } else {
            format!("stale adapter(s): {}", stale.join(", "))
        },
        fix: install_fix(target),
    });
    // Helper binary: built in the target or beside this executable.
    let in_target = target.join(HELPER_BINARY).is_file();
    let beside_self = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("agentic-loop")))
        .map(|path| path.is_file())
        .unwrap_or(false);
    out.push(Check {
        name: "helper_binary",
        ok: in_target || beside_self,
        detail: if in_target {
            format!("{HELPER_BINARY} present")
        } else if beside_self {
            "helper binary beside doctor executable".into()
        } else {
            format!("{HELPER_BINARY} unavailable")
        },
        fix: format!(
            "cargo build --release --manifest-path {}/Cargo.toml",
            target.display()
        ),
    });
    out
}

/// JSON report: `{"ok":bool,"checks":[{name,status,detail,fix}]}`.
pub fn report_json(target: &Path) -> (bool, String) {
    let all = checks(target);
    let ok = all.iter().all(|check| check.ok);
    let text = |value: &str| Value::String(value.to_string());
    let body = Value::Object(vec![
        ("ok".into(), Value::Bool(ok)),
        (
            "checks".into(),
            Value::Array(
                all.iter()
                    .map(|check| {
                        Value::Object(vec![
                            ("name".into(), text(check.name)),
                            (
                                "status".into(),
                                text(if check.ok { "pass" } else { "fail" }),
                            ),
                            ("detail".into(), text(&check.detail)),
                            ("fix".into(), text(if check.ok { "" } else { &check.fix })),
                        ])
                    })
                    .collect(),
            ),
        ),
    ]);
    (ok, json::stringify(&body).unwrap_or_else(|_| "{}".into()))
}

/// CLI entry: `doctor [target]` (default current directory).
pub fn run_cli(args: &[String]) -> i32 {
    let target = args.first().map(String::as_str).unwrap_or(".");
    let (ok, report) = report_json(Path::new(target));
    println!("{report}");
    if ok {
        0
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agentic-doctor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp target");
        dir
    }

    #[test]
    fn missing_everything_names_each_failure_with_fix() {
        let dir = target("empty");
        let (ok, report) = report_json(&dir);
        assert!(!ok);
        for name in ["agents_md", "state_md", "mcp_config", "adapters"] {
            assert!(report.contains(name), "{report}");
        }
        assert!(report.contains("STATE.md missing"), "{report}");
        assert!(report.contains("agentic-loop install"), "{report}");
        // Doctor modified nothing.
        assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installed_project_passes_and_stale_adapter_fails() {
        let dir = target("installed");
        crate::host_install::install(&dir, &["claude".to_string()], false).expect("install");
        std::fs::create_dir_all(dir.join("target/release")).expect("release dir");
        std::fs::write(dir.join(HELPER_BINARY), "fake").expect("helper");
        let (ok, report) = report_json(&dir);
        assert!(ok, "{report}");
        std::fs::write(dir.join("CLAUDE.md"), "stale\n").expect("stale");
        let (ok, report) = report_json(&dir);
        assert!(!ok);
        assert!(report.contains("stale adapter"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_state_fails() {
        let dir = target("state");
        crate::host_install::install(&dir, &["codex".to_string()], false).expect("install");
        std::fs::write(dir.join("STATE.md"), "# STATE\nno next line\n").expect("state");
        let (ok, report) = report_json(&dir);
        assert!(!ok);
        assert!(report.contains("no Next: line"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
