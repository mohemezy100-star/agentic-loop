//! Persistence across restart: memory, tasks, bounded events, and
//! non-secret provider settings in one versioned JSON file.
//!
//! File: `<workspace>/.agentic/state.json`, written atomically
//! (temp file + rename). API keys, passwords, auth tokens, and
//! dashboard sessions are never persisted; every string is redacted
//! before write. Corrupt or wrong-version data fails closed with a
//! named error and the original file is preserved untouched.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::error::{redact, Error, Result};
use crate::events::{Event, MAX_EVENTS_PER_RUN};
use crate::json::{self, Value};
use crate::memory::Record;
use crate::tasks::{Status, Task, MAX_TASKS};

// ============================ SETTINGS ============================
// Schema version; mismatch fails closed, never silently resets.
pub const SCHEMA_VERSION: u64 = 1;
// Data directory inside the workspace (existing `.agentic` convention).
pub const DATA_DIR: &str = ".agentic";
// Retention caps (tasks/events reuse their module limits).
pub const MAX_MEMORY_RECORDS: usize = 1000;
// ==================================================================

/// Non-secret provider settings. `key_env` is a variable *name* only.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f64,
    pub budget_micros: u64,
    pub key_env: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            model: "deepseek-chat".into(),
            temperature: 0.2,
            budget_micros: 5_000_000,
            key_env: "DEEPSEEK_API_KEY".into(),
        }
    }
}

/// Everything persisted. IDs are stable across restart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub memory: Vec<Record>,
    pub tasks: Vec<Task>,
    pub events: Vec<Event>,
    pub settings: Settings,
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        self.seq == other.seq
            && self.id == other.id
            && self.run_id == other.run_id
            && self.kind == other.kind
            && self.data == other.data
    }
}

pub struct Store {
    dir: PathBuf,
}

fn text(value: &str) -> Value {
    Value::String(redact(value))
}
fn num(value: u64) -> Value {
    Value::Number(value as f64)
}
fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}
fn get_str(value: &Value, name: &str) -> Result<String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Blocked(format!("persist corrupt: missing {name}")))
}
fn get_num(value: &Value, name: &str) -> Result<f64> {
    match value.get(name) {
        Some(Value::Number(number)) => Ok(*number),
        _ => Err(Error::Blocked(format!("persist corrupt: missing {name}"))),
    }
}
fn get_arr<'a>(value: &'a Value, name: &str) -> Result<&'a [Value]> {
    match value.get(name) {
        Some(Value::Array(items)) => Ok(items),
        _ => Err(Error::Blocked(format!("persist corrupt: missing {name}"))),
    }
}

