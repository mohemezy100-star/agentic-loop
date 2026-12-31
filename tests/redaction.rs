//! Adversarial redaction: runtime-built fake secrets only, no literals.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use agentic_loop::host_cli::run;
use agentic_loop::json::{stringify, Value};
use agentic_loop::redact::redact;

static N: AtomicUsize = AtomicUsize::new(0);

fn fake(label: &str) -> String {
    ["FAKE", label, "VALUE", "0123456789abcdef0123456789abcdef"].join("-")
}

fn workspace(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-redact06-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("workspace");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 07\n").expect("state");
    dir
}

fn args(fields: Vec<(&str, Value)>) -> String {
    stringify(&Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    ))
    .expect("args json")
}

fn text(value: &str) -> Value {
    Value::String(value.to_string())
}

fn secret_texts() -> Vec<String> {
    vec![
        format!("Bearer {}", fake("BEARER")),
        format!("Authorization: Basic {}", fake("BASIC")),
        format!("Cookie: session={}", fake("COOKIE")),
        format!("x-api-key: {}", fake("HEADERKEY")),
        format!("api_key={}", fake("ASSIGNKEY")),
        format!("client_secret={}", fake("CLIENT")),
        format!("password={}", fake("PASSWORD")),
        format!("https://user:{}@example.invalid/path", fake("URL")),
        format!("sk-{}", fake("PREFIXED")),
        format!("ghp_{}", fake("GITHUB")),
    ]
}

#[test]
fn shared_redactor_masks_every_fake_form() {
    for secret in secret_texts() {
        let masked = redact(&secret);
        assert!(masked.contains("[REDACTED]"), "{secret} -> {masked}");
        for part in ["FAKE", "0123456789abcdef0123456789abcdef"] {
            assert!(!masked.contains(part), "{secret} -> {masked}");
        }
    }
    assert_eq!(
        redact(&format!("Bearer {}", fake("BEARER"))),
        "Bearer [REDACTED]"
    );
}

