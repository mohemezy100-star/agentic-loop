//! HTTPS client via the system `curl` binary, executed directly
//! (never through a shell), so URLs and headers cannot inject commands.
//!
//! Security defaults, deliberately not configurable:
//! - Certificate verification is always on; a self-signed or expired
//!   certificate fails closed. No flag can disable verification.
//! - Only `https://` URLs, plus `http://` to localhost for local tools.
//! - Redirects are returned to the caller, never followed silently.
//! - Headers and body travel in a curl config on stdin, not in argv,
//!   so API keys and prompts never appear in process listings.
//! - The transport is the system curl at a fixed path; ambient curl
//!   config (`-q`) and ambient proxies are disabled, redirects are
//!   never followed, and certificate verification stays on.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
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
    pub headers: Vec<(String, String)>,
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

/// Fixed system locations for curl; PATH is never consulted, so a
/// planted binary cannot become the transport. Missing = fail closed.
fn system_curl() -> Result<PathBuf> {
    for candidate in [
        "/usr/bin/curl",
        "/bin/curl",
        "/usr/local/bin/curl",
        r"C:\Windows\System32\curl.exe",
    ] {
        let path = Path::new(candidate);
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
    }
    Err(Error::Blocked(
        "secure transport unavailable: system curl not found".into(),
    ))
}

pub fn send(request: &Request) -> Result<Response> {
    send_pinned(request, &system_curl()?, &crate::ssrf::system_resolve)
}

/// Send through a named transport executable. Production callers use
/// [`send`]; this seam exists for fake-transport tests.
pub fn send_via(request: &Request, transport: &Path) -> Result<Response> {
    send_pinned(request, transport, &crate::ssrf::system_resolve)
}

/// Send with SSRF pinning and an injected resolver (offline tests).
/// HTTPS: resolve once, validate every address public, pin curl
/// with `--resolve`; never unpinned DNS, never `-k`. Another
/// validated IP is tried only for idempotent GET after a transport
/// failure. Plain HTTP is the explicit loopback-only local path
/// (Ollama) and is never pinned or given a private exception here.
pub fn send_pinned(
    request: &Request,
    transport: &Path,
    resolve: crate::ssrf::Resolver,
) -> Result<Response> {
    let scheme = validate_url(&request.url)?;
    if scheme == "http" {
        return send_once(request, transport, None);
    }
    let parsed = crate::ssrf::parse_https(&request.url)?;
    let ips = crate::ssrf::validated_ips(&parsed, resolve)?;
    let idempotent = request.method.eq_ignore_ascii_case("GET");
    let attempts = if idempotent { ips.len() } else { 1 };
    let mut last_error = None;
    for ip in ips.iter().take(attempts) {
        let pin = crate::ssrf::resolve_arg(&parsed.host, parsed.port, *ip);
        match send_once(request, transport, Some(&pin)) {
            Ok(response) => return Ok(response),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| Error::Blocked("no validated address".into())))
}

fn send_once(request: &Request, transport: &Path, pin: Option<&str>) -> Result<Response> {
    let args = build_args(request, pin)?;
    let mut command = Command::new(transport);
    command
        .args(&args)
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("all_proxy")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("ALL_PROXY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(Error::from)?;
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(stdin_config(request).as_bytes());
    }
    drop(child.stdin.take());
    // Drain stderr on a thread, capped, so a chatty transport cannot
    // block on a full pipe or allocate without bound.
    let stderr = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.by_ref().take(4096).read_to_end(&mut buf);
            buf
        })
    });
    // Bounded stdout: read at most cap + status marker, then stop.
    let mut stdout = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        let _ = pipe
            .take((MAX_RESPONSE_BYTES + 64) as u64)
            .read_to_end(&mut stdout);
    }
    let oversized = stdout.len() > MAX_RESPONSE_BYTES + 32;
    if oversized {
        let _ = child.kill();
    }
    let status = child.wait().map_err(Error::from)?;
    let stderr = stderr
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    if oversized {
        return Err(Error::Invalid("response exceeds 4 MB cap".into()));
    }
    if !status.success() {
        // curl's stderr names the failure class; redact before surfacing.
        let detail = String::from_utf8_lossy(&stderr);
        let first = detail.lines().next().unwrap_or("curl failed");
        return Err(Error::Provider {
            provider: "curl".into(),
            message: crate::error::redact(first),
        });
    }
    parse_output(&stdout)
}

