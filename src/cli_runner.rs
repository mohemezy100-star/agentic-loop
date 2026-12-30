//! Run approved CLI agents with argument arrays and stdin. No shell.
//!
//! Prompt text containing a destructive shell command is passed as
//! data: it travels on stdin or as one argv entry, never through
//! `sh -c`, so metacharacters like `;`, `$(...)`, and backticks stay
//! inert. Only agents discovery found available AND the maintainer
//! approved may run. Timeout 120 seconds, output capped at 1 MB.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cli_agents::AgentInfo;
use crate::error::{Error, Result};
use crate::tool_output::compress_log;

// ============================ SETTINGS ============================
pub const TIMEOUT_SECS: u64 = 120;
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
// ==================================================================

#[derive(Debug, Clone)]
pub struct RunOutput {
    pub exit_code: Option<i32>,
    /// Combined stdout+stderr, capped, then log-compressed.
    pub output: String,
    pub truncated: bool,
}

/// Run one approved agent. `args` is an argument array; `prompt`
/// goes to stdin. Neither is ever interpreted by a shell.
pub fn run_agent(
    agent: &AgentInfo,
    approved: &[&str],
    args: &[&str],
    prompt: &str,
) -> Result<RunOutput> {
    run_agent_timeout(
        agent,
        approved,
        args,
        prompt,
        Duration::from_secs(TIMEOUT_SECS),
    )
}

pub fn run_agent_timeout(
    agent: &AgentInfo,
    approved: &[&str],
    args: &[&str],
    prompt: &str,
    timeout: Duration,
) -> Result<RunOutput> {
    run_agent_in(agent, approved, args, prompt, timeout, None)
}

/// Same as [`run_agent_timeout`], in an explicit working directory.
pub fn run_agent_in(
    agent: &AgentInfo,
    approved: &[&str],
    args: &[&str],
    prompt: &str,
    timeout: Duration,
    cwd: Option<&std::path::Path>,
) -> Result<RunOutput> {
    if !approved.contains(&agent.name.as_str()) {
        return Err(Error::Denied(format!(
            "agent {} is not approved to run",
            agent.name
        )));
    }
    let path = match (&agent.available, &agent.path) {
        (true, Some(path)) => path.clone(),
        _ => {
            return Err(Error::Blocked(format!(
                "agent {} is not available",
                agent.name
            )))
        }
    };
    let mut output = spawn_core(&path, args, prompt, timeout, cwd, None, &agent.name)?;
    output.output = compress_log(&output.output).text;
    Ok(output)
}

/// Production CLI adapter entry. Generic configured adapters use the
/// documented interface: no arguments, prompt on stdin. Codex, Claude
/// Code, and Qoder invocation interfaces are not documented in this
/// repo, so they return an explicit unverified error instead of an
/// invented invocation. Fake-executable success proves process
/// mechanics only, not vendor compatibility.
#[allow(clippy::too_many_arguments)]
pub fn run_adapter(
    name: &str,
    path_var: &std::ffi::OsString,
    workspace: &std::path::Path,
    cwd: &std::path::Path,
    prompt: &str,
    timeout: Duration,
    parent_env: &[(String, String)],
) -> Result<RunOutput> {
    if crate::cli_agents::KNOWN_AGENTS
        .iter()
        .any(|(display, binary)| name == *display || name == *binary)
    {
        return Err(Error::Blocked(format!(
            "adapter {name} invocation unverified: interface not documented in repo"
        )));
    }
    let agents = crate::cli_agents::discover_in(path_var, &[name]);
    let agent = agents
        .iter()
        .find(|agent| agent.name == name)
        .ok_or_else(|| Error::Blocked(format!("adapter {name} not found")))?;
    let path = match (&agent.available, &agent.path) {
        (true, Some(path)) => path.clone(),
        _ => return Err(Error::Blocked(format!("adapter {name} not found"))),
    };
    let workspace = workspace
        .canonicalize()
        .map_err(|_| Error::Invalid("workspace does not exist".into()))?;
    let cwd = cwd
        .canonicalize()
        .map_err(|_| Error::Invalid("cwd does not exist".into()))?;
    if !cwd.starts_with(&workspace) {
        return Err(Error::Denied("cwd outside workspace".into()));
    }
    let executable = path
        .canonicalize()
        .map_err(|_| Error::Blocked(format!("adapter {name} not found")))?;
    if executable.starts_with(&workspace) {
        return Err(Error::Denied(
            "adapter executable inside workspace rejected".into(),
        ));
    }
    // Cleared environment: minimal platform variables only. Provider
    // keys and unrelated parent secrets never reach the child.
    const KEEP: [&str; 10] = [
        "PATH",
        "HOME",
        "USER",
        "LANG",
        "TERM",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SystemRoot",
        "PATHEXT",
    ];
    let env: Vec<(String, String)> = parent_env
        .iter()
        .filter(|(key, _)| KEEP.contains(&key.as_str()))
        .cloned()
        .collect();
    let output = spawn_core(
        &executable,
        &[],
        prompt,
        timeout,
        Some(&cwd),
        Some(&env),
        name,
    )?;
    let fenced = crate::injection::Segment::untrusted(
        &format!("cli:{name}"),
        &crate::error::redact(&output.output),
    )
    .render();
    if output.exit_code != Some(0) {
        return Err(Error::Provider {
            provider: name.to_string(),
            message: format!(
                "exit {}: {}",
                output.exit_code.unwrap_or(-1),
                crate::error::redact(&output.output)
            ),
        });
    }
    Ok(RunOutput {
        exit_code: output.exit_code,
        output: fenced,
        truncated: output.truncated,
    })
}

