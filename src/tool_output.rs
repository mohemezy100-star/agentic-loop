//! Tool-output compression: head, tail, errors, and repeat counts.
//!
//! A 5,000-line compiler log becomes at most 120 lines: the first
//! lines (what ran), every distinct error (what broke, first error
//! first), repeat counts (what spammed), and the last 20 lines
//! (how it ended). Nothing is invented; omission is marked with counts.

use std::collections::HashMap;

// ============================ SETTINGS ============================
// Hard cap on returned lines, markers included.
pub const MAX_OUTPUT_LINES: usize = 120;
// Lines kept from the start and from the end of the log.
pub const HEAD_LINES: usize = 20;
pub const TAIL_LINES: usize = 20;
// Distinct error lines kept, in order of first appearance.
pub const MAX_ERROR_LINES: usize = 50;
// Most-repeated lines reported with their counts.
pub const MAX_REPEATS: usize = 20;
// A line must repeat at least this often to be reported.
pub const REPEAT_THRESHOLD: usize = 3;
// ==================================================================

#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub text: String,
    pub total_lines: usize,
    pub shown_lines: usize,
    pub error_lines: usize,
    pub repeated_lines: usize,
}

/// Compress one tool log. Short logs (<= cap) pass through unchanged.
pub fn compress_log(log: &str) -> ToolOutput {
    let lines: Vec<&str> = log.lines().collect();
    let total = lines.len();
    let errors = distinct_errors(&lines);
    let repeats = repeat_counts(&lines);
    if total <= MAX_OUTPUT_LINES {
        return ToolOutput {
            text: log.trim_end_matches('\n').to_string(),
            total_lines: total,
            shown_lines: total,
            error_lines: errors.len(),
            repeated_lines: repeats.len(),
        };
    }

    let mut out: Vec<String> = Vec::new();
    out.push(format!("[tool output: {total} lines, compressed]"));
    out.extend(lines[..HEAD_LINES].iter().map(|line| line.to_string()));

    if !errors.is_empty() {
        out.push(format!("[errors: {} distinct, first first]", errors.len()));
        out.extend(errors.iter().take(MAX_ERROR_LINES).cloned());
        if errors.len() > MAX_ERROR_LINES {
            out.push(format!(
                "[... {} more distinct errors omitted]",
                errors.len() - MAX_ERROR_LINES
            ));
        }
    }

    if !repeats.is_empty() {
        out.push("[repeated lines]".to_string());
        for (line, count) in repeats.iter().take(MAX_REPEATS) {
            out.push(format!("[x{count}] {line}"));
        }
    }

    let shown_so_far = out.len() + TAIL_LINES + 1;
    if shown_so_far < MAX_OUTPUT_LINES {
        out.push(format!(
            "[... {} middle lines omitted]",
            total - HEAD_LINES - TAIL_LINES
        ));
    }
    out.extend(
        lines[total - TAIL_LINES..]
            .iter()
            .map(|line| line.to_string()),
    );

    // Final guarantee: never return more than the cap. Errors and the
    // tail matter most, so trim from the head section if ever needed.
    if out.len() > MAX_OUTPUT_LINES {
        let excess = out.len() - MAX_OUTPUT_LINES;
        out.drain(1..=excess.min(HEAD_LINES));
    }
    if out.len() > MAX_OUTPUT_LINES {
        out.truncate(MAX_OUTPUT_LINES);
    }

    ToolOutput {
        shown_lines: out.len(),
        text: out.join("\n"),
        total_lines: total,
        error_lines: errors.len(),
        repeated_lines: repeats.len(),
    }
}

fn is_error(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    ["error", "fail", "panic", "fatal", "denied", "exception"]
        .iter()
        .any(|word| lower.contains(word))
}

/// Distinct error lines in order of first appearance, so the first
/// error — usually the root cause — is always first.
fn distinct_errors(lines: &[&str]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut errors = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if is_error(trimmed) && seen.insert(trimmed.to_string()) {
            errors.push(trimmed.to_string());
        }
    }
    errors
}

/// Lines repeated at least REPEAT_THRESHOLD times, most repeated first.
fn repeat_counts(lines: &[&str]) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for line in lines {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            *counts.entry(trimmed).or_insert(0) += 1;
        }
    }
    let mut repeats: Vec<(String, usize)> = counts
        .into_iter()
        .filter(|(_, count)| *count >= REPEAT_THRESHOLD)
        .map(|(line, count)| (line.to_string(), count))
        .collect();
    repeats.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    repeats
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big_log() -> String {
        let mut log = String::from("cargo build --release\n");
        for i in 0..4_900 {
            log.push_str(&format!("   Compiling crate-{i} v0.1.0\n"));
            if i % 500 == 0 {
                log.push_str("warning: unused variable `x`\n");
            }
        }
        log.push_str("error[E0308]: mismatched types in src/json.rs:120\n");
        log.push_str("error: could not compile `agentic-loop`\n");
        for i in 0..80 {
            log.push_str(&format!("note: see docs page {i}\n"));
        }
        log.push_str("build failed in 42s\n");
        log
    }

    #[test]
    fn five_thousand_line_log_compresses_to_cap() {
        let log = big_log();
        assert!(log.lines().count() >= 4_900);
        let out = compress_log(&log);
        assert!(out.shown_lines <= MAX_OUTPUT_LINES);
        assert!(out.text.lines().count() <= MAX_OUTPUT_LINES);
        // Head, first error, repeat counts, and tail all survive.
        assert!(out.text.contains("cargo build --release"));
        assert!(out.text.contains("error[E0308]: mismatched types"));
        assert!(out.text.contains("could not compile"));
        assert!(out.text.contains("[x10] warning: unused variable"));
        assert!(out.text.contains("build failed in 42s"));
        assert_eq!(out.error_lines, 3);
    }

    #[test]
    fn short_log_passes_through() {
        let out = compress_log("line one\nline two\n");
        assert_eq!(out.text, "line one\nline two");
        assert_eq!(out.shown_lines, 2);
    }

    #[test]
    fn many_errors_still_respect_cap() {
        let mut log = String::new();
        for i in 0..5_000 {
            log.push_str(&format!("error number {i} happened\n"));
        }
        let out = compress_log(&log);
        assert!(out.shown_lines <= MAX_OUTPUT_LINES);
        assert!(out.text.contains("error number 0 happened"));
        assert!(out.text.contains("more distinct errors omitted"));
    }
}
