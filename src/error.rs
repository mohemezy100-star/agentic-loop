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

/// Remove secret-looking values. One shared redactor for every
/// return, write, memory, gate, handoff, and state surface.
pub fn redact(text: &str) -> String {
    let mut out = redact_private_keys(text);
    out = redact_assignments(&out);
    out = redact_url_credentials(&out);
    out = redact_prefixed(&out);
    out
}

fn redact_private_keys(text: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find("-----BEGIN") {
        if let Some(rel) = out[start..].find("PRIVATE KEY-----") {
            let end_marker = start + rel + "PRIVATE KEY-----".len();
            let end = out[end_marker..]
                .find("-----END")
                .map(|i| {
                    let e = end_marker + i;
                    out[e..]
                        .find("-----")
                        .map(|j| e + j + 5)
                        .unwrap_or(out.len())
                })
                .unwrap_or(out.len());
            out.replace_range(start..end, "<redacted>");
        } else {
            break;
        }
    }
    out
}

const ASSIGN_KEYS: [&str; 9] = [
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "api_key",
    "access_token",
    "private_key",
    "apikey",
];

fn redact_assignments(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let mut matched = false;
        for key in ASSIGN_KEYS {
            if lower[i..].starts_with(key) {
                let before_ok = i == 0
                    || !matches!(bytes[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_');
                // "token count" / "password" with no value: no separator follows.
                let mut j = i + key.len();
                // Optional closing quote (JSON key), spaces, separator, spaces, opening quote.
                if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    j += 1;
                }
                while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                if before_ok && j < text.len() && (bytes[j] == b'=' || bytes[j] == b':') {
                    j += 1;
                    while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                        j += 1;
                    }
                    let quote = if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                        let q = bytes[j];
                        j += 1;
                        Some(q)
                    } else {
                        None
                    };
                    let value_start = j;
                    while j < text.len()
                        && !matches!(
                            bytes[j],
                            b' ' | b'\t' | b'\n' | b'\r' | b',' | b'}' | b']' | b';' | b'"' | b'\''
                        )
                    {
                        j += 1;
                    }
                    if j > value_start {
                        out.push_str(&text[i..value_start]);
                        out.push_str("<redacted>");
                        if let Some(q) = quote {
                            out.push(q as char);
                            if j < text.len() && bytes[j] == q {
                                j += 1;
                            }
                        }
                        i = j;
                        matched = true;
                        break;
                    }
                }
            }
        }
        if !matched {
            let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

fn redact_url_credentials(text: &str) -> String {
    let mut out = text.to_string();
    let mut search = 0;
    while let Some(rel) = out[search..].find("://") {
        let auth_start = search + rel + 3;
        let rest = &out[auth_start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        let authority = &rest[..end];
        if let Some(at) = authority.rfind('@') {
            if let Some(colon) = authority[..at].find(':') {
                let cut = auth_start + colon + 1;
                let at_abs = auth_start + at;
                out.replace_range(cut..at_abs, "<redacted>");
                search = cut + "<redacted>".len();
                continue;
            }
        }
        search = auth_start + end.max(1);
    }
    out
}

fn redact_prefixed(text: &str) -> String {
    const PREFIXES: [&str; 16] = [
        "sk-proj-",
        "sk-",
        "github_pat_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "AIza",
        "AKIA",
        "ASIA",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "xoxr-",
        "xoxs-",
    ];
    let mut out = String::with_capacity(text.len());
    let mut after_bearer = false;
    for token in text.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim();
        if after_bearer && !trimmed.is_empty() {
            let trailing: String = token.chars().filter(|c| c.is_whitespace()).collect();
            out.push_str("<redacted>");
            out.push_str(&trailing);
            after_bearer = false;
            continue;
        }
        after_bearer = trimmed.eq_ignore_ascii_case("bearer");
        // JWT: three base64url segments, first starting eyJ.
        let core = trimmed.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']'));
        if core.starts_with("eyJ") && core.matches('.').count() == 2 && core.len() > 20 {
            out.push_str(&token.replace(core, "<redacted>"));
            continue;
        }
        let mut replaced = None;
        for prefix in PREFIXES {
            if let Some(pos) = token.find(prefix) {
                let tail = &token[pos..];
                let secret_len = tail
                    .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
                    .unwrap_or(tail.len());
                if secret_len > prefix.len() + 4 {
                    replaced = Some(format!(
                        "{}<redacted>{}",
                        &token[..pos],
                        &tail[secret_len..]
                    ));
                    break;
                }
            }
        }
        out.push_str(replaced.as_deref().unwrap_or(token));
    }
    out
}

/// Stable FNV-1a hash for content identity (not security).
pub fn action_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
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
        let error = Error::MissingKey("EXAMPLE".into());
        assert_eq!(
            error.to_string(),
            "missing required environment variable: EXAMPLE"
        );
    }

    #[test]
    fn io_errors_convert_with_from() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let error: Error = io.into();
        assert!(error.to_string().contains("io error"));
    }
}
