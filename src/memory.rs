//! JSONL memory with tags, timestamps, hashes, deduplication,
//! and ranked recall. Append-only below the size cap; at the
//! cap the newest entries are retained and the oldest dropped
//! (no archive, no summarization).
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
/// Hard cap on memory.jsonl size. Recall returns at most
/// `MAX_RECALL_ITEMS` within `RECALL_TOKEN_BUDGET`, and entries
/// are at most `MAX_TEXT_CHARS` of text, so 4 MiB retains
/// thousands of typical entries while bounding the dedup scan
/// and recall read (compare the 1 MiB state cap).
pub const MAX_MEMORY_BYTES: usize = 4 * 1024 * 1024;
/// Rotation target: 75% of the cap. When an append would cross
/// the cap, the newest complete lines fitting this target
/// (including the new entry) are kept and the oldest dropped,
/// so rotation does not rewrite on every following append.
/// Retention is newest-only; dropped entries are gone.
pub const ROTATION_TARGET_BYTES: usize = MAX_MEMORY_BYTES * 3 / 4;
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
    cap_bytes: usize,
    target_bytes: usize,
}

/// Outcome of a store: whether a record was appended and
/// whether that append rotated (dropped oldest entries).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoreOutcome {
    pub stored: bool,
    pub rotated: bool,
}

impl Memory {
    pub fn new(path: &Path) -> Memory {
        Memory {
            path: path.to_path_buf(),
            cap_bytes: MAX_MEMORY_BYTES,
            target_bytes: ROTATION_TARGET_BYTES,
        }
    }

    /// Test seam: same policy at small deterministic limits.
    #[cfg(test)]
    fn with_limits(path: &Path, cap_bytes: usize, target_bytes: usize) -> Memory {
        Memory {
            path: path.to_path_buf(),
            cap_bytes,
            target_bytes,
        }
    }

    fn workspace(&self) -> &Path {
        self.path
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."))
    }

    /// Append one memory, rotating at the cap. `stored` is
    /// false when it is a duplicate. Caller holds the write lock.
    pub fn store(&self, text: &str, tags: &[&str]) -> Result<StoreOutcome> {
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
        let record = Record {
            hash: hash.clone(),
            ts: now_secs(),
            tags: tags.iter().map(|t| t.to_ascii_lowercase()).collect(),
            text: normalized,
        };
        let line = to_line(&record)?;
        // A single entry larger than the rotation target can
        // never fit: reject before writing anything, never
        // truncate it into invalid JSON.
        if line.len() + 1 > self.target_bytes {
            return Err(Error::Invalid(
                "memory entry larger than rotation target".into(),
            ));
        }
        if self.load()?.iter().any(|record| record.hash == hash) {
            return Ok(StoreOutcome {
                stored: false,
                rotated: false,
            });
        }
        let workspace = self.workspace();
        let (tail, total) =
            crate::safe_write::read_checked_tail(workspace, &self.path, self.cap_bytes)?
                .unwrap_or_default();
        if total + (line.len() + 1) as u64 <= self.cap_bytes as u64 {
            // Below cap: append only, byte-for-byte unchanged
            // existing content.
            crate::safe_write::append_checked(workspace, &self.path, &line)?;
            return Ok(StoreOutcome {
                stored: true,
                rotated: false,
            });
        }
        // Rotate under the caller's write lock: keep the newest
        // complete lines (exact bytes, exact order, corrupt
        // lines included) that fit the target with the new
        // entry, drop the oldest, write atomically as private
        // state. Final size is at or below the target, hence
        // at or below the cap. No archive file is created.
        let budget = self.target_bytes - (line.len() + 1);
        let retained = newest_lines_within(&tail, budget);
        let mut body = retained.to_vec();
        if !body.is_empty() && !body.ends_with(b"\n") {
            body.push(b'\n');
        }
        body.extend_from_slice(line.as_bytes());
        body.push(b'\n');
        crate::safe_write::write_atomic_bytes(workspace, &self.path, &body)?;
        Ok(StoreOutcome {
            stored: true,
            rotated: true,
        })
    }

