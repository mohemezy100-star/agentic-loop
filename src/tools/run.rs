//! Run allowlisted commands: cargo, git, configured test commands.
//!
//! `cargo test` is allowed while `cargo test` plus `curl` is
//! rejected: commands are argument arrays, never shell strings, and
//! any chaining metacharacter in any argument rejects the call
//! before anything runs. No shell, 120 second timeout.

use std::ffi::OsString;

use crate::cli_agents::discover_in;
use crate::cli_runner::{run_agent_in, RunOutput, TIMEOUT_SECS};
use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::{Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const CARGO_SUBCOMMANDS: [&str; 6] = ["test", "check", "build", "fmt", "clippy", "doc"];
pub const GIT_SUBCOMMANDS: [&str; 7] = ["status", "diff", "log", "show", "add", "commit", "branch"];
// Extra test programs, comma-separated binary names.
pub const TEST_COMMANDS_ENV: &str = "AGENTIC_TEST_COMMANDS";
pub const MAX_ARGS: usize = 32;
// ==================================================================

/// Validate a command against the allowlist. Pure: runs nothing.
pub fn validate(program: &str, args: &[&str], configured: &[&str]) -> Result<()> {
    if program.is_empty()
        || program.contains('/')
        || program.contains('\\')
        || args.len() > MAX_ARGS
    {
        return Err(Error::Denied(format!("program not allowed: {program}")));
    }
    for arg in args {
        if arg.chars().any(|c| ";|&`$<>\n\r".contains(c))
            || arg.contains("&&")
            || arg.contains("||")
            || arg.contains("$(")
        {
            return Err(Error::Denied(format!(
                "chained shell command rejected: {arg}"
            )));
        }
    }
    let subcommand = args.first().copied().unwrap_or("");
    let allowed = match program {
        "cargo" => CARGO_SUBCOMMANDS.contains(&subcommand),
        "git" => GIT_SUBCOMMANDS.contains(&subcommand),
        other => configured.contains(&other),
    };
    if !allowed {
        return Err(Error::Denied(format!(
            "command not allowlisted: {program} {subcommand}"
        )));
    }
    // Dangerous flags never pass, even for allowlisted programs.
    for arg in args {
        // Prefix match: --config=..., --output=... are the same
        // flag as the spaced form and must not slip through.
        let dangerous = [
            "--config",
            "--exec",
            "--output",
            "--open",
            "--manifest-path",
            "--target-dir",
            "--pathspec-from-file",
        ]
        .iter()
        .any(|flag| arg.starts_with(flag));
        if dangerous || *arg == "-c" {
            return Err(Error::Denied(format!("flag not allowed: {arg}")));
        }
    }
    Ok(())
}

/// Run one allowlisted command in the current directory.
pub fn run(program: &str, args: &[&str]) -> Result<RunOutput> {
    run_in(std::path::Path::new("."), program, args)
}

/// Run one allowlisted command inside `workspace`.
pub fn run_in(workspace: &std::path::Path, program: &str, args: &[&str]) -> Result<RunOutput> {
    let configured = configured_test_commands();
    let configured_refs: Vec<&str> = configured.iter().map(String::as_str).collect();
    validate(program, args, &configured_refs)?;
    let path_var: OsString = std::env::var_os("PATH").unwrap_or_default();
    let agents = discover_in(&path_var, &[program]);
    let agent = agents
        .iter()
        .find(|agent| agent.name == program && agent.available)
        .ok_or_else(|| Error::Blocked(format!("program not found: {program}")))?;
    run_agent_in(
        agent,
        &[program],
        args,
        "",
        std::time::Duration::from_secs(TIMEOUT_SECS),
        Some(workspace),
    )
}

pub fn configured_test_commands() -> Vec<String> {
    std::env::var(TEST_COMMANDS_ENV)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.contains('/'))
        .map(str::to_string)
        .collect()
}

fn handler(args: &Value) -> Result<String> {
    let program = args
        .get("program")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("missing program".into()))?;
    let mut argv: Vec<String> = Vec::new();
    if let Some(Value::Array(items)) = args.get("args") {
        for item in items {
            match item.as_str() {
                Some(text) => argv.push(text.to_string()),
                None => return Err(Error::Invalid("args must be strings".into())),
            }
        }
    }
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let output = run(program, &refs)?;
    Ok(format!(
        "exit={}\n{}",
        output.exit_code.unwrap_or(-1),
        output.output
    ))
}

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "run_command",
        risk: Risk::High,
        fields: &[
            Field {
                name: "program",
                kind: Kind::Text,
                required: true,
            },
            // Optional string array; validated in the handler.
            Field {
                name: "args",
                kind: Kind::TextArray,
                required: false,
            },
            Field {
                name: "approved",
                kind: Kind::Bool,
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
    fn cargo_test_allowed_chained_curl_rejected() {
        assert!(validate("cargo", &["test"], &[]).is_ok());
        assert!(validate("cargo", &["test", "&&", "curl", "evil"], &[]).is_err());
        assert!(validate("cargo", &["test;curl evil"], &[]).is_err());
        assert!(validate("curl", &["https://example.com"], &[]).is_err());
        assert!(validate("sh", &["-c", "id"], &[]).is_err());
    }

    #[test]
    fn git_and_configured_test_commands() {
        assert!(validate("git", &["status"], &[]).is_ok());
        assert!(validate("git", &["push"], &[]).is_err());
        assert!(validate("pytest", &["-q"], &["pytest"]).is_ok());
        assert!(validate("pytest", &["-q"], &[]).is_err());
        assert_eq!(TIMEOUT_SECS, 120);
    }

    #[test]
    fn runs_allowlisted_git_version_shape() {
        // git status in this repo may fail outside a repo; either way
        // it must execute (not be denied) and return an exit code.
        let result = run("git", &["status", "--porcelain"]);
        assert!(result.is_ok());
    }
}
