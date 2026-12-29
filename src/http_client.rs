//! HTTPS client via the system `curl` binary, executed directly
//! (never through a shell), so URLs and headers cannot inject commands.
//!
//! Security defaults, deliberately not configurable:
//! - Certificate verification is always on; a self-signed or expired
//!   certificate fails closed. No flag can disable verification.
//! - Only `https://` URLs, plus `http://` to localhost for local tools.
//! - Redirects are returned to the caller, never followed silently.
//! - Headers travel in a 0600 temp config file, not in argv, so API
//!   keys do not appear in process listings. The file is deleted after.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Whole-request timeout; curl aborts after this many seconds.
pub const TIMEOUT_SECS: u32 = 30;
// Connection-establishment timeout inside the total above.
pub const CONNECT_TIMEOUT_SECS: u32 = 10;
// Response body cap: 4 MB. Larger responses are an error, not truncated.
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    /// Ok for 2xx; 401/403 become safe `Error::Auth`, others `Invalid`.
    pub fn ensure_ok(self) -> Result<Response> {
        match self.status {
            200..=299 => Ok(self),
            401 | 403 => Err(Error::from_http_status("http", self.status)),
            status => Err(Error::Invalid(format!("http status {status}"))),
        }
    }
}

pub fn send(request: &Request) -> Result<Response> {
    let args = build_args(request)?;
    let config = write_header_config(&request.headers)?;
    let mut command = Command::new("curl");
    command
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = &config {
        command.arg("--config").arg(path);
    }
    let mut child = command.spawn().map_err(Error::from)?;
    if let (Some(body), Some(stdin)) = (&request.body, child.stdin.as_mut()) {
        let _ = stdin.write_all(body.as_bytes());
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().map_err(Error::from)?;
    if let Some(path) = &config {
        let _ = std::fs::remove_file(path);
    }
    if !output.status.success() {
        // curl's stderr names the failure class; redact before surfacing.
        let detail = String::from_utf8_lossy(&output.stderr);
        let first = detail.lines().next().unwrap_or("curl failed");
        return Err(Error::Provider {
            provider: "curl".into(),
            message: crate::error::redact(first),
        });
    }
    parse_output(&output.stdout)
}

fn build_args(request: &Request) -> Result<Vec<String>> {
    let method = request.method.to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
        return Err(Error::Invalid(format!("unsupported method {method}")));
    }
    let scheme = validate_url(&request.url)?;
    for (name, value) in &request.headers {
        validate_header(name, value)?;
    }
    let mut args: Vec<String> = [
        "--silent",
        "--show-error",
        "--tlsv1.2",
        "--proto",
        if scheme == "https" { "=https" } else { "=http" },
        "--connect-timeout",
        &CONNECT_TIMEOUT_SECS.to_string(),
        "--max-time",
        &TIMEOUT_SECS.to_string(),
        "--max-filesize",
        &MAX_RESPONSE_BYTES.to_string(),
        "--request",
        &method,
        "--write-out",
        "\n__STATUS__:%{http_code}",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    if request.body.is_some() {
        args.push("--data-binary".into());
        args.push("@-".into());
    }
    args.push("--".into());
    args.push(request.url.clone());
    Ok(args)
}

fn validate_url(url: &str) -> Result<&'static str> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Invalid("url contains whitespace/control".into()));
    }
    if let Some(rest) = url.strip_prefix("https://") {
        if rest.is_empty() {
            return Err(Error::Invalid("url has no host".into()));
        }
        return Ok("https");
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', ':', '?']).next().unwrap_or("");
        if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return Ok("http");
        }
        return Err(Error::Invalid("plain http is localhost-only".into()));
    }
    Err(Error::Invalid("url must start with https://".into()))
}

fn validate_header(name: &str, value: &str) -> Result<()> {
    let name_ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !name_ok || value.chars().any(|c| c == '\r' || c == '\n') {
        return Err(Error::Invalid("invalid header".into()));
    }
    Ok(())
}

fn write_header_config(headers: &[(String, String)]) -> Result<Option<std::path::PathBuf>> {
    if headers.is_empty() {
        return Ok(None);
    }
    let unique = format!(
        "agentic-loop-curl-{}-{}.conf",
        std::process::id(),
        crate::log::new_run_id()
    );
    let path = std::env::temp_dir().join(unique);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(Error::from)?;
    for (name, value) in headers {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        writeln!(file, "header = \"{name}: {escaped}\"").map_err(Error::from)?;
    }
    Ok(Some(path))
}

fn parse_output(stdout: &[u8]) -> Result<Response> {
    if stdout.len() > MAX_RESPONSE_BYTES + 32 {
        return Err(Error::Invalid("response exceeds 4 MB cap".into()));
    }
    let text = String::from_utf8_lossy(stdout);
    let (body, marker) = text
        .rsplit_once("\n__STATUS__:")
        .ok_or_else(|| Error::Invalid("curl output missing status".into()))?;
    let status: u16 = marker
        .trim()
        .parse()
        .map_err(|_| Error::Invalid("curl output bad status".into()))?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(Error::Invalid("response exceeds 4 MB cap".into()));
    }
    Ok(Response {
        status,
        body: body.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(url: &str) -> Request {
        Request {
            method: "GET".into(),
            url: url.into(),
            headers: vec![("Authorization".into(), "Bearer secret".into())],
            body: None,
        }
    }

    #[test]
    fn args_enforce_tls_timeout_and_cap() {
        let args = build_args(&request("https://api.example.com/v1"));
        assert!(args.is_ok());
        if let Ok(args) = args {
            let joined = args.join(" ");
            assert!(joined.contains("--tlsv1.2"));
            assert!(joined.contains("--max-time 30"));
            assert!(joined.contains("--max-filesize 4194304"));
            // No short flags at all: every option is a long, auditable name.
            assert!(args
                .iter()
                .all(|arg| !arg.starts_with('-') || arg.starts_with("--")));
            // The secret header value must never be in argv.
            assert!(!joined.contains("secret"));
        }
    }

    #[test]
    fn url_policy_is_https_or_localhost() {
        assert!(build_args(&request("https://example.com")).is_ok());
        assert!(build_args(&request("http://127.0.0.1:8787/health")).is_ok());
        assert!(build_args(&request("http://example.com")).is_err());
        assert!(build_args(&request("file:///etc/passwd")).is_err());
        assert!(build_args(&request("https://exa mple.com")).is_err());
    }

    #[test]
    fn bad_method_and_header_injection_rejected() {
        let mut bad = request("https://example.com");
        bad.method = "GET; rm -rf".into();
        assert!(build_args(&bad).is_err());
        let mut bad = request("https://example.com");
        bad.headers = vec![("X-Test".into(), "a\r\nInjected: 1".into())];
        assert!(build_args(&bad).is_err());
    }

    #[test]
    fn status_mapping_is_safe() {
        let denied = Response {
            status: 401,
            body: "key=secret".into(),
        };
        let message = format!("{:?}", denied.ensure_ok());
        assert!(!message.contains("secret"));
    }
}
