//! Few-shot example selection: maximum 2 relevant examples.
//!
//! Examples are scored by tag/term overlap with the task, so a
//! patch task receives one patch example only — irrelevant
//! examples are never padded in. Selected text is capped at
//! [`MAX_EXAMPLE_TOKENS`] estimated tokens.

use crate::budget::estimate_tokens;
use crate::compress::compress;

// ============================ SETTINGS ============================
pub const MAX_EXAMPLES: usize = 2;
pub const MAX_EXAMPLE_TOKENS: u64 = 600;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Example {
    pub name: &'static str,
    pub tags: &'static [&'static str],
    pub text: String,
}

pub fn bank() -> Vec<Example> {
    vec![
        example(
            "patch",
            &["patch", "edit", "fix", "diff"],
            "Task: patch the timeout.\nOld: const TIMEOUT: u64 = 5;\n\
New: const TIMEOUT: u64 = 30;\nVerify: cargo test timeout passes.",
        ),
        example(
            "write-file",
            &["write", "create", "file", "module"],
            "Task: create src/health.rs.\nOutput: complete file, registered \
in lib.rs.\nVerify: cargo check green.",
        ),
        example(
            "search",
            &["search", "find", "grep", "locate"],
            "Task: find unwrap uses.\nOutput: path, line, snippet per match.\n\
Verify: count matches the grep total.",
        ),
        example(
            "test",
            &["test", "verify", "gate", "assert"],
            "Task: test the parser.\nOutput: test with a known vector.\n\
Verify: cargo test parser passes.",
        ),
        example(
            "security",
            &["security", "auth", "secret", "token"],
            "Task: mask a key.\nOutput: set ****last4 only, never the key.\n\
Verify: response contains no full secret.",
        ),
        example(
            "api",
            &["api", "route", "endpoint", "http"],
            "Task: add GET /api/health.\nOutput: 200 {\"status\":\"ok\"}.\n\
Verify: curl returns ok.",
        ),
    ]
}

fn example(name: &'static str, tags: &'static [&'static str], text: &str) -> Example {
    Example {
        name,
        tags,
        text: text.to_string(),
    }
}

fn score(task_terms: &[String], example: &Example) -> usize {
    example
        .tags
        .iter()
        .filter(|tag| task_terms.iter().any(|term| term == *tag))
        .count()
}

/// At most [`MAX_EXAMPLES`] examples with score > 0, best first.
pub fn select(task: &str, examples: &[Example]) -> Vec<Example> {
    let terms: Vec<String> = task
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(|term| term.to_string())
        .collect();
    let mut scored: Vec<(usize, &Example)> = examples
        .iter()
        .map(|example| (score(&terms, example), example))
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(b.1.name)));
    scored
        .into_iter()
        .take(MAX_EXAMPLES)
        .map(|(_, example)| example.clone())
        .collect()
}

/// Render selected examples, capped at [`MAX_EXAMPLE_TOKENS`].
pub fn render(task: &str, examples: &[Example]) -> String {
    let selected = select(task, examples);
    if selected.is_empty() {
        return String::new();
    }
    let joined = selected
        .iter()
        .map(|example| format!("Example ({}):\n{}", example.name, example.text))
        .collect::<Vec<_>>()
        .join("\n\n");
    if estimate_tokens(&joined) <= MAX_EXAMPLE_TOKENS {
        joined
    } else {
        compress(&joined, MAX_EXAMPLE_TOKENS).text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_relevance_patch_only() {
        let selected = select("patch this to fix the bug", &bank());
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].name, "patch");
        let none = select("cook dinner tonight", &bank());
        assert!(none.is_empty());
        let two = select("write a test file and verify", &bank());
        assert!(two.len() <= MAX_EXAMPLES);
    }

    #[test]
    fn examples_token_cap() {
        let huge = vec![Example {
            name: "patch",
            tags: &["patch"],
            text: "patch detail line with many words ".repeat(1000),
        }];
        let rendered = render("patch this", &huge);
        assert!(estimate_tokens(&rendered) <= MAX_EXAMPLE_TOKENS);
    }
}
