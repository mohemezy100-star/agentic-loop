//! Append-only JSONL memory with tags, timestamps, hashes,
//! deduplication, and ranked recall.
//!
//! Duplicate memories collapse into one hashed record: storing the
//! same normalized text twice appends nothing the second time.
//! Secrets are never stored — any text the redactor would change
//! is refused outright. Recall returns at most 8 items within a
//! 1200-token budget.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::budget::estimate_tokens;
use crate::error::action_hash;
use crate::error::{Error, Result};
use crate::json::{parse, stringify, Value};
use crate::redact::{contains_private_key, redact};

// ============================ SETTINGS ============================
pub const MAX_RECALL_ITEMS: usize = 8;
pub const RECALL_TOKEN_BUDGET: usize = 1200;
pub const MAX_TEXT_CHARS: usize = 4000;
pub const DEFAULT_FILE: &str = ".agentic/memory.jsonl";
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub hash: String,
    pub ts: u64,
    pub tags: Vec<String>,
    pub text: String,
}

pub struct Memory {
    path: PathBuf,
}

impl Memory {
    pub fn new(path: &Path) -> Memory {
        Memory {
            path: path.to_path_buf(),
        }
    }

    /// Append one memory. Returns false when it is a duplicate.
    pub fn store(&self, text: &str, tags: &[&str]) -> Result<bool> {
        let normalized = normalize(text);
        if normalized.is_empty() || normalized.chars().count() > MAX_TEXT_CHARS {
            return Err(Error::Invalid("memory text empty or too long".into()));
        }
        if contains_private_key(&normalized) || redact(&normalized) != normalized {
            return Err(Error::Denied("secret-like text is never stored".into()));
        }
        for tag in tags {
            if contains_private_key(tag) || redact(tag) != *tag {
                return Err(Error::Denied("secret-like tag is never stored".into()));
            }
        }
        let hash = hash_of(&normalized);
        if self.load()?.iter().any(|record| record.hash == hash) {
            return Ok(false);
        }
        let record = Record {
            hash,
            ts: now_secs(),
            tags: tags.iter().map(|t| t.to_ascii_lowercase()).collect(),
            text: normalized,
        };
        let workspace = self
            .path
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."));
        crate::safe_write::append_checked(workspace, &self.path, &to_line(&record)?)?;
        Ok(true)
    }

    pub fn load(&self) -> Result<Vec<Record>> {
        let workspace = self
            .path
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."));
        let text = match crate::safe_write::read_checked(workspace, &self.path)? {
            Some(text) => text,
            None => return Ok(Vec::new()),
        };
        let mut records = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Some(mut record) = from_line(line) {
                // Legacy records written before the shared redactor
                // are masked on read; never re-exposed or duplicated.
                record.text = redact(&record.text);
                record.tags = record.tags.iter().map(|tag| redact(tag)).collect();
                records.push(record);
            }
        }
        Ok(records)
    }

    /// Ranked recall: query-term and tag matches first, then newest.
    pub fn recall(&self, query: &str) -> Result<Vec<Record>> {
        let terms: Vec<String> = query
            .to_ascii_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let mut scored: Vec<(i64, Record)> = self
            .load()?
            .into_iter()
            .map(|record| (score(&record, &terms), record))
            .filter(|(score, _)| *score > 0 || terms.is_empty())
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.ts.cmp(&a.1.ts)));
        let mut out = Vec::new();
        let mut tokens = 0;
        for (_, record) in scored {
            let cost = estimate_tokens(&record.text);
            if out.len() >= MAX_RECALL_ITEMS || tokens + cost > RECALL_TOKEN_BUDGET as u64 {
                continue;
            }
            tokens += cost;
            out.push(record);
        }
        Ok(out)
    }
}

fn score(record: &Record, terms: &[String]) -> i64 {
    let text = record.text.to_ascii_lowercase();
    let mut total = 0;
    for term in terms {
        if text.contains(term.as_str()) {
            total += 2;
        }
        if record.tags.iter().any(|tag| tag == term) {
            total += 3;
        }
    }
    total
}

pub fn hash_of(normalized: &str) -> String {
    format!("{:016x}", action_hash(normalized))
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn to_line(record: &Record) -> Result<String> {
    stringify(&Value::Object(vec![
        ("hash".into(), Value::String(record.hash.clone())),
        ("ts".into(), Value::Number(record.ts as f64)),
        (
            "tags".into(),
            Value::Array(
                record
                    .tags
                    .iter()
                    .map(|t| Value::String(t.clone()))
                    .collect(),
            ),
        ),
        ("text".into(), Value::String(record.text.clone())),
    ]))
}

fn from_line(line: &str) -> Option<Record> {
    let value = parse(line).ok()?;
    let text = value.get("text")?.as_str()?.to_string();
    let hash = value.get("hash")?.as_str()?.to_string();
    if hash != hash_of(&normalize(&text)) {
        return None; // tampered or corrupt line: skip, never trust
    }
    let ts = match value.get("ts") {
        Some(Value::Number(n)) => *n as u64,
        _ => 0,
    };
    let tags = match value.get("tags") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    Some(Record {
        hash,
        ts,
        tags,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_memory(tag: &str) -> Memory {
        let dir = std::env::temp_dir().join(format!("agentic-memory-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Memory::new(&dir.join("memory.jsonl"))
    }

    #[test]
    fn duplicates_collapse_and_secrets_never_stored() {
        let memory = temp_memory("dedup");
        assert_eq!(memory.store("use cargo test", &["rust"]).ok(), Some(true));
        assert_eq!(
            memory.store("  use   cargo test ", &["rust"]).ok(),
            Some(false)
        );
        assert_eq!(memory.load().map(|r| r.len()).ok(), Some(1));
        assert!(memory.store("api_key=sk-secretvalue123", &[]).is_err());
        assert!(memory.store("Bearer abcdefghijklmnop", &[]).is_err());
        assert_eq!(memory.load().map(|r| r.len()).ok(), Some(1));
    }

    #[test]
    fn ranked_recall_within_limits() {
        let memory = temp_memory("recall");
        for n in 0..20 {
            let _ = memory.store(&format!("note {n} about rust testing"), &["rust"]);
        }
        let _ = memory.store("deploy checklist for friday", &["ops"]);
        let hits = memory.recall("rust").unwrap_or_default();
        assert!(!hits.is_empty() && hits.len() <= MAX_RECALL_ITEMS);
        let tokens: u64 = hits.iter().map(|r| estimate_tokens(&r.text)).sum();
        assert!(tokens <= RECALL_TOKEN_BUDGET as u64);
        let ops = memory.recall("ops").unwrap_or_default();
        assert_eq!(
            ops.first().map(|r| r.text.as_str()),
            Some("deploy checklist for friday")
        );
    }
}
