//! Compressed prompts with all 8 quality elements.
//!
//! Every generated prompt contains, in order: role, directive,
//! audience, input, output, constraints, gate, and example —
//! a generated coding prompt starts with "You are" and "Create".
//! Long context is compressed before it is embedded.

use crate::budget::estimate_tokens;
use crate::compress::compress;
use crate::error::{Error, Result};
use crate::redact::redact;

// ============================ SETTINGS ============================
pub const DEFAULT_CONTEXT_BUDGET_TOKENS: u64 = 1200;
pub const QUALITY_ELEMENTS: [&str; 8] = [
    "role",
    "directive",
    "audience",
    "input",
    "output",
    "constraints",
    "gate",
    "example",
];
// ==================================================================

#[derive(Debug, Clone)]
pub struct PromptSpec {
    pub role: String,
    pub directive: String,
    pub audience: String,
    pub input: String,
    pub output: String,
    pub constraints: String,
    pub gate: String,
    pub example: String,
    pub context: String,
}

impl PromptSpec {
    pub fn coding(task: &str, input: &str, output: &str, gate: &str) -> PromptSpec {
        PromptSpec {
            role: "a senior Rust engineer".into(),
            directive: format!("Create {task}"),
            audience: "a beginner maintainer".into(),
            input: input.to_string(),
            output: output.to_string(),
            constraints: "Rust 2021, std-only, no crates, no unsafe/unwrap/panic \
in production code, least code, no duplicated logic, keep the project compiling"
                .into(),
            gate: gate.to_string(),
            example: "a generated coding prompt starts with You are and Create".into(),
            context: String::new(),
        }
    }

    fn fields(&self) -> [(&str, &str); 8] {
        [
            ("role", &self.role),
            ("directive", &self.directive),
            ("audience", &self.audience),
            ("input", &self.input),
            ("output", &self.output),
            ("constraints", &self.constraints),
            ("gate", &self.gate),
            ("example", &self.example),
        ]
    }

    pub fn validate(&self) -> Result<()> {
        for (name, value) in self.fields() {
            if value.trim().is_empty() {
                return Err(Error::Invalid(format!("prompt element missing: {name}")));
            }
        }
        Ok(())
    }

    pub fn build(&self) -> Result<String> {
        self.build_with_budget(DEFAULT_CONTEXT_BUDGET_TOKENS)
    }

    pub fn build_with_budget(&self, context_budget_tokens: u64) -> Result<String> {
        self.validate()?;
        let mut prompt = format!(
            "You are {}. {} for {}.\nINPUT: {}\nOUTPUT: {}\nConstraints: {}.\nGATE: {}\nExample: {}",
            self.role.trim(),
            self.directive.trim(),
            self.audience.trim(),
            self.input.trim(),
            self.output.trim(),
            self.constraints.trim(),
            self.gate.trim(),
            self.example.trim(),
        );
        if !self.context.trim().is_empty() {
            let compressed = compress(&self.context, context_budget_tokens);
            prompt.push_str("\nCONTEXT (compressed):\n");
            prompt.push_str(&compressed.text);
        }
        Ok(redact(&prompt))
    }

    pub fn estimated_tokens(&self) -> Result<u64> {
        Ok(estimate_tokens(&self.build()?))
    }
}

/// Which of the 8 quality elements a prompt text contains.
pub fn quality_elements_present(prompt: &str) -> Vec<&'static str> {
    let checks: [(&str, bool); 8] = [
        ("role", prompt.starts_with("You are ")),
        (
            "directive",
            prompt.contains(" Create ") || prompt.contains(". Create "),
        ),
        (
            "audience",
            prompt.contains("for a ") || prompt.contains("for an "),
        ),
        ("input", prompt.contains("\nINPUT: ")),
        ("output", prompt.contains("\nOUTPUT: ")),
        ("constraints", prompt.contains("\nConstraints: ")),
        ("gate", prompt.contains("\nGATE: ")),
        ("example", prompt.contains("\nExample: ")),
    ];
    checks
        .into_iter()
        .filter(|(_, present)| *present)
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_contains_all_8_quality_elements() {
        let spec = PromptSpec::coding(
            "src/prompt.rs building compressed prompts",
            "src/context.rs and src/compress.rs",
            "one complete src/prompt.rs, maximum 300 lines",
            "cargo test prompt succeeds",
        );
        let prompt = spec.build();
        assert!(prompt.is_ok());
        if let Ok(prompt) = prompt {
            assert!(prompt.starts_with("You are "));
            assert!(prompt.contains("Create "));
            assert_eq!(quality_elements_present(&prompt).len(), 8);
            assert_eq!(QUALITY_ELEMENTS.len(), 8);
        }
    }

    #[test]
    fn prompt_compresses_long_context_and_rejects_missing() {
        let mut spec = PromptSpec::coding("x", "in", "out", "gate");
        spec.context = (0..500)
            .map(|i| format!("repeated context line {i} with detail"))
            .collect::<Vec<_>>()
            .join("\n");
        let prompt = spec.build_with_budget(100);
        assert!(prompt.is_ok());
        if let Ok(prompt) = prompt {
            assert!(estimate_tokens(&prompt) < 400);
        }
        spec.example.clear();
        assert!(spec.build().is_err());
    }
}
