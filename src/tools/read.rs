//! Read bounded text ranges inside the workspace only.
//!
//! A parent-directory secret path is rejected before opening: the
//! requested path is checked lexically, then canonicalized (which
//! resolves symlinks) and required to stay under the canonical
//! workspace. Binaries and files over 1 MB are refused.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::{check_path, Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const MAX_FILE_BYTES: u64 = crate::limits::MAX_FILE_BYTES;
pub const MAX_LINES: usize = 500;
// ==================================================================

/// Read lines `start_line..start_line+max_lines` (1-based) of a
/// workspace-relative text file. Output lines are numbered.
pub fn read_range(
    workspace: &Path,
    path: &str,
    start_line: usize,
    max_lines: usize,
) -> Result<String> {
    let resolved = resolve(workspace, path)?;
    let metadata = std::fs::metadata(&resolved).map_err(Error::from)?;
    if !metadata.is_file() {
        return Err(Error::Invalid(format!("not a file: {path}")));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(format!("file over 1 MB refused: {path}")));
    }
    let bytes = std::fs::read(&resolved).map_err(Error::from)?;
    if bytes.contains(&0) {
        return Err(Error::Invalid(format!("binary file refused: {path}")));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| Error::Invalid(format!("not UTF-8 text: {path}")))?;
    let start = start_line.max(1);
    let count = max_lines.clamp(1, MAX_LINES);
    let mut out = String::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if number >= start && number < start + count {
            out.push_str(&format!("{number}: {line}\n"));
        }
    }
    Ok(out)
}

/// Resolve a workspace-relative path, rejecting traversal and
/// symlink escapes. Shared by the read and write tools.
pub fn resolve(workspace: &Path, path: &str) -> Result<PathBuf> {
    check_path(path)?;
    let root = workspace.canonicalize().map_err(Error::from)?;
    let candidate: PathBuf = root.join(path);
    let resolved = candidate
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("file not found: {path}")))?;
    if !resolved.starts_with(&root) {
        return Err(Error::Denied(format!("path escapes the workspace: {path}")));
    }
    Ok(resolved)
}

fn handler(args: &Value) -> Result<String> {
    let path = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("missing path".into()))?;
    let number = |name: &str, default: usize| match args.get(name) {
        Some(Value::Number(value)) if *value >= 0.0 => *value as usize,
        _ => default,
    };
    read_range(
        Path::new("."),
        path,
        number("start_line", 1),
        number("max_lines", MAX_LINES),
    )
}

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "read_file",
        risk: Risk::Low,
        fields: &[
            Field {
                name: "path",
                kind: Kind::Path,
                required: true,
            },
            Field {
                name: "start_line",
                kind: Kind::Number,
                required: false,
            },
            Field {
                name: "max_lines",
                kind: Kind::Number,
                required: false,
            },
        ],
        handler,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentic-read-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("ws"));
        dir
    }

    #[test]
    fn allowed_range_reads_numbered_lines() {
        let base = workspace("ok");
        let ws = base.join("ws");
        assert!(std::fs::write(ws.join("a.txt"), "one\ntwo\nthree\n").is_ok());
        let result = read_range(&ws, "a.txt", 2, 1);
        assert!(matches!(result, Ok(ref text) if text == "2: two\n"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn escape_paths_rejected_before_opening() {
        let base = workspace("escape");
        let ws = base.join("ws");
        assert!(std::fs::write(base.join("secret.txt"), "secret").is_ok());
        assert!(read_range(&ws, "../secret.txt", 1, 10).is_err());
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(base.join("secret.txt"), ws.join("link.txt"));
            let escaped = read_range(&ws, "link.txt", 1, 10);
            assert!(matches!(escaped, Err(Error::Denied(_))));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn binary_and_oversize_refused() {
        let base = workspace("bin");
        let ws = base.join("ws");
        assert!(std::fs::write(ws.join("b.bin"), [0u8, 1, 2]).is_ok());
        assert!(read_range(&ws, "b.bin", 1, 10).is_err());
        let big = vec![b'x'; (MAX_FILE_BYTES + 1) as usize];
        assert!(std::fs::write(ws.join("big.txt"), big).is_ok());
        assert!(read_range(&ws, "big.txt", 1, 10).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
