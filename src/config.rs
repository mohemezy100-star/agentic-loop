//! Configuration: one commented `SETTINGS` block for every tunable,
//! and secrets read from environment variables only.
//!
//! Beginner notes:
//! - To change behavior, edit `SETTINGS` below. Nowhere else.
//! - Secrets (API keys) are never written in code or files. Set them in
//!   your shell, for example: `export DEEPSEEK_API_KEY=...`
//! - A missing secret fails with an error naming the variable, and the
//!   value itself is never printed or logged.

use std::fmt;

/// Every tunable in the project. This is the only settings block.
pub struct Settings {
    /// Directory the agent may write to; writes outside are refused.
    pub workspace: &'static str,
    /// Hard budget for `STATE.md`, in estimated tokens (bytes / 4).
    pub state_token_budget: usize,
    /// Retries after a failing verification gate before BLOCKED.
    pub max_gate_retries: u32,
    /// Localhost port for the web UI. Binds 127.0.0.1 only, never exposed.
    pub ui_port: u16,
    /// Seconds a single shell/tool command may run before it is killed.
    pub command_timeout_secs: u64,
    /// Seconds a provider (agent CLI) call may run before it is killed.
    pub provider_timeout_secs: u64,
    /// Bytes a compressed tool output may occupy in context.
    pub compressed_output_budget_bytes: usize,
    /// Verification commands run after each ACT step, in order.
    pub gate_commands: &'static [&'static str],
}

// ============================ SETTINGS ============================
// Change values here only. Every other module reads `SETTINGS`.
pub const SETTINGS: Settings = Settings {
    workspace: ".",
    state_token_budget: 700,
    max_gate_retries: 3,
    ui_port: 8787,
    command_timeout_secs: 120,
    provider_timeout_secs: 600,
    compressed_output_budget_bytes: 2048,
    gate_commands: &["cargo fmt --check", "cargo check", "cargo test"],
};
// ========================== END SETTINGS ==========================

/// Configuration failure. Names the variable, never carries its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Required environment variable is not set.
    MissingKey(String),
    /// Required environment variable is set but empty or whitespace.
    EmptyKey(String),
    /// Secret contains control characters; refused before any use.
    InvalidKey(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::MissingKey(name) => {
                write!(f, "missing required environment variable: {name}")
            }
            ConfigError::EmptyKey(name) => {
                write!(f, "environment variable is empty: {name}")
            }
            ConfigError::InvalidKey(name) => {
                write!(
                    f,
                    "environment variable contains control characters: {name}"
                )
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// A secret value that cannot leak through `Debug` or `Display`.
/// Read the real value only via [`Secret::expose`], at the call site
/// that hands it to the provider process environment.
pub struct Secret(String);

impl Secret {
    /// The actual secret value. Never log the return value.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Read a required secret from the environment.
/// Missing or empty values return a named error; nothing is logged.
pub fn secret(name: &str) -> Result<Secret, ConfigError> {
    secret_from(name, |key| std::env::var(key).ok())
}

/// Same as [`secret`], with an injectable lookup so tests never touch
/// the real environment.
pub fn secret_from(
    name: &str,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<Secret, ConfigError> {
    match lookup(name) {
        None => Err(ConfigError::MissingKey(name.to_string())),
        Some(value) if value.trim().is_empty() => Err(ConfigError::EmptyKey(name.to_string())),
        Some(value) if value.chars().any(|c| c.is_control()) => {
            Err(ConfigError::InvalidKey(name.to_string()))
        }
        Some(value) => Ok(Secret(value)),
    }
}

/// Read an optional secret: `Ok(None)` when unset, named error when
/// set but empty (a likely misconfiguration worth surfacing).
pub fn optional_secret(name: &str) -> Result<Option<Secret>, ConfigError> {
    match secret(name) {
        Ok(value) => Ok(Some(value)),
        Err(ConfigError::MissingKey(_)) => Ok(None),
        Err(empty) => Err(empty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_key_returns_named_error() {
        let result = secret_from("DEEPSEEK_API_KEY", |_| None);
        assert_eq!(
            result.err(),
            Some(ConfigError::MissingKey("DEEPSEEK_API_KEY".into()))
        );
    }

    #[test]
    fn empty_key_returns_named_error() {
        let result = secret_from("DEEPSEEK_API_KEY", |_| Some("  ".to_string()));
        assert_eq!(
            result.err(),
            Some(ConfigError::EmptyKey("DEEPSEEK_API_KEY".into()))
        );
    }

    #[test]
    fn secret_value_never_appears_in_debug_or_display() {
        let value = secret_from("DEEPSEEK_API_KEY", |_| Some("s3cr3t-value".to_string()));
        let secret = match value {
            Ok(secret) => secret,
            Err(error) => {
                assert!(error.to_string().is_empty(), "unexpected error: {error}");
                return;
            }
        };
        assert_eq!(secret.expose(), "s3cr3t-value");
        assert!(!format!("{secret:?}").contains("s3cr3t-value"));
        assert!(!format!("{secret}").contains("s3cr3t-value"));
    }

    #[test]
    fn settings_match_spec_budgets() {
        assert_eq!(SETTINGS.state_token_budget, 700);
        assert_eq!(SETTINGS.max_gate_retries, 3);
        assert!(!SETTINGS.gate_commands.is_empty());
    }
}