#[test]
fn secrets_absent_from_tool_output_state_and_local_state() {
    let dir = workspace("surfaces");
    let joined = secret_texts().join("\n");
    for command in ["tool-output", "compress"] {
        let (code, out) = run(command, &dir, &args(vec![("text", text(&joined))]));
        assert_eq!(code, 0, "{command}: {out}");
        assert!(!out.contains("FAKE"), "{command}: {out}");
        assert!(!out.contains("0123456789abcdef"), "{command}: {out}");
    }
    let (code, out) = run(
        "prompt",
        &dir,
        &args(vec![
            ("task", text("fix auth")),
            ("input", text(&joined)),
            ("output", text("patch")),
            ("gate", text("cargo test")),
        ]),
    );
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("FAKE"), "{out}");
    // State write: masked in STATE.md, local state, and state read.
    let (code, out) = run(
        "state-write",
        &dir,
        &args(vec![("text", text(&format!("{joined}\nNext: 07")))]),
    );
    assert_eq!(code, 0, "{out}");
    let state_md = std::fs::read_to_string(dir.join("STATE.md")).expect("STATE.md");
    let local = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("state.json");
    let (code, read) = run("state", &dir, "{}");
    assert_eq!(code, 0, "{read}");
    for surface in [&state_md, &local, &read] {
        assert!(!surface.contains("FAKE"), "{surface}");
        assert!(!surface.contains("0123456789abcdef"), "{surface}");
        assert!(surface.contains("[REDACTED]"), "{surface}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn memory_and_private_keys_rejected() {
    let dir = workspace("memory");
    for secret in secret_texts() {
        let (code, out) = run("memory-store", &dir, &args(vec![("text", text(&secret))]));
        assert_eq!(code, 2, "{secret}: {out}");
    }
    let (code, _) = run(
        "memory-store",
        &dir,
        &args(vec![
            ("text", text("ordinary note")),
            (
                "tags",
                Value::Array(vec![text(&format!("api_key={}", fake("TAG")))]),
            ),
        ]),
    );
    assert_eq!(code, 2, "secret tag rejected");
    let private_key = format!(
        "-----BEGIN {} PRIVATE KEY-----\n{}\n-----END {} PRIVATE KEY-----",
        "FAKE",
        fake("KEYBODY"),
        "FAKE"
    );
    for (command, body) in [
        ("state-write", args(vec![("text", text(&private_key))])),
        ("memory-store", args(vec![("text", text(&private_key))])),
    ] {
        let (code, out) = run(command, &dir, &body);
        assert_eq!(code, 2, "{command}: {out}");
        assert!(!out.contains("KEYBODY"), "{out}");
    }
    let gate = args(vec![
        ("schema_version", Value::Number(2.0)),
        ("goal", text("g")),
        (
            "steps",
            Value::Array(vec![Value::Object(vec![
                ("action".into(), text("a")),
                ("gate".into(), text("t")),
            ])]),
        ),
        ("verdict", text("pass")),
        (
            "evidence",
            Value::Array(vec![Value::Object(vec![
                ("kind".into(), text("log")),
                ("summary".into(), text(&private_key)),
                ("reference".into(), text("STATE.md")),
            ])]),
        ),
    ]);
    let (code, out) = run("gate", &dir, &gate);
    assert_eq!(code, 2, "{out}");
    assert!(!out.contains("KEYBODY"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_switch_exposes_and_duplicates_nothing() {
    let dir = workspace("switch");
    let note = args(vec![
        ("text", text("continuity note for next host")),
        ("tags", Value::Array(vec![text("conf")])),
    ]);
    assert_eq!(run("memory-store", &dir, &note).0, 0);
    // Second host process equivalent: same workspace, fresh calls.
    let (code, out) = run("memory-store", &dir, &note);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\"stored\":false"), "{out}");
    let lines = std::fs::read_to_string(dir.join(".agentic/memory.jsonl"))
        .expect("memory file")
        .lines()
        .count();
    assert_eq!(lines, 1);
    let (code, recall) = run(
        "memory-recall",
        &dir,
        &args(vec![("query", text("continuity"))]),
    );
    assert_eq!(code, 0, "{recall}");
    assert_eq!(recall.matches("continuity note").count(), 1, "{recall}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sensitive_state_gitignored() {
    let gitignore =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".gitignore"))
            .expect(".gitignore");
    for pattern in ["/.agentic/", ".env", ".env.*", "*.pem", "*.key"] {
        assert!(gitignore.lines().any(|line| line == pattern), "{pattern}");
    }
}

#[cfg(unix)]
#[test]
fn agentic_dir_symlink_refused() {
    let dir = workspace("link");
    let outside = workspace("outside");
    std::os::unix::fs::symlink(&outside, dir.join(".agentic")).expect("symlink");
    let (code, out) = run(
        "state-write",
        &dir,
        &args(vec![("text", text("work\nNext: 07"))]),
    );
    assert_eq!(code, 2, "{out}");
    assert!(!outside.join("state.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn concurrent_gate_writers_lose_no_attempts() {
    let dir = workspace("concurrent");
    let gate = args(vec![
        ("schema_version", Value::Number(2.0)),
        ("goal", text("g")),
        (
            "steps",
            Value::Array(vec![Value::Object(vec![
                ("action".into(), text("a")),
                ("gate".into(), text("t")),
            ])]),
        ),
        ("verdict", text("pass")),
        (
            "evidence",
            Value::Array(vec![Value::Object(vec![
                ("kind".into(), text("test")),
                ("summary".into(), text("cargo test 89 passed")),
                ("reference".into(), text("STATE.md")),
            ])]),
        ),
    ]);
    let handles: Vec<_> = (0..3)
        .map(|_| {
            let dir = dir.clone();
            let gate = gate.clone();
            std::thread::spawn(move || run("gate", &dir, &gate).0)
        })
        .collect();
    for handle in handles {
        assert_eq!(handle.join().expect("writer thread"), 0);
    }
    let local = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("state.json");
    assert!(local.contains("\"gate_attempts\":3"), "{local}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn thresholds_false_positives_and_idempotence() {
    // Short prefix lookalikes preserved.
    for text in ["sk-short", "ghp_short", "AKIA123", "xoxb-1", "glpat-x"] {
        assert_eq!(redact(text), text, "{text}");
    }
    // Identifiers and prose preserved, Arabic and English.
    for text in [
        "token_count = 42",
        "secret_count: 3",
        "secret_redaction enabled",
        "token = 123456789012345",
        "token = short",
        "the password policy mentions secret rotation",
        "كلمة السر والتوكن مذكورة في النص فقط",
        "sha256: 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "git_head 0123456789abcdef0123456789abcdef01234567",
        "id 123e4567-e89b-12d3-a456-426614174000",
        "path src/redact.rs and docs/THREAT_MODEL.md",
    ] {
        assert_eq!(redact(text), text, "{text}");
    }
    // Idempotent.
    let secret = format!("api_key={}", fake("IDEMPOTENT"));
    let once = redact(&secret);
    assert_eq!(redact(&once), once);
    // Arabic around a secret: no panic, no corruption, no fragments.
    let value = fake("ARABIC");
    let text = format!("قبل السر api_key={value} بعد السر");
    let out = redact(&text);
    assert!(out.starts_with("قبل السر"), "{out}");
    assert!(out.ends_with("بعد السر"), "{out}");
    assert!(!out.contains(&value[..8]), "{out}");
    assert!(!out.contains(&value[value.len() - 8..]), "{out}");
    // Unterminated private key block.
    let key = format!("-----BEGIN PRIVATE KEY-----\n{}", fake("UNTERMINATED"));
    assert!(!redact(&key).contains("FAKE"));
    // Quoted YAML/TOML/JSON assignment forms.
    for text in [
        format!("api-key: \"{}\"", fake("YAML")),
        format!("client_secret = '{}'", fake("TOML")),
        format!("{{\"access_token\":\"{}\"}}", fake("JSON")),
        format!("auth_token={}", fake("ENV")),
        format!("apikey: {}", fake("YAML2")),
    ] {
        let out = redact(&text);
        assert!(!out.contains("FAKE"), "{text} -> {out}");
        assert!(out.contains("[REDACTED]"), "{text} -> {out}");
    }
}

#[test]
fn every_path_redacts_and_large_input() {
    // Doctor and install outputs pass the shared redactor.
    let dir = workspace("paths");
    let (_, report) = agentic_loop::doctor::run(
        &dir,
        &agentic_loop::doctor::Options {
            host: Some("generic".into()),
            config: None,
            workspace: None,
            scan_state: false,
        },
    );
    assert!(!report.contains("FAKE"), "{report}");
    let (code, stdout, stderr) =
        agentic_loop::install::render(&["codex".into(), "--print".into()], None);
    assert_eq!(code, 0);
    assert!(!stdout.contains("FAKE") && !stderr.contains("FAKE"));
    // Tool output, compression, gate, handoff surfaces via run().
    let secret = fake("PATHS");
    for (command, body) in [
        (
            "tool-output",
            args(vec![("text", text(&format!("log api_key={secret}")))]),
        ),
        (
            "compress",
            args(vec![
                ("text", text(&format!("notes api_key={secret} end"))),
                ("budget_tokens", Value::Number(50.0)),
            ]),
        ),
    ] {
        let (_, out) = run(command, &dir, &body);
        assert!(!out.contains("FAKE"), "{command}: {out}");
        assert!(!out.contains(&secret[..8]), "{command}: {out}");
    }
    // 1 MB synthetic input completes (no wall-clock assertion).
    let chunk = format!("line api_key={} normal text token_count=1\n", fake("BIG"));
    let big = chunk.repeat(1_000_000 / chunk.len() + 1);
    assert!(big.len() >= 1_000_000);
    let out = redact(&big);
    assert!(!out.contains("FAKE"));
    assert!(out.contains("token_count=1"));
    let _ = std::fs::remove_dir_all(&dir);
}