impl Store {
    /// Open the store under `workspace/data_rel`. Traversal, absolute
    /// paths, and symlink escapes are denied.
    pub fn open(workspace: &Path, data_rel: &str) -> Result<Store> {
        let rel = Path::new(data_rel);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::RootDir))
        {
            return Err(Error::Denied(format!(
                "persist data directory escapes workspace: {data_rel}"
            )));
        }
        let root = workspace.canonicalize().map_err(Error::from)?;
        let dir = root.join(rel);
        std::fs::create_dir_all(&dir).map_err(Error::from)?;
        if dir.is_symlink() || !dir.canonicalize().map_err(Error::from)?.starts_with(&root) {
            return Err(Error::Denied(
                "persist data directory escapes workspace".into(),
            ));
        }
        Ok(Store { dir })
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    /// Load the snapshot. Missing file = empty defaults; corrupt or
    /// wrong-version data fails closed and preserves the file.
    pub fn load(&self) -> Result<Snapshot> {
        let raw = match std::fs::read_to_string(self.file()) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Snapshot::default()),
            Err(e) => return Err(e.into()),
        };
        let root = json::parse(&raw)
            .map_err(|_| Error::Blocked("persist corrupt: invalid JSON".into()))?;
        let version = get_num(&root, "version")? as u64;
        if version != SCHEMA_VERSION {
            return Err(Error::Blocked(format!(
                "persist schema version {version} unsupported (expected {SCHEMA_VERSION})"
            )));
        }
        let mut snapshot = Snapshot::default();
        for item in get_arr(&root, "memory")? {
            snapshot.memory.push(Record {
                hash: get_str(item, "hash")?,
                ts: get_num(item, "ts")? as u64,
                tags: get_arr(item, "tags")?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect(),
                text: get_str(item, "text")?,
            });
        }
        for item in get_arr(&root, "tasks")? {
            snapshot.tasks.push(Task {
                id: get_str(item, "id")?,
                goal: get_str(item, "goal")?,
                verified_steps: get_num(item, "verified_steps")? as usize,
                total_steps: get_num(item, "total_steps")? as usize,
                status: Status::from_persisted(&get_str(item, "status")?),
                updated: get_num(item, "updated")? as u64,
            });
        }
        for item in get_arr(&root, "events")? {
            let id = get_num(item, "id")? as u64;
            snapshot.events.push(Event {
                seq: get_num(item, "seq").map(|v| v as u64).unwrap_or(id),
                id,
                run_id: get_str(item, "run_id")?,
                kind: get_str(item, "kind")?,
                data: get_str(item, "data")?,
            });
        }
        let settings = root
            .get("settings")
            .ok_or_else(|| Error::Blocked("persist corrupt: missing settings".into()))?;
        snapshot.settings = Settings {
            provider: get_str(settings, "provider")?,
            base_url: get_str(settings, "base_url")?,
            model: get_str(settings, "model")?,
            temperature: get_num(settings, "temperature")?,
            budget_micros: get_num(settings, "budget_micros")? as u64,
            key_env: get_str(settings, "key_env")?,
        };
        Ok(snapshot)
    }

    /// Save atomically with retention caps and redaction. A
    /// secret-shaped `key_env` (a value, not a name) is refused.
    pub fn save(&self, snapshot: &Snapshot) -> Result<()> {
        let key_env = &snapshot.settings.key_env;
        if !key_env
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            || key_env.is_empty()
        {
            return Err(Error::Denied(
                "persist refused: key_env must be a variable name, never a key".into(),
            ));
        }
        let memory: Vec<&Record> = snapshot
            .memory
            .iter()
            .rev()
            .take(MAX_MEMORY_RECORDS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let tasks: Vec<&Task> = snapshot.tasks.iter().take(MAX_TASKS).collect();
        // Bounded events: newest MAX_EVENTS_PER_RUN per run.
        let mut per_run: HashMap<&str, usize> = HashMap::new();
        let mut events: Vec<&Event> = Vec::new();
        for event in snapshot.events.iter().rev() {
            let count = per_run.entry(event.run_id.as_str()).or_insert(0);
            if *count < MAX_EVENTS_PER_RUN {
                *count += 1;
                events.push(event);
            }
        }
        events.reverse();
        let settings = &snapshot.settings;
        let body = obj(vec![
            ("version", num(SCHEMA_VERSION)),
            (
                "memory",
                Value::Array(
                    memory
                        .iter()
                        .map(|r| {
                            obj(vec![
                                ("hash", text(&r.hash)),
                                ("ts", num(r.ts)),
                                (
                                    "tags",
                                    Value::Array(r.tags.iter().map(|t| text(t)).collect()),
                                ),
                                ("text", text(&r.text)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "tasks",
                Value::Array(
                    tasks
                        .iter()
                        .map(|t| {
                            obj(vec![
                                ("id", text(&t.id)),
                                ("goal", text(&t.goal)),
                                ("verified_steps", num(t.verified_steps as u64)),
                                ("total_steps", num(t.total_steps as u64)),
                                ("status", text(t.status.as_str())),
                                ("updated", num(t.updated)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "events",
                Value::Array(
                    events
                        .iter()
                        .map(|e| {
                            obj(vec![
                                ("seq", num(e.seq)),
                                ("id", num(e.id)),
                                ("run_id", text(&e.run_id)),
                                ("kind", text(&e.kind)),
                                ("data", text(&e.data)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "settings",
                obj(vec![
                    ("provider", text(&settings.provider)),
                    ("base_url", text(&settings.base_url)),
                    ("model", text(&settings.model)),
                    ("temperature", Value::Number(settings.temperature)),
                    ("budget_micros", num(settings.budget_micros)),
                    ("key_env", text(&settings.key_env)),
                ]),
            ),
        ]);
        let serialized = json::stringify(&body)?;
        let tmp = self.dir.join("state.json.tmp");
        {
            let mut file = std::fs::File::create(&tmp).map_err(Error::from)?;
            file.write_all(serialized.as_bytes()).map_err(Error::from)?;
            file.sync_all().map_err(Error::from)?;
        }
        std::fs::rename(&tmp, self.file()).map_err(Error::from)?;
        Ok(())
    }
}
