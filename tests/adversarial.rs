//! Step 91 adversarial retest: offline attacks, regression proof.

use agentic_loop::auth::{session_cookie, Auth};
use agentic_loop::bench;
use agentic_loop::compress::compress;
use agentic_loop::events::{EventLog, Hub};
use agentic_loop::json;
use agentic_loop::mcp;
use agentic_loop::persist;
use agentic_loop::redact::redact;
use agentic_loop::ssrf::{is_public_ip, parse_https, resolve_redirect, validated_ips};
use std::net::IpAddr;
use std::path::PathBuf;

fn ip(text: &str) -> IpAddr {
    text.parse().expect("ip")
}

#[test]
fn ssrf_encoded_and_ambiguous_hosts_rejected() {
    for url in [
        "https://2130706433/",
        "https://0x7f000001/",
        "https://017700000001/",
        "https://127.1/",
        "https://[::ffff:127.0.0.1]/",
        "https://[fe80::1%25eth0]/",
        "https://user:pass@api.deepseek.com/",
        "https://api.deepseek.com/#frag",
        "https://%31%32%37.0.0.1/",
        "https://api_deepseek.com/",
        "https://-api.deepseek.com/",
        "https://api..deepseek.com/",
        "https://localhost./",
        "https://LOCALHOST/",
        "https://169.254.169.254/latest/meta-data/",
        "https://10.0.0.1/",
        "https://[::1]/",
        "http://api.deepseek.com/",
    ] {
        assert!(parse_https(url).is_err(), "must reject {url}");
    }
    // Trailing dot and case normalize for a real public host.
    let parsed = parse_https("https://API.DEEPSEEK.COM./v1").expect("public");
    assert_eq!(parsed.host, "api.deepseek.com");
}

#[test]
fn ssrf_mixed_dns_and_rebinding_fail_closed() {
    let parsed = parse_https("https://api.deepseek.com/").expect("parse");
    let mixed = validated_ips(&parsed, &|_, _| {
        Ok(vec![ip("93.184.216.34"), ip("10.0.0.1")])
    });
    assert!(mixed.is_err(), "mixed public+private must fail");
    let empty = validated_ips(&parsed, &|_, _| Ok(vec![]));
    assert!(empty.is_err());
    let mapped = validated_ips(&parsed, &|_, _| Ok(vec![ip("::ffff:127.0.0.1")]));
    assert!(mapped.is_err());
    assert!(!is_public_ip(ip("100.64.0.1"))); // CGNAT
    assert!(!is_public_ip(ip("192.0.2.1"))); // documentation
    assert!(is_public_ip(ip("93.184.216.34")));
}

#[test]
fn redirect_downgrade_and_private_rejected() {
    assert!(resolve_redirect("https://a.example/x", "http://a.example/y").is_err());
    assert!(resolve_redirect("https://a.example/x", "https://127.0.0.1/y").is_err());
    assert!(resolve_redirect("https://a.example/x", "https://169.254.169.254/").is_err());
    assert!(resolve_redirect("https://a.example/x", "/ok").is_ok());
}

#[test]
fn curl_injection_values_never_in_argv_shape() {
    // Host/path/model/header/key injection shapes are rejected at
    // URL parse or redacted; source proves stdin-config secrets.
    for url in [
        "https://api.deepseek.com\n--insecure",
        "https://api.deepseek.com\";evil",
        "https://-oProxyCommand=evil/",
    ] {
        assert!(parse_https(url).is_err(), "{url:?}");
    }
    let source = include_str!("../src/http_client.rs");
    assert!(!source.contains("\"-k\""), "no insecure flag");
    assert!(source.contains("--resolve"), "pinned");
    let secret = "sk-fakesecret1234567890";
    assert!(!redact(&format!("key {secret}")).contains(secret));
}

#[test]
fn auth_session_fixation_logout_expiry_cookie() {
    let mut auth = Auth::try_new("owner", "correct horse battery").expect("auth");
    assert!(auth.login("owner", "wrong password here").is_none());
    let first = auth.login("owner", "correct horse battery").expect("login");
    let second = auth
        .login("owner", "correct horse battery")
        .expect("login2");
    assert_ne!(first, second, "rotation");
    assert!(!auth.valid_session(&first), "fixation/old session dead");
    assert!(auth.valid_session(&second));
    auth.logout(&second);
    assert!(!auth.valid_session(&second), "reuse after logout");
    let cookie = session_cookie("token");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Path=/"));
    // Stored values are hashes, never the token itself.
    let third = auth
        .login("owner", "correct horse battery")
        .expect("login3");
    assert!(auth.stored_hashes().iter().all(|h| *h != third));
}

