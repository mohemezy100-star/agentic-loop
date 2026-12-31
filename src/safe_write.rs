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

/// Read a pinned file: canonicalize the final target and
/// require containment before opening the canonical path.
/// A symlink to inside may be read; outside is rejected.
/// Returns Ok(None) when the file does not exist.
pub fn read_checked(workspace: &Path, target: &Path) -> Result<Option<String>> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    let real = match target.canonicalize() {
        Ok(real) => real,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !real.starts_with(&root) {
        return Err(Error::Denied("read path escapes workspace".into()));
    }
    std::fs::read_to_string(&real)
        .map(Some)
        .map_err(Error::from)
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
        .and_then(|()| file.sync_all())
        .map_err(Error::from)
        .and_then(|()| {
            // Recheck containment and destination before rename;
            // on failure the temp is cleaned and original intact.
            let checked = check_target(workspace, &target)?;
            if checked != target {
                return Err(Error::Denied("write path changed during write".into()));
            }
            std::fs::rename(&tmp, &target).map_err(Error::from)
        });
    #[cfg(unix)]
    if result.is_ok() {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Append after the same checks; refuses symlink targets.
pub fn append_checked(workspace: &Path, target: &Path, line: &str) -> Result<()> {
    let target = check_target(workspace, target)?;
    // Recheck immediately before opening; residual race between
    // this check and open is documented, not eliminated.
    if check_target(workspace, &target)? != target {
        return Err(Error::Denied("append path changed".into()));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target)
        .map_err(Error::from)?;
    writeln!(file, "{line}")
        .and_then(|()| file.sync_all())
        .map_err(Error::from)
}

/// Cross-process write lock: exclusive lock file, bounded spin.
/// Held only around load-modify-save; removed on drop. A crashed
/// holder leaves a stale lock that fails closed after the spin.
pub struct WriteLock {
    path: PathBuf,
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn acquire_lock(workspace: &Path, dir: &Path) -> Result<WriteLock> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    std::fs::create_dir_all(dir).map_err(Error::from)?;
    if dir.is_symlink() || !dir.canonicalize().map_err(Error::from)?.starts_with(&root) {
        return Err(Error::Denied("lock path escapes workspace".into()));
    }
    let path = dir.join(".agentic-write.lock");
    for _ in 0..200 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(WriteLock { path }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Blocked("write lock held by another process".into()))
}
