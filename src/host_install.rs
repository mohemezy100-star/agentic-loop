//! Install the host layer into a target project.
//!
//! Usage: `agentic-loop install <target> [--agents a,b] [--dry-run]`.
//! Writes canonical `AGENTS.md`, a starter `STATE.md` only when the
//! target has none (existing STATE is always preserved), and the
//! selected hosts' thin adapters/configs. Replaced files are backed
//! up (`<file>.bak`, then `.bak1`, ...). Reinstalling identical
//! content writes nothing: installs are idempotent. All writes stay
//! inside the target; symlinked parents escaping it are refused.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Hosts installed when --agents is not given.
pub const DEFAULT_AGENTS: [&str; 3] = ["codex", "claude", "gemini"];
// Starter STATE for a fresh target; never overwrites an existing one.
const STARTER_STATE: &str = "# STATE\n\nNext: describe the first step here.\n";
// ==================================================================

/// One planned file: target-relative path and complete content.
struct Planned {
    path: &'static str,
    content: &'static str,
    preserve: bool,
}

fn planned(agents: &[String]) -> Result<Vec<Planned>> {
    let mut files = vec![
        Planned {
            path: "AGENTS.md",
            content: include_str!("../AGENTS.md"),
            preserve: false,
        },
        Planned {
            path: "STATE.md",
            content: STARTER_STATE,
            preserve: true,
        },
    ];
    for agent in agents {
        let extra: &[(&str, &str)] = match agent.as_str() {
            "codex" => &[(".codex/config.toml", include_str!("../agent/configs/codex.toml"))],
            "claude" => &[
                ("CLAUDE.md", include_str!("../CLAUDE.md")),
                (".mcp.json", include_str!("../agent/configs/claude-mcp.json")),
            ],
            "gemini" => &[
                ("GEMINI.md", include_str!("../GEMINI.md")),
                (
                    ".gemini/settings.json",
                    include_str!("../agent/configs/gemini-settings.json"),
                ),
            ],
            "cursor" => &[(
                ".cursor/rules/agentic-loop.mdc",
                include_str!("../.cursor/rules/agentic-loop.mdc"),
            )],
            "copilot" => &[(
                ".github/muse-instructions.md",
                include_str!("../.github/muse-instructions.md"),
            )],
            "generic" => &[
                ("agent/SYSTEM.md", include_str!("../agent/SYSTEM.md")),
                (
                    "agent/configs/generic-mcp.json",
                    include_str!("../agent/configs/generic-mcp.json"),
                ),
            ],
            "qoder" => &[("agent/QODER.md", include_str!("../agent/QODER.md"))],
            "deepseek" => &[(
                "agent/DEEPSEEK_SYSTEM.md",
                include_str!("../agent/DEEPSEEK_SYSTEM.md"),
            )],
            other => {
                return Err(Error::Invalid(format!(
                    "unknown agent: {other} (codex claude gemini cursor copilot generic qoder deepseek)"
                )))
            }
        };
        for (path, content) in extra {
            if !files.iter().any(|file| file.path == *path) {
                files.push(Planned {
                    path,
                    content,
                    preserve: false,
                });
            }
        }
    }
    Ok(files)
}

/// What one install did (or, dry-run, would do), per file.
#[derive(Debug, Default)]
pub struct Report {
    pub actions: Vec<String>,
}

fn backup_path(path: &Path) -> PathBuf {
    let mut candidate = path.with_extension(match path.extension() {
        Some(ext) => format!("{}.bak", ext.to_string_lossy()),
        None => "bak".to_string(),
    });
    let mut counter = 1;
    while candidate.exists() {
        candidate = path.with_extension(format!("bak{counter}"));
        counter += 1;
    }
    candidate
}

