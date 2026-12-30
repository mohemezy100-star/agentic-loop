//! Structured one-line log events: `key=value` pairs, grep-friendly,
//! at most 240 characters, secrets redacted before anything is printed.
//!
//! Example: `run=42 step=3 tool=read tokens=180 ms=12 ok=1`
//!
//! Beginner notes:
//! - Build an [`Event`], call [`Event::emit`] (stderr) or
//!   [`Event::format`] (string, for tests and the audit log).
//! - The 240-character cap is enforced in `format`, never by callers.

use std::time::{SystemTime, UNIX_EPOCH};

/// Hard cap for one event line, in characters.
pub const MAX_EVENT_CHARS: usize = 240;

/// One structured event. `msg` is optional free text; it is redacted,
/// flattened to one line, and truncated to fit the cap.
#[derive(Debug, Clone)]
pub struct Event {
    /// Run identifier, shared by every event in one task run.
    pub run: u64,
    /// Loop step number within the run.
    pub step: u32,
    /// Tool or phase name, e.g. `read`, `plan`, `verify`.
    pub tool: String,
    /// Estimated tokens spent on this step.
    pub tokens: u64,
    /// Latency of this step in milliseconds.
    pub ms: u64,
    /// Status: true = success, false = failure.
    pub ok: bool,
    /// Optional short note; empty means omitted.
    pub msg: String,
}

impl Event {
    /// New event with no message; chain [`Event::msg`] to add one.
    pub fn new(run: u64, step: u32, tool: &str, tokens: u64, ms: u64, ok: bool) -> Event {
        Event {
            run,
            step,
            tool: tool.to_string(),
            tokens,
            ms,
            ok,
            msg: String::new(),
        }
    }

    /// Attach a short note (redacted and truncated at format time).
    pub fn msg(mut self, msg: &str) -> Event {
        self.msg = msg.to_string();
        self
    }

    /// Render the one-line event, guaranteed <= 240 characters.
    pub fn format(&self) -> String {
        let mut line = format!(
            "run={} step={} tool={} tokens={} ms={} ok={}",
            self.run,
            self.step,
            clean(&self.tool),
            self.tokens,
            self.ms,
            u8::from(self.ok),
        );
        if !self.msg.trim().is_empty() {
            line.push_str(" msg=");
            line.push_str(&clean(&crate::redact::redact(&self.msg)));
        }
        truncate_chars(&line, MAX_EVENT_CHARS)
    }

    /// Print the event to stderr (stdout stays for user output).
    pub fn emit(&self) {
        eprintln!("{}", self.format());
    }
}

/// Fresh run ID from clock + process, unique enough for local runs.
pub fn new_run_id() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos ^ u64::from(std::process::id())
}

/// Flatten text to one `key=value`-safe token: whitespace and `=`
/// become `_`, so a value can never break the line structure.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_whitespace() || c == '=' {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Cut to at most `max` characters, marking truncation with `~`.
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('~');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_event_matches_spec_shape() {
        let line = Event::new(42, 3, "read", 180, 12, true).format();
        assert_eq!(line, "run=42 step=3 tool=read tokens=180 ms=12 ok=1");
    }

    #[test]
    fn long_event_is_capped_at_240_chars() {
        let long = "x".repeat(1000);
        let line = Event::new(1, 1, "plan", 0, 0, false).msg(&long).format();
        assert!(line.chars().count() <= MAX_EVENT_CHARS);
        assert!(line.ends_with('~'));
        assert!(line.contains("ok=0"));
    }

    #[test]
    fn message_is_redacted_and_flattened() {
        let line = Event::new(7, 2, "provider", 10, 5, false)
            .msg("failed api_key=s3cr3t-value\nsecond line")
            .format();
        assert!(!line.contains("s3cr3t-value"));
        assert!(!line.contains('\n'));
        assert!(line.contains("<redacted>"));
    }

    #[test]
    fn run_ids_are_nonzero() {
        assert_ne!(new_run_id(), 0);
    }
}
