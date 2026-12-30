//! SSRF pinning primitives shared by web fetch and providers.
//!
//! Every outbound HTTPS request: parse/normalize the URL, reject
//! credentials and fragments, resolve the hostname exactly once,
//! fail closed if any address is non-public, then pin curl to a
//! validated IP with `--resolve` while the URL keeps the original
//! hostname for SNI, certificate verification, and Host. There is
//! never a fallback to unpinned DNS.

use std::net::{IpAddr, ToSocketAddrs};

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Manual redirect cap for web fetch (curl redirects stay disabled).
pub const MAX_REDIRECTS: usize = 5;
// ==================================================================

/// Parsed, normalized HTTPS URL parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub host: String,
    pub port: u16,
    pub literal_ip: Option<IpAddr>,
}

/// Parse an https URL. Credentials, fragments, ambiguous numeric
/// hosts, and private literal IPs are rejected.
pub fn parse_https(url: &str) -> Result<Parsed> {
    if url.contains('#') {
        return Err(Error::Denied("url fragment rejected".into()));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Denied("url whitespace/control rejected".into()));
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| Error::Denied("only https URLs are allowed".into()))?;
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(Error::Denied("url host missing or has credentials".into()));
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (host, tail) = stripped
            .split_once(']')
            .ok_or_else(|| Error::Denied("bad IPv6 authority".into()))?;
        let port = match tail.strip_prefix(':') {
            Some(port) => port.parse().map_err(|_| Error::Denied("bad port".into()))?,
            None if tail.is_empty() => 443,
            None => return Err(Error::Denied("bad authority".into())),
        };
        (host.to_string(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (
                host.to_string(),
                port.parse().map_err(|_| Error::Denied("bad port".into()))?,
            ),
            None => (authority.to_string(), 443),
        }
    };
    let host = host.to_ascii_lowercase();
    let host = host.trim_end_matches('.').to_string();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(Error::Denied(format!("private host rejected: {host}")));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(Error::Denied(format!("private host rejected: {host}")));
        }
        return Ok(Parsed {
            host,
            port,
            literal_ip: Some(ip),
        });
    }
    // Ambiguous numeric spellings (2130706433, 0x7f000001, 127.1).
    let numericish = host
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
        && host
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'x' || ('a'..='f').contains(&c));
    if numericish {
        return Err(Error::Denied(format!("ambiguous host rejected: {host}")));
    }
    // Encoded, zone-id, underscore, or empty-label hosts are never
    // legitimate provider/web hosts; reject before resolution.
    let bad_label = host.split('.').any(|label| {
        label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    if bad_label {
        return Err(Error::Denied(format!("invalid host rejected: {host}")));
    }
    Ok(Parsed {
        host,
        port,
        literal_ip: None,
    })
}

/// True only for globally routable unicast addresses. Private,
/// loopback, link-local (incl. 169.254.169.254 metadata), multicast,
/// unspecified, CGNAT, documentation, benchmarking, reserved, and
/// IPv4-mapped/embedded forms of any of those are non-public.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_documentation()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (64..128).contains(&o[1])) // CGNAT
                || (o[0] == 192 && o[1] == 0) // IETF special / 192.0.2 doc via is_documentation
                || (o[0] == 198 && (18..20).contains(&o[1])) // benchmarking
                || (o[0] == 198 && o[1] == 51) // TEST-NET-2 (also documentation)
                || (o[0] == 203 && o[1] == 0)) // TEST-NET-3
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            // Embedded IPv4: 6to4 2002::/16 and Teredo 2001:0::/32.
            if s[0] == 0x2002 {
                let v4 = std::net::Ipv4Addr::new(
                    (s[1] >> 8) as u8,
                    s[1] as u8,
                    (s[2] >> 8) as u8,
                    s[2] as u8,
                );
                if !is_public_ip(IpAddr::V4(v4)) {
                    return false;
                }
            }
            !(v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unspecified()
                || (s[0] & 0xfe00) == 0xfc00 // unique local (incl fd00:ec2::254)
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x2001 && s[1] == 0) // Teredo
                || (s[0] & 0xe000) != 0x2000) // only global unicast 2000::/3
        }
    }
}

/// Resolver seam for offline tests: one call per hop.
pub type Resolver<'a> = &'a dyn Fn(&str, u16) -> Result<Vec<IpAddr>>;

/// Production resolver: system DNS, exactly one lookup.
pub fn system_resolve(host: &str, port: u16) -> Result<Vec<IpAddr>> {
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| Error::Blocked(format!("DNS failed for {host}: {e}")))?;
    Ok(addrs.map(|addr| addr.ip()).collect())
}

/// Resolve once, dedupe, fail closed on empty or any non-public.
pub fn validated_ips(parsed: &Parsed, resolve: Resolver) -> Result<Vec<IpAddr>> {
    if let Some(ip) = parsed.literal_ip {
        return Ok(vec![ip]); // already validated public; no DNS
    }
    let mut ips: Vec<IpAddr> = Vec::new();
    for ip in resolve(&parsed.host, parsed.port)? {
        if !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    if ips.is_empty() {
        return Err(Error::Blocked(format!(
            "DNS returned no addresses for {}",
            parsed.host
        )));
    }
    if let Some(bad) = ips.iter().find(|ip| !is_public_ip(**ip)) {
        return Err(Error::Denied(format!(
            "host {} resolves to non-public address {bad}",
            parsed.host
        )));
    }
    Ok(ips)
}

/// curl `--resolve` value; IPv6 addresses are bracketed.
pub fn resolve_arg(host: &str, port: u16, ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => format!("{host}:{port}:[{v6}]"),
        IpAddr::V4(v4) => format!("{host}:{port}:{v4}"),
    }
}

/// Resolve a redirect Location against the current URL. HTTPS is
/// required on every hop; downgrade and credentials are rejected.
pub fn resolve_redirect(from: &str, location: &str) -> Result<String> {
    let origin = parse_https(from)?;
    if location.contains('#') {
        return Err(Error::Denied("redirect fragment rejected".into()));
    }
    let target = if let Some(rest) = location.strip_prefix("//") {
        format!("https://{rest}")
    } else if location.starts_with('/') {
        let authority = if origin.port == 443 {
            origin.host.clone()
        } else {
            format!("{}:{}", origin.host, origin.port)
        };
        format!("https://{authority}{location}")
    } else if location.contains("://") {
        location.to_string() // parse_https rejects http downgrade
    } else {
        // Relative to the current directory.
        let base = from.split('?').next().unwrap_or(from);
        let dir = base.rsplit_once('/').map(|(dir, _)| dir).unwrap_or(base);
        format!("{dir}/{location}")
    };
    parse_https(&target)?;
    Ok(target)
}

/// Headers that must never cross hosts on a redirect.
pub fn is_sensitive_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "cookie" | "x-api-key" | "api-key" | "proxy-authorization"
    )
}
