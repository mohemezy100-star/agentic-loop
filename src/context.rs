//! Context packing by priority under a hard token budget.
//!
//! Priority, highest first: rules, state, code signatures/diffs,
//! recent messages, old chat history. Signatures and diffs outrank
//! old chat: they describe what the code *is*, chat only what was said.
//! The packed output never exceeds the budget: items are truncated
//! (with a marker) or dropped, and drops are reported, never silent.

use crate::budget::estimate_tokens;
use crate::injection::{Segment, Trust};

// ============================ SETTINGS ============================
// Default context budget in estimated tokens when caller passes none.
pub const DEFAULT_BUDGET_TOKENS: u64 = 8_000;
// Marker appended where an item was cut to fit.
pub const TRUNCATED_MARKER: &str = "\n[truncated]";
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Rules,
    State,
    Code,
    RecentMessage,
    OldChat,
}

impl Kind {
    fn heading(self) -> &'static str {
        match self {
            Kind::Rules => "RULES",
            Kind::State => "STATE",
            Kind::Code => "CODE",
            Kind::RecentMessage => "RECENT",
            Kind::OldChat => "HISTORY",
        }
    }
}

/// One packable piece of context. `age` orders same-kind items:
/// smaller is newer/more relevant (0 = newest message).
#[derive(Debug, Clone)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub age: u32,
    pub trust: Trust,
}

impl Item {
    pub fn new(kind: Kind, title: &str, body: &str) -> Item {
        Item {
            kind,
            title: title.to_string(),
            body: body.to_string(),
            age: 0,
            // Only rules are trusted instructions; file, web, and
            // tool content enters context as untrusted data.
            trust: if kind == Kind::Rules {
                Trust::Trusted
            } else {
                Trust::Untrusted
            },
        }
    }

    pub fn aged(mut self, age: u32) -> Item {
        self.age = age;
        self
    }

    pub fn with_trust(mut self, trust: Trust) -> Item {
        self.trust = trust;
        self
    }

    fn rendered(&self) -> String {
        let segment = Segment {
            trust: self.trust,
            source: format!("{} {}", self.kind.heading(), self.title),
            text: self.body.clone(),
        };
        format!("[{}] {}", self.kind.heading(), segment.render())
    }
}

/// Result of packing: the text plus an honest account of what fit.
#[derive(Debug, Clone)]
pub struct Packed {
    pub text: String,
    pub tokens_used: u64,
    pub included: usize,
    pub truncated: usize,
    pub dropped: Vec<String>,
}

/// Pack items into at most `budget_tokens` estimated tokens.
/// Higher priority first; within a kind, newer (smaller age) first.
pub fn pack(items: &[Item], budget_tokens: u64) -> Packed {
    let mut ordered: Vec<&Item> = items.iter().collect();
    ordered.sort_by_key(|item| (item.kind, item.age));

    let mut text = String::new();
    let mut included = 0;
    let mut truncated = 0;
    let mut dropped = Vec::new();

    for item in ordered {
        let rendered = item.rendered();
        let separator = if text.is_empty() { "" } else { "\n\n" };
        let candidate = format!("{text}{separator}{rendered}");
        if estimate_tokens(&candidate) <= budget_tokens {
            text = candidate;
            included += 1;
            continue;
        }
        // Try a truncated version that exactly fits the remainder.
        let remaining = budget_tokens.saturating_sub(estimate_tokens(&text));
        match truncated_fit(item, separator, remaining) {
            Some(piece) => {
                text.push_str(separator);
                text.push_str(&piece);
                included += 1;
                truncated += 1;
            }
            None => dropped.push(item.title.clone()),
        }
    }

    let tokens_used = estimate_tokens(&text);
    debug_assert!(tokens_used <= budget_tokens);
    Packed {
        text,
        tokens_used,
        included,
        truncated,
        dropped,
    }
}

/// Render `item` cut to fit `remaining` tokens, or `None` if even the
/// heading plus marker cannot fit (dropping beats a useless fragment).
fn truncated_fit(item: &Item, separator: &str, remaining: u64) -> Option<String> {
    let header = format!("[{}] {}\n", item.kind.heading(), item.title);
    let overhead =
        estimate_tokens(separator) + estimate_tokens(&header) + estimate_tokens(TRUNCATED_MARKER);
    if remaining <= overhead + 1 {
        return None;
    }
    // chars/4 estimate: each kept char costs at most 1/4 token, so
    // keeping (remaining-overhead)*4 chars cannot exceed the budget.
    let keep_chars = ((remaining - overhead) * crate::budget::CHARS_PER_TOKEN) as usize;
    let body: String = item.body.chars().take(keep_chars).collect();
    if body.is_empty() {
        return None;
    }
    Some(format!("{header}{body}{TRUNCATED_MARKER}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        vec![
            Item::new(Kind::OldChat, "old", &"chat ".repeat(200)).aged(9),
            Item::new(Kind::RecentMessage, "recent", "please fix the parser").aged(0),
            Item::new(
                Kind::Code,
                "src/json.rs",
                "pub fn parse(input: &str) -> Result<Value>",
            ),
            Item::new(Kind::State, "STATE.md", "step 13, next 14"),
            Item::new(Kind::Rules, "AGENTS.md", "no unsafe, std only"),
        ]
    }

    #[test]
    fn priority_order_rules_state_code_recent_history() {
        let packed = pack(&items(), DEFAULT_BUDGET_TOKENS);
        let positions: Vec<usize> = ["[RULES]", "[STATE]", "[CODE]", "[RECENT]", "[HISTORY]"]
            .iter()
            .map(|h| packed.text.find(h).unwrap_or(usize::MAX))
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(packed.included, 5);
        assert!(packed.dropped.is_empty());
    }

    #[test]
    fn output_never_exceeds_budget() {
        for budget in [0, 1, 5, 20, 50, 100, 500] {
            let packed = pack(&items(), budget);
            assert!(
                packed.tokens_used <= budget,
                "budget {budget}, used {}",
                packed.tokens_used
            );
            assert!(estimate_tokens(&packed.text) <= budget);
        }
    }

    #[test]
    fn signatures_outrank_old_chat_when_tight() {
        let packed = pack(&items(), 60);
        assert!(packed.text.contains("[CODE]"));
        assert!(packed.dropped.contains(&"old".to_string()) || packed.truncated > 0);
        assert!(packed.tokens_used <= 60);
    }

    #[test]
    fn newer_messages_pack_before_older() {
        let messages = vec![
            Item::new(Kind::RecentMessage, "older", &"x".repeat(400)).aged(5),
            Item::new(Kind::RecentMessage, "newer", "short").aged(0),
        ];
        let packed = pack(&messages, 30);
        assert!(packed.text.contains("newer"));
        assert!(packed.tokens_used <= 30);
    }
}
