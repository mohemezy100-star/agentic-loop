//! Doctor state scan: runtime-built fake secrets only, counts
//! by category, zero fragments in output.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use agentic_loop::doctor::{parse_args, run, Options};
use agentic_loop::redact::{redact, scan};

static N: AtomicUsize = AtomicUsize::new(0);

fn workspace(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-scan-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".agentic")).expect("workspace");
    dir
}

fn scan_options() -> Options {
    Options {
        scan_state: true,
        ..Options::default()
    }
}

fn known_prefix_fake() -> String {
    ["sk", "-", "FAKE", "0123456789", "abcdefghij", "0123456789"].join("")
}

fn encoded_fake() -> String {
    [
        "Zm9v", "QmFy", "MTIz", "NDU2", "Nzg5", "MGFi", "Y2Rl", "Zg==",
    ]
    .join("")
}

#[test]
fn clean_and_absent_state_exit_zero() {
    let dir = workspace("clean");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 03\n").expect("state");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("scan STATE.md: clean findings=0"), "{out}");
    assert!(out.contains("scan .agentic/state.json: absent"), "{out}");
    assert!(out.contains("scan .agentic/memory.jsonl: absent"), "{out}");
    assert!(out.contains("0 findings, 0 errors"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stored_known_prefix_counted_without_fragments() {
    let dir = workspace("stored");
    let secret = known_prefix_fake();
    std::fs::write(
        dir.join(".agentic/memory.jsonl"),
        format!("{{\"text\":\"note {secret} end\"}}\n"),
    )
    .expect("memory");
    std::fs::write(dir.join("STATE.md"), "# STATE\n").expect("state");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("known_prefix=1"), "{out}");
    assert!(out.contains("rotate the exposed credential first"), "{out}");
    assert!(out.contains("invalidates its hash"), "{out}");
    for fragment in ["FAKE", "0123456789", "abcdefghij", &secret[..10]] {
        assert!(!out.contains(fragment), "fragment leaked: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn encoded_labeled_detected_unlabeled_and_hashes_clean() {
    let dir = workspace("encoded");
    let encoded = encoded_fake();
    let hex = "0123456789abcdef".repeat(4);
    std::fs::write(
        dir.join("STATE.md"),
        format!("# STATE\ncredential = {encoded}\n"),
    )
    .expect("state");
    std::fs::write(
        dir.join(".agentic/state.json"),
        format!("{{\"credential\":\"{hex}\"}}"),
    )
    .expect("state json");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 3, "{out}");
    assert_eq!(out.matches("encoded_labeled=1").count(), 2, "{out}");
    assert!(!out.contains(&encoded[..12]), "{out}");
    assert!(!out.contains(&hex[..16]), "{out}");

    // Unlabeled base64, labeled sha256, git head, UUIDs: clean.
    let clean = format!(
        "blob {encoded}\nsha256: {hex}\ngit_head {}\nid 123e4567-e89b-12d3-a456-426614174000\ncredential = 123e4567-e89b-12d3-a456-426614174000\n",
        "0123456789abcdef".repeat(2) + "01234567"
    );
    assert_eq!(scan(&clean).total(), 0, "{clean}");
    assert_eq!(redact(&clean), clean);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn split_secret_one_finding_both_fragments_masked() {
    let first = ["sk", "-proj-", "Ab3d"].join("");
    let second = ["Ef5g", "Hi7j", "Kl9m", "No1p", "Qr3s"].join("");
    let split = format!("note {first}\n{second} end");
    let counts = scan(&split);
    assert_eq!(counts.split_secret, 1, "{counts:?}");
    assert_eq!(counts.total(), 1, "{counts:?}");
    let masked = redact(&split);
    assert!(!masked.contains(&first), "{masked}");
    assert!(!masked.contains(&second), "{masked}");

    // String concatenation form.
    let concat = format!(
        "let k = \"ghp_\" + \"{}\";",
        "Ab3dEf5gHi7jKl9mNo1pQr3sTu5vWx7yZ9ab"
    );
    assert_eq!(scan(&concat).split_secret, 1);
    assert!(!redact(&concat).contains("Ab3dEf5g"));

    // Partial prefix completed on the next line.
    let partial = format!("github_pa\nt_{}", "Ab3dEf5gHi7jKl9mNo1pQr3sTu5v");
    assert_eq!(scan(&partial).split_secret, 1);

    // Normal identifiers and short fragments are not flagged.
    for text in [
        "let sk_helper = compute_value();\ncontinuation_line_here",
        "npm_install\npackages_are_listed_here",
        "ghp_\nshort",
        "sk-short\nanother ordinary line here",
    ] {
        assert_eq!(scan(text).total(), 0, "{text}");
    }

    // Through the scan CLI surface.
    let dir = workspace("split");
    std::fs::write(dir.join("STATE.md"), format!("# STATE\n{split}\n")).expect("state");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("split_secret=1"), "{out}");
    assert!(!out.contains(&second[..8]), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn symlink_escape_rejected_never_scanned() {
    let dir = workspace("link");
    let outside = workspace("outside");
    let secret = known_prefix_fake();
    std::fs::write(outside.join("STATE.md"), format!("note {secret}\n")).expect("outside");
    std::os::unix::fs::symlink(outside.join("STATE.md"), dir.join("STATE.md")).expect("symlink");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("scan STATE.md: error"), "{out}");
    assert!(!out.contains("FAKE"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn oversized_file_bounded_error_and_exit_codes() {
    let dir = workspace("oversized");
    std::fs::write(dir.join("STATE.md"), "x".repeat(1024 * 1024 + 1)).expect("state");
    let (code, out) = run(&dir, &scan_options());
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error oversized"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);

    // Argument handling: scan mode parses, conflicts are usage errors.
    let parsed = parse_args(&["--scan-state".into()]).expect("scan args");
    assert!(parsed.scan_state);
    assert!(parse_args(&["--scan-state".into(), "--host".into(), "codex".into()]).is_err());
}
