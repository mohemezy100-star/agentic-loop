//! Compiler errors -> one minimal patch request.
//!
//! Compressed compiler output becomes a single focused patch
//! request: one borrow error produces one focused patch, never
//! a rewrite. Maximum [`MAX_ATTEMPTS`] attempts. Tests are
//! never weakened: a patch that removes or loosens an assertion
//! or test is rejected before it can be applied.

use crate::error::{Error, Result};
use crate::tool_output::compress_log;

// ============================ SETTINGS ============================
pub const MAX_ATTEMPTS: usize = 5;
pub const MAX_ERROR_LINES: usize = 30;
// ==================================================================

#[derive(Debug, Clone)]
pub struct PatchRequest {
    pub attempt: usize,
    pub code: String,
    pub location: String,
    pub message: String,
    pub instruction: String,
}

pub fn patch_request(compiler_output: &str, attempt: usize) -> Result<PatchRequest> {
    if attempt == 0 || attempt > MAX_ATTEMPTS {
        return Err(Error::Blocked(format!(
            "repair attempt {attempt} outside 1..={MAX_ATTEMPTS}"
        )));
    }
    let compressed = compress_log(compiler_output).text;
    let mut code = String::new();
    let mut message = String::new();
    let mut location = String::new();
    for line in compressed.lines() {
        let trimmed = line.trim();
        if message.is_empty() && trimmed.starts_with("error") {
            message = trimmed.to_string();
            if let Some(start) = trimmed.find('[') {
                if let Some(end) = trimmed[start..].find(']') {
                    code = trimmed[start + 1..start + end].to_string();
                }
            }
        }
        if location.is_empty() && trimmed.starts_with("-->") {
            location = trimmed.trim_start_matches("-->").trim().to_string();
        }
    }
    if message.is_empty() {
        return Err(Error::Invalid("no compiler error found".into()));
    }
    let error_lines: Vec<&str> = compressed
        .lines()
        .filter(|line| {
            let t = line.trim();
            t.starts_with("error") || t.starts_with("-->") || t.starts_with("= help")
        })
        .take(MAX_ERROR_LINES)
        .collect();
    Ok(PatchRequest {
        attempt,
        code,
        location: location.clone(),
        message: message.clone(),
        instruction: format!(
            "Attempt {attempt}/{MAX_ATTEMPTS}. Fix only this compiler error with the \
smallest possible patch. Do not weaken, delete, or skip any test or assertion. \
Do not refactor unrelated code.\nError: {message}\nLocation: {location}\n{}",
            error_lines.join("\n")
        ),
    })
}

/// Reject patches that weaken tests: removed assertions/tests or
/// added ignore/should_panic markers.
pub fn validate_patch(diff: &str) -> Result<()> {
    for line in diff.lines() {
        let trimmed = line.trim();
        if let Some(removed) = trimmed.strip_prefix('-') {
            let removed = removed.trim();
            if removed.starts_with("assert")
                || removed.starts_with("#[test]")
                || removed.contains("assert_eq!")
                || removed.contains("assert_ne!")
            {
                return Err(Error::Denied(
                    "patch weakens tests: assertion or test removed".into(),
                ));
            }
        }
        if let Some(added) = trimmed.strip_prefix('+') {
            let added = added.trim();
            if added.starts_with("#[ignore]") || added.starts_with("#[should_panic") {
                return Err(Error::Denied(
                    "patch weakens tests: ignore/should_panic added".into(),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BORROW: &str = "error[E0502]: cannot borrow `items` as mutable because it is also borrowed as immutable\n  --> src/api.rs:42:9\n   |\n42 |     items.push(first);\n   |     ^^^^^^^^^^^^^^^^^ mutable borrow occurs here\n   = help: clone the value first\n";

    #[test]
    fn repair_one_borrow_error_one_focused_patch() {
        let request = patch_request(BORROW, 1);
        assert!(request.is_ok());
        if let Ok(request) = request {
            assert_eq!(request.code, "E0502");
            assert_eq!(request.location, "src/api.rs:42:9");
            assert!(request.instruction.contains("smallest possible patch"));
            assert!(request.instruction.contains("Do not weaken"));
        }
        assert!(patch_request(BORROW, MAX_ATTEMPTS + 1).is_err());
        assert!(patch_request("all good", 1).is_err());
    }

    #[test]
    fn repair_tests_never_weakened() {
        assert!(
            validate_patch("-    assert_eq!(total, 3);\n+    assert_eq!(total, 3);\n").is_err()
        );
        assert!(validate_patch("-#[test]\n").is_err());
        assert!(validate_patch("+#[ignore]\n").is_err());
        assert!(validate_patch("-    let x = borrow();\n+    let x = borrow().clone();\n").is_ok());
    }
}
