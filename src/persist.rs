//! Persistence under `.agentic/state.json`, MCP-invoked only.
//! Versioned JSON, atomic write, redacted, corrupt fails closed.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::redact::redact;

// ============================ SETTINGS ============================
pub const SCHEMA_VERSION: u64 = 1;
pub const MAX_STATE_BYTES: usize = 1024 * 1024;
/// Backup file name prefix inside `.agentic` for the exact
/// pre-migration copy of a schema 1 gate-evidence state file:
/// `state.json.schema1-backup-<unix>-<pid>-<seq>`, unique and
/// never overwriting an existing backup.
pub const SCHEMA1_BACKUP_PREFIX: &str = "state.json.schema1-backup-";
/// Marker written into a migrated legacy gate record. A legacy
/// record is unverified history, never PASS evidence.
pub const LEGACY_GATE_MARKER: &str = "legacy_unverified";
// ==================================================================

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub state_text: String,
    pub memory: Vec<String>,
    pub rendered_hash: String,
    pub gate_verdict: String,
    pub gate_evidence: String,
    pub gate_unix: u64,
    pub gate_fingerprint: String,
    pub gate_attempts: u64,
    pub asserted_host: String,
}

/// True for the pre-0.4.0 (schema 1) rendered gate evidence:
/// flat `command/exit_code/output_sha256/git_head/summary`
/// fields. Schema 2 evidence renders as `evidence=[...]`.
/// The persist `version` field is 1 in both releases; the
/// gate-evidence format is what changed.
pub fn is_legacy_gate_evidence(evidence: &str) -> bool {
    evidence.starts_with("asserted_by_host command=")
        && evidence.contains(" exit_code=")
        && evidence.contains(" output_sha256=")
}

/// Gate schema label for doctor reporting, from stored evidence.
pub fn gate_schema_label(evidence: &str) -> &'static str {
    if is_legacy_gate_evidence(evidence) {
        "1 (legacy; exact backup created on first write)"
    } else if evidence.starts_with(LEGACY_GATE_MARKER) {
        "legacy_unverified (migrated schema 1 record, not PASS evidence)"
    } else if evidence.starts_with("asserted_by_host evidence=[") {
        "2"
    } else if evidence.is_empty() {
        "none (no gate record)"
    } else {
        "unknown gate evidence format (unverified)"
    }
}