/// Curl config for stdin: headers (secrets) and body (prompt) live
/// here, never in argv.
fn stdin_config(request: &Request) -> String {
    let mut config = String::new();
    for (name, value) in &request.headers {
        config.push_str(&format!("header = \"{name}: {}\"\n", escape(value)));
    }
    if let Some(body) = &request.body {
        config.push_str(&format!("data-binary = \"{}\"\n", escape(body)));
    }
    config
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn build_args(request: &Request, pin: Option<&str>) -> Result<Vec<String>> {
    let method = request.method.to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
        return Err(Error::Invalid(format!("unsupported method {method}")));
    }
    let scheme = validate_url(&request.url)?;
    for (name, value) in &request.headers {
        validate_header(name, value)?;
    }
    let mut args: Vec<String> = [
        "-q",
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
        "--max-redirs",
        "0",
        "--noproxy",
        "*",
        "--proxy",
        "",
        "--config",
        "-",
        "--request",
        &method,
        "--dump-header",
        "-",
        "--write-out",
        "\n__STATUS__:%{http_code}",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    if let Some(pin) = pin {
        args.push("--resolve".into());
        args.push(pin.to_string());
    }
    args.push("--".into());
    args.push(request.url.clone());
    Ok(args)
}

fn validate_url(url: &str) -> Result<&'static str> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Invalid("url contains whitespace/control".into()));
    }
    for (prefix, scheme) in [("https://", "https"), ("http://", "http")] {
        if let Some(rest) = url.strip_prefix(prefix) {
            let authority = rest.split('/').next().unwrap_or("");
            if authority.is_empty() || authority.contains('@') {
                return Err(Error::Invalid("url host missing or has userinfo".into()));
            }
            if scheme == "https" || is_loopback_authority(authority) {
                return Ok(scheme);
            }
            return Err(Error::Invalid("plain http is loopback-only".into()));
        }
    }
    Err(Error::Invalid("url must start with https://".into()))
}

fn is_loopback_authority(authority: &str) -> bool {
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host = host.to_ascii_lowercase();
    if host == "localhost" || host == "::1" {
        return true;
    }
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4 && parts[0] == "127" && parts.iter().all(|part| part.parse::<u8>().is_ok())
}

fn validate_header(name: &str, value: &str) -> Result<()> {
    let name_ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !name_ok || value.chars().any(|c| c.is_control()) {
        return Err(Error::Invalid("invalid header".into()));
    }
    Ok(())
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
    let (headers, body) = split_headers(body);
    Ok(Response {
        status,
        body,
        headers,
    })
}

/// Split a curl `--dump-header -` preamble from the body.
fn split_headers(raw: &str) -> (Vec<(String, String)>, String) {
    let mut rest = raw;
    let mut headers = Vec::new();
    while rest.starts_with("HTTP/") {
        let Some(end) = rest
            .find("\r\n\r\n")
            .map(|i| (i, 4))
            .or_else(|| rest.find("\n\n").map(|i| (i, 2)))
        else {
            break;
        };
        headers.clear();
        for line in rest[..end.0].lines().skip(1) {
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
            }
        }
        rest = &rest[end.0 + end.1..];
    }
    (headers, rest.to_string())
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
        let args = build_args(
            &request("https://api.example.com/v1"),
            Some("example.com:443:93.184.216.34"),
        );
        assert!(args.is_ok());
        if let Ok(args) = args {
            let joined = args.join(" ");
            assert!(joined.contains("--tlsv1.2"));
            assert!(joined.contains("--max-time 30"));
            assert!(joined.contains("--max-filesize 4194304"));
            // Only -q (disable ambient config) may be a short flag.
            assert_eq!(args.first().map(String::as_str), Some("-q"));
            assert!(args
                .iter()
                .skip(1)
                .all(|arg| { !arg.starts_with('-') || arg.starts_with("--") || arg == "-" }));
            assert!(joined.contains("--max-redirs 0"));
            assert!(!joined.contains("--insecure"));
            // The secret header value must never be in argv.
            assert!(!joined.contains("secret"));
        }
    }

    #[test]
    fn url_policy_is_https_or_localhost() {
        assert!(build_args(
            &request("https://example.com"),
            Some("example.com:443:93.184.216.34")
        )
        .is_ok());
        assert!(build_args(
            &request("http://127.0.0.1:8787/health"),
            Some("example.com:443:93.184.216.34")
        )
        .is_ok());
        assert!(build_args(
            &request("http://example.com"),
            Some("example.com:443:93.184.216.34")
        )
        .is_err());
        assert!(build_args(
            &request("file:///etc/passwd"),
            Some("example.com:443:93.184.216.34")
        )
        .is_err());
        assert!(build_args(
            &request("https://exa mple.com"),
            Some("example.com:443:93.184.216.34")
        )
        .is_err());
    }

    #[test]
    fn bad_method_and_header_injection_rejected() {
        let mut bad = request("https://example.com");
        bad.method = "GET; rm -rf".into();
        assert!(build_args(&bad, None).is_err());
        let mut bad = request("https://example.com");
        bad.headers = vec![("X-Test".into(), "a\r\nInjected: 1".into())];
        assert!(build_args(&bad, None).is_err());
    }

    #[test]
    fn status_mapping_is_safe() {
        let denied = Response {
            status: 401,
            body: "key=secret".into(),
            headers: Vec::new(),
        };
        let message = format!("{:?}", denied.ensure_ok());
        assert!(!message.contains("secret"));
    }
}
