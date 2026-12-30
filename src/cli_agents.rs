//! Discover CLI agents in PATH: Codex, Claude Code, Qoder, and any
//! configured names.
//!
//! Discovery never runs an unknown executable. It only looks at the
//! filesystem: is there a file with that name in a PATH directory,
//! and is it executable? Output is name, path, and availability
//! only — no versions, no probing, no shell.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

// ============================ SETTINGS ============================
// Known agents: display name -> binary name in PATH.
pub const KNOWN_AGENTS: [(&str, &str); 3] = [
    ("Codex", "codex"),
    ("Claude Code", "claude"),
    ("Qoder", "qoder"),
];
// Extra configured agents, comma-separated binary names.
pub const CONFIGURED_ENV: &str = "AGENTIC_CLI_AGENTS";
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct AgentInfo {
    pub name: String,
    pub path: Option<PathBuf>,
    pub available: bool,
}

impl AgentInfo {
    /// One line: name, path, availability. Nothing else.
    pub fn line(&self) -> String {
        match &self.path {
            Some(path) => format!("{} {} available", self.name, path.display()),
            None => format!("{} - unavailable", self.name),
        }
    }
}

/// Discover known plus configured agents in the current PATH.
pub fn discover() -> Vec<AgentInfo> {
    let path_var = env::var_os("PATH").unwrap_or_default();
    let configured = env::var(CONFIGURED_ENV).unwrap_or_default();
    let extra: Vec<&str> = configured
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    discover_in(&path_var, &extra)
}

/// Same, with an explicit PATH value (tests use a temp directory).
pub fn discover_in(path_var: &OsString, configured: &[&str]) -> Vec<AgentInfo> {
    let mut agents: Vec<AgentInfo> = KNOWN_AGENTS
        .iter()
        .map(|(name, binary)| probe(name, binary, path_var))
        .collect();
    for binary in configured {
        if !agents.iter().any(|agent| agent.name == *binary) {
            agents.push(probe(binary, binary, path_var));
        }
    }
    agents
}

fn probe(name: &str, binary: &str, path_var: &OsString) -> AgentInfo {
    // A configured name with a slash is a path, not a PATH lookup;
    // still only stat it, never execute it.
    // No hardcoded slash or exe assumption: both separators mean
    // a path; Windows also tries PATHEXT-style extensions.
    let found = if binary.contains('/') || binary.contains('\\') {
        let path = PathBuf::from(binary);
        (path.is_absolute() && is_executable(&path)).then_some(path)
    } else {
        env::split_paths(path_var)
            .filter(|dir| dir.is_absolute())
            .flat_map(|dir| candidates(&dir, binary))
            .find(|candidate| is_executable(candidate))
    };
    AgentInfo {
        name: name.to_string(),
        available: found.is_some(),
        path: found,
    }
}

fn candidates(dir: &Path, binary: &str) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut names = vec![dir.join(binary)];
        for ext in ["exe", "cmd", "bat"] {
            names.push(dir.join(format!("{binary}.{ext}")));
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![dir.join(binary)]
    }
}

fn is_executable(path: &Path) -> bool {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return false,
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("agentic-cli-agents-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn finds_executable_without_running_it() {
        let dir = temp_dir("find");
        let fake = dir.join("codex");
        // If discovery executed this, it would create a marker file.
        let marker = dir.join("executed");
        let script = format!("#!/bin/sh\ntouch {}\n", marker.display());
        assert!(std::fs::write(&fake, script).is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755));
        }
        let agents = discover_in(&dir.clone().into_os_string(), &["my-agent"]);
        let codex = agents.iter().find(|agent| agent.name == "Codex");
        assert!(codex.is_some());
        if let Some(codex) = codex {
            assert!(codex.available);
            assert_eq!(codex.path.as_deref(), Some(fake.as_path()));
            assert!(codex.line().contains("available"));
        }
        assert!(!marker.exists(), "discovery executed the binary");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_agents_report_unavailable() {
        let dir = temp_dir("missing");
        let agents = discover_in(&dir.clone().into_os_string(), &[]);
        assert_eq!(agents.len(), 3);
        for agent in &agents {
            assert!(!agent.available);
            assert!(agent.path.is_none());
            assert!(agent.line().ends_with("unavailable"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
