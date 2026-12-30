//! Traversal and symlink attack tests. Temporary directories
//! only: every fixture lives under the system temp dir and is
//! removed afterwards. Encoded, absolute, and symlink escapes
//! must be denied (policy-denied errors), never followed.

use std::path::PathBuf;

use agentic_loop::tools::read::read_range;
use agentic_loop::tools::search::search;
use agentic_loop::tools::write::{patch_file, write_file};

fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("agentic-traversal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let workspace = base.join("workspace");
    let outside = base.join("outside");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&outside).expect("outside");
    std::fs::write(outside.join("secret.txt"), "top secret\n").expect("secret");
    std::fs::write(workspace.join("ok.txt"), "hello\n").expect("ok");
    (workspace, outside)
}

#[cfg(unix)]
fn symlink(original: &PathBuf, link: &PathBuf) {
    std::os::unix::fs::symlink(original, link).expect("symlink");
}

#[test]
fn traversal_parent_absolute_encoded_denied() {
    let (workspace, outside) = fixture("read");
    for attack in [
        "../outside/secret.txt",
        "../../etc/passwd",
        "subdir/../../outside/secret.txt",
        "%2e%2e%2foutside%2fsecret.txt",
        "..%2foutside%2fsecret.txt",
        "..\\outside\\secret.txt",
    ] {
        assert!(
            read_range(&workspace, attack, 1, 10).is_err(),
            "attack must be denied: {attack}"
        );
    }
    let absolute = outside.join("secret.txt");
    assert!(read_range(&workspace, &absolute.to_string_lossy(), 1, 10).is_err());
    assert!(read_range(&workspace, "/etc/passwd", 1, 10).is_err());
    // Legitimate read still works.
    assert!(read_range(&workspace, "ok.txt", 1, 10).is_ok());
}

#[cfg(unix)]
#[test]
fn traversal_symlink_file_and_dir_denied() {
    let (workspace, outside) = fixture("symlink");
    symlink(&outside.join("secret.txt"), &workspace.join("link.txt"));
    symlink(&outside, &workspace.join("linkdir"));
    assert!(read_range(&workspace, "link.txt", 1, 10).is_err());
    assert!(read_range(&workspace, "linkdir/secret.txt", 1, 10).is_err());
    assert!(write_file(&workspace, "link.txt", "pwned\n").is_err());
    assert!(write_file(&workspace, "linkdir/new.txt", "pwned\n").is_err());
    assert!(patch_file(&workspace, "link.txt", "top secret", "pwned").is_err());
    let secret = std::fs::read_to_string(outside.join("secret.txt")).expect("secret");
    assert_eq!(secret, "top secret\n");
    assert!(!outside.join("new.txt").exists());
}

#[test]
fn traversal_write_and_patch_escapes_denied() {
    let (workspace, outside) = fixture("write");
    for attack in [
        "../outside/new.txt",
        "/tmp/agentic-escape.txt",
        "..\\outside\\new.txt",
    ] {
        assert!(
            write_file(&workspace, attack, "pwned\n").is_err(),
            "{attack}"
        );
    }
    assert!(patch_file(&workspace, "../outside/secret.txt", "top", "pwned").is_err());
    assert!(!outside.join("new.txt").exists());
    assert!(write_file(&workspace, "new.txt", "fine\n").is_ok());
}

#[cfg(unix)]
#[test]
fn traversal_search_never_follows_symlinks() {
    let (workspace, outside) = fixture("search");
    symlink(&outside, &workspace.join("linkdir"));
    let matches = search(&workspace, "top secret").expect("search");
    assert!(matches.is_empty(), "symlinked secret must not be found");
}
