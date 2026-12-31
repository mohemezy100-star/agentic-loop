//! TOCTOU/symlink containment for workspace-pinned paths.
#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::PathBuf;

use agentic_loop::safe_write::{append_checked, read_checked, write_atomic};

fn dirs(tag: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("agentic-toctou-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let ws = base.join("ws");
    let outside = base.join("outside");
    std::fs::create_dir_all(&ws).expect("ws");
    std::fs::create_dir_all(&outside).expect("outside");
    (ws, outside)
}

#[test]
fn read_containment() {
    let (ws, outside) = dirs("read");
    std::fs::write(outside.join("secret.txt"), "OUT").expect("out");
    std::fs::write(ws.join("real.txt"), "IN").expect("in");
    symlink(outside.join("secret.txt"), ws.join("escape.txt")).expect("link");
    symlink(ws.join("real.txt"), ws.join("inside.txt")).expect("link");
    // Symlink read escape rejected; inside symlink read allowed.
    assert!(read_checked(&ws, &ws.join("escape.txt")).is_err());
    assert_eq!(
        read_checked(&ws, &ws.join("inside.txt")).expect("read"),
        Some("IN".to_string())
    );
    // Parent escape and absolute outside rejected.
    assert!(read_checked(&ws, &ws.join("../outside/secret.txt")).is_err());
    assert!(read_checked(&ws, &outside.join("secret.txt")).is_err());
    assert_eq!(read_checked(&ws, &ws.join("missing.txt")).expect("m"), None);
}

#[test]
fn write_containment() {
    let (ws, outside) = dirs("write");
    std::fs::write(outside.join("victim.txt"), "ORIGINAL").expect("victim");
    // Symlinked destination rejected, target unchanged.
    symlink(outside.join("victim.txt"), ws.join("dest.txt")).expect("link");
    assert!(write_atomic(&ws, &ws.join("dest.txt"), "PWNED").is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join("victim.txt")).expect("v"),
        "ORIGINAL"
    );
    // Symlinked state directory to outside rejected.
    symlink(&outside, ws.join(".agentic")).expect("dir link");
    assert!(write_atomic(&ws, &ws.join(".agentic/state.json"), "{}").is_err());
    assert!(!outside.join("state.json").exists());
    // Parent escape rejected.
    assert!(write_atomic(&ws, &ws.join("../outside/x.txt"), "x").is_err());
    // Preplanted temp symlink not followed.
    let ws2 = ws.join("sub");
    std::fs::create_dir_all(&ws2).expect("sub");
    symlink(outside.join("victim.txt"), ws2.join("STATE.md.tmp")).expect("tmp link");
    assert!(write_atomic(&ws, &ws2.join("STATE.md"), "new").is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join("victim.txt")).expect("v"),
        "ORIGINAL"
    );
    // Normal write works and original survives a failed write:
    // destination is a directory, rename must fail, temp cleaned.
    std::fs::write(ws.join("keep.txt"), "KEEP").expect("keep");
    write_atomic(&ws, &ws.join("keep.txt"), "KEPT").expect("write");
    assert_eq!(
        std::fs::read_to_string(ws.join("keep.txt")).expect("k"),
        "KEPT"
    );
    std::fs::create_dir_all(ws.join("adir")).expect("adir");
    assert!(write_atomic(&ws, &ws.join("adir"), "x").is_err());
    let leftovers: Vec<_> = std::fs::read_dir(&ws)
        .expect("ls")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".agentic-tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "temp leftovers: {leftovers:?}");
}

#[test]
fn append_containment() {
    let (ws, outside) = dirs("append");
    std::fs::write(outside.join("log.txt"), "ORIGINAL\n").expect("log");
    symlink(outside.join("log.txt"), ws.join("memory.jsonl")).expect("link");
    assert!(append_checked(&ws, &ws.join("memory.jsonl"), "PWNED").is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join("log.txt")).expect("l"),
        "ORIGINAL\n"
    );
    append_checked(&ws, &ws.join("ok.jsonl"), "line").expect("append");
    assert_eq!(
        std::fs::read_to_string(ws.join("ok.jsonl")).expect("o"),
        "line\n"
    );
}
