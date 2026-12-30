//! One typed error for the whole project, plus redaction so error
//! messages can never leak secrets into logs, STATE.md, or the UI.
//!
//! Example: HTTP 401 becomes `Error::Auth` with a safe message; the
//! API key that failed is never included.

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// The single error type. Variants name the failure kind; messages are
/// human-readable and always passed through [`redact`] before display.
#[derive(Debug)]
pub enum Error {
    /// Filesystem or process I/O failure.
    Io(std::io::Error),
    /// Required environment variable is not set (name only).
    MissingKey(String),
    /// Required environment variable is set but empty (name only).
    EmptyKey(String),
    /// Authentication or authorization failed (e.g. HTTP 401/403).
    Auth(String),
    /// Policy refused an action (outside workspace, needs approval).
    Denied(String),
    /// Loop stopped: budget exhausted or gate retries used up.
    Blocked(String),
    /// Caller supplied invalid input.
    Invalid(String),
    /// A provider (agent CLI) failed; message is redacted.
    Provider { provider: String, message: String },
    /// A command or provider call exceeded its timeout.
    Timeout(String),
    /// A verification gate command failed.
    GateFailed(String),
}

impl Error {
    /// Build an auth error from an HTTP status, with a safe message.
    pub fn from_http_status(provider: &str, status: u16) -> Error {
        match status {
            401 | 403 => Error::Auth(format!(
                "{provider} rejected the credentials (HTTP {status}); \
                 check the provider API key environment variable"
            )),
            _ => Error::Provider {
                provider: provider.to_string(),
                message: format!("HTTP {status}"),
            },
        }
    }

    pub fn provider(provider: &str, message: impl Into<String>) -> Error {
        Error::Provider {
            provider: provider.to_string(),
            message: redact(&message.into()),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "io error: {}", redact(&error.to_string())),
            Error::MissingKey(name) => {
                write!(f, "missing required environment variable: {name}")
            }
            Error::EmptyKey(name) => write!(f, "environment variable is empty: {name}"),
            Error::Auth(message) => write!(f, "auth error: {}", redact(message)),
            Error::Denied(message) => write!(f, "denied: {}", redact(message)),
            Error::Blocked(message) => write!(f, "blocked: {}", redact(message)),
            Error::Invalid(message) => write!(f, "invalid input: {}", redact(message)),
            Error::Provider { provider, message } => {
                write!(f, "provider {provider} failed: {}", redact(message))
            }
            Error::Timeout(message) => write!(f, "timeout: {}", redact(message)),
            Error::GateFailed(message) => {
                write!(f, "verification gate failed: {}", redact(message))
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        Error::Io(error)
    }
}

impl From<crate::config::ConfigError> for Error {
    fn from(error: crate::config::ConfigError) -> Error {
        match error {
            crate::config::ConfigError::MissingKey(name) => Error::MissingKey(name),
            crate::config::ConfigError::EmptyKey(name) => Error::EmptyKey(name),
            crate::config::ConfigError::InvalidKey(name) => {
                Error::Invalid(format!("secret in {name} contains control characters"))
            }
        }
    }
}

/// Remove secret-looking values (`key=value`, `Bearer <token>`, known
/// token prefixes). Over-redacting is acceptable; leaking is not.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_bearer = false;
    for token in text.split_inclusive(char::is_whitespace) {
        if after_bearer && !token.trim().is_empty() {
            let trailing: String = token.chars().filter(|c| c.is_whitespace()).collect();
            out.push_str("<redacted>");
            out.push_str(&trailing);
            after_bearer = false;
            continue;
        }
        after_bearer = token.trim().eq_ignore_ascii_case("bearer");
        out.push_str(&redact_token(token));
    }
    out
}

fn redact_token(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    for marker in ["api_key", "apikey", "password", "secret", "token="] {
        if let Some(pos) = lower.find(marker) {
            if let Some(eq) = token[pos..].find(['=', ':']) {
                let cut = pos + eq + 1;
                return format!("{}<redacted>", &token[..cut]);
            }
        }
    }
    if lower.starts_with("bearer") && token.len() > 10 {
        return "Bearer <redacted>".to_string();
    }
    for prefix in ["sk-", "ghp_", "gho_", "xoxb-", "AKIA"] {
        // Secret may be quoted/embedded (JSON, URLs), not only at
        // token start; mask from the prefix to token end.
        if let Some(pos) = token.find(prefix) {
            if token.len() - pos > 12 {
                return format!("{}<redacted>", &token[..pos]);
            }
        }
    }
    token.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_401_becomes_safe_auth_error() {
        let message = Error::from_http_status("deepseek", 401).to_string();
        assert!(message.contains("auth error"));
        assert!(message.contains("401"));
    }

    #[test]
    fn messages_never_contain_secrets() {
        let error = Error::provider(
            "deepseek",
            "failed api_key=s3cr3t-value Bearer abcdefghijklmnop sk-1234567890abcdef",
        );
        let message = error.to_string();
        assert!(!message.contains("s3cr3t-value"));
        assert!(!message.contains("abcdefghijklmnop"));
        assert!(!message.contains("sk-1234567890abcdef"));
        assert!(message.contains("<redacted>"));
    }

    #[test]
    fn missing_key_names_variable_without_value() {
        let error: Error = crate::config::ConfigError::MissingKey("DEEPSEEK_API_KEY".into()).into();
        assert_eq!(
            error.to_string(),
            "missing required environment variable: DEEPSEEK_API_KEY"
        );
    }

    #[test]
    fn io_errors_convert_with_from() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let error: Error = io.into();
        assert!(error.to_string().contains("io error"));
    }
}
