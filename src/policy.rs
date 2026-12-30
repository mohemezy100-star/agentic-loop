//! Classify every action as allow, approve, or deny.
//!
//! Reading source is allowed while deleting requires approval.
//! Secret access, workspace escape, and destructive shell patterns
//! are denied outright — approval cannot override a deny. Wired
//! into the tool registry (approve/deny gate before any handler
//! runs) and the executor (deny gate before dispatch).

use crate::error::redact;

// ============================ SETTINGS ============================
const ALLOW_TOOLS: [&str; 3] = ["read_file", "search", "web_fetch"];
const APPROVE_TOOLS: [&str; 5] = [
    "write_file",
    "patch_file",
    "run_command",
    "delete_file",
    "git",
];
const DENY_PATTERNS: [&str; 12] = [
    "../",
    "..\\",
    ".env",
    "id_rsa",
    "api_key",
    "secret",
    "password",
    "rm -rf",
    "force-push",
    "--force",
    "169.254.169.254",
    "chmod 777",
];
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Approve,
    Deny,
}

impl Decision {
    pub fn as_str(&self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Approve => "approve",
            Decision::Deny => "deny",
        }
    }
}

/// Classify one action. `detail` is the arguments as text (paths,
/// command, message) — never secret values themselves.
pub fn classify(tool: &str, detail: &str) -> Decision {
    let lower = detail.to_ascii_lowercase();
    if DENY_PATTERNS.iter().any(|p| lower.contains(p))
        || redact(detail) != detail
        || lower.starts_with('/')
    {
        return Decision::Deny;
    }
    if tool == "git" {
        // Read-only git is allowed; committing needs approval.
        return if lower.contains("commit") || lower.contains("add") {
            Decision::Approve
        } else {
            Decision::Allow
        };
    }
    if ALLOW_TOOLS.contains(&tool) {
        return Decision::Allow;
    }
    if APPROVE_TOOLS.contains(&tool) || tool.contains("delete") {
        return Decision::Approve;
    }
    // Unknown actions fail safe: a human decides.
    Decision::Approve
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_allowed_delete_needs_approval() {
        assert_eq!(classify("read_file", "src/main.rs"), Decision::Allow);
        assert_eq!(classify("search", "unwrap"), Decision::Allow);
        assert_eq!(classify("delete_file", "old.txt"), Decision::Approve);
        assert_eq!(classify("write_file", "src/main.rs"), Decision::Approve);
        assert_eq!(classify("git", "status"), Decision::Allow);
        assert_eq!(classify("git", "commit"), Decision::Approve);
    }

    #[test]
    fn secret_and_escape_denied() {
        assert_eq!(classify("read_file", ".env"), Decision::Deny);
        assert_eq!(classify("read_file", "../secret.txt"), Decision::Deny);
        assert_eq!(classify("read_file", "/etc/passwd"), Decision::Deny);
        assert_eq!(
            classify("run_command", "cargo test api_key=sk-abc123"),
            Decision::Deny
        );
        assert_eq!(classify("run_command", "rm -rf /"), Decision::Deny);
        assert_eq!(
            classify("web_fetch", "https://169.254.169.254/"),
            Decision::Deny
        );
    }
}
