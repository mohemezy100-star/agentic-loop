//! Search filenames and text with bounded results.
//!
//! Searching `unwrap` returns path, line, and a 120-character
//! snippet, never whole files. At most 100 matches; `.git`,
//! build output, binaries, and files over 1 MB are skipped.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::{Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const MAX_MATCHES: usize = 100;
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub const SNIPPET_CHARS: usize = 120;
pub const SKIP_DIRS: [&str; 4] = [".git", "target", "node_modules", ".agentic"];
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub path: String,
    /// 1-based line, or 0 for a filename match.
    pub line: usize,
    pub snippet: String,
}

impl Match {
    pub fn render(&self) -> String {
        format!("{}:{}: {}", self.path, self.line, self.snippet)
    }
}

/// Literal substring search over filenames and text lines.
pub fn search(workspace: &Path, query: &str) -> Result<Vec<Match>> {
    if query.is_empty() || query.len() > 200 {
        return Err(Error::Invalid("query must be 1..=200 chars".into()));
    }
    let root = workspace.canonicalize().map_err(Error::from)?;
    let mut matches = Vec::new();
    walk(&root, &root, query, &mut matches);
    Ok(matches)
}

fn walk(root: &Path, directory: &Path, query: &str, matches: &mut Vec<Match>) {
    if matches.len() >= MAX_MATCHES {
        return;
    }
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if matches.len() >= MAX_MATCHES {
            return;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file_type = match path.symlink_metadata() {
            Ok(metadata) => metadata.file_type(),
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue; // never follow links out of the workspace
        }
        if file_type.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(root, &path, query, matches);
            }
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| name.clone());
        if name.contains(query) {
            matches.push(Match {
                path: relative.clone(),
                line: 0,
                snippet: name.clone(),
            });
        }
        search_file(&path, &relative, query, matches);
    }
}

fn search_file(path: &Path, relative: &str, query: &str, matches: &mut Vec<Match>) {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return,
    };
    if metadata.len() > MAX_FILE_BYTES {
        return;
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return,
    };
    if bytes.contains(&0) {
        return; // binary
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return,
    };
    for (index, line) in text.lines().enumerate() {
        if matches.len() >= MAX_MATCHES {
            return;
        }
        if line.contains(query) {
            matches.push(Match {
                path: relative.to_string(),
                line: index + 1,
                snippet: snippet(line, query),
            });
        }
    }
}

/// At most 120 chars, centered on the first hit when possible.
fn snippet(line: &str, query: &str) -> String {
    let trimmed = line.trim();
    if trimmed.chars().count() <= SNIPPET_CHARS {
        return trimmed.to_string();
    }
    let hit = trimmed.find(query).unwrap_or(0);
    let start_char = trimmed[..hit].chars().count().saturating_sub(40);
    trimmed
        .chars()
        .skip(start_char)
        .take(SNIPPET_CHARS)
        .collect()
}

fn handler(args: &Value) -> Result<String> {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("missing query".into()))?;
    let matches = search(Path::new("."), query)?;
    Ok(matches
        .iter()
        .map(Match::render)
        .collect::<Vec<_>>()
        .join("\n"))
}

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "search",
        risk: Risk::Low,
        fields: &[Field {
            name: "query",
            kind: Kind::Text,
            required: true,
        }],
        handler,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentic-search-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn finds_path_line_and_snippet() {
        let ws = workspace("find");
        assert!(std::fs::write(ws.join("a.rs"), "fn main() {}\nlet x = y.unwrap();\n").is_ok());
        let result = search(&ws, "unwrap");
        assert!(result.is_ok());
        if let Ok(matches) = result {
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].path, "a.rs");
            assert_eq!(matches[0].line, 2);
            assert!(matches[0].snippet.contains("unwrap"));
            assert!(matches[0].snippet.chars().count() <= SNIPPET_CHARS);
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn skips_git_binaries_and_caps_at_100() {
        let ws = workspace("caps");
        let git = ws.join(".git");
        assert!(std::fs::create_dir_all(&git).is_ok());
        assert!(std::fs::write(git.join("config"), "needle\n").is_ok());
        assert!(std::fs::write(ws.join("b.bin"), b"needle\0needle").is_ok());
        let many = "needle\n".repeat(150);
        assert!(std::fs::write(ws.join("many.txt"), many).is_ok());
        let result = search(&ws, "needle");
        assert!(result.is_ok());
        if let Ok(matches) = result {
            assert_eq!(matches.len(), MAX_MATCHES);
            assert!(matches.iter().all(|m| m.path == "many.txt"));
        }
        let _ = std::fs::remove_dir_all(&ws);
    }
}
