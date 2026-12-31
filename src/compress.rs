//! Extractive compression: keep the lines that carry facts, drop the
//! rest. No model call, no invented text — every output line existed
//! verbatim in the input, so paths, numbers, errors, and decisions
//! survive exactly as written.
//!
//! How it works: split into lines, deduplicate, score each line by
//! fact content, keep the highest scores within the token budget,
//! then restore original order.

use std::collections::{HashMap, HashSet};

use crate::budget::estimate_tokens;

// ============================ SETTINGS ============================
// Default target: keep at most this percent of the original tokens.
pub const DEFAULT_TARGET_PERCENT: u64 = 35;
// Lines scoring at least this are "facts" and are kept first.
pub const FACT_SCORE: i32 = 10;
// Diversity selection considers at most this many top candidates.
const MAX_CANDIDATES: usize = 1_500;
// Cap on the uncovered-token bonus in diversity selection.
const COVERAGE_CAP: f64 = 18.0;
// Bonus for covering a new tenth of the input (beginning,
// middle, and end all stay represented).
const SEGMENT_BONUS: f64 = 4.0;
// Token-cost discount in diversity selection.
const COST_WEIGHT: f64 = 0.05;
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
    let context = apply_context(&mut lines);
    let facts_total = lines.iter().filter(|(_, _, s)| *s >= FACT_SCORE).count();

    // Greedy diversity selection (maximal marginal relevance):
    // each pick maximizes score plus the value of tokens not yet
    // covered by earlier picks, discounted by token cost. This
    // stops the budget being spent on many similar lines while
    // unique fact lines are dropped. Candidates are capped so
    // selection stays fast on very large inputs.
    let mut ranked = lines.clone();
    ranked.sort_by(|a, b| {
        rank_key(b.1, b.2)
            .cmp(&rank_key(a.1, a.2))
            .then(a.0.cmp(&b.0))
    });
    ranked.truncate(MAX_CANDIDATES);
    let mut kept: Vec<(usize, &str, i32)> = Vec::new();
    let mut used = 0u64;
    let mut covered: HashSet<&str> = HashSet::new();
    let max_index = lines.iter().map(|(i, _, _)| *i).max().unwrap_or(0).max(1);
    let mut segment_covered = [0usize; 10];
    let mut remaining: Vec<(usize, &str, i32)> = ranked;
    while !remaining.is_empty() {
        let mut best: Option<usize> = None;
        let mut best_value = f64::MIN;
        for (position, candidate) in remaining.iter().enumerate() {
            let cost = estimate_tokens(candidate.1) + 1;
            if used + cost > budget_tokens {
                continue;
            }
            let gain: f64 = context
                .tokens_of(candidate.0)
                .iter()
                .filter(|token| !covered.contains(token.as_str()))
                .map(|token| context.idf(token))
                .sum();
            let segment = (candidate.0 * 10 / (max_index + 1)).min(9);
            let segment_bonus = match segment_covered[segment] {
                0 => SEGMENT_BONUS,
                1 => SEGMENT_BONUS / 3.0,
                _ => 0.0,
            };
            let value = f64::from(candidate.2) + gain.min(COVERAGE_CAP) + segment_bonus
                - cost as f64 * COST_WEIGHT;
            if value > best_value {
                best_value = value;
                best = Some(position);
            }
        }
        let Some(position) = best else { break };
        let candidate = remaining.remove(position);
        used += estimate_tokens(candidate.1) + 1;
        for token in context.tokens_of(candidate.0) {
            covered.insert(token.as_str());
        }
        segment_covered[(candidate.0 * 10 / (max_index + 1)).min(9)] += 1;
        kept.push(candidate);
    }
    // Local swap improvement: replace a kept line with an unkept
    // one when the swap fits the budget and raises total score
    // plus covered-token value. Bounded passes and candidates.
    for _ in 0..3 {
        let kept_indexes: HashSet<usize> = kept.iter().map(|(i, _, _)| *i).collect();
        let mut token_counts: HashMap<&str, usize> = HashMap::new();
        for (index, _, _) in &kept {
            for token in context.tokens_of(*index) {
                *token_counts.entry(token.as_str()).or_insert(0) += 1;
            }
        }
        let mut best_swap: Option<(usize, (usize, &str, i32), f64)> = None;
        for candidate in remaining.iter().take(300) {
            if kept_indexes.contains(&candidate.0) {
                continue;
            }
            let candidate_cost = estimate_tokens(candidate.1) + 1;
            for (position, current) in kept.iter().enumerate() {
                let current_cost = estimate_tokens(current.1) + 1;
                if used - current_cost + candidate_cost > budget_tokens {
                    continue;
                }
                let gained: f64 = context
                    .tokens_of(candidate.0)
                    .iter()
                    .filter(|t| {
                        token_counts.get(t.as_str()).copied().unwrap_or(0)
                            == usize::from(context.tokens_of(current.0).iter().any(|x| x == *t))
                    })
                    .map(|t| context.idf(t))
                    .sum();
                let lost: f64 = context
                    .tokens_of(current.0)
                    .iter()
                    .filter(|t| {
                        token_counts.get(t.as_str()).copied().unwrap_or(0) == 1
                            && !context.tokens_of(candidate.0).iter().any(|x| x == *t)
                    })
                    .map(|t| context.idf(t))
                    .sum();
                let delta = f64::from(candidate.2 - current.2) + gained.min(COVERAGE_CAP)
                    - lost.min(COVERAGE_CAP);
                if delta > 1.0 && best_swap.as_ref().is_none_or(|(_, _, best)| delta > *best) {
                    best_swap = Some((position, *candidate, delta));
                }
            }
        }
        let Some((position, candidate, _)) = best_swap else {
            break;
        };
        let current = kept[position];
        used = used - (estimate_tokens(current.1) + 1) + (estimate_tokens(candidate.1) + 1);
        kept[position] = candidate;
        remaining.retain(|item| item.0 != candidate.0);
        remaining.push(current);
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
        kept_percent: (after_tokens * 100).checked_div(before_tokens).unwrap_or(0),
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

/// Fact score for one line. Severity, root causes, status codes,
/// numbers with units, key=value pairs, decisions and constraints
/// (English and Arabic), headings, and identifiers are the facts a
/// later step must not lose. Repeated low-severity log noise, stack
/// frames, and filler are penalized. All signals are general; no
/// benchmark-specific text is recognized.
pub fn score(line: &str) -> i32 {
    let lower = line.to_ascii_lowercase();
    let mut points = 0;
    if line.contains('/') || line.contains('\\') {
        points += 5; // a path
    }
    // Severity tiers: the strongest signal present counts most, a
    // second distinct tier adds a little.
    let mut severity = 0;
    for (words, value) in [
        (
            &["fatal", "critical", "panic", "segfault", "abort", "crash"][..],
            14,
        ),
        (
            &[
                "error",
                "exception",
                "failed",
                "failure",
                "denied",
                "blocked",
                "invalid",
                "timeout",
                "timed out",
                "refused",
                "rejected",
                "unreachable",
                "corrupt",
            ][..],
            10,
        ),
        (
            &["warn", "warning", "deprecated", "retry", "retries", "slow"][..],
            5,
        ),
    ] {
        if words.iter().any(|w| lower.contains(w)) {
            severity += value;
        }
    }
    points += severity.min(18);
    // Root-cause and exception-class lines outrank their frames.
    if lower.contains("caused by")
        || lower.contains("root cause")
        || lower.contains("because")
        || lower.contains("reason:")
    {
        points += 8;
    }
    if line.contains("Error") || line.contains("Exception") || lower.contains("errno") {
        points += 5;
    }
    // Status / exit codes: a standalone 3-digit code in HTTP range
    // near a status word, or an explicit exit/status assignment.
    if has_status_code(&lower) {
        points += 7;
    }
    // Numbers: plain counts are weak (timestamps and ids inflate
    // them); numbers carrying a unit or bound are facts.
    let numbers = line
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .count();
    points += (numbers as i32 * 2).min(6);
    points += (numbers_with_units(&lower) as i32 * 4).min(10);
    // key=value / key: value pairs carry configuration facts.
    points += (key_value_pairs(line) as i32 * 2).min(6);
    for word in ["tokens", "percent", "budget", "cost", "limit", "quota"] {
        if lower.contains(word) {
            points += 3;
            break;
        }
    }
    // Decisions and constraints, English.
    let mut decision = 0;
    for word in [
        "decision",
        "decided",
        "approved",
        "rejected",
        "agreed",
        "must",
        "never",
        "always",
        "required",
        "forbidden",
        "constraint",
        "maximum",
        "minimum",
        "at most",
        "at least",
        "do not",
        "shall",
        "policy",
        "deadline",
        "only",
    ] {
        if lower.contains(word) {
            decision += 4;
        }
    }
    points += decision.min(12);
    // Decisions and constraints, Arabic (checked on the original
    // line; ASCII lowercasing does not affect Arabic script).
    let mut arabic = 0;
    for word in [
        "يجب",
        "ممنوع",
        "قرار",
        "تقرر",
        "الحد الأقصى",
        "الحد الأدنى",
        "لا يجوز",
        "إلزامي",
        "موعد نهائي",
        "شرط",
        "قيود",
        "فقط",
        "دائما",
        "أبدا",
        "خطأ",
        "فشل",
    ] {
        if line.contains(word) {
            arabic += 4;
        }
    }
    points += arabic.min(12);
    if lower.contains("test") && (lower.contains("::") || lower.contains('_')) {
        points += 7; // a test name
    }
    if line.contains("::") || line.contains('_') {
        points += 2; // an identifier
    }
    if line.starts_with('#') {
        points += 6; // a heading
    } else if line.starts_with("- ") || line.starts_with("* ") {
        points += 2; // structure
    }
    if line.contains('|') {
        points += 2; // a table row
    }
    if line.contains('$') || line.contains('€') {
        points += 4; // a money amount
    }
    let mut markers = 0;
    for word in [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "final",
        "total",
        "average",
        "median",
        "first",
        "second",
        "third",
        "without",
        "none",
        "zero",
    ] {
        if lower.contains(word) {
            markers += 2;
        }
    }
    points += markers.min(8);
    if line
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| t.len() >= 12 && t.chars().all(|c| c.is_ascii_hexdigit()))
    {
        points += 4; // a hash or long identifier
    }
    if line.split_once(':').is_some_and(|(label, _)| {
        !label.is_empty()
            && label.len() <= 40
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " _-".contains(c))
    }) {
        points += 3; // a labeled line
    }
    // Capitalized names mid-line and quoted spans carry facts.
    let proper = line
        .split_whitespace()
        .skip(1)
        .filter(|w| {
            let mut chars = w.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
                && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        })
        .count();
    points += (proper as i32 * 2).min(6);
    if line.contains('`') || line.contains('"') {
        points += 3;
    }
    // Penalties: stack frames and routine log levels are noise
    // unless they also carry a severity signal above.
    let trimmed = lower.trim_start();
    if trimmed.starts_with("at ")
        || trimmed.starts_with("file \"")
        || trimmed.starts_with("traceback")
        || (trimmed.starts_with('#') && trimmed[1..].starts_with(|c: char| c.is_ascii_digit()))
    {
        points -= 8;
    }
    for level in [
        " info ", " debug ", " trace ", "[info]", "[debug]", "[trace]",
    ] {
        if lower.contains(level) || trimmed.starts_with(level.trim()) {
            points -= 4;
            break;
        }
    }
    for filler in [
        "thanks",
        "thank you",
        "hello",
        "please note",
        "as mentioned",
        "basically",
        "just checking",
        "sounds good",
        "okay",
        "شكرا",
        "مرحبا",
    ] {
        if lower.contains(filler) || line.contains(filler) {
            points -= 3;
            break;
        }
    }
    let chars = line.chars().count();
    if chars > 500 {
        points -= 6; // rambling line: expensive, usually low signal
    } else if chars > 300 {
        points -= 3;
    }
    points
}