    pub fn load(&self) -> Result<Vec<Record>> {
        // Bounded read: at most the newest cap-sized,
        // line-aligned tail. A legacy oversized file therefore
        // never loads unbounded data; entries older than the
        // tail are invisible to recall and dedup until the
        // first append rotates the file back under the cap.
        let (tail, _total) = match crate::safe_write::read_checked_tail(
            self.workspace(),
            &self.path,
            self.cap_bytes,
        )? {
            Some(found) => found,
            None => return Ok(Vec::new()),
        };
        let text = String::from_utf8_lossy(&tail);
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

/// Newest contiguous complete lines of `bytes` fitting
/// `budget`, as an exact byte slice. Line-based only: records
/// are never parsed, reformatted, or reordered here.
fn newest_lines_within(bytes: &[u8], budget: usize) -> &[u8] {
    let mut start = bytes.len();
    let mut used = 0usize;
    while start > 0 {
        let line_start = bytes[..start]
            .iter()
            .rposition(|b| *b == b'\n')
            .map(|pos| {
                if pos + 1 == start {
                    // Trailing newline: previous line ends here.
                    bytes[..pos]
                        .iter()
                        .rposition(|b| *b == b'\n')
                        .map(|p| p + 1)
                        .unwrap_or(0)
                } else {
                    pos + 1
                }
            })
            .unwrap_or(0);
        let line_len = start - line_start;
        if used + line_len > budget {
            break;
        }
        used += line_len;
        start = line_start;
    }
    &bytes[start..]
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
        assert_eq!(
            memory
                .store("use cargo test", &["rust"])
                .map(|o| o.stored)
                .ok(),
            Some(true)
        );
        assert_eq!(
            memory
                .store("  use   cargo test ", &["rust"])
                .map(|o| o.stored)
                .ok(),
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
    fn limited_memory(tag: &str, cap: usize, target: usize) -> (PathBuf, Memory) {
        let dir =
            std::env::temp_dir().join(format!("agentic-memory-rot-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".agentic/memory.jsonl");
        (dir, Memory::with_limits(&path, cap, target))
    }

    fn padded(n: usize) -> String {
        format!("entry {n} {}", "x".repeat(110))
    }

    #[test]
    fn below_cap_append_is_byte_for_byte() {
        let (dir, memory) = limited_memory("below", 800, 600);
        assert!(!memory.store(&padded(1), &[]).unwrap().rotated);
        let before = std::fs::read(dir.join(".agentic/memory.jsonl")).unwrap();
        assert!(!memory.store(&padded(2), &[]).unwrap().rotated);
        let after = std::fs::read(dir.join(".agentic/memory.jsonl")).unwrap();
        assert!(after.starts_with(&before));
        assert!(after.len() <= 800);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crossing_cap_drops_oldest_keeps_newest_in_order() {
        let (dir, memory) = limited_memory("cross", 800, 600);
        let mut rotated = false;
        for n in 1..=5 {
            rotated = memory.store(&padded(n), &[]).unwrap().rotated;
        }
        assert!(rotated);
        let raw = std::fs::read_to_string(dir.join(".agentic/memory.jsonl")).unwrap();
        assert!(raw.len() <= 800);
        assert!(!raw.contains("entry 1 "));
        assert!(!raw.contains("entry 2 "));
        let pos3 = raw.find("entry 3 ").unwrap();
        let pos4 = raw.find("entry 4 ").unwrap();
        let pos5 = raw.find("entry 5 ").unwrap();
        assert!(pos3 < pos4 && pos4 < pos5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_appends_stay_at_or_below_cap() {
        let (dir, memory) = limited_memory("repeat", 800, 600);
        for n in 1..=30 {
            memory.store(&padded(n), &[]).unwrap();
            let len = std::fs::metadata(dir.join(".agentic/memory.jsonl"))
                .unwrap()
                .len();
            assert!(len <= 800, "len {len} after entry {n}");
        }
        let texts: Vec<String> = memory.load().unwrap().into_iter().map(|r| r.text).collect();
        assert!(texts.last().unwrap().starts_with("entry 30 "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_single_entry_rejected_file_unchanged() {
        let (dir, memory) = limited_memory("oversized", 800, 600);
        memory.store(&padded(1), &[]).unwrap();
        let before = std::fs::read(dir.join(".agentic/memory.jsonl")).unwrap();
        let huge = format!("huge {}", "y".repeat(700));
        assert!(memory.store(&huge, &[]).is_err());
        assert_eq!(
            std::fs::read(dir.join(".agentic/memory.jsonl")).unwrap(),
            before
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recent_corrupt_line_preserved_through_rotation() {
        let (dir, memory) = limited_memory("corrupt", 800, 600);
        for n in 1..=4 {
            memory.store(&padded(n), &[]).unwrap();
        }
        let path = dir.join(".agentic/memory.jsonl");
        let mut raw = std::fs::read(&path).unwrap();
        raw.extend_from_slice(b"corrupt {not json\n");
        std::fs::write(&path, &raw).unwrap();
        assert!(memory.store(&padded(5), &[]).unwrap().rotated);
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("corrupt {not json\n"));
        assert!(after.contains("entry 5 "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arabic_entry_retained_intact_through_rotation() {
        let (dir, memory) = limited_memory("arabic", 800, 600);
        for n in 1..=4 {
            memory.store(&padded(n), &[]).unwrap();
        }
        let arabic = format!("ذاكرة عربية مهمة {}", "ن".repeat(40));
        assert!(memory.store(&arabic, &["عربي"]).unwrap().rotated);
        let hits = memory.recall("عربية").unwrap();
        assert_eq!(hits.first().map(|r| r.text.as_str()), Some(arabic.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotated_file_is_owner_only_on_unix() {
        let (dir, memory) = limited_memory("mode", 800, 600);
        for n in 1..=5 {
            memory.store(&padded(n), &[]).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(".agentic/memory.jsonl"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn symlinked_memory_destination_still_rejected() {
        let (dir, memory) = limited_memory("symlink", 800, 600);
        let _ = &memory;
        #[cfg(unix)]
        {
            std::fs::create_dir_all(dir.join(".agentic")).unwrap();
            let target = dir.join("target.jsonl");
            std::fs::write(&target, "precious\n").unwrap();
            std::os::unix::fs::symlink(&target, dir.join(".agentic/memory.jsonl")).unwrap();
            assert!(memory.store(&padded(1), &[]).is_err());
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious\n");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_oversized_recall_bounded_and_first_append_rotates() {
        let (dir, memory) = limited_memory("legacy", 800, 600);
        std::fs::create_dir_all(dir.join(".agentic")).unwrap();
        // Build a legacy file far over the cap from valid lines.
        let mut body = String::new();
        for n in 1..=20 {
            let record = Record {
                hash: hash_of(&normalize(&padded(n))),
                ts: n as u64,
                tags: Vec::new(),
                text: padded(n),
            };
            body.push_str(&to_line(&record).unwrap());
            body.push('\n');
        }
        std::fs::write(dir.join(".agentic/memory.jsonl"), &body).unwrap();
        assert!(body.len() > 800);
        // Recall/load see only the newest cap-sized tail.
        let loaded = memory.load().unwrap();
        assert!(loaded.len() < 20);
        assert!(loaded.last().unwrap().text.starts_with("entry 20 "));
        assert!(!loaded.iter().any(|r| r.text.starts_with("entry 1 ")));
        // First append after upgrade rotates back under the cap.
        assert!(memory.store(&padded(21), &[]).unwrap().rotated);
        let len = std::fs::metadata(dir.join(".agentic/memory.jsonl"))
            .unwrap()
            .len();
        assert!(len <= 800);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
