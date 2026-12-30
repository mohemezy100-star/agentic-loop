//! Step 86 auth hardening: boundary, login, sessions, key binding.

use agentic_loop::api::{effective_key_env, Api, ProviderSettings};
use agentic_loop::auth::{pbkdf2_sha256, session_cookie, Auth};
use agentic_loop::server::Request;
use std::path::PathBuf;

const KEY: &str = "sk-testsecret1234567890wxyz";

fn api(tag: &str) -> (Api, PathBuf) {
    let dir = std::env::temp_dir().join(format!("agentic-auth86-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    (Api::new(&dir.join("tasks.json"), &dir), dir)
}

fn request(method: &str, path: &str, headers: Vec<(&str, &str)>, body: &str) -> Request {
    Request {
        method: method.into(),
        path: path.into(),
        headers: headers
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
        body: body.into(),
    }
}

fn good_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Host", "127.0.0.1:8787"), ("X-Agentic-Request", "1")]
}

#[test]
fn rebinding_host_cross_site_and_missing_header_rejected() {
    let (api, dir) = api("boundary");
    let mut headers = good_headers();
    headers[0] = ("Host", "evil.example.com");
    assert_eq!(
        api.route(&request("GET", "/api/health", headers, ""))
            .status,
        403
    );
    let mut headers = good_headers();
    headers.push(("Origin", "https://evil.example.com"));
    assert_eq!(
        api.route(&request("POST", "/api/runs", headers, "{\"goal\":\"x\"}"))
            .status,
        403
    );
    let mut headers = good_headers();
    headers.push(("Sec-Fetch-Site", "cross-site"));
    assert_eq!(
        api.route(&request("POST", "/api/runs", headers, "{\"goal\":\"x\"}"))
            .status,
        403
    );
    assert_eq!(
        api.route(&request(
            "POST",
            "/api/runs",
            vec![("Host", "127.0.0.1:8787")],
            "{\"goal\":\"x\"}"
        ))
        .status,
        403,
        "missing custom header"
    );
    let ok = api.route(&request("GET", "/api/health", good_headers(), ""));
    assert_eq!(ok.status, 200);
    for (name, value) in [
        ("Content-Security-Policy", "default-src 'self'"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Frame-Options", "DENY"),
        ("Cache-Control", "no-store"),
    ] {
        assert!(
            ok.headers
                .iter()
                .any(|(n, v)| n == name && v.contains(value)),
            "missing {name}"
        );
    }
    assert!(!ok.headers.iter().any(|(n, _)| n.contains("Access-Control")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pbkdf2_vector_weak_password_and_generic_failure() {
    // RFC 8018-style known vector: password/salt, 1 iteration.
    let hash = pbkdf2_sha256(b"password", b"salt", 1);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
    assert!(Auth::try_new("admin", "short").is_err());
    assert!(Auth::from_hash("admin", "pbkdf2-sha256$1000$00$00").is_err());
    let (api, dir) = api("generic");
    let api = api.with_auth("admin", "correct horse battery");
    for body in [
        "{\"user\":\"admin\",\"password\":\"wrong password!\"}",
        "{\"user\":\"nobody\",\"password\":\"correct horse battery\"}",
    ] {
        let response = api.route(&request("POST", "/api/login", good_headers(), body));
        assert_eq!(response.status, 401);
        assert!(
            response.body.contains("invalid credentials"),
            "{}",
            response.body
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn throttling_lockout_and_recovery_fake_clock() {
    let mut auth = Auth::new("admin", "correct horse battery");
    for _ in 0..5 {
        assert!(auth
            .login_at("admin", "wrong password!", "127.0.0.1", 1000)
            .is_none());
    }
    // Locked even with the right password, but never permanently.
    assert!(auth
        .login_at("admin", "correct horse battery", "127.0.0.1", 1000)
        .is_none());
    assert!(auth
        .login_at("admin", "correct horse battery", "127.0.0.1", 1000 + 901)
        .is_some());
}

#[test]
fn session_cookie_rotation_expiry_logout_csrf() {
    let cookie = session_cookie("abc");
    for flag in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(flag), "{cookie}");
    }
    let mut auth = Auth::new("admin", "correct horse battery");
    let (token1, csrf1) = auth
        .login_at("admin", "correct horse battery", "127.0.0.1", 1000)
        .expect("login");
    assert_eq!(token1.len(), 64, "256-bit token");
    assert!(auth.valid_session_at(&token1, 1000));
    assert!(auth.csrf_valid_at(&token1, &csrf1, 1000));
    assert!(!auth.csrf_valid_at(&token1, "wrong", 1000));
    // Idle expiry (31 min) and absolute expiry (8h+).
    assert!(!auth.valid_session_at(&token1, 1000 + 31 * 60));
    let (token2, _) = auth
        .login_at("admin", "correct horse battery", "127.0.0.1", 2000)
        .expect("login2");
    assert!(
        !auth.valid_session_at(&token1, 2000),
        "rotation invalidates old"
    );
    let mut now = 2000;
    while now + 29 * 60 <= 2000 + 8 * 3600 {
        now += 29 * 60; // stay idle-fresh
        assert!(auth.valid_session_at(&token2, now));
    }
    assert!(!auth.valid_session_at(&token2, 2000 + 8 * 3600 + 60));
    let (token3, _) = auth
        .login_at("admin", "correct horse battery", "127.0.0.1", 5000)
        .expect("login3");
    auth.logout(&token3);
    assert!(!auth.valid_session_at(&token3, 5000));
}

#[test]
fn provider_key_never_sent_to_changed_host_by_default() {
    std::env::set_var("DEEPSEEK_API_KEY", KEY);
    std::env::remove_var("AGENTIC_ALLOW_CUSTOM_PROVIDER_URL");
    std::env::remove_var("AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST");
    let mut settings = ProviderSettings::default();
    assert_eq!(effective_key_env(&settings), "DEEPSEEK_API_KEY");
    settings.base_url = "https://attacker.example.com".into();
    assert_eq!(effective_key_env(&settings), "", "key stripped by default");
    // First opt-in alone still strips the key.
    std::env::set_var("AGENTIC_ALLOW_CUSTOM_PROVIDER_URL", "1");
    assert_eq!(effective_key_env(&settings), "");
    std::env::set_var("AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST", "1");
    assert_eq!(effective_key_env(&settings), "DEEPSEEK_API_KEY");
    std::env::remove_var("AGENTIC_ALLOW_CUSTOM_PROVIDER_URL");
    std::env::remove_var("AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST");

    // Settings change to custom host rejected without opt-in;
    // no full key in responses or persisted files.
    let (api, dir) = api("keybind");
    let rejected = api.route(&request(
        "POST",
        "/api/provider-settings",
        good_headers(),
        "{\"base_url\":\"https://attacker.example.com\"}",
    ));
    assert_eq!(rejected.status, 403);
    let ok = api.route(&request(
        "POST",
        "/api/provider-settings",
        good_headers(),
        "{\"model\":\"m2\"}",
    ));
    assert_eq!(ok.status, 200);
    assert!(!ok.body.contains(KEY), "{}", ok.body);
    let persisted = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("state");
    assert!(!persisted.contains(KEY));
    std::env::remove_var("DEEPSEEK_API_KEY");
    let _ = std::fs::remove_dir_all(&dir);
}
