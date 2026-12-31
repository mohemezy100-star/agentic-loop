//! Shared audited workspace writes.
//!
//! Residual TOCTOU limit: std-only has no openat2/dirfd, so a
//! hostile process racing between check and rename could still
//! swap a parent. Checks + exclusive temp creation close the
//! pre-created symlink attacks; the race window remains.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

// ---- Private-state permissions (P13) ----
// On Unix, private state under `.agentic/` is owner-only:
// files are created 0600 before any content is written and a
// newly created `.agentic` directory is 0700. An existing
// `.agentic` directory mode is left unchanged. STATE.md is a
// user-visible handoff: a new file is 0600, an existing file
// keeps its mode across atomic replace. On non-Unix (Windows)
// std cannot set ACLs, so these helpers are honest no-ops and
// files inherit the workspace ACLs; no owner-only claim there.

/// True for targets directly under a `.agentic` directory.
fn is_private_state(target: &Path) -> bool {
    target
        .parent()
        .and_then(Path::file_name)
        .map(|name| name == ".agentic")
        .unwrap_or(false)
}

/// OpenOptions creating new files owner-only on Unix.
#[allow(unused_mut)] // mut only used on Unix
fn private_open_options() -> std::fs::OpenOptions {
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Tighten an already-open private file to 0600 (Unix).
#[cfg(unix)]
fn tighten_private(file: &std::fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn tighten_private(_file: &std::fs::File) -> std::io::Result<()> {
    Ok(())
}

/// Set an open file to an existing target's mode (Unix), used
/// to preserve a user-visible file's mode across rename.
#[cfg(unix)]
fn match_existing_mode(file: &std::fs::File, existing: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(existing)?.permissions().mode();
    file.set_permissions(std::fs::Permissions::from_mode(mode & 0o7777))
}

#[cfg(not(unix))]
fn match_existing_mode(_file: &std::fs::File, _existing: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Create `dir` if missing; a new `.agentic` is 0700 on Unix.
/// An existing directory's mode is never changed.
#[allow(unused_mut)] // mut only used on Unix
pub fn ensure_dir(dir: &Path) -> Result<()> {
    if dir.exists() {
        return Ok(());
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    if dir.file_name().map(|n| n == ".agentic").unwrap_or(false) {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(dir) {
        Ok(()) => Ok(()),
        // Lost a creation race: fine if it exists now.
        Err(_) if dir.exists() => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn check_target(workspace: &Path, target: &Path) -> Result<PathBuf> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    let parent = target
        .parent()
        .ok_or_else(|| Error::Denied("write path has no parent".into()))?;
    ensure_dir(parent)?;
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

/// Bounded tail read: canonical containment as `read_checked`,
/// but at most the newest `max_bytes`, aligned to a line
/// boundary (a partial first line is dropped). Returns the
/// tail bytes and the total file length, so callers can tell
/// a legacy oversized file from a below-cap one without ever
/// loading unbounded data into memory.
pub fn read_checked_tail(
    workspace: &Path,
    target: &Path,
    max_bytes: usize,
) -> Result<Option<(Vec<u8>, u64)>> {
    use std::io::{Read, Seek, SeekFrom};
    let root = workspace.canonicalize().map_err(Error::from)?;
    let real = match target.canonicalize() {
        Ok(real) => real,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !real.starts_with(&root) {
        return Err(Error::Denied("read path escapes workspace".into()));
    }
    let mut file = std::fs::File::open(&real).map_err(Error::from)?;
    let total = file.metadata().map_err(Error::from)?.len();
    let start = total.saturating_sub(max_bytes as u64);
    file.seek(SeekFrom::Start(start)).map_err(Error::from)?;
    let mut bytes = Vec::with_capacity((total - start) as usize);
    file.read_to_end(&mut bytes).map_err(Error::from)?;
    if start > 0 {
        // Drop the partial first line; keep complete lines only.
        match bytes.iter().position(|b| *b == b'\n') {
            Some(pos) => {
                bytes.drain(..=pos);
            }
            None => bytes.clear(),
        }
    }
    Ok(Some((bytes, total)))
}

/// Atomic write via unique exclusively-created temp + rename.
pub fn write_atomic(workspace: &Path, target: &Path, body: &str) -> Result<()> {
    write_atomic_bytes(workspace, target, body.as_bytes())
}

/// Atomic write of exact bytes; same checks and private-state
/// permissions as `write_atomic`.
pub fn write_atomic_bytes(workspace: &Path, target: &Path, body: &[u8]) -> Result<()> {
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
        match private_open_options()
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
        .write_all(body)
        .and_then(|()| file.sync_all())
        .map_err(Error::from)
        .and_then(|()| {
            // Recheck containment and destination before rename;
            // on failure the temp is cleaned and original intact.
            let checked = check_target(workspace, &target)?;
            if checked != target {
                return Err(Error::Denied("write path changed during write".into()));
            }
            // Temp was created 0600. Private state stays 0600
            // (tightening any existing file it replaces); a
            // user-visible target (STATE.md) keeps its existing
            // mode, while a newly created one stays 0600.
            if !is_private_state(&target) && target.exists() {
                match_existing_mode(&file, &target).map_err(Error::from)?;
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
    let mut file = private_open_options()
        .create(true)
        .append(true)
        .open(&target)
        .map_err(Error::from)?;
    // Tighten an existing private file before appending.
    if is_private_state(&target) {
        tighten_private(&file).map_err(Error::from)?;
    }
    writeln!(file, "{line}")
        .and_then(|()| file.sync_all())
        .map_err(Error::from)
}

/// Stale-lock recovery threshold.
///
/// The lock is held only around bounded local load-modify-save
/// work (state capped at 1 MiB, one memory append after a local
/// scan, plus fsync); it is never held across a host call, a
/// session, or any unbounded operation. Even a pathological
/// scan/fsync stall completes in seconds, so 300 s is at least
/// ten times a generous 30 s longest-realistic hold bound.
pub const STALE_LOCK_THRESHOLD: std::time::Duration = std::time::Duration::from_secs(300);

static LOCK_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Cross-process write lock: exclusive lock file, bounded spin.
/// Held only around load-modify-save; removed on drop only when
/// the file still carries this guard's ownership token. A lock
/// older than `STALE_LOCK_THRESHOLD` (crashed holder) is
/// recovered; a fresh or future-dated lock is never stolen.
pub struct WriteLock {
    path: PathBuf,
    token: String,
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        // Delete only our own lock: never a replacement lock,
        // never through a symlink. Residual check-then-remove
        // race is documented in docs/THREAT_MODEL.md.
        let Ok(meta) = std::fs::symlink_metadata(&self.path) else {
            return;
        };
        if !meta.file_type().is_file() {
            return;
        }
        if let Ok(content) = std::fs::read_to_string(&self.path) {
            if lock_field(&content, "token") == Some(self.token.as_str()) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

fn lock_field<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    content.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key && !value.is_empty()).then_some(value)
    })
}

fn new_token(now: std::time::SystemTime) -> String {
    let nanos = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = LOCK_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{nanos}-{seq}", std::process::id())
}

/// Create the lock file exclusively and write ownership record.
/// `AlreadyExists` is returned as-is for the caller to classify.
fn try_create_lock(
    path: &Path,
    token: &str,
    now: std::time::SystemTime,
) -> std::io::Result<WriteLock> {
    let mut file = private_open_options()
        .write(true)
        .create_new(true)
        .open(path)?;
    let created = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let body = format!(
        "token={token}\npid={}\ncreated_unix={created}\n",
        std::process::id()
    );
    if let Err(e) = file
        .write_all(body.as_bytes())
        .and_then(|()| file.sync_all())
    {
        // We just created this file exclusively; removing it
        // cannot delete another owner's lock.
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(WriteLock {
        path: path.to_path_buf(),
        token: token.to_string(),
    })
}

/// Point-in-time view of an existing lock path. A symlinked lock
/// is never read through: only the link itself is inspected.
struct LockSnapshot {
    is_symlink: bool,
    content: Option<String>,
    link_target: Option<PathBuf>,
    modified: std::time::SystemTime,
}

fn inspect_lock(path: &Path) -> Option<LockSnapshot> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    if meta.file_type().is_symlink() {
        return Some(LockSnapshot {
            is_symlink: true,
            content: None,
            link_target: std::fs::read_link(path).ok(),
            modified,
        });
    }
    if !meta.file_type().is_file() {
        // Non-regular lock path: treat as fresh, fail closed.
        return Some(LockSnapshot {
            is_symlink: false,
            content: None,
            link_target: None,
            modified: std::time::SystemTime::now(),
        });
    }
    Some(LockSnapshot {
        is_symlink: false,
        // Unreadable content is unparseable: age by mtime only.
        content: std::fs::read_to_string(path).ok(),
        link_target: None,
        modified,
    })
}

/// Stale only when every known timestamp is older than the
/// threshold. Future-dated locks (clock skew) are respected.
/// Empty/old-format/corrupt content ages by modification time.
fn lock_is_stale(
    snap: &LockSnapshot,
    now: std::time::SystemTime,
    threshold: std::time::Duration,
) -> bool {
    if snap.modified > now {
        return false;
    }
    let mut newest = snap.modified;
    if let Some(created) = snap
        .content
        .as_deref()
        .and_then(|c| lock_field(c, "created_unix"))
        .and_then(|v| v.parse::<u64>().ok())
        .map(|secs| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
    {
        if created > now {
            return false;
        }
        newest = newest.max(created);
    }
    now.duration_since(newest)
        .map(|age| age > threshold)
        .unwrap_or(false)
}

fn same_lock(a: &LockSnapshot, b: &LockSnapshot) -> bool {
    a.is_symlink == b.is_symlink
        && a.content == b.content
        && a.link_target == b.link_target
        && a.modified == b.modified
}

/// Remove a verified stale file via rename to a unique path.
/// Returns false when another process won the rename or the
/// renamed file is not the inspected snapshot (a live
/// replacement is restored, never deleted).
fn remove_verified_stale(path: &Path, snap: &LockSnapshot, token: &str) -> bool {
    let recovery = path.with_file_name(format!(".agentic-write.lock.recovery-{token}"));
    if std::fs::rename(path, &recovery).is_err() {
        return false;
    }
    let verified = inspect_lock(&recovery)
        .map(|moved| same_lock(snap, &moved))
        .unwrap_or(false);
    if !verified {
        if std::fs::symlink_metadata(path).is_err() {
            let _ = std::fs::rename(&recovery, path);
        }
        return false;
    }
    // Removing the recovery path removes the stale file itself,
    // or only the link for a symlinked lock.
    std::fs::remove_file(&recovery).is_ok()
}

/// Retry creation exactly once after losing a recovery race;
/// fail closed if another lock now exists.
fn retry_create_once(path: &Path, token: &str, now: std::time::SystemTime) -> Result<WriteLock> {
    match try_create_lock(path, token, now) {
        Ok(guard) => Ok(guard),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(Error::Blocked("write lock held by another process".into()))
        }
        Err(e) => Err(e.into()),
    }
}

/// Claim exclusive recovery rights via a claim file, so only
/// one process renames the stale lock at a time. A stale claim
/// (crashed recoverer) is itself removed after verification.
fn claim_recovery(
    claim_path: &Path,
    token: &str,
    now: std::time::SystemTime,
    threshold: std::time::Duration,
) -> Option<WriteLock> {
    match try_create_lock(claim_path, token, now) {
        Ok(guard) => Some(guard),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let snap = inspect_lock(claim_path)?;
            if lock_is_stale(&snap, now, threshold)
                && remove_verified_stale(claim_path, &snap, token)
            {
                try_create_lock(claim_path, token, now).ok()
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

/// Recover a stale lock under the recovery claim. The lock is
/// re-inspected under the claim: if it is no longer the exact
/// stale snapshot, recovery aborts and fails closed, so a live
/// replacement lock is never renamed away by a late recoverer.
fn recover_stale_lock(
    path: &Path,
    snap: &LockSnapshot,
    token: &str,
    now: std::time::SystemTime,
    threshold: std::time::Duration,
) -> Result<WriteLock> {
    let claim_path = path.with_file_name(".agentic-write.lock.recovery-claim");
    let Some(_claim) = claim_recovery(&claim_path, token, now, threshold) else {
        return retry_create_once(path, token, now);
    };
    // Bounded removal retries absorb transient sharing
    // violations (Windows) while another process inspects.
    for _ in 0..50 {
        match inspect_lock(path) {
            Some(current)
                if same_lock(snap, &current) && lock_is_stale(&current, now, threshold) =>
            {
                if remove_verified_stale(path, &current, token) {
                    return retry_create_once(path, token, now);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => break,
        }
    }
    Err(Error::Blocked("write lock held by another process".into()))
}

pub fn acquire_lock(workspace: &Path, dir: &Path) -> Result<WriteLock> {
    acquire_lock_with(
        workspace,
        dir,
        STALE_LOCK_THRESHOLD,
        std::time::SystemTime::now(),
        200,
    )
}

/// Internal seam: production passes `STALE_LOCK_THRESHOLD`,
/// the current time, and the bounded 200 x 10 ms spin; tests
/// pass a fixed `now` so staleness is deterministic without
/// sleeping for the real threshold.
fn acquire_lock_with(
    workspace: &Path,
    dir: &Path,
    threshold: std::time::Duration,
    now: std::time::SystemTime,
    spin_attempts: u32,
) -> Result<WriteLock> {
    let root = workspace.canonicalize().map_err(Error::from)?;
    ensure_dir(dir)?;
    if dir.is_symlink() || !dir.canonicalize().map_err(Error::from)?.starts_with(&root) {
        return Err(Error::Denied("lock path escapes workspace".into()));
    }
    let path = dir.join(".agentic-write.lock");
    let token = new_token(now);
    for _ in 0..spin_attempts.max(1) {
        match try_create_lock(&path, &token, now) {
            Ok(guard) => return Ok(guard),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                match inspect_lock(&path) {
                    // Vanished between create and inspect: retry.
                    None => continue,
                    Some(snap) if lock_is_stale(&snap, now, threshold) => {
                        return recover_stale_lock(&path, &snap, &token, now, threshold);
                    }
                    Some(_) => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Blocked("write lock held by another process".into()))
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let seq = LOCK_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let ws = std::env::temp_dir().join(format!(
            "agentic-lock-test-{}-{name}-{seq}",
            std::process::id()
        ));
        let dir = ws.join(".agentic");
        std::fs::create_dir_all(&dir).unwrap();
        (ws, dir)
    }

    fn acquire_at(ws: &Path, dir: &Path, now: std::time::SystemTime) -> Result<WriteLock> {
        acquire_lock_with(ws, dir, STALE_LOCK_THRESHOLD, now, 3)
    }

    fn later(secs: u64) -> std::time::SystemTime {
        std::time::SystemTime::now() + std::time::Duration::from_secs(secs)
    }

    #[test]
    fn fresh_lock_respected_and_unchanged() {
        let (ws, dir) = fixture("fresh");
        let guard = acquire_at(&ws, &dir, std::time::SystemTime::now()).unwrap();
        let path = dir.join(".agentic-write.lock");
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains(&format!("pid={}", std::process::id())));
        assert!(acquire_at(&ws, &dir, std::time::SystemTime::now()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        drop(guard);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn stale_empty_lock_recovered_with_new_token() {
        let (ws, dir) = fixture("stale");
        let path = dir.join(".agentic-write.lock");
        std::fs::write(&path, "").unwrap(); // old-format lock
        let guard = acquire_at(&ws, &dir, later(301)).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(lock_field(&content, "token").is_some());
        assert!(lock_field(&content, "created_unix").is_some());
        drop(guard);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn corrupt_stale_lock_recovered() {
        let (ws, dir) = fixture("corrupt-stale");
        let path = dir.join(".agentic-write.lock");
        std::fs::write(&path, "not a lock record\n").unwrap();
        let guard = acquire_at(&ws, &dir, later(3600)).unwrap();
        assert!(lock_field(&std::fs::read_to_string(&path).unwrap(), "token").is_some());
        drop(guard);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn corrupt_fresh_lock_respected() {
        let (ws, dir) = fixture("corrupt-fresh");
        let path = dir.join(".agentic-write.lock");
        std::fs::write(&path, "not a lock record\n").unwrap();
        assert!(acquire_at(&ws, &dir, std::time::SystemTime::now()).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "not a lock record\n"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn future_dated_lock_respected() {
        let (ws, dir) = fixture("future");
        let path = dir.join(".agentic-write.lock");
        let future = later(3600)
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let body = format!("token=other\npid=1\ncreated_unix={future}\n");
        std::fs::write(&path, &body).unwrap();
        // Even far past the threshold by mtime, the future
        // creation time keeps the lock respected.
        assert!(acquire_at(&ws, &dir, later(301)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn symlinked_stale_lock_target_unchanged() {
        let (ws, dir) = fixture("symlink");
        let path = dir.join(".agentic-write.lock");
        let target = ws.join("target.txt");
        std::fs::write(&target, "precious\n").unwrap();
        let _ = &path;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, &path).unwrap();
            let guard = acquire_at(&ws, &dir, later(3600)).unwrap();
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious\n");
            assert!(!path.is_symlink());
            drop(guard);
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious\n");
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn guard_release_keeps_replacement_lock() {
        let (ws, dir) = fixture("replacement");
        let guard = acquire_at(&ws, &dir, std::time::SystemTime::now()).unwrap();
        let path = dir.join(".agentic-write.lock");
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "token=someone-else\npid=1\ncreated_unix=1\n").unwrap();
        drop(guard);
        assert_eq!(
            lock_field(&std::fs::read_to_string(&path).unwrap(), "token"),
            Some("someone-else")
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn concurrent_stale_recovery_exactly_one_winner() {
        let (ws, dir) = fixture("concurrent");
        let path = dir.join(".agentic-write.lock");
        std::fs::write(&path, "").unwrap();
        let now = later(3600);
        let (tx, rx) = std::sync::mpsc::channel();
        let mut handles = Vec::new();
        for _ in 0..8 {
            let (ws, dir, tx) = (ws.clone(), dir.clone(), tx.clone());
            handles.push(std::thread::spawn(move || {
                let result = acquire_lock_with(&ws, &dir, STALE_LOCK_THRESHOLD, now, 5);
                let _ = tx.send(result);
            }));
        }
        drop(tx);
        // Guards stay alive in the channel until all contenders
        // report, so no second acquisition can slip in.
        let results: Vec<Result<WriteLock>> = rx.iter().collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        drop(results);
        let _ = std::fs::remove_dir_all(&ws);
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        let seq = LOCK_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let ws = std::env::temp_dir().join(format!(
            "agentic-perm-test-{}-{name}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&ws).unwrap();
        ws
    }

    #[cfg(unix)]
    fn assert_mode(path: &Path, expected: u32) {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, expected, "mode of {}", path.display());
    }

    #[cfg(not(unix))]
    fn assert_mode(_path: &Path, _expected: u32) {}

    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(not(unix))]
    fn set_mode(_path: &Path, _mode: u32) {}

    #[test]
    fn new_private_state_file_and_dir_are_owner_only() {
        let ws = fixture("new-private");
        let target = ws.join(".agentic/state.json");
        write_atomic(&ws, &target, "{}\n").unwrap();
        assert_mode(&target, 0o600);
        assert_mode(&ws.join(".agentic"), 0o700);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn new_appended_memory_file_is_owner_only() {
        let ws = fixture("new-memory");
        let target = ws.join(".agentic/memory.jsonl");
        append_checked(&ws, &target, "line").unwrap();
        assert_mode(&target, 0o600);
        assert_mode(&ws.join(".agentic"), 0o700);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn existing_private_files_tightened_on_write_and_append() {
        let ws = fixture("tighten");
        let state = ws.join(".agentic/state.json");
        let memory = ws.join(".agentic/memory.jsonl");
        write_atomic(&ws, &state, "a\n").unwrap();
        append_checked(&ws, &memory, "a").unwrap();
        set_mode(&state, 0o644);
        set_mode(&memory, 0o644);
        write_atomic(&ws, &state, "b\n").unwrap();
        append_checked(&ws, &memory, "b").unwrap();
        assert_mode(&state, 0o600);
        assert_mode(&memory, 0o600);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn lock_file_is_owner_only() {
        let ws = fixture("lock");
        let dir = ws.join(".agentic");
        let guard = acquire_lock(&ws, &dir).unwrap();
        assert_mode(&dir.join(".agentic-write.lock"), 0o600);
        assert_mode(&dir, 0o700);
        drop(guard);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn state_md_new_owner_only_existing_mode_preserved() {
        let ws = fixture("state-md");
        let target = ws.join("STATE.md");
        write_atomic(&ws, &target, "a\n").unwrap();
        assert_mode(&target, 0o600);
        set_mode(&target, 0o644);
        write_atomic(&ws, &target, "b\n").unwrap();
        assert_mode(&target, 0o644);
        let _ = std::fs::remove_dir_all(&ws);
    }
}
