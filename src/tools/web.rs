//! Fetch public HTTPS pages with SSRF protection.
//!
//! The cloud metadata address (169.254.169.254) is rejected, as are
//! localhost, private/link-local/reserved IPs, `.local`/`.internal`
//! names, plain HTTP, credentials in the URL, and non-443 ports.
//! Hostnames are resolved first and every resolved address must be
//! public. Responses over 2 MB are refused; redirects are not
//! followed (the HTTP client never follows them).

use std::net::{IpAddr, ToSocketAddrs};

use crate::error::{Error, Result};
use crate::http_client::{send, Request};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::{Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const BLOCKED_SUFFIXES: [&str; 4] = [".local", ".internal", ".lan", ".home"];
// ==================================================================

/// Extract and validate the host of an https URL. Pure, no DNS.
pub fn validate_url(url: &str) -> Result<String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| Error::Denied("only https URLs are allowed".into()))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err(Error::Denied("credentials in URL rejected".into()));
    }
    let host = authority
        .strip_prefix('[')
        .and_then(|h| h.split(']').next())
        .unwrap_or_else(|| authority.split(':').next().unwrap_or(""));
    if let Some(port) = authority.rsplit(':').next() {
        if authority.contains(':') && !authority.ends_with(']') && port != "443" {
            return Err(Error::Denied("only port 443 is allowed".into()));
        }
    }
    let lower = host.to_ascii_lowercase();
    let lower = lower.trim_end_matches('.').to_string();
    // Ambiguous numeric spellings (2130706433, 0x7f000001,
    // 0177.0.0.1, 127.1) fail closed: resolvers disagree.
    let numericish = !lower.is_empty()
        && lower
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'x' || ('a'..='f').contains(&c))
        && lower
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
        && lower.parse::<IpAddr>().is_err();
    if numericish {
        return Err(Error::Denied(format!("ambiguous host rejected: {host}")));
    }
    if lower.is_empty()
        || lower == "localhost"
        || BLOCKED_SUFFIXES.iter().any(|s| lower.ends_with(s))
    {
        return Err(Error::Denied(format!("private host rejected: {host}")));
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(Error::Denied(format!("private host rejected: {host}")));
        }
    }
    Ok(lower)
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local() // includes 169.254.169.254 metadata
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.octets()[0] == 0
                || (v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
                || (v4.octets()[0] == 192 && v4.octets()[1] == 0)
                || (v4.octets()[0] == 198 && (18..20).contains(&v4.octets()[1])))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            !(v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // unique local
                || (v6.segments()[0] & 0xffc0) == 0xfe80) // link local
        }
    }
}

/// Resolve the host; every address must be public.
pub fn check_resolved(host: &str) -> Result<()> {
    if host.parse::<IpAddr>().is_ok() {
        return Ok(()); // already checked in validate_url
    }
    let addrs: Vec<_> = (host, 443)
        .to_socket_addrs()
        .map_err(|e| Error::Blocked(format!("DNS failed for {host}: {e}")))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public_ip(a.ip())) {
        return Err(Error::Denied(format!(
            "host resolves to a private address: {host}"
        )));
    }
    Ok(())
}

/// Validate a redirect target before following it. Relative
/// targets stay on the (already validated) origin; absolute and
/// protocol-relative targets are re-validated from scratch, so a
/// public URL redirecting to localhost is blocked.
pub fn check_redirect(from: &str, location: &str) -> Result<String> {
    validate_url(from)?;
    if let Some(rest) = location.strip_prefix("//") {
        let target = format!("https://{rest}");
        validate_url(&target)?;
        return Ok(target);
    }
    if location.starts_with('/') {
        let host = validate_url(from)?;
        return Ok(format!("https://{host}{location}"));
    }
    validate_url(location)?;
    Ok(location.to_string())
}

pub fn fetch(url: &str) -> Result<String> {
    let host = validate_url(url)?;
    check_resolved(&host)?;
    let response = send(&Request {
        method: "GET".into(),
        url: url.to_string(),
        headers: vec![("Accept".into(), "text/html,text/plain".into())],
        body: None,
    })?;
    // Redirects are never followed blindly: the client exposes no
    // Location header, so a 3xx fails closed instead of guessing.
    if (300..400).contains(&response.status) {
        return Err(Error::Blocked(format!(
            "redirect not followed (status {})",
            response.status
        )));
    }
    if response.body.len() > MAX_RESPONSE_BYTES {
        return Err(Error::Blocked("response over 2 MB refused".into()));
    }
    Ok(format!("status={}\n{}", response.status, response.body))
}

fn handler(args: &Value) -> Result<String> {
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("missing url".into()))?;
    fetch(url)
}

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "web_fetch",
        risk: Risk::Medium,
        fields: &[Field {
            name: "url",
            kind: Kind::Text,
            required: true,
        }],
        handler,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_private_endpoints_rejected() {
        for url in [
            "https://169.254.169.254/latest/meta-data/",
            "https://127.0.0.1/admin",
            "https://10.0.0.5/",
            "https://192.168.1.1/",
            "https://172.16.0.1/",
            "https://[::1]/",
            "https://localhost/",
            "https://printer.local/",
            "https://db.internal/",
            "http://example.com/",
            "https://user:pass@example.com/",
            "https://example.com:8080/",
        ] {
            assert!(validate_url(url).is_err(), "should reject {url}");
            assert!(fetch(url).is_err(), "fetch should reject {url}");
        }
    }

    #[test]
    fn public_https_allowed_shape() {
        assert_eq!(
            validate_url("https://example.com/page?q=1").ok().as_deref(),
            Some("example.com")
        );
        assert!(validate_url("https://8.8.8.8/").is_ok());
        assert_eq!(MAX_RESPONSE_BYTES, 2 * 1024 * 1024);
    }
}
