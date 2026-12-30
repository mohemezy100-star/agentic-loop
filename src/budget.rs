//! Token, cost, time, and step budget with hard stop limits.
//!
//! At 90% of any limit the mode becomes [`Mode::SummaryOnly`]: the loop
//! should stop starting new work and only summarize. At 100% charging
//! more usage is an error ([`Mode::Stopped`]) — a hard stop, not advice.

use std::time::Instant;

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Estimated characters per token for English/code text (bytes/4 rule).
pub const CHARS_PER_TOKEN: u64 = 4;
// Default price: micro-dollars per 1,000 tokens (1_000_000 = $1).
// Providers override these rates; defaults are a mid-range estimate.
pub const INPUT_MICROS_PER_1K: u64 = 3_000;
pub const OUTPUT_MICROS_PER_1K: u64 = 15_000;
// Fraction of any limit that switches the loop to summary-only mode.
pub const SUMMARY_AT_PERCENT: u64 = 90;
// ==================================================================
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    chars.div_ceil(CHARS_PER_TOKEN)
}
pub fn estimate_cost_micros(input_tokens: u64, output_tokens: u64) -> u64 {
    (input_tokens * INPUT_MICROS_PER_1K + output_tokens * OUTPUT_MICROS_PER_1K) / 1_000
}
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub tokens: u64,
    pub cost_micros: u64,
    pub seconds: u64,
    pub steps: u32,
}
impl Default for Limits {
    fn default() -> Limits {
        Limits {
            tokens: 200_000,
            cost_micros: 5_000_000, // $5
            seconds: 3_600,
            steps: 80,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    SummaryOnly,
    Stopped,
}
#[derive(Debug)]
pub struct Budget {
    limits: Limits,
    tokens: u64,
    cost_micros: u64,
    steps: u32,
    started: Instant,
}
#[rustfmt::skip]
impl Budget {
    pub fn new(limits: Limits) -> Budget {
        Budget {
            limits,
            tokens: 0,
            cost_micros: 0,
            steps: 0,
            started: Instant::now(),
        }
    }

    /// Record one step's usage. Errors when a hard limit is reached,
    /// so the caller must stop instead of silently overspending.
    pub fn charge(&mut self, input_tokens: u64, output_tokens: u64) -> Result<Mode> {
        self.tokens += input_tokens + output_tokens;
        self.cost_micros += estimate_cost_micros(input_tokens, output_tokens);
        self.steps += 1;
        match self.mode() {
            Mode::Stopped => Err(Error::Blocked(format!(
                "budget hard stop: {}% used",
                self.percent_used()
            ))),
            mode => Ok(mode),
        }
    }

    /// Worst-case usage across all limited dimensions, as a percent.
    pub fn percent_used(&self) -> u64 {
        let mut worst = 0;
        for (used, limit) in [
            (self.tokens, self.limits.tokens),
            (self.cost_micros, self.limits.cost_micros),
            (self.elapsed_seconds(), self.limits.seconds),
            (u64::from(self.steps), u64::from(self.limits.steps)),
        ] {
            if let Some(percent) = (used * 100).checked_div(limit) {
                worst = worst.max(percent);
            }
        }
        worst
    }

    pub fn mode(&self) -> Mode {
        match self.percent_used() {
            100.. => Mode::Stopped,
            p if p >= SUMMARY_AT_PERCENT => Mode::SummaryOnly,
            _ => Mode::Normal,
        }
    }

    pub fn elapsed_seconds(&self) -> u64 { self.started.elapsed().as_secs() }
    pub fn remaining_tokens(&self) -> u64 { self.limits.tokens.saturating_sub(self.tokens) }
    pub fn remaining_steps(&self) -> u32 { self.limits.steps.saturating_sub(self.steps) }
    pub fn remaining_seconds(&self) -> u64 { self.limits.seconds.saturating_sub(self.elapsed_seconds()) }

    /// Estimated seconds for the remaining steps at the current pace.
    pub fn estimated_seconds_left(&self) -> u64 {
        if self.steps == 0 {
            return 0;
        }
        self.elapsed_seconds() * u64::from(self.remaining_steps()) / u64::from(self.steps)
    }
    pub fn tokens_used(&self) -> u64 { self.tokens }
    pub fn cost_micros_used(&self) -> u64 { self.cost_micros }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(tokens: u64) -> Budget {
        Budget::new(Limits {
            tokens,
            cost_micros: 0,
            seconds: 0,
            steps: 0,
        })
    }

    #[test]
    fn estimates_are_sane() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_cost_micros(1_000, 1_000), 18_000);
    }

    #[test]
    fn at_90_percent_switches_to_summary_only() {
        let mut budget = budget(1_000);
        assert_eq!(budget.charge(800, 0).ok(), Some(Mode::Normal));
        assert_eq!(budget.charge(100, 0).ok(), Some(Mode::SummaryOnly));
        assert_eq!(budget.percent_used(), 90);
        assert_eq!(budget.remaining_tokens(), 100);
    }

    #[test]
    fn at_100_percent_hard_stops() {
        let mut budget = budget(1_000);
        assert!(budget.charge(900, 0).is_ok());
        assert!(budget.charge(100, 0).is_err());
        assert_eq!(budget.mode(), Mode::Stopped);
        assert_eq!(budget.remaining_tokens(), 0);
    }

    #[test]
    fn step_limit_also_hard_stops() {
        let mut budget = Budget::new(Limits {
            tokens: 0,
            cost_micros: 0,
            seconds: 0,
            steps: 2,
        });
        assert!(budget.charge(1, 1).is_ok());
        assert!(budget.charge(1, 1).is_err());
        assert_eq!(budget.remaining_steps(), 0);
    }
}