/// Install into `target`. The target must exist; nothing outside it
/// is ever written, and existing `STATE.md` is preserved.
pub fn install(target: &Path, agents: &[String], dry_run: bool) -> Result<Report> {
    let root = target
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("target not found: {}", target.display())))?;
    if !root.is_dir() {
        return Err(Error::Invalid("target is not a directory".into()));
    }
    let mut report = Report::default();
    for file in planned(agents)? {
        let destination = root.join(file.path);
        let existing = std::fs::read_to_string(&destination).ok();
        match existing.as_deref() {
            Some(_) if file.preserve => {
                report.actions.push(format!("preserve {}", file.path));
                continue;
            }
            Some(current) if current == file.content => {
                report.actions.push(format!("unchanged {}", file.path));
                continue;
            }
            _ => {}
        }
        if dry_run {
            let verb = if existing.is_some() {
                "replace"
            } else {
                "create"
            };
            report.actions.push(format!("{verb} {}", file.path));
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(Error::from)?;
            let real_parent = parent.canonicalize().map_err(Error::from)?;
            if !real_parent.starts_with(&root) {
                return Err(Error::Denied(format!(
                    "path escapes the target: {}",
                    file.path
                )));
            }
        }
        if destination.is_symlink() {
            return Err(Error::Denied(format!(
                "refusing to write through symlink: {}",
                file.path
            )));
        }
        if existing.is_some() {
            let backup = backup_path(&destination);
            std::fs::copy(&destination, &backup).map_err(Error::from)?;
            report.actions.push(format!(
                "backup {} -> {}",
                file.path,
                backup.strip_prefix(&root).unwrap_or(&backup).display()
            ));
        }
        std::fs::write(&destination, file.content).map_err(Error::from)?;
        report.actions.push(format!("write {}", file.path));
    }
    Ok(report)
}

/// CLI entry: `install <target> [--agents a,b] [--dry-run]`.
pub fn run_cli(args: &[String]) -> i32 {
    let mut target: Option<&str> = None;
    let mut agents: Vec<String> = DEFAULT_AGENTS.iter().map(|a| a.to_string()).collect();
    let mut dry_run = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dry-run" => dry_run = true,
            "--agents" => {
                index += 1;
                match args.get(index) {
                    Some(list) => agents = list.split(',').map(|a| a.trim().to_string()).collect(),
                    None => {
                        eprintln!(
                            "usage: agentic-loop install <target> [--agents a,b] [--dry-run]"
                        );
                        return 2;
                    }
                }
            }
            other if target.is_none() => target = Some(other),
            other => {
                eprintln!("unknown install argument: {other}");
                return 2;
            }
        }
        index += 1;
    }
    let Some(target) = target else {
        eprintln!("usage: agentic-loop install <target> [--agents a,b] [--dry-run]");
        return 2;
    };
    match install(Path::new(target), &agents, dry_run) {
        Ok(report) => {
            for action in &report.actions {
                println!("{action}");
            }
            0
        }
        Err(error) => {
            eprintln!("install failed: {error}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("agentic-install-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp target");
        dir
    }

    #[test]
    fn reinstall_is_idempotent_and_preserves_state() {
        let dir = target("idem");
        std::fs::write(dir.join("STATE.md"), "# STATE\nNext: mine.\n").expect("state");
        std::fs::write(dir.join("CLAUDE.md"), "old adapter\n").expect("adapter");
        let agents = vec!["claude".to_string(), "codex".to_string()];
        let first = install(&dir, &agents, false).expect("first install");
        assert!(first.actions.iter().any(|a| a.contains("backup CLAUDE.md")));
        assert!(dir.join("CLAUDE.md.bak").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("STATE.md")).expect("state"),
            "# STATE\nNext: mine.\n"
        );
        let second = install(&dir, &agents, false).expect("second install");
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
    fn dry_run_writes_nothing_and_unknown_agent_fails() {
        let dir = target("dry");
        let report = install(&dir, &["gemini".to_string()], true).expect("dry run");
        assert!(report.actions.iter().any(|a| a.starts_with("create")));
        assert!(!dir.join("AGENTS.md").exists());
        assert!(install(&dir, &["nope".to_string()], false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