/// Ranking key: score scaled up, discounted by estimated token
/// cost so density wins over raw length.
fn rank_key(line: &str, score: i32) -> i64 {
    i64::from(score) * 10 - (estimate_tokens(line) / 4) as i64
}

/// Context signals that need the whole input: rare unique tokens,
/// first/last occurrence value, and near-duplicate template
/// penalties. Linear in total tokens; no pairwise comparison.
/// Per-line unique tokens and inverse document frequency, keyed by
/// original line index, for diversity selection.
struct Context {
    tokens: HashMap<usize, Vec<String>>,
    idf: HashMap<String, f64>,
}

impl Context {
    fn tokens_of(&self, index: usize) -> &[String] {
        self.tokens.get(&index).map_or(&[], Vec::as_slice)
    }

    fn idf(&self, token: &str) -> f64 {
        self.idf.get(token).copied().unwrap_or(0.0)
    }
}

fn apply_context(lines: &mut [(usize, &str, i32)]) -> Context {
    if lines.is_empty() {
        return Context {
            tokens: HashMap::new(),
            idf: HashMap::new(),
        };
    }
    let total = lines.len();
    // Document frequency of each token across lines.
    let mut frequency: HashMap<String, usize> = HashMap::new();
    let mut line_tokens: Vec<Vec<String>> = Vec::with_capacity(total);
    for (_, line, _) in lines.iter() {
        let mut unique: HashSet<String> = HashSet::new();
        for token in tokens(line) {
            unique.insert(token);
        }
        for token in &unique {
            *frequency.entry(token.clone()).or_insert(0) += 1;
        }
        line_tokens.push(unique.into_iter().collect());
    }
    // Near-duplicate templates: same shape with digits masked.
    let mut template_seen: HashMap<String, usize> = HashMap::new();
    for (position, (_, _, score)) in lines.iter_mut().enumerate() {
        // Rare tokens (appear in exactly one line) mark unique facts.
        let rare = line_tokens[position]
            .iter()
            .filter(|t| t.chars().count() >= 4 && frequency.get(*t) == Some(&1))
            .count();
        *score += (rare as i32).min(6);
        // Information density: total inverse document frequency
        // per root token count favors lines packed with uncommon
        // content over long routine lines.
        let idf_sum: f64 = line_tokens[position]
            .iter()
            .map(|t| ((total + 1) as f64 / (frequency[t] + 1) as f64).ln())
            .sum();
        let density = idf_sum / (line_tokens[position].len().max(1) as f64).sqrt();
        *score += density.min(10.0) as i32;
        let common = line_tokens[position]
            .iter()
            .filter(|t| frequency[*t] * 10 > total)
            .count();
        if !line_tokens[position].is_empty() && common * 2 > line_tokens[position].len() {
            *score -= 8;
        }
        // Opening and closing lines disproportionately carry the
        // task, the decision, and the outcome.
        let edge = (total / 20).max(1);
        if total >= 20 && (position < edge || position >= total - edge) {
            *score += 4;
        }
    }
    for (_, line, score) in lines.iter_mut() {
        let template = template_of(line);
        let count = template_seen.entry(template).or_insert(0);
        if *count == 0 {
            *score += 1; // first occurrence of this shape
        } else {
            // Each repeat of the same shape is worth less.
            *score -= ((*count as i32) * 8).min(40);
        }
        *count += 1;
    }
    let idf = frequency
        .iter()
        .map(|(token, df)| {
            let value = ((total + 1) as f64 / (*df + 1) as f64).ln();
            (token.clone(), value)
        })
        .collect();
    let tokens = lines
        .iter()
        .map(|(index, _, _)| *index)
        .zip(line_tokens)
        .collect();
    Context { tokens, idf }
}