/// Mark a legacy gate record in memory: verdict can no longer
/// read as PASS and the original schema 1 text is preserved
/// verbatim after the marker. No schema 2 evidence (kind /
/// summary / reference) is fabricated from the flat fields.
fn mark_legacy(verdict: &mut String, evidence: &mut String) {
    if is_legacy_gate_evidence(evidence) {
        if !verdict.is_empty() {
            *verdict = LEGACY_GATE_MARKER.to_string();
        }
        *evidence = format!(
            "{LEGACY_GATE_MARKER} schema1 gate record (not PASS evidence): {}",
            redact(evidence)
        );
    }
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(workspace: &Path, data_rel: &str) -> Result<Store> {
        let rel = Path::new(data_rel);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::RootDir))
        {
            return Err(Error::Denied("persist path escapes workspace".into()));
        }
        let root = workspace.canonicalize().map_err(Error::from)?;
        let dir = root.join(rel);
        crate::safe_write::ensure_dir(&dir)?;
        if dir.is_symlink() || !dir.canonicalize().map_err(Error::from)?.starts_with(&root) {
            return Err(Error::Denied("persist path escapes workspace".into()));
        }
        Ok(Store { dir })
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    pub fn load(&self) -> Result<Snapshot> {
        let workspace = self.dir.parent().unwrap_or(Path::new("."));
        let raw = match crate::safe_write::read_checked(workspace, &self.file())? {
            Some(raw) => raw,
            None => return Ok(Snapshot::default()),
        };
        if raw.len() > MAX_STATE_BYTES {
            return Err(Error::Blocked("persist oversized".into()));
        }
        let root = json::parse(&raw)
            .map_err(|_| Error::Blocked("persist corrupt: invalid JSON".into()))?;
        let version = match root.get("version") {
            Some(Value::Number(n)) => *n as u64,
            _ => return Err(Error::Blocked("persist corrupt: version".into())),
        };
        if version != SCHEMA_VERSION {
            return Err(Error::Blocked("persist schema version".into()));
        }
        let state_text = root
            .get("state_text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let memory = match root.get("memory") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        };
        let rendered_hash = root
            .get("rendered_hash")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let get_str = |key: &str| {
            root.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let mut gate_verdict = get_str("gate_verdict");
        let mut gate_evidence = redact(&get_str("gate_evidence"));
        // In-memory only: loading never modifies the file or
        // creates a backup. The exact original bytes are
        // backed up by the first save that would overwrite it.
        mark_legacy(&mut gate_verdict, &mut gate_evidence);
        Ok(Snapshot {
            state_text: redact(&state_text),
            memory: memory.iter().map(|item| redact(item)).collect(),
            rendered_hash,
            gate_verdict,
            gate_evidence,
            gate_unix: match root.get("gate_unix") {
                Some(Value::Number(n)) => *n as u64,
                _ => 0,
            },
            gate_fingerprint: get_str("gate_fingerprint"),
            asserted_host: redact(&get_str("asserted_host")),
            gate_attempts: match root.get("gate_attempts") {
                Some(Value::Number(n)) if *n >= 0.0 => *n as u64,
                _ => 0,
            },
        })
    }

    pub fn save(&self, snapshot: &Snapshot) -> Result<()> {
        self.save_inner(snapshot, false)
    }

    /// `fail_backup` is a test seam: simulate backup creation
    /// failure and prove the write aborts with the original
    /// schema 1 file intact.
    fn save_inner(&self, snapshot: &Snapshot, fail_backup: bool) -> Result<()> {
        let root = self
            .dir
            .parent()
            .ok_or_else(|| Error::Denied("persist parent".into()))?;
        // Inspect the existing file before overwriting it.
        // Corrupt or unknown-schema state fails closed and is
        // never overwritten or backed up as schema 1. A legacy
        // schema 1 gate record is backed up byte-for-byte
        // first; if that fails the write aborts untouched.
        if let Some(raw) = crate::safe_write::read_checked(root, &self.file())? {
            if raw.len() > MAX_STATE_BYTES {
                return Err(Error::Blocked("persist oversized".into()));
            }
            let existing = json::parse(&raw)
                .map_err(|_| Error::Blocked("persist corrupt: invalid JSON".into()))?;
            match existing.get("version") {
                Some(Value::Number(n)) if *n as u64 == SCHEMA_VERSION => {}
                Some(Value::Number(_)) => {
                    return Err(Error::Blocked("persist schema version".into()))
                }
                _ => return Err(Error::Blocked("persist corrupt: version".into())),
            }
            let evidence = existing
                .get("gate_evidence")
                .and_then(Value::as_str)
                .unwrap_or("");
            if is_legacy_gate_evidence(evidence) {
                self.backup_schema1(root, raw.as_bytes(), fail_backup)?;
            }
        }
        // A snapshot carrying a legacy record directly (not via
        // load) is marked the same way; never PASS evidence.
        let mut snapshot = snapshot.clone();
        mark_legacy(&mut snapshot.gate_verdict, &mut snapshot.gate_evidence);
        let snapshot = &snapshot;
        let value = Value::Object(vec![
            ("version".into(), Value::Number(SCHEMA_VERSION as f64)),
            (
                "state_text".into(),
                Value::String(redact(&snapshot.state_text)),
            ),
            (
                "rendered_hash".into(),
                Value::String(snapshot.rendered_hash.clone()),
            ),
            (
                "gate_verdict".into(),
                Value::String(snapshot.gate_verdict.clone()),
            ),
            (
                "gate_evidence".into(),
                Value::String(redact(&snapshot.gate_evidence)),
            ),
            ("gate_unix".into(), Value::Number(snapshot.gate_unix as f64)),
            (
                "gate_fingerprint".into(),
                Value::String(snapshot.gate_fingerprint.clone()),
            ),
            (
                "gate_attempts".into(),
                Value::Number(snapshot.gate_attempts as f64),
            ),
            (
                "asserted_host".into(),
                Value::String(redact(&snapshot.asserted_host)),
            ),
            (
                "memory".into(),
                Value::Array(
                    snapshot
                        .memory
                        .iter()
                        .take(1000)
                        .map(|m| Value::String(redact(m)))
                        .collect(),
                ),
            ),
        ]);
        let body = json::stringify(&value)?;
        if body.len() > MAX_STATE_BYTES {
            return Err(Error::Blocked("persist oversized".into()));
        }
        crate::safe_write::write_atomic(root, &self.file(), &body)
    }

    /// Write the exact original schema 1 bytes to a unique
    /// private backup inside `.agentic` through the atomic
    /// private write path (0600 on Unix). An existing backup
    /// is never overwritten: the sequence advances instead.
    fn backup_schema1(&self, root: &Path, raw: &[u8], fail_backup: bool) -> Result<()> {
        if fail_backup {
            return Err(Error::Blocked(
                "schema 1 backup failed (simulated); original state intact, write aborted".into(),
            ));
        }
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        for seq in 0..100u32 {
            let candidate = self.dir.join(format!(
                "{SCHEMA1_BACKUP_PREFIX}{unix}-{}-{seq}",
                std::process::id()
            ));
            if candidate.exists() || candidate.is_symlink() {
                continue;
            }
            return crate::safe_write::write_atomic_bytes(root, &candidate, raw).map_err(|e| {
                Error::Blocked(format!(
                    "schema 1 backup failed; original state intact, write aborted: {e}"
                ))
            });
        }
        Err(Error::Blocked(
            "schema 1 backup failed: no unique backup name; original state intact, write aborted"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_failure_aborts_write_with_original_intact() {
        let dir = std::env::temp_dir().join(format!("agentic-p08-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".agentic")).expect("dir");
        let body = "{\"version\":1,\"gate_verdict\":\"pass\",\"gate_evidence\":\"asserted_by_host command=cargo test exit_code=0 output_sha256=abc git_head=def summary=ok\"}";
        std::fs::write(dir.join(".agentic/state.json"), body).expect("write");
        let store = Store::open(&dir, ".agentic").expect("open");
        let snap = store.load().expect("load");
        let err = store
            .save_inner(&snap, true)
            .expect_err("backup failure must abort");
        assert!(err.to_string().contains("original state intact"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join(".agentic/state.json")).expect("read"),
            body
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