fn spawn_core(
    path: &std::path::Path,
    args: &[&str],
    prompt: &str,
    timeout: Duration,
    cwd: Option<&std::path::Path>,
    env: Option<&[(String, String)]>,
    name: &str,
) -> Result<RunOutput> {
    let mut command = Command::new(path);
    // Never inherit the caller's cargo target dir: a verification
    // command in another project must build in its own target.
    command.env_remove("CARGO_TARGET_DIR");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.args(args);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    if let Some(env) = env {
        command.env_clear();
        for (key, value) in env {
            command.env(key, value);
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A just-written executable can briefly report ETXTBSY; retry a
    // few times, then fail explicitly. Never fall back to a shell.
    let mut attempts = 0;
    let mut child = loop {
        match command.spawn() {
            Ok(child) => break child,
            Err(error) if error.raw_os_error() == Some(26) && attempts < 20 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                return Err(Error::Blocked(format!("spawn {name} failed: {error}")));
            }
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let prompt = prompt.to_string();
        std::thread::spawn(move || {
            let _ = stdin.write_all(prompt.as_bytes());
        });
    }
    let stdout = child.stdout.take().map(read_capped);
    let stderr = child.stderr.take().map(read_capped);
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(Error::from)? {
            Some(status) => break status,
            None if started.elapsed() >= timeout => {
                kill_tree(&mut child);
                let _ = child.wait();
                return Err(Error::Timeout(format!(
                    "agent {name} exceeded {}s timeout",
                    timeout.as_secs()
                )));
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let (out, out_truncated) = join(stdout);
    let (err, err_truncated) = join(stderr);
    let truncated = out_truncated || err_truncated;
    let mut combined = format!("{out}{err}");
    if truncated {
        combined.push_str("\n[truncated]");
    }
    Ok(RunOutput {
        exit_code: status.code(),
        output: combined,
        truncated,
    })
}

fn read_capped<R: Read + Send + 'static>(mut reader: R) -> std::thread::JoinHandle<(String, bool)> {
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut truncated = false;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if buffer.len() + count <= MAX_OUTPUT_BYTES / 2 {
                        buffer.extend_from_slice(&chunk[..count]);
                    } else {
                        truncated = true;
                        let room = (MAX_OUTPUT_BYTES / 2).saturating_sub(buffer.len());
                        buffer.extend_from_slice(&chunk[..room.min(count)]);
                        // Keep draining so the child never blocks.
                    }
                }
            }
        }
        (String::from_utf8_lossy(&buffer).into_owned(), truncated)
    })
}

fn join(handle: Option<std::thread::JoinHandle<(String, bool)>>) -> (String, bool) {
    match handle {
        Some(handle) => handle.join().unwrap_or_default(),
        None => (String::new(), false),
    }
}

/// Terminate the child and its descendants on timeout. Unix: the
/// child leads its own process group, killed via /bin/kill with a
/// negative pid (std-only, no unsafe). Windows: taskkill /T before
/// the parent is reaped. A descendant that calls setsid escapes
/// the group; that remains a documented residual.
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        let _ = Command::new("/bin/kill")
            .args(["-KILL", "--", &group])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fake_agent(tag: &str, script: &str) -> (AgentInfo, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("agentic-cli-runner-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("fake-agent");
        assert!(std::fs::write(&path, script).is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
        }
        (
            AgentInfo {
                name: "Fake".into(),
                path: Some(path.clone()),
                available: true,
            },
            dir,
        )
    }

    #[test]
    fn shell_metacharacters_remain_inert() {
        let (agent, dir) = fake_agent("inert", "#!/bin/sh\ncat\necho \"args:$1\"\n");
        let marker = dir.join("pwned");
        let prompt = format!(
            "hello; touch {} $(touch {}) `touch {}`",
            marker.display(),
            marker.display(),
            marker.display()
        );
        let result = run_agent(&agent, &["Fake"], &[&prompt], &prompt);
        assert!(result.is_ok());
        if let Ok(output) = result {
            assert_eq!(output.exit_code, Some(0));
            assert!(output.output.contains("hello; touch"));
        }
        assert!(!marker.exists(), "shell metacharacters executed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unapproved_agent_never_runs() {
        let (agent, dir) = fake_agent("denied", "#!/bin/sh\necho ran\n");
        let result = run_agent(&agent, &["Codex"], &[], "hi");
        assert!(matches!(result, Err(Error::Denied(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn timeout_kills_slow_agent() {
        let (agent, dir) = fake_agent("slow", "#!/bin/sh\nsleep 5\n");
        let result = run_agent_timeout(&agent, &["Fake"], &[], "hi", Duration::from_millis(200));
        assert!(matches!(result, Err(Error::Timeout(_))));
        assert_eq!(TIMEOUT_SECS, 120);
        assert_eq!(MAX_OUTPUT_BYTES, 1024 * 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
