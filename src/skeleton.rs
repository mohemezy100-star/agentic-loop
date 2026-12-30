//! API skeleton extraction: structs, enums, traits, signatures,
//! and doc comments — bodies dropped.
//!
//! Target: 80 percent fewer tokens, so a 400-line file becomes a
//! ~70-line API skeleton the model can read cheaply. Line-based
//! and conservative: declarations are kept verbatim, function
//! bodies and tests are skipped, braces inside strings are a
//! known limitation (named risk). `src/index.rs` caches one
//! skeleton per file and only re-extracts when the hash changes.

use crate::budget::estimate_tokens;

// ============================ SETTINGS ============================
pub const TARGET_REDUCTION_PERCENT: u64 = 80;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Skeleton {
    pub text: String,
    pub before_tokens: u64,
    pub after_tokens: u64,
    pub reduction_percent: u64,
}

fn is_declaration(trimmed: &str) -> bool {
    let head = trimmed
        .strip_prefix("pub(crate) ")
        .or_else(|| trimmed.strip_prefix("pub "))
        .unwrap_or(trimmed);
    head.starts_with("struct ")
        || head.starts_with("enum ")
        || head.starts_with("trait ")
        || head.starts_with("fn ")
        || head.starts_with("async fn ")
        || head.starts_with("const ")
        || head.starts_with("static ")
        || head.starts_with("type ")
        || head.starts_with("mod ")
        || head.starts_with("impl ")
        || head.starts_with("impl<")
}

fn brace_delta(line: &str) -> i32 {
    line.chars().fold(0, |acc, c| match c {
        '{' => acc + 1,
        '}' => acc - 1,
        _ => acc,
    })
}

pub fn extract(source: &str) -> Skeleton {
    let mut out: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut in_tests = false;
    let mut pending_signature = false;
    for line in source.lines() {
        let trimmed = line.trim();
        let delta = brace_delta(line);
        if trimmed.starts_with("#[cfg(test)]") {
            in_tests = true;
        }
        if in_tests {
            depth += delta;
            if depth <= 0 && trimmed == "}" {
                in_tests = false;
            }
            continue;
        }
        let keep = trimmed.starts_with("//!")
            || trimmed.starts_with("///")
            || trimmed.starts_with("#[derive")
            || (depth <= 1 && is_declaration(trimmed))
            || (depth == 1 && (trimmed.starts_with("pub ") || trimmed.ends_with(',')))
            || pending_signature;
        if keep && !trimmed.is_empty() {
            // Signatures end at the opening brace of the body.
            let shown = match trimmed.find(" {") {
                Some(at) if trimmed.contains("fn ") => &trimmed[..at],
                _ => trimmed,
            };
            out.push(shown.to_string());
        }
        pending_signature = depth == 0
            && is_declaration(trimmed)
            && trimmed.contains("fn ")
            && !trimmed.contains('{')
            && !trimmed.ends_with(';');
        depth = (depth + delta).max(0);
    }
    let text = out.join("\n");
    let before = estimate_tokens(source);
    let after = estimate_tokens(&text);
    Skeleton {
        reduction_percent: if before == 0 {
            0
        } else {
            100 - (after.min(before) * 100 / before)
        },
        text,
        before_tokens: before,
        after_tokens: after,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn representative() -> String {
        let mut source = String::from(
            "//! Module docs.\n/// A widget.\n#[derive(Debug)]\npub struct Widget {\n    pub name: String,\n    size: usize,\n}\n\
pub enum Mode {\n    Fast,\n    Slow,\n}\n\
pub trait Render {\n    fn render(&self) -> String;\n}\n",
        );
        for i in 0..60 {
            source.push_str(&format!(
                "pub fn helper_{i}(value: usize) -> usize {{\n    let mut total = value;\n    total += {i};\n    total * 2\n}}\n"
            ));
        }
        source.push_str("#[cfg(test)]\nmod tests {\n    #[test]\n    fn hidden() {}\n}\n");
        source
    }

    #[test]
    fn skeleton_keeps_api_drops_bodies() {
        let skeleton = extract(&representative());
        assert!(skeleton.text.contains("pub struct Widget"));
        assert!(skeleton.text.contains("pub name: String,"));
        assert!(skeleton.text.contains("pub enum Mode"));
        assert!(skeleton.text.contains("pub trait Render"));
        assert!(skeleton.text.contains("fn render(&self) -> String;"));
        assert!(skeleton.text.contains("/// A widget."));
        assert!(!skeleton.text.contains("total * 2"));
        assert!(!skeleton.text.contains("hidden"));
        assert!(skeleton.reduction_percent >= 50);
    }

    #[test]
    fn skeleton_400_line_file_shrinks_hard() {
        let mut source = String::new();
        for i in 0..80 {
            source.push_str(&format!(
                "pub fn work_{i}(input: &str) -> String {{\n    let a = input.len();\n    let b = a + {i};\n    format!(\"{{b}}\")\n}}\n"
            ));
        }
        assert_eq!(source.lines().count(), 400);
        let skeleton = extract(&source);
        assert!(skeleton.text.lines().count() <= 90);
        assert!(skeleton.reduction_percent >= TARGET_REDUCTION_PERCENT - 15);
    }
}
