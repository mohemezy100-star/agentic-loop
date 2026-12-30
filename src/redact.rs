//! Masking keys, tokens, passwords, and authorization headers.
//!
//! One redactor wired into logs, memory, prompts, and the API,
//! so a secret masked in one surface is masked in all of them.
//! Bearer token text becomes `Bearer <redacted>`.

use crate::error::redact as base_redact;

// ============================ SETTINGS ============================
pub const MASK: &str = "<redacted>";
pub const HEADER_NAMES: [&str; 5] = [
    "authorization",
    "x-api-key",
    "api-key",
    "cookie",
    "set-cookie",
];
// ==================================================================

pub fn redact(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        out.push_str(&redact_line(line));
        out.push('\n');
    }
    if text.ends_with('\n') || out.is_empty() {
        out
    } else {
        out.trim_end_matches('\n').to_string()
    }
}

fn redact_line(line: &str) -> String {
    let lower = line.to_lowercase();
    for header in HEADER_NAMES {
        if lower.trim_start().starts_with(header) {
            if let Some(colon) = line.find(':') {
                let value = line[colon + 1..].trim();
                if value.to_lowercase().starts_with("bearer") {
                    return format!("{}: Bearer {MASK}", &line[..colon]);
                }
                return format!("{}: {MASK}", &line[..colon]);
            }
        }
    }
    base_redact(line)
}

pub fn contains_secret(text: &str) -> bool {
    redact(text) != text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Event;
    use crate::memory::Memory;
    use crate::prompt::PromptSpec;

    #[test]
    fn redact_bearer_and_headers() {
        assert_eq!(redact("Bearer abc123token"), "Bearer <redacted>");
        assert_eq!(
            redact("Authorization: Bearer abc123token"),
            "Authorization: Bearer <redacted>"
        );
        assert_eq!(redact("x-api-key: sk-secretvalue"), "x-api-key: <redacted>");
        assert!(!redact("password=hunter2").contains("hunter2"));
    }

    #[test]
    fn redact_across_logs_memory_prompts_api() {
        // Logs.
        let line = Event::new(1, 1, "tool", 0, 0, true)
            .msg("Authorization: Bearer abc123token")
            .format();
        assert!(!line.contains("abc123token"));
        // Memory refuses secret-bearing text.
        let dir = std::env::temp_dir().join("agentic-redact-test");
        let _ = std::fs::create_dir_all(&dir);
        let memory = Memory::new(&dir.join("memory.jsonl"));
        assert!(memory.store("api_key=sk-secretvalue", &[]).is_err());
        // Prompts are redacted before building.
        let spec = PromptSpec::coding(
            "fix auth",
            "Authorization: Bearer abc123token",
            "patch",
            "cargo test",
        );
        let built = spec.build();
        assert!(built
            .map(|text| !text.contains("abc123token"))
            .unwrap_or(false));
        // API error envelope uses the same redactor (wired in api.rs).
        assert!(contains_secret("token=abc123"));
        assert!(!contains_secret("plain status ok"));
    }
}
