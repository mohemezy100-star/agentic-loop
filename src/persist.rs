//! Persistence under `.agentic/state.json`, MCP-invoked only.
//! Versioned JSON, atomic write, redacted, corrupt fails closed.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::redact::redact;

// ============================ SETTINGS ============================
pub const SCHEMA_VERSION: u64 = 1;
pub const MAX_STATE_BYTES: usize = 1024 * 1024;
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
        std::fs::create_dir_all(&dir).map_err(Error::from)?;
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
        Ok(Snapshot {
            state_text: redact(&state_text),
            memory: memory.iter().map(|item| redact(item)).collect(),
            rendered_hash,
            gate_verdict: get_str("gate_verdict"),
            gate_evidence: redact(&get_str("gate_evidence")),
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
        let root = self
            .dir
            .parent()
            .ok_or_else(|| Error::Denied("persist parent".into()))?;
        crate::safe_write::write_atomic(root, &self.file(), &body)
    }
}
