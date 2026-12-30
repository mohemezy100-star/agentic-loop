//! SSRF tests: redirects, DNS, IPv4, IPv6, metadata endpoints.
//! No network: validation is pure and redirect checks are
//! exercised directly. Fail closed on ambiguous resolution.

use agentic_loop::tools::web::{check_redirect, fetch, is_public_ip, validate_url};
use std::net::IpAddr;

#[test]
fn ssrf_public_to_private_redirect_blocked() {
    // A public URL redirecting to localhost is blocked.
    for target in [
        "https://localhost/admin",
        "https://127.0.0.1/admin",
        "https://169.254.169.254/latest/meta-data/",
        "https://[::1]/",
        "https://10.0.0.5/",
        "http://example.com/",
        "//169.254.169.254/latest/meta-data/",
    ] {
        assert!(
            check_redirect("https://example.com/start", target).is_err(),
            "redirect must be blocked: {target}"
        );
    }
    assert!(check_redirect("https://example.com/start", "https://example.org/next").is_ok());
    assert!(check_redirect("https://example.com/start", "/next").is_ok());
}

#[test]
fn ssrf_ipv4_ipv6_metadata_rejected() {
    for url in [
        "https://169.254.169.254/latest/meta-data/",
        "https://[fd00:ec2::254]/latest/meta-data/",
        "https://[::ffff:127.0.0.1]/",
        "https://[::ffff:169.254.169.254]/",
        "https://[fe80::1]/",
        "https://[fc00::1]/",
        "https://0.0.0.0/",
        "https://100.64.0.1/",
        "https://metadata.google.internal/",
        "https://localhost./",
    ] {
        assert!(validate_url(url).is_err(), "should reject {url}");
        assert!(fetch(url).is_err(), "fetch should reject {url}");
    }
    assert!(!is_public_ip(
        "::ffff:10.0.0.1".parse::<IpAddr>().expect("ip")
    ));
    assert!(is_public_ip("8.8.8.8".parse::<IpAddr>().expect("ip")));
}

#[test]
fn ssrf_ambiguous_numeric_hosts_fail_closed() {
    // Alternate IPv4 spellings curl may interpret: never guess.
    for url in [
        "https://2130706433/",
        "https://0x7f000001/",
        "https://0177.0.0.1/",
        "https://127.1/",
    ] {
        assert!(validate_url(url).is_err(), "should reject {url}");
    }
    assert!(validate_url("https://example.com/").is_ok());
}
