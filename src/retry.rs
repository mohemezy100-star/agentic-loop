//! Bounded retries: exponential backoff, jitter, total timeout, and
//! a circuit breaker.
//!
//! HTTP 429 retries 3 times while HTTP 401 stops immediately: auth
//! errors are never retried, because a wrong key stays wrong and
//! hammering it can lock the account.

use std::time::{Duration, Instant};

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
pub const MAX_RETRIES: u32 = 3;
pub const BASE_DELAY_MS: u64 = 200;
pub const MAX_DELAY_MS: u64 = 5_000;
pub const TOTAL_TIMEOUT_SECS: u64 = 60;
// Consecutive failures that open the circuit, and cooldown.
pub const BREAKER_THRESHOLD: u32 = 5;
pub const BREAKER_COOLDOWN_SECS: u64 = 30;
// ==================================================================

/// Is this error worth retrying? Auth/denied/invalid: never.
pub fn retryable(error: &Error) -> bool {
    match error {
        Error::Timeout(_) => true,
        Error::Provider { message, .. } => {
            message.contains("429")
                || message.contains("500")
                || message.contains("502")
                || message.contains("503")
                || message.contains("504")
        }
        Error::Io(_) => true,
        _ => false,
    }
}

/// Backoff for retry `attempt` (0-based): base * 2^attempt, capped,
/// plus deterministic jitter from `seed` (0..=base/2).
pub fn backoff(attempt: u32, seed: u64) -> Duration {
    let exponential = BASE_DELAY_MS.saturating_mul(1u64 << attempt.min(10));
    let capped = exponential.min(MAX_DELAY_MS);
    let jitter = if BASE_DELAY_MS == 0 {
        0
    } else {
        seed.wrapping_mul(2_654_435_761) % (BASE_DELAY_MS / 2 + 1)
    };
    Duration::from_millis(capped + jitter)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Circuit {
    Closed,
    Open,
    HalfOpen,
}

#[derive(Debug, Default)]
pub struct Breaker {
    failures: u32,
    opened_at: Option<Instant>,
}

impl Breaker {
    pub fn new() -> Self {
        Self {
            failures: 0,
            opened_at: None,
        }
    }

    pub fn state(&self) -> Circuit {
        match self.opened_at {
            None => Circuit::Closed,
            Some(opened) if opened.elapsed() >= Duration::from_secs(BREAKER_COOLDOWN_SECS) => {
                Circuit::HalfOpen
            }
            Some(_) => Circuit::Open,
        }
    }

    pub fn record_success(&mut self) {
        self.failures = 0;
        self.opened_at = None;
    }

    pub fn record_failure(&mut self) {
        self.failures += 1;
        if self.failures >= BREAKER_THRESHOLD {
            self.opened_at = Some(Instant::now());
        }
    }
}

/// Run `operation`, retrying retryable failures with backoff, inside
/// the total timeout and the circuit breaker. `sleep` is injectable
/// so tests never actually wait.
pub fn run<T, F, S>(breaker: &mut Breaker, seed: u64, mut operation: F, mut sleep: S) -> Result<T>
where
    F: FnMut() -> Result<T>,
    S: FnMut(Duration),
{
    if breaker.state() == Circuit::Open {
        return Err(Error::Blocked("circuit breaker is open".into()));
    }
    let started = Instant::now();
    let mut attempt = 0;
    loop {
        match operation() {
            Ok(value) => {
                breaker.record_success();
                return Ok(value);
            }
            Err(error) => {
                breaker.record_failure();
                if !retryable(&error) || attempt >= MAX_RETRIES {
                    return Err(error);
                }
                if started.elapsed() >= Duration::from_secs(TOTAL_TIMEOUT_SECS) {
                    return Err(Error::Timeout("retry budget exhausted".into()));
                }
                sleep(backoff(attempt, seed.wrapping_add(u64::from(attempt))));
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn http_429_retries_three_times_then_succeeds() {
        let calls = Cell::new(0);
        let mut breaker = Breaker::new();
        let result = run(
            &mut breaker,
            42,
            || {
                calls.set(calls.get() + 1);
                if calls.get() <= 3 {
                    Err(Error::from_http_status("deepseek", 429))
                } else {
                    Ok("done")
                }
            },
            |_| {},
        );
        assert!(matches!(result, Ok("done")));
        assert_eq!(calls.get(), 4); // 1 try + 3 retries
    }

    #[test]
    fn auth_errors_are_never_retried() {
        let calls = Cell::new(0);
        let mut breaker = Breaker::new();
        let result: Result<()> = run(
            &mut breaker,
            1,
            || {
                calls.set(calls.get() + 1);
                Err(Error::from_http_status("deepseek", 401))
            },
            |_| {},
        );
        assert!(matches!(result, Err(Error::Auth(_))));
        assert_eq!(calls.get(), 1);
        assert!(!retryable(&Error::Auth("no".into())));
    }

    #[test]
    fn backoff_is_bounded_with_jitter() {
        for attempt in 0..8 {
            let delay = backoff(attempt, 7).as_millis() as u64;
            assert!(delay <= MAX_DELAY_MS + BASE_DELAY_MS / 2);
            assert!(delay >= BASE_DELAY_MS.min(MAX_DELAY_MS));
        }
        assert!(backoff(3, 7) > backoff(0, 7));
    }

    #[test]
    fn circuit_breaker_opens_after_threshold() {
        let mut breaker = Breaker::new();
        for _ in 0..BREAKER_THRESHOLD {
            breaker.record_failure();
        }
        assert_eq!(breaker.state(), Circuit::Open);
        let blocked: Result<()> = run(&mut breaker, 1, || Ok(()), |_| {});
        assert!(matches!(blocked, Err(Error::Blocked(_))));
        breaker.record_success();
        assert_eq!(breaker.state(), Circuit::Closed);
    }
}
