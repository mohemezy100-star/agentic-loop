//! Route each task to a model by task, cost, latency, context size,
//! and failure history. Deterministic, with logged reasons.
//!
//! Same inputs always pick the same model: ties break by name, never
//! by hash order or time. Compression uses the cheapest model;
//! security review uses the strongest. Every decision carries a
//! human-readable reason for the log.

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Failures at or above this count sideline a model (fallback).
pub const MAX_FAILURES: u32 = 3;
// Minimum strength (0-100) for security review.
pub const SECURITY_MIN_STRENGTH: u32 = 80;
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Compression,
    Chat,
    Code,
    SecurityReview,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub name: String,
    /// Micro-dollars per 1k tokens, input+output blended.
    pub cost_micros_per_1k: u64,
    pub latency_ms: u64,
    pub context_tokens: u64,
    /// Capability score 0-100, maintainer-assigned.
    pub strength: u32,
    pub failures: u32,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub model: String,
    pub reason: String,
}

/// Pick a model for `task` needing `needed_context` tokens.
/// `budget_percent_used` at 90+ forces the cheapest eligible model.
pub fn route(
    task: Task,
    candidates: &[Candidate],
    needed_context: u64,
    budget_percent_used: u64,
) -> Result<Route> {
    let mut eligible: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| {
            candidate.available
                && candidate.failures < MAX_FAILURES
                && candidate.context_tokens >= needed_context
        })
        .collect();
    if task == Task::SecurityReview {
        eligible.retain(|candidate| candidate.strength >= SECURITY_MIN_STRENGTH);
    }
    if eligible.is_empty() {
        return Err(Error::Blocked(
            "no eligible model for task/context/failure limits".into(),
        ));
    }
    // Deterministic order before any scoring: name ascending.
    eligible.sort_by(|a, b| a.name.cmp(&b.name));
    let cheapest = budget_percent_used >= 90 || task == Task::Compression;
    let picked = if cheapest {
        eligible
            .iter()
            .min_by_key(|candidate| (candidate.cost_micros_per_1k, candidate.latency_ms))
    } else if task == Task::SecurityReview {
        eligible.iter().max_by_key(|candidate| candidate.strength)
    } else {
        // Balanced: strength per cost, latency as tiebreak.
        eligible.iter().max_by_key(|candidate| {
            let value =
                u64::from(candidate.strength) * 1_000_000 / candidate.cost_micros_per_1k.max(1);
            (value, u64::MAX - candidate.latency_ms)
        })
    };
    let picked = match picked {
        Some(candidate) => *candidate,
        None => return Err(Error::Blocked("no eligible model".into())),
    };
    let reason = format!(
        "task={task:?} model={} cost={}/1k latency={}ms context={} strength={} failures={} budget={}%",
        picked.name,
        picked.cost_micros_per_1k,
        picked.latency_ms,
        picked.context_tokens,
        picked.strength,
        picked.failures,
        budget_percent_used
    );
    Ok(Route {
        model: picked.name.clone(),
        reason,
    })
}

/// Default candidate table for the built-in providers.
pub fn default_candidates() -> Vec<Candidate> {
    vec![
        Candidate {
            name: "ollama".into(),
            cost_micros_per_1k: 0,
            latency_ms: 800,
            context_tokens: 32_000,
            strength: 55,
            failures: 0,
            available: true,
        },
        Candidate {
            name: "deepseek".into(),
            cost_micros_per_1k: 1_000,
            latency_ms: 1_200,
            context_tokens: 128_000,
            strength: 78,
            failures: 0,
            available: true,
        },
        Candidate {
            name: "anthropic".into(),
            cost_micros_per_1k: 15_000,
            latency_ms: 1_500,
            context_tokens: 200_000,
            strength: 95,
            failures: 0,
            available: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_uses_cheapest() {
        let chosen = route(Task::Compression, &default_candidates(), 1_000, 10);
        assert!(chosen.is_ok());
        if let Ok(route) = chosen {
            assert_eq!(route.model, "ollama");
            assert!(route.reason.contains("task=Compression"));
        }
    }

    #[test]
    fn security_review_uses_strongest() {
        let chosen = route(Task::SecurityReview, &default_candidates(), 1_000, 10);
        assert!(chosen.is_ok());
        if let Ok(route) = chosen {
            assert_eq!(route.model, "anthropic");
        }
    }

    #[test]
    fn fallback_skips_failed_and_small_context() {
        let mut candidates = default_candidates();
        candidates[0].failures = MAX_FAILURES;
        let chosen = route(Task::Compression, &candidates, 1_000, 10);
        assert!(chosen.is_ok());
        if let Ok(route) = chosen {
            assert_eq!(route.model, "deepseek");
        }
        // Only anthropic fits a 150k context.
        let big = route(Task::Chat, &default_candidates(), 150_000, 10);
        assert!(big.is_ok());
        if let Ok(big) = big {
            assert_eq!(big.model, "anthropic");
        }
        assert!(route(Task::Chat, &default_candidates(), 500_000, 10).is_err());
    }

    #[test]
    fn tight_budget_forces_cheapest_and_is_deterministic() {
        let first = route(Task::Code, &default_candidates(), 1_000, 95);
        let second = route(Task::Code, &default_candidates(), 1_000, 95);
        assert_eq!(first.as_ref().ok(), second.ok().as_ref());
        if let Ok(route) = first {
            assert_eq!(route.model, "ollama");
        }
    }
}