fn tokens(line: &str) -> impl Iterator<Item = String> + '_ {
    line.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
}

/// Line shape with variable parts masked (numbers, capitalized
/// names, paths, key=value values, long identifiers), so routine
/// lines that differ only in their values share one template.
fn template_of(line: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for word in line.split_whitespace() {
        if word.contains('/') || word.contains('\\') {
            parts.push("/".to_string());
        } else if let Some((key, _)) = word.split_once('=') {
            parts.push(format!("{}=", key.to_ascii_lowercase()));
        } else if word.chars().any(|c| c.is_ascii_digit()) {
            parts.push("#".to_string());
        } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            parts.push("@".to_string());
        } else {
            parts.push(word.to_ascii_lowercase());
        }
    }
    parts.join(" ")
}

fn has_status_code(lower: &str) -> bool {
    if lower.contains("exit code") || lower.contains("status=") || lower.contains("status:") {
        return lower.chars().any(|c| c.is_ascii_digit());
    }
    if !(lower.contains("http") || lower.contains("status") || lower.contains("code")) {
        return false;
    }
    lower
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u32>().ok())
        .any(|n| (100..=599).contains(&n))
}

fn numbers_with_units(lower: &str) -> usize {
    const UNITS: &[&str] = &[
        "ms", "s", "sec", "seconds", "minutes", "hours", "days", "kb", "mb", "gb", "bytes",
        "tokens", "lines", "files", "tests", "users", "requests", "retries", "percent", "%", "mib",
        "kib",
    ];
    let mut count = 0;
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            let mut k = j;
            while k < bytes.len() && bytes[k] == b' ' {
                k += 1;
            }
            let rest = &lower[k..];
            if UNITS.iter().any(|unit| {
                rest.starts_with(unit)
                    && rest[unit.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_ascii_alphabetic())
            }) {
                count += 1;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    count
}

fn key_value_pairs(line: &str) -> usize {
    line.split_whitespace()
        .filter(|word| {
            if let Some((key, value)) = word.split_once('=') {
                !key.is_empty()
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && !value.is_empty()
            } else {
                false
            }
        })
        .count()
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

    fn filler(count: usize) -> String {
        const A: &[&str] = &[
            "garden", "harbor", "meadow", "cinder", "velvet", "orbit", "timber", "saffron",
            "cobalt", "willow", "marble", "zephyr", "quartz", "basil", "copper", "fern",
        ];
        const B: &[&str] = &[
            "planning",
            "review",
            "summary",
            "discussion",
            "workshop",
            "briefing",
            "session",
            "overview",
            "update",
            "meeting",
            "report",
            "notes",
            "agenda",
            "minutes",
            "digest",
            "bulletin",
        ];
        const C: &[&str] = &[
            "morning",
            "evening",
            "weekly",
            "monthly",
            "quarterly",
            "annual",
            "regular",
            "general",
            "ordinary",
            "standard",
            "typical",
            "normal",
            "usual",
            "common",
            "simple",
            "plain",
        ];
        let mut text = String::new();
        for i in 0..count {
            text.push_str(&format!(
                "{} {} {} conversation about everyday topics and schedules {}\n",
                A[i % 16],
                B[(i / 16) % 16],
                C[(i / 256) % 16],
                i
            ));
        }
        text
    }

    #[test]
    fn error_line_beats_repeated_info_lines() {
        let mut input = String::new();
        for i in 0..200 {
            input.push_str(&format!(
                "2026-01-01T00:00:{:02} INFO worker heartbeat ok queue=3\n",
                i % 60
            ));
        }
        input.push_str("2026-01-01T00:05:00 ERROR payment gateway refused connection status=503\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.text.contains("payment gateway refused"));
        assert!(out.text.contains("status=503"));
    }

    #[test]
    fn numeric_constraint_beats_filler() {
        let mut input = filler(200);
        input.push_str("the retry budget must stay at most 250 ms per request\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.text.contains("250 ms"));
    }

    #[test]
    fn arabic_constraint_line_is_retained() {
        let mut input = filler(200);
        input.push_str("يجب ألا يتجاوز الحد الأقصى 40 طلبا في الدقيقة الواحدة\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.text.contains("الحد الأقصى 40"));
    }

    #[test]
    fn root_cause_beats_stack_frames() {
        let mut input = filler(400);
        input.push_str("Traceback (most recent call last):\n");
        for i in 0..40 {
            input.push_str(&format!(
                "  at module{i}.run (src/module{i}.rs:{})\n",
                i + 10
            ));
        }
        input.push_str("caused by: disk quota exceeded because the volume is full\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.text.contains("caused by: disk quota exceeded"));
        let frames = out.text.matches("at module").count();
        assert!(frames < 10, "kept {frames} stack frames");
    }

    #[test]
    fn near_duplicate_lines_are_deduplicated() {
        let mut input = String::new();
        for i in 0..200 {
            input.push_str(&format!(
                "INFO cache warmup finished entries={} elapsed={}ms\n",
                1000 + i,
                40 + i
            ));
        }
        input.push_str(&filler(400));
        input.push_str("decision: the cache size limit is 512 mb for every node\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.text.contains("cache size limit is 512 mb"));
        let repeats = out.text.matches("cache warmup finished").count();
        assert!(repeats <= 3, "kept {repeats} near-duplicates");
    }

    #[test]
    fn output_order_matches_input_order() {
        let mut input = String::new();
        input.push_str("decision: first the schema migration must finish\n");
        input.push_str(&filler(100));
        input.push_str("error: second the exporter failed with status=500\n");
        input.push_str(&filler(100));
        input.push_str("deadline: third the report is due within 2 days\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        let first = out.text.find("first the schema").expect("first kept");
        let second = out.text.find("second the exporter").expect("second kept");
        let third = out.text.find("third the report").expect("third kept");
        assert!(first < second && second < third);
    }

    #[test]
    fn large_input_completes() {
        // 60k lines: selection is candidate-capped and context is
        // linear, so this must finish as part of the normal suite
        // (no wall-clock assertion).
        let mut input = filler(60_000);
        input.push_str("error: final checkpoint failed status=500\n");
        let out = compress_to_percent(&input, DEFAULT_TARGET_PERCENT);
        assert!(out.after_tokens <= out.before_tokens * 35 / 100 + 1);
        assert!(out.text.contains("final checkpoint failed"));
    }

    #[test]
    fn empty_input_is_safe() {
        let out = compress("", 100);
        assert_eq!(out.after_tokens, 0);
        assert_eq!(out.kept_percent, 0);
    }
}
