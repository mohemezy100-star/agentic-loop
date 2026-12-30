//! Shared audited workspace writes.
//!
//! Residual TOCTOU limit: std-only has no openat2/dirfd, so a
//! hostile process racing between check and rename could still
//! swap a parent. Checks + exclusive temp creation close the
//! pre-created symlink attacks; the race window remains.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

fn check_target(workspace: &Path, target: &Path) -> Result<PathBuf> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    let parent = target
        .parent()
        .ok_or_else(|| Error::Denied("write path has no parent".into()))?;
    std::fs::create_dir_all(parent).map_err(Error::from)?;
    if parent.is_symlink() {
        return Err(Error::Denied("write parent symlink refused".into()));
    }
    let parent_real = parent.canonicalize().map_err(Error::from)?;
    if !parent_real.starts_with(&root) {
        return Err(Error::Denied("write path escapes workspace".into()));
    }
    if target.is_symlink() {
        return Err(Error::Denied("write target symlink refused".into()));
    }
    if let Ok(meta) = std::fs::metadata(target) {
        if !meta.is_file() {
            return Err(Error::Denied("write target not regular file".into()));
        }
    }
    let name = target
        .file_name()
        .ok_or_else(|| Error::Denied("write path has no name".into()))?;
    Ok(parent_real.join(name))
}

/// Atomic write via unique exclusively-created temp + rename.
pub fn write_atomic(workspace: &Path, target: &Path, body: &str) -> Result<()> {
    let target = check_target(workspace, target)?;
    // Legacy fixed temp names (e.g. STATE.md.tmp) must not be symlinks.
    let legacy_tmp = target.with_extension("md.tmp");
    if legacy_tmp.is_symlink() {
        return Err(Error::Denied("temporary symlink refused".into()));
    }
    let parent = target.parent().unwrap_or(Path::new("."));
    let mut attempt = 0u32;
    let (tmp, mut file) = loop {
        let candidate = parent.join(format!(".agentic-tmp-{}-{}", std::process::id(), attempt));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 100 => {
                attempt += 1;
            }
            Err(e) => return Err(e.into()),
        }
    };
    let result = file
        .write_all(body.as_bytes())
        .map_err(Error::from)
        .and_then(|()| std::fs::rename(&tmp, &target).map_err(Error::from));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Append after the same checks; refuses symlink targets.
pub fn append_checked(workspace: &Path, target: &Path, line: &str) -> Result<()> {
    let target = check_target(workspace, target)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target)
        .map_err(Error::from)?;
    writeln!(file, "{line}").map_err(Error::from)
}
