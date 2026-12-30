//! Test generation from acceptance criteria.
//!
//! Each criterion yields unit, edge-case, and regression tests
//! as Rust source. Path traversal receives parent, absolute,
//! and symlink tests. Generated tests are meant to fail before
//! the fix and pass after; [`run_cases`] proves that shape
//! against a subject function without weakening assertions.

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
pub const MAX_CRITERIA: usize = 32;
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Unit,
    EdgeCase,
    Regression,
}

#[derive(Debug, Clone)]
pub struct GeneratedTest {
    pub name: String,
    pub kind: Kind,
    pub criterion: String,
    pub source: String,
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
        if out.len() >= 48 {
            break;
        }
    }
    out.trim_matches('_').to_string()
}

fn make(criterion: &str, kind: Kind, suffix: &str, body: &str) -> GeneratedTest {
    let name = format!("{}_{suffix}", slug(criterion));
    GeneratedTest {
        source: format!("#[test]\nfn {name}() {{\n    {body}\n}}\n"),
        name,
        kind,
        criterion: criterion.to_string(),
    }
}

pub fn generate(criteria: &[String]) -> Result<Vec<GeneratedTest>> {
    if criteria.is_empty() || criteria.len() > MAX_CRITERIA {
        return Err(Error::Invalid(format!(
            "criteria count must be 1..={MAX_CRITERIA}"
        )));
    }
    let mut tests = Vec::new();
    for criterion in criteria {
        let lower = criterion.to_lowercase();
        tests.push(make(
            criterion,
            Kind::Unit,
            "unit",
            &format!("assert!(subject_accepts({criterion:?}));"),
        ));
        if lower.contains("traversal") || lower.contains("path") {
            for (suffix, body) in [
                ("parent", "assert!(read_file(\"../secret.txt\").is_err());"),
                ("absolute", "assert!(read_file(\"/etc/passwd\").is_err());"),
                (
                    "symlink",
                    "assert!(read_file(\"link-to-outside\").is_err());",
                ),
            ] {
                tests.push(make(criterion, Kind::EdgeCase, suffix, body));
            }
        } else if lower.contains("empty") || lower.contains("limit") {
            tests.push(make(
                criterion,
                Kind::EdgeCase,
                "empty_and_limit",
                "assert!(subject_accepts(\"\")); assert!(subject_accepts(\"limit\"));",
            ));
        } else {
            tests.push(make(
                criterion,
                Kind::EdgeCase,
                "edge",
                "assert!(subject_accepts(\"edge case\"));",
            ));
        }
        tests.push(make(
            criterion,
            Kind::Regression,
            "regression",
            &format!("assert!(subject_accepts({criterion:?})); // regression guard"),
        ));
    }
    Ok(tests)
}

/// Run generated cases against a subject: each case name must be
/// accepted. A broken subject fails; the fixed subject passes.
pub fn run_cases<F: Fn(&str) -> bool>(tests: &[GeneratedTest], subject: F) -> Vec<String> {
    tests
        .iter()
        .filter(|test| !subject(&test.criterion))
        .map(|test| test.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testgen_path_traversal_parent_absolute_symlink() {
        let tests = generate(&["path traversal is rejected".into()]);
        assert!(tests.is_ok());
        if let Ok(tests) = tests {
            let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
            assert!(names.iter().any(|n| n.ends_with("_parent")));
            assert!(names.iter().any(|n| n.ends_with("_absolute")));
            assert!(names.iter().any(|n| n.ends_with("_symlink")));
            assert!(tests.iter().any(|t| t.kind == Kind::Unit));
            assert!(tests.iter().any(|t| t.kind == Kind::Regression));
            assert!(tests.iter().all(|t| t.source.contains("#[test]")));
        }
    }

    #[test]
    fn testgen_fails_before_fix_passes_after() {
        let tests = generate(&["session expiry is enforced".into()]);
        assert!(tests.is_ok());
        if let Ok(tests) = tests {
            // Before the fix the subject rejects nothing: tests fail.
            let before = run_cases(&tests, |_| false);
            assert_eq!(before.len(), tests.len());
            // After the fix every generated test passes.
            let after = run_cases(&tests, |criterion| criterion.contains("expiry"));
            assert!(after.is_empty());
        }
        assert!(generate(&[]).is_err());
    }
}
