//! Persistence under `.agentic/state.json`, MCP-invoked only.
//! Versioned JSON, atomic write, redacted, corrupt fails closed.

use std::path::{Component, Path, PathBuf};

use crate::error::{redact, Error, Result};
use crate::json::{self, Value};

// ============================ SETTINGS ============================
pub const SCHEMA_VERSION: u64 = 1;
pub const MAX_STATE_BYTES: usize = 1024 * 1024;
// ==================================================================

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub state_text: String,
    pub memory: Vec<String>,
    pub rendered_hash: String,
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
        let raw = match std::fs::read_to_string(self.file()) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Snapshot::default()),
            Err(e) => return Err(e.into()),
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
        Ok(Snapshot {
            state_text,
            memory,
            rendered_hash,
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
        let tmp = self.dir.join("state.json.tmp");
        std::fs::write(&tmp, body).map_err(Error::from)?;
        std::fs::rename(&tmp, self.file()).map_err(Error::from)?;
        Ok(())
    }
}
