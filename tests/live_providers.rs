//! Step 81: live providers through chat, loopback only, no live network.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use agentic_loop::api::Api;
use agentic_loop::server::Request;

struct Server {
    url: String,
    hits: Arc<AtomicUsize>,
}

fn serve(status: u16, body: String, max_hits: usize) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming().take(max_hits) {
            let Ok(mut stream) = stream else { break };
            counter.fetch_add(1, Ordering::SeqCst);
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(clone) => clone,
                Err(_) => break,
            });
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut payload = vec![0u8; length];
            let _ = reader.read_exact(&mut payload);
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    Server { url, hits }
}

fn api(tag: &str) -> Api {
    let dir = std::env::temp_dir().join(format!("agentic-live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    Api::new(&dir.join("tasks.json"), &dir)
}

fn request(path: &str, body: String) -> Request {
    Request {
        method: "POST".into(),
        path: path.into(),
        headers: vec![
            ("Host".into(), "127.0.0.1:8787".into()),
            ("X-Agentic-Request".into(), "1".into()),
        ],
        body,
    }
}

fn chat(api: &Api, provider: &str, base_url: &str, key_env: &str) -> (u16, String) {
    let update = api.route(&request(
        "/api/provider-settings",
        format!(
            r#"{{"provider":"{provider}","base_url":"{base_url}","model":"test-model","key_env":"{key_env}"}}"#
        ),
    ));
    assert_eq!(update.status, 200, "{}", update.body);
    let reply = api.route(&request(
        "/api/chat",
        r#"{"message":"unique-prompt-marker"}"#.into(),
    ));
    (reply.status, reply.body)
}

#[test]
fn openai_shape_returns_provider_content_not_echo() {
    std::env::set_var("AGENTIC_LIVE_OPENAI_KEY", "sk-live-test-openai");
    let server = serve(
        200,
        r#"{"choices":[{"message":{"content":"provider answer openai"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#.into(),
        1,
    );
    let (status, body) = chat(
        &api("openai"),
        "deepseek",
        &server.url,
        "AGENTIC_LIVE_OPENAI_KEY",
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("provider answer openai"), "{body}");
    assert!(body.contains(r#""provider":"deepseek""#), "{body}");
    assert!(!body.contains("received: unique-prompt-marker"), "{body}");
}

#[test]
fn anthropic_shape_returns_provider_content_not_echo() {
    std::env::set_var("AGENTIC_LIVE_ANTHROPIC_KEY", "sk-live-test-anthropic");
    let server = serve(
        200,
        r#"{"content":[{"type":"text","text":"provider answer anthropic"}],"stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":2}}"#.into(),
        1,
    );
    let (status, body) = chat(
        &api("anthropic"),
        "anthropic",
        &server.url,
        "AGENTIC_LIVE_ANTHROPIC_KEY",
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("provider answer anthropic"), "{body}");
    assert!(body.contains(r#""provider":"anthropic""#), "{body}");
    assert!(!body.contains("received:"), "{body}");
}

#[test]
fn ollama_shape_returns_provider_content_not_echo() {
    let server = serve(
        200,
        r#"{"choices":[{"message":{"content":"provider answer ollama"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#.into(),
        1,
    );
    let base = format!("{}/v1", server.url);
    let (status, body) = chat(&api("ollama"), "ollama", &base, "AGENTIC_LIVE_UNUSED");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("provider answer ollama"), "{body}");
    assert!(body.contains(r#""provider":"ollama""#), "{body}");
}

#[test]
fn missing_key_and_http_errors_are_explicit_and_redacted() {
    std::env::remove_var("AGENTIC_LIVE_MISSING_KEY");
    let (status, body) = chat(
        &api("missing"),
        "deepseek",
        "https://api.deepseek.com",
        "AGENTIC_LIVE_MISSING_KEY",
    );
    assert_ne!(status, 200, "{body}");
    assert!(body.contains("AGENTIC_LIVE_MISSING_KEY"), "{body}");
    assert!(!body.contains("unique-prompt-marker"), "{body}");

    std::env::set_var("AGENTIC_LIVE_ERR_KEY", "sk-live-secret-err");
    for (code, max_hits) in [(401u16, 1usize), (429, 4), (500, 4)] {
        let server = serve(
            code,
            r#"{"error":"bad key sk-live-secret-err"}"#.into(),
            max_hits,
        );
        let (status, body) = chat(
            &api(&format!("err{code}")),
            "deepseek",
            &server.url,
            "AGENTIC_LIVE_ERR_KEY",
        );
        assert_ne!(status, 200, "{code} {body}");
        assert!(body.contains(r#""error""#), "{body}");
        assert!(!body.contains("sk-live-secret-err"), "{body}");
        assert!(!body.contains("unique-prompt-marker"), "{body}");
        assert_eq!(server.hits.load(Ordering::SeqCst), max_hits, "{code}");
    }
}

#[test]
fn malformed_and_oversized_responses_are_explicit_errors() {
    std::env::set_var("AGENTIC_LIVE_BAD_KEY", "sk-live-test-bad");
    let server = serve(200, "not json".into(), 1);
    let (status, body) = chat(
        &api("malformed"),
        "deepseek",
        &server.url,
        "AGENTIC_LIVE_BAD_KEY",
    );
    assert_ne!(status, 200, "{body}");
    assert!(body.contains(r#""error""#), "{body}");

    let server = serve(200, "x".repeat(4 * 1024 * 1024 + 1024), 1);
    let (status, body) = chat(
        &api("oversized"),
        "deepseek",
        &server.url,
        "AGENTIC_LIVE_BAD_KEY",
    );
    assert_ne!(status, 200, "{body}");
    assert!(body.contains(r#""error""#), "{body}");
}

#[test]
fn non_loopback_http_and_explicit_mock() {
    let api = api("policy");
    let update = api.route(&request(
        "/api/provider-settings",
        r#"{"provider":"deepseek","base_url":"http://example.com","model":"m","key_env":"X"}"#
            .into(),
    ));
    assert_eq!(update.status, 400, "{}", update.body);

    let (status, body) = chat(&api, "mock", "https://api.deepseek.com", "X");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains(r#""provider":"mock""#), "{body}");
    assert!(body.contains("mock"), "{body}");
    assert!(!body.contains("received: unique-prompt-marker"), "{body}");
}

#[cfg(unix)]
#[test]
fn fake_transport_proves_argv_hygiene() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("agentic-fake-curl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let argv_file = dir.join("argv.txt");
    let script = dir.join("curl");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat > /dev/null\nprintf '{{}}'\nprintf '\\n__STATUS__:200'\n",
            argv_file.display()
        ),
    )
    .expect("script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");

    // Fake resolver: offline, pinned to a public IP (step 85).
    let resolver = |_host: &str, _port: u16| Ok(vec!["93.184.216.34".parse().expect("ip")]);
    let response = agentic_loop::http_client::send_pinned(
        &agentic_loop::http_client::Request {
            method: "POST".into(),
            url: "https://api.example.com/v1".into(),
            headers: vec![("Authorization".into(), "Bearer sk-argv-secret".into())],
            body: Some(r#"{"message":"argv-prompt-marker"}"#.into()),
        },
        &script,
        &resolver,
    );
    assert!(response.is_ok(), "{response:?}");
    let argv = std::fs::read_to_string(&argv_file).expect("argv");
    assert!(argv.lines().next() == Some("-q"), "{argv}");
    for flag in ["--noproxy", "--proxy", "--max-redirs", "--config"] {
        assert!(argv.contains(flag), "{flag} missing in {argv}");
    }
    assert!(!argv.contains("--insecure"), "{argv}");
    assert!(
        !argv.lines().any(|line| line == "-k" || line == "-L"),
        "{argv}"
    );
    assert!(!argv.contains("sk-argv-secret"), "{argv}");
    assert!(!argv.contains("argv-prompt-marker"), "{argv}");
}
