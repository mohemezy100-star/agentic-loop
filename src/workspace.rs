//! Canonical workspace pinning at startup.
//!
//! Pin by `--workspace PATH` argument or `AGENTIC_LOOP_WORKSPACE`
//! environment variable. Both set and different is rejected.
//! No pin falls back to the canonical launch cwd. All state,
//! memory, and gate paths are confined to the pinned root.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub const WORKSPACE_ENV: &str = "AGENTIC_LOOP_WORKSPACE";

fn canonical_dir(path: &Path, cwd: &Path) -> Result<PathBuf> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let canonical = joined
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("workspace not found: {}", path.display())))?;
    if !canonical.is_dir() {
        return Err(Error::Invalid(format!(
            "workspace is not a directory: {}",
            path.display()
        )));
    }
    Ok(canonical)
}

/// Resolve the pinned workspace from explicit arg, env, or cwd.
pub fn resolve_pin(arg: Option<&Path>, env: Option<&str>, cwd: &Path) -> Result<PathBuf> {
    let from_arg = arg.map(|path| canonical_dir(path, cwd)).transpose()?;
    let from_env = env
        .filter(|value| !value.trim().is_empty())
        .map(|value| canonical_dir(Path::new(value), cwd))
        .transpose()?;
    match (from_arg, from_env) {
        (Some(a), Some(b)) if a != b => Err(Error::Denied(format!(
            "workspace pin mismatch: --workspace {} != {WORKSPACE_ENV} {}",
            a.display(),
            b.display()
        ))),
        (Some(pin), _) | (_, Some(pin)) => Ok(pin),
        (None, None) => canonical_dir(cwd, cwd),
    }
}

/// Extract `--workspace PATH` from CLI args; returns remaining args.
pub fn extract_workspace_arg(
    args: &[String],
) -> std::result::Result<(Option<PathBuf>, Vec<String>), String> {
    let mut workspace = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--workspace" {
            let value = args.get(i + 1).ok_or("--workspace needs a path")?;
            if workspace.is_some() {
                return Err("--workspace given twice".to_string());
            }
            workspace = Some(PathBuf::from(value));
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    Ok((workspace, rest))
}
