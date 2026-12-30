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

// ---- Step 85 pinning: fake resolver + fake curl, offline ----

use agentic_loop::http_client::{send_pinned, Request};
use agentic_loop::ssrf::{parse_https, resolve_redirect, validated_ips};
use std::cell::Cell;
use std::path::PathBuf;

fn fake_curl(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("agentic-ssrf-{tag}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let args_file = dir.join("args.txt");
    let script = dir.join("curl");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> {}\ncat >/dev/null\nprintf 'HTTP/1.1 200 OK\\r\\nContent-Type: text/plain\\r\\n\\r\\nok\\n__STATUS__:200'\n",
            args_file.display()
        ),
    )
    .expect("fake curl");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    (script, args_file)
}

fn get(url: &str) -> Request {
    Request {
        method: "GET".into(),
        url: url.into(),
        headers: vec![("Authorization".into(), "Bearer secret".into())],
        body: None,
    }
}

#[test]
fn ssrf_pinned_once_no_unpinned_fallback() {
    let (curl, args_file) = fake_curl("pin");
    let calls = Cell::new(0);
    // First lookup public; a second would return metadata. The
    // request must use only the pinned public IP.
    let resolver = |_host: &str, _port: u16| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            Ok(vec!["93.184.216.34".parse().expect("ip")])
        } else {
            Ok(vec!["169.254.169.254".parse().expect("ip")])
        }
    };
    let response =
        send_pinned(&get("https://example.com/page"), &curl, &resolver).expect("pinned send");
    assert_eq!(response.status, 200);
    assert_eq!(calls.get(), 1, "exactly one DNS lookup per hop");
    let args = std::fs::read_to_string(&args_file).expect("args");
    assert!(
        args.contains("--resolve\nexample.com:443:93.184.216.34"),
        "{args}"
    );
    assert!(
        args.contains("https://example.com/page"),
        "hostname URL kept: {args}"
    );
    assert!(!args.contains("169.254.169.254"), "{args}");
    assert!(
        !args.lines().any(|a| a == "-k" || a == "--insecure"),
        "{args}"
    );
    assert!(!args.contains("secret"), "secret never in argv: {args}");
}

#[test]
fn ssrf_ipv6_bracket_pin_and_mixed_answers_rejected() {
    let (curl, args_file) = fake_curl("v6");
    let resolver = |_host: &str, _port: u16| {
        Ok(vec!["2606:2800:220:1:248:1893:25c8:1946"
            .parse()
            .expect("ip")])
    };
    send_pinned(&get("https://example.com/"), &curl, &resolver).expect("v6 send");
    let args = std::fs::read_to_string(&args_file).expect("args");
    assert!(
        args.contains("example.com:443:[2606:2800:220:1:248:1893:25c8:1946]"),
        "{args}"
    );
    // Mixed public + private answers: fail closed, curl never runs.
    let (curl2, args2) = fake_curl("mixed");
    let mixed = |_host: &str, _port: u16| {
        Ok(vec![
            "93.184.216.34".parse().expect("ip"),
            "10.0.0.5".parse().expect("ip"),
        ])
    };
    assert!(send_pinned(&get("https://example.com/"), &curl2, &mixed).is_err());
    assert!(!args2.exists(), "no unpinned fallback attempt");
    let mapped = |_host: &str, _port: u16| Ok(vec!["::ffff:127.0.0.1".parse().expect("ip")]);
    assert!(send_pinned(&get("https://example.com/"), &curl2, &mapped).is_err());
    let empty = |_host: &str, _port: u16| Ok(Vec::new());
    assert!(send_pinned(&get("https://example.com/"), &curl2, &empty).is_err());
}

#[test]
fn ssrf_literal_metadata_and_redirect_rules() {
    assert!(parse_https("https://169.254.169.254/latest/meta-data/").is_err());
    assert!(parse_https("https://user:pass@example.com/").is_err());
    assert!(parse_https("https://example.com/#frag").is_err());
    // Redirect to private and HTTPS downgrade are rejected.
    assert!(resolve_redirect("https://example.com/a", "https://169.254.169.254/").is_err());
    assert!(resolve_redirect("https://example.com/a", "http://example.com/b").is_err());
    assert_eq!(
        resolve_redirect("https://example.com/a/b", "../c").expect("relative"),
        "https://example.com/a/../c"
    );
    assert_eq!(
        resolve_redirect("https://example.com/a", "/next").expect("absolute path"),
        "https://example.com/next"
    );
    // Validated IPs: literal public IP needs no DNS.
    let parsed = parse_https("https://8.8.8.8/").expect("literal");
    let no_dns = |_host: &str, _port: u16| panic!("DNS must not run for literal IP");
    assert_eq!(validated_ips(&parsed, &no_dns).expect("ips").len(), 1);
}