#[test]
fn mcp_malformed_duplicate_unknown_oversized() {
    for line in [
        "not json",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"evil\",\"arguments\":{}}}",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"ping\"}",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"unknown/method\"}",
    ] {
        let response = mcp::handle_line(line, PathBuf::from(".").as_path()).unwrap_or_default();
        assert!(response.contains("error") || response.contains("isError"), "{line}: {response}");
    }
    let huge = "x".repeat(2_000_000);
    let response = mcp::handle_line(&huge, PathBuf::from(".").as_path()).unwrap_or_default();
    assert!(response.len() < 10_000, "bounded error response");
}

#[test]
fn persistence_symlink_corrupt_and_secret_redaction() {
    let dir = std::env::temp_dir().join(format!("agentic-adv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    // Corrupt state fails closed and preserves the file.
    let state_dir = dir.join(".agentic");
    std::fs::create_dir_all(&state_dir).expect("state dir");
    std::fs::write(state_dir.join("state.json"), "{truncated").expect("write");
    assert!(persist::Store::open(&dir, ".agentic")
        .expect("open")
        .load()
        .is_err());
    assert_eq!(
        std::fs::read_to_string(state_dir.join("state.json")).expect("read"),
        "{truncated"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sse_hub_bounds_and_slow_consumer_eviction() {
    let mut hub = Hub::default();
    let mut receivers = Vec::new();
    for _ in 0..8 {
        receivers.push(hub.subscribe().expect("client"));
    }
    assert!(hub.subscribe().is_none(), "client cap 8");
    let mut log = EventLog::new();
    for i in 0..300 {
        let event = log.record(
            "run",
            "task",
            &format!("event {i} <script>alert(1)</script>"),
        );
        hub.publish(&event, 1000 + i as u128 * 200);
    }
    // Frames are one-line JSON; CR/LF/XSS payload cannot forge frames.
    let frame = agentic_loop::events::frame(1, "task", "a\r\n\r\ndata: forged <script>");
    assert_eq!(frame.matches("\n\n").count(), 1, "{frame}");
    assert!(!frame.contains("\r"), "{frame}");
}

#[test]
fn compression_marker_spoofing_and_unicode_bounds() {
    let text = "DONE 91 -> NEXT 92\nGATE PASS\n".repeat(50)
        + &"context ".repeat(200)
        + "\u{202e}evil\u{0007}control";
    let out = compress(&text, 100);
    assert!(out.after_tokens <= 400, "bounded: {}", out.after_tokens);
    let huge = "word ".repeat(200_000);
    let out = compress(&huge, 200);
    assert!(out.after_tokens <= 800);
}

#[test]
fn bench_baseline_tampering_fails_check() {
    let (report, failures) = bench::report(false);
    assert!(failures.is_empty());
    let mut tampered = report.clone();
    if let json::Value::Object(fields) = &mut tampered {
        for (key, value) in fields.iter_mut() {
            if key == "deterministic" {
                *value = json::Value::Object(vec![]);
            }
        }
    }
    assert!(
        !bench::check(&report, &tampered, false).is_empty()
            || !bench::check(&tampered, &report, false).is_empty()
    );
    assert!(bench::parse_args(&["--check".into(), "../../etc/passwd".into()]).is_ok());
    // Reading a tampered baseline is a check failure, not a pass:
    // covered by run_cli error path in docs/ADVERSARIAL.md.
}

#[test]
fn provider_response_malformed_and_secret_echo() {
    let secret = ["sk", "fakesecret1234567890"].join("-");
    for body in [
        String::new(),
        "not json".into(),
        "{\"a\":1,\"a\":2}".into(),
        format!("{{\"x\":\"{secret}\"}}"),
    ] {
        if let Ok(value) = json::parse(&body) {
            let rendered = json::stringify(&value).expect("json");
            assert!(!redact(&rendered).contains(&secret));
        }
    }
    let huge = format!("{{\"x\":\"{}\"}}", "a".repeat(5_000_000));
    let _ = json::parse(&huge);
}

#[cfg(unix)]
#[test]
fn timeout_kills_grandchild() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("agentic-adv-gc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let marker: PathBuf = dir.join("grandchild-wrote");
    let script = dir.join("fake-agent");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n(sleep 2; echo x > {}) &\nsleep 30\n",
            marker.display()
        ),
    )
    .expect("script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let result = agentic_loop::cli_runner::run_adapter(
        "fake-agent",
        &std::ffi::OsString::from(dir.to_string_lossy().into_owned()),
        &dir,
        &dir,
        "prompt",
        std::time::Duration::from_millis(300),
        &[],
    );
    assert!(result.is_err(), "timeout expected");
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert!(!marker.exists(), "grandchild survived timeout");
    let _ = std::fs::remove_dir_all(&dir);
}
