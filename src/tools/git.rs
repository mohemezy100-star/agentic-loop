//! Git status, diff, branch, and approved commits.
//!
//! No force-push (push is not even offered) and no credential
//! handling: this tool never reads, stores, or passes tokens.
//! Commits require explicit approval. Diff output is compressed
//! to changed files plus at most 200 lines.

use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::run::run;
use crate::tools::{check_path, Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const MAX_DIFF_LINES: usize = 200;
pub const MAX_MESSAGE_CHARS: usize = 200;
// ==================================================================

pub fn status() -> Result<String> {
    let output = run("git", &["status", "--porcelain=v1", "--branch"])?;
    Ok(format!("exit={}\n{}", exit(&output), output.output))
}

pub fn branch() -> Result<String> {
    let output = run("git", &["branch", "--show-current"])?;
    Ok(output.output.trim().to_string())
}

/// Changed files plus a diff capped at 200 lines.
pub fn diff() -> Result<String> {
    let names = run("git", &["diff", "--name-only"])?;
    let body = run("git", &["diff"])?;
    Ok(compress_diff(&names.output, &body.output))
}

pub fn compress_diff(changed_files: &str, diff_body: &str) -> String {
    let files: Vec<&str> = changed_files.lines().filter(|l| !l.is_empty()).collect();
    let mut out = format!("changed files ({}):\n", files.len());
    for file in &files {
        out.push_str(&format!("  {file}\n"));
    }
    let lines: Vec<&str> = diff_body.lines().collect();
    for line in lines.iter().take(MAX_DIFF_LINES) {
        out.push_str(line);
        out.push('\n');
    }
    if lines.len() > MAX_DIFF_LINES {
        out.push_str(&format!(
            "... {} more diff lines omitted\n",
            lines.len() - MAX_DIFF_LINES
        ));
    }
    out
}

/// Stage `paths` and commit. Refuses without approval; never
/// amends, never force-anything, never touches credentials.
pub fn commit(approved: bool, message: &str, paths: &[&str]) -> Result<String> {
    if !approved {
        return Err(Error::Denied("commit requires maintainer approval".into()));
    }
    if message.trim().is_empty() || message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(Error::Invalid("commit message empty or too long".into()));
    }
    if paths.is_empty() {
        return Err(Error::Invalid("commit needs at least one path".into()));
    }
    for path in paths {
        check_path(path)?;
    }
    let mut add_args: Vec<&str> = vec!["add", "--"];
    add_args.extend_from_slice(paths);
    let added = run("git", &add_args)?;
    if added.exit_code != Some(0) {
        return Err(Error::GateFailed(format!(
            "git add failed: {}",
            added.output
        )));
    }
    let committed = run("git", &["commit", "-m", message])?;
    if committed.exit_code != Some(0) {
        return Err(Error::GateFailed(format!(
            "git commit failed: {}",
            committed.output
        )));
    }
    Ok(committed.output)
}

fn exit(output: &crate::cli_runner::RunOutput) -> i32 {
    output.exit_code.unwrap_or(-1)
}

fn handler(args: &Value) -> Result<String> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("missing action".into()))?;
    match action {
        "status" => status(),
        "diff" => diff(),
        "branch" => branch(),
        "commit" => {
            let approved = matches!(args.get("approved"), Some(Value::Bool(true)));
            let message = args.get("message").and_then(Value::as_str).unwrap_or("");
            let mut paths: Vec<String> = Vec::new();
            if let Some(Value::Array(items)) = args.get("paths") {
                for item in items {
                    if let Some(path) = item.as_str() {
                        paths.push(path.to_string());
                    }
                }
            }
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            commit(approved, message, &refs)
        }
        other => Err(Error::Invalid(format!("unknown git action: {other}"))),
    }
}

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "git",
        risk: Risk::High,
        fields: &[
            Field {
                name: "action",
                kind: Kind::Text,
                required: true,
            },
            Field {
                name: "approved",
                kind: Kind::Bool,
                required: false,
            },
            Field {
                name: "message",
                kind: Kind::Text,
                required: false,
            },
            Field {
                name: "paths",
                kind: Kind::TextArray,
                required: false,
            },
        ],
        handler,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_requires_approval() {
        let denied = commit(false, "msg", &["a.txt"]);
        assert!(matches!(denied, Err(Error::Denied(_))));
        assert!(commit(true, "", &["a.txt"]).is_err());
        assert!(commit(true, "msg", &[]).is_err());
        assert!(commit(true, "msg", &["../evil"]).is_err());
    }

    #[test]
    fn diff_compressed_to_files_plus_200_lines() {
        let body = (0..300)
            .map(|n| format!("+line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let compressed = compress_diff("a.rs\nb.rs\n", &body);
        assert!(compressed.contains("changed files (2)"));
        assert!(compressed.contains("100 more diff lines omitted"));
        assert!(compressed.lines().count() <= MAX_DIFF_LINES + 5);
    }
}
