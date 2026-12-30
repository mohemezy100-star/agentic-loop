//! Write files atomically, patch by exact match, keep a backup,
//! and return a unified diff.
//!
//! A patch matching 0 or multiple places fails safely: the file is
//! left byte-identical, because the new content is only renamed
//! over the original after every check passed.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::Risk;
use crate::tools::read::resolve;
use crate::tools::{check_path, Field, Kind, ToolSpec};

// ============================ SETTINGS ============================
pub const MAX_CONTENT_BYTES: usize = 1024 * 1024;
pub const BACKUP_SUFFIX: &str = ".bak";
// ==================================================================

/// Replace a whole file (creating it if needed) inside the
/// workspace. Returns a unified diff.
pub fn write_file(workspace: &Path, path: &str, content: &str) -> Result<String> {
    check_content(content)?;
    let target = target_path(workspace, path)?;
    let old = std::fs::read_to_string(&target).unwrap_or_default();
    commit(&target, content)?;
    Ok(unified_diff(path, &old, content))
}

/// Replace exactly one occurrence of `old` with `new`.
/// 0 or multiple matches fail and leave the file byte-identical.
pub fn patch_file(workspace: &Path, path: &str, old: &str, new: &str) -> Result<String> {
    if old.is_empty() {
        return Err(Error::Invalid("patch old text is empty".into()));
    }
    let target = resolve(workspace, path)?;
    let current = std::fs::read_to_string(&target).map_err(Error::from)?;
    let matches = current.matches(old).count();
    if matches != 1 {
        return Err(Error::Invalid(format!(
            "patch matches {matches} places, need exactly 1"
        )));
    }
    let updated = current.replacen(old, new, 1);
    check_content(&updated)?;
    commit(&target, &updated)?;
    Ok(unified_diff(path, &current, &updated))
}

/// Backup, then atomic replace: write a temp file in the same
/// directory, fsync, rename over the target.
fn commit(target: &Path, content: &str) -> Result<()> {
    if target.exists() {
        let backup = backup_path(target);
        std::fs::copy(target, &backup).map_err(Error::from)?;
    }
    let directory = target.parent().unwrap_or(Path::new("."));
    let temp = directory.join(format!(".agentic-tmp-{}", std::process::id()));
    let write_result = (|| -> Result<()> {
        let mut file = std::fs::File::create(&temp).map_err(Error::from)?;
        file.write_all(content.as_bytes()).map_err(Error::from)?;
        file.sync_all().map_err(Error::from)?;
        drop(file);
        std::fs::rename(&temp, target).map_err(Error::from)
    })();
    if write_result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    write_result
}

fn backup_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(BACKUP_SUFFIX);
    PathBuf::from(name)
}

/// Existing file: canonical confinement. New file: parent must
/// resolve inside the workspace.
fn target_path(workspace: &Path, path: &str) -> Result<PathBuf> {
    check_path(path)?;
    if let Ok(resolved) = resolve(workspace, path) {
        return Ok(resolved);
    }
    let root = workspace.canonicalize().map_err(Error::from)?;
    let candidate = root.join(path);
    // A symlink target is denied outright: writing through or
    // replacing a link is never a legitimate workspace write.
    if candidate
        .symlink_metadata()
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(Error::Denied(format!("path escapes the workspace: {path}")));
    }
    let parent = candidate
        .parent()
        .ok_or_else(|| Error::Invalid(format!("bad path: {path}")))?;
    let parent = parent
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("parent not found: {path}")))?;
    if !parent.starts_with(&root) {
        return Err(Error::Denied(format!("path escapes the workspace: {path}")));
    }
    let name = candidate
        .file_name()
        .ok_or_else(|| Error::Invalid(format!("bad path: {path}")))?;
    Ok(parent.join(name))
}

fn check_content(content: &str) -> Result<()> {
    if content.len() > MAX_CONTENT_BYTES {
        return Err(Error::Invalid("content over 1 MB refused".into()));
    }
    if content.contains('\0') {
        return Err(Error::Invalid("binary content refused".into()));
    }
    Ok(())
}

/// Small unified diff: common prefix/suffix lines as context.
pub fn unified_diff(path: &str, old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut prefix = 0;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old_lines.len() - prefix
        && suffix < new_lines.len() - prefix
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        prefix + 1,
        old_lines.len() - prefix - suffix,
        prefix + 1,
        new_lines.len() - prefix - suffix
    ));
    for line in &old_lines[prefix..old_lines.len() - suffix] {
        out.push_str(&format!("-{line}\n"));
    }
    for line in &new_lines[prefix..new_lines.len() - suffix] {
        out.push_str(&format!("+{line}\n"));
    }
    out
}

fn text_arg<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    args.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid(format!("missing {name}")))
}

fn write_handler(args: &Value) -> Result<String> {
    write_file(
        Path::new("."),
        text_arg(args, "path")?,
        text_arg(args, "content")?,
    )
}

fn patch_handler(args: &Value) -> Result<String> {
    patch_file(
        Path::new("."),
        text_arg(args, "path")?,
        text_arg(args, "old")?,
        text_arg(args, "new")?,
    )
}

pub fn write_spec() -> ToolSpec {
    ToolSpec {
        name: "write_file",
        risk: Risk::Medium,
        fields: &[
            Field {
                name: "path",
                kind: Kind::Path,
                required: true,
            },
            Field {
                name: "content",
                kind: Kind::Text,
                required: true,
            },
            Field {
                name: "approved",
                kind: Kind::Bool,
                required: false,
            },
        ],
        handler: write_handler,
    }
}

pub fn patch_spec() -> ToolSpec {
    ToolSpec {
        name: "patch_file",
        risk: Risk::Medium,
        fields: &[
            Field {
                name: "path",
                kind: Kind::Path,
                required: true,
            },
            Field {
                name: "old",
                kind: Kind::Text,
                required: true,
            },
            Field {
                name: "new",
                kind: Kind::Text,
                required: true,
            },
            Field {
                name: "approved",
                kind: Kind::Bool,
                required: false,
            },
        ],
        handler: patch_handler,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentic-write-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn write_is_atomic_with_backup_and_diff() {
        let ws = workspace("atomic");
        assert!(write_file(&ws, "a.txt", "one\n").is_ok());
        let diff = write_file(&ws, "a.txt", "two\n");
        assert!(matches!(diff, Ok(ref d) if d.contains("-one") && d.contains("+two")));
        let backup = std::fs::read_to_string(ws.join("a.txt.bak"));
        assert!(matches!(backup, Ok(ref text) if text == "one\n"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn failed_patches_leave_file_byte_identical() {
        let ws = workspace("patch");
        let original = "x x\n";
        assert!(std::fs::write(ws.join("a.txt"), original).is_ok());
        assert!(patch_file(&ws, "a.txt", "missing", "y").is_err());
        assert!(patch_file(&ws, "a.txt", "x", "y").is_err()); // 2 matches
        let after = std::fs::read(ws.join("a.txt"));
        assert!(matches!(after, Ok(ref bytes) if bytes == original.as_bytes()));
        let ok = patch_file(&ws, "a.txt", "x x", "z");
        assert!(matches!(ok, Ok(ref d) if d.contains("+z")));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn escape_write_rejected() {
        let ws = workspace("escape");
        assert!(write_file(&ws, "../evil.txt", "x").is_err());
        let _ = std::fs::remove_dir_all(&ws);
    }
}
