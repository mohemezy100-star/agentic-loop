//! Extractive compression: keep the lines that carry facts, drop the
//! rest. No model call, no invented text — every output line existed
//! verbatim in the input, so paths, numbers, errors, and decisions
//! survive exactly as written.
//!
//! How it works: split into lines, deduplicate, score each line by
//! fact content, keep the highest scores within the token budget,
//! then restore original order.

use std::collections::HashSet;

use crate::budget::estimate_tokens;

// ============================ SETTINGS ============================
// Default target: keep at most this percent of the original tokens.
pub const DEFAULT_TARGET_PERCENT: u64 = 35;
// Lines scoring at least this are "facts" and are kept first.
pub const FACT_SCORE: i32 = 10;
// ==================================================================

/// Compression result with metrics for the audit log.
#[derive(Debug, Clone)]
pub struct Compressed {
    pub text: String,
    pub before_tokens: u64,
    pub after_tokens: u64,
    /// after/before as a percent (35 means kept 35%).
    pub kept_percent: u64,
    pub kept_lines: usize,
    pub dropped_lines: usize,
    pub deduped_lines: usize,
    pub facts_kept: usize,
    pub facts_total: usize,
}

/// Compress `text` to at most `budget_tokens` estimated tokens.
pub fn compress(text: &str, budget_tokens: u64) -> Compressed {
    let before_tokens = estimate_tokens(text);
    let mut seen: HashSet<String> = HashSet::new();
    let mut deduped_lines = 0;
    let mut lines: Vec<(usize, &str, i32)> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !seen.insert(normalize(trimmed)) {
            deduped_lines += 1;
            continue;
        }
        lines.push((index, trimmed, score(trimmed)));
    }
    let facts_total = lines.iter().filter(|(_, _, s)| *s >= FACT_SCORE).count();

    // Highest score first; ties keep original order.
    let mut ranked = lines.clone();
    ranked.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));

    let mut kept: Vec<(usize, &str, i32)> = Vec::new();
    let mut used = 0u64;
    for candidate in ranked {
        let cost = estimate_tokens(candidate.1) + 1; // newline
        if used + cost <= budget_tokens {
            used += cost;
            kept.push(candidate);
        }
    }
    kept.sort_by_key(|(index, _, _)| *index);
    let facts_kept = kept.iter().filter(|(_, _, s)| *s >= FACT_SCORE).count();
    let text_out = kept
        .iter()
        .map(|(_, line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let after_tokens = estimate_tokens(&text_out);
    Compressed {
        kept_percent: if before_tokens == 0 {
            0
        } else {
            after_tokens * 100 / before_tokens
        },
        dropped_lines: lines.len() - kept.len(),
        kept_lines: kept.len(),
        text: text_out,
        before_tokens,
        after_tokens,
        deduped_lines,
        facts_kept,
        facts_total,
    }
}

/// Compress to a percentage of the original size (default 35%).
pub fn compress_to_percent(text: &str, percent: u64) -> Compressed {
    let budget = estimate_tokens(text) * percent / 100;
    compress(text, budget)
}

/// Fact score for one line. Paths, numbers, errors, decisions, and
/// test names are the facts a later step must not lose.
pub fn score(line: &str) -> i32 {
    let lower = line.to_ascii_lowercase();
    let mut points = 0;
    if line.contains('/') || line.contains('\\') {
        points += 6; // a path
    }
    // Numbers: count, line, status, version. More numbers, more facts.
    let numbers = line
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .count();
    points += (numbers as i32 * 3).min(9);
    for word in ["tokens", "percent", "budget", "cost", "limit"] {
        if lower.contains(word) {
            points += 3;
            break;
        }
    }
    for word in ["error", "fail", "panic", "denied", "blocked", "invalid"] {
        if lower.contains(word) {
            points += 8;
            break;
        }
    }
    for word in ["decision", "decided", "approved", "must", "never", "done"] {
        if lower.contains(word) {
            points += 6;
            break;
        }
    }
    if lower.contains("test") && (lower.contains("::") || lower.contains('_')) {
        points += 8; // a test name
    }
    if line.starts_with('#') || line.starts_with("- ") {
        points += 2; // structure
    }
    if line.len() > 300 {
        points -= 4; // rambling line: expensive, usually low signal
    }
    points
}

fn normalize(line: &str) -> String {
    line.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> String {
        let mut text = String::new();
        for i in 0..400 {
            text.push_str(&format!(
                "some filler discussion about topic number {i} and general thoughts\n"
            ));
        }
        text.push_str("error: test json::malformed_json_is_rejected FAILED at src/json.rs:120\n");
        text.push_str("decision: approved curl with certificate verification, never insecure\n");
        text.push_str("budget hard stop at 100 percent, 200000 tokens, cost 5000000 micros\n");
        text.push_str("error: test json::malformed_json_is_rejected FAILED at src/json.rs:120\n");
        text
    }

    #[test]
    fn facts_survive_compression() {
        let input = sample();
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.after_tokens <= out.before_tokens * 35 / 100 + 1);
        assert!(out.text.contains("malformed_json_is_rejected"));
        assert!(out.text.contains("src/json.rs:120"));
        assert!(out.text.contains("decision: approved"));
        assert!(out.text.contains("200000 tokens"));
        assert_eq!(out.facts_kept, out.facts_total);
        assert_eq!(out.deduped_lines, 1);
    }

    #[test]
    fn ten_thousand_tokens_to_at_most_3500() {
        // ~10k tokens of filler (40k chars) plus the failing test name.
        let mut input = "filler words without facts here ".repeat(1_250);
        input.push_str("\nFAILED tests::budget_hard_stop in src/budget.rs\n");
        let out = compress(&input, 3_500);
        assert!(out.before_tokens >= 9_000);
        assert!(out.after_tokens <= 3_500);
        assert!(out.text.contains("budget_hard_stop"));
    }

    #[test]
    fn metrics_and_dedup_are_reported() {
        let input = "same line\nsame line\nsame  line\nother\n";
        let out = compress(input, 1_000);
        assert_eq!(out.deduped_lines, 2);
        assert_eq!(out.kept_lines, 2);
        assert!(out.kept_percent <= 100);
    }

    #[test]
    fn empty_input_is_safe() {
        let out = compress("", 100);
        assert_eq!(out.after_tokens, 0);
        assert_eq!(out.kept_percent, 0);
    }
}
