//! Verify a finished step from recorded evidence, never from claims.
//!
//! Rule: no step passes without evidence. "Tests pass" means a
//! recorded exit code 0; "file changed" means the path is in the
//! outcome's changed list; "criterion met" means the criterion text
//! appears in the evidence. Anything unrecorded fails the verdict
//! and is named, so the loop knows exactly what to redo.

use crate::executor::StepOutcome;

// ============================ SETTINGS ============================
// A step with zero checks can never pass; evidence is mandatory.
pub const REQUIRE_EVIDENCE: bool = true;
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: String,
    pub passed: bool,
    pub evidence: String,
}

#[derive(Debug, Clone)]
pub struct Verdict {
    pub passed: bool,
    pub checks: Vec<Check>,
}

impl Verdict {
    /// Names of failed checks, for the repair prompt.
    pub fn failures(&self) -> Vec<String> {
        self.checks
            .iter()
            .filter(|check| !check.passed)
            .map(|check| check.name.clone())
            .collect()
    }
}

fn check(name: &str, passed: bool, evidence: String) -> Check {
    // Empty evidence can never pass, whatever the caller claims.
    let passed = passed && (!REQUIRE_EVIDENCE || !evidence.trim().is_empty());
    Check {
        name: name.to_string(),
        passed,
        evidence,
    }
}

/// Verify one executed step: tool result, expected files, diff,
/// test exit code, and acceptance criteria against the evidence.
pub fn verify_step(
    outcome: &StepOutcome,
    expected_files: &[&str],
    test_exit_code: Option<i32>,
    acceptance: &[&str],
) -> Verdict {
    let mut checks = Vec::new();
    checks.push(check(
        "tool succeeded",
        outcome.ok,
        if outcome.ok {
            "tool result ok=true".into()
        } else {
            String::new()
        },
    ));
    for file in expected_files {
        let found = outcome.changed_paths.iter().any(|path| path == file);
        checks.push(check(
            &format!("file changed: {file}"),
            found,
            if found {
                format!("changed_paths contains {file}")
            } else {
                String::new()
            },
        ));
    }
    if !expected_files.is_empty() {
        checks.push(check(
            "diff recorded",
            !outcome.diff.trim().is_empty(),
            if outcome.diff.trim().is_empty() {
                String::new()
            } else {
                format!("diff {} bytes", outcome.diff.len())
            },
        ));
    }
    checks.push(check(
        "tests pass (exit 0)",
        test_exit_code == Some(0),
        match test_exit_code {
            Some(code) => format!("test exit code {code}"),
            None => String::new(),
        },
    ));
    let evidence = format!("{}\n{}", outcome.output, outcome.diff);
    for criterion in acceptance {
        let found = evidence.contains(criterion);
        checks.push(check(
            &format!("acceptance: {criterion}"),
            found,
            if found {
                format!("evidence contains '{criterion}'")
            } else {
                String::new()
            },
        ));
    }
    let passed = !checks.is_empty() && checks.iter().all(|item| item.passed);
    Verdict { passed, checks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome() -> StepOutcome {
        StepOutcome {
            step_index: 1,
            ok: true,
            output: "login works, 12 passed".into(),
            changed_paths: vec!["src/api.rs".into()],
            diff: "+fn login() {}".into(),
            verification: "cargo test api passes".into(),
        }
    }

    #[test]
    fn full_evidence_passes() {
        let verdict = verify_step(&outcome(), &["src/api.rs"], Some(0), &["login works"]);
        assert!(verdict.passed);
        assert!(verdict.failures().is_empty());
    }

    #[test]
    fn tests_pass_rejected_without_exit_code() {
        // The claim is in the output, but no exit code was recorded.
        let verdict = verify_step(&outcome(), &["src/api.rs"], None, &["login works"]);
        assert!(!verdict.passed);
        assert_eq!(verdict.failures(), vec!["tests pass (exit 0)".to_string()]);
        let nonzero = verify_step(&outcome(), &["src/api.rs"], Some(101), &[]);
        assert!(!nonzero.passed);
    }

    #[test]
    fn missing_file_or_diff_or_criterion_fails() {
        let mut no_diff = outcome();
        no_diff.diff = String::new();
        let verdict = verify_step(&no_diff, &["src/ui.rs"], Some(0), &["logout works"]);
        assert!(!verdict.passed);
        assert_eq!(verdict.failures().len(), 3);
    }

    #[test]
    fn failed_tool_never_passes() {
        let mut failed = outcome();
        failed.ok = false;
        let verdict = verify_step(&failed, &["src/api.rs"], Some(0), &["login works"]);
        assert!(!verdict.passed);
    }
}
