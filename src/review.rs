//! Diff review: vulnerabilities, duplication, complexity,
//! missing tests, and token waste.
//!
//! Findings are ranked (blocking first) with file and line.
//! A new unwrap is reported as blocking. Only added lines are
//! judged; removed code cannot introduce a vulnerability.

use std::collections::HashMap;

use crate::error::redact;

// ============================ SETTINGS ============================
pub const MAX_BRANCHES_PER_FILE: usize = 40;
pub const DUPLICATE_LINE_THRESHOLD: usize = 3;
pub const TOKEN_WASTE_LINES: usize = 400;
// ==================================================================

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Blocking,
    Warning,
    Note,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub severity: Severity,
    pub category: String,
    pub file: String,
    pub line: usize,
    pub message: String,
}

fn push(
    findings: &mut Vec<Finding>,
    severity: Severity,
    category: &str,
    file: &str,
    line: usize,
    message: &str,
) {
    findings.push(Finding {
        severity,
        category: category.into(),
        file: file.into(),
        line,
        message: message.into(),
    });
}

pub fn review(diff: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut file = String::from("(unknown)");
    let mut line_no = 0usize;
    let mut added: HashMap<String, (String, usize, usize)> = HashMap::new();
    let mut branches: HashMap<String, usize> = HashMap::new();
    let mut source_files: Vec<String> = Vec::new();
    let mut has_test_change = false;
    let mut added_lines = 0usize;
    for raw in diff.lines() {
        if let Some(path) = raw.strip_prefix("+++ b/") {
            file = path.trim().to_string();
            if file.starts_with("src/") && file.ends_with(".rs") {
                source_files.push(file.clone());
            }
            continue;
        }
        if raw.starts_with("@@") {
            if let Some(plus) = raw.split('+').nth(1) {
                line_no = plus
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(1);
            }
            continue;
        }
        let Some(content) = raw.strip_prefix('+') else {
            if !raw.starts_with('-') {
                line_no += 1;
            }
            continue;
        };
        if raw.starts_with("+++") {
            continue;
        }
        added_lines += 1;
        let trimmed = content.trim();
        if trimmed.contains("#[test]") || file.contains("test") {
            has_test_change = true;
        }
        for (needle, label) in [
            (".unwrap()", "new unwrap is blocking"),
            (".expect(", "new expect is blocking"),
            ("panic!(", "new panic is blocking"),
            ("unsafe ", "new unsafe is blocking"),
            ("unsafe{", "new unsafe is blocking"),
            ("Command::new(\"sh\")", "shell execution is blocking"),
            ("0.0.0.0", "binding all interfaces is blocking"),
        ] {
            if trimmed.contains(needle) {
                push(
                    &mut findings,
                    Severity::Blocking,
                    "vulnerability",
                    &file,
                    line_no,
                    label,
                );
            }
        }
        if redact(trimmed) != trimmed {
            push(
                &mut findings,
                Severity::Blocking,
                "vulnerability",
                &file,
                line_no,
                "possible secret in added line",
            );
        }
        if trimmed.len() > 24 {
            let entry = added
                .entry(trimmed.to_string())
                .or_insert_with(|| (file.clone(), line_no, 0));
            entry.2 += 1;
        }
        let branch_count = ["if ", "match ", "while ", "for ", "&&", "||"]
            .iter()
            .filter(|needle| trimmed.contains(**needle))
            .count();
        *branches.entry(file.clone()).or_insert(0) += branch_count;
        line_no += 1;
    }
    for (text, (dup_file, dup_line, count)) in &added {
        if *count >= DUPLICATE_LINE_THRESHOLD {
            push(
                &mut findings,
                Severity::Warning,
                "duplication",
                dup_file,
                *dup_line,
                &format!(
                    "line repeated {count} times: {}",
                    &text[..text.len().min(60)]
                ),
            );
        }
    }
    for (branch_file, count) in &branches {
        if *count > MAX_BRANCHES_PER_FILE {
            push(
                &mut findings,
                Severity::Warning,
                "complexity",
                branch_file,
                1,
                &format!("{count} branch points added; split the function"),
            );
        }
    }
    if !source_files.is_empty() && !has_test_change {
        push(
            &mut findings,
            Severity::Warning,
            "missing-tests",
            &source_files[0],
            1,
            "source changed without a test change",
        );
    }
    if added_lines > TOKEN_WASTE_LINES {
        push(
            &mut findings,
            Severity::Note,
            "token-waste",
            &file,
            1,
            &format!("{added_lines} lines added; consider a skeleton-first diff"),
        );
    }
    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then(a.file.cmp(&b.file))
            .then(a.line.cmp(&b.line))
    });
    findings
}

pub fn blocking(findings: &[Finding]) -> usize {
    findings
        .iter()
        .filter(|finding| finding.severity == Severity::Blocking)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_new_unwrap_is_blocking() {
        let diff = "+++ b/src/api.rs\n@@ -10,0 +11,2 @@\n+    let value = parse(input).unwrap();\n+    #[test]\n";
        let findings = review(diff);
        assert_eq!(blocking(&findings), 1);
        assert_eq!(findings[0].severity, Severity::Blocking);
        assert_eq!(findings[0].file, "src/api.rs");
        assert_eq!(findings[0].line, 11);
    }

    #[test]
    fn review_duplicated_diff_and_missing_tests() {
        let repeated = "+    let total = compute_value(input, options);\n";
        let diff = format!("+++ b/src/api.rs\n@@ -1,0 +2,3 @@\n{repeated}{repeated}{repeated}");
        let findings = review(&diff);
        assert!(findings.iter().any(|f| f.category == "duplication"));
        assert!(findings.iter().any(|f| f.category == "missing-tests"));
        let clean =
            review("+++ b/src/api.rs\n@@ -1,0 +2,2 @@\n+    let x = compute();\n+    #[test]\n");
        assert!(clean.is_empty());
    }
}
