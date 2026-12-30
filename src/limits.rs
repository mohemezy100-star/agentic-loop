//! One place for every cap: request, file, tool, iteration,
//! time, and output. Wired across server, tools, and the loop
//! so a limit changed here changes everywhere. Every limit has
//! a named error: the 31st iteration stops with IterationLimit.

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
pub const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub const MAX_TOOL_CALLS: usize = 100;
pub const MAX_ITERATIONS: usize = 30;
pub const MAX_TIME_SECS: u64 = 120;
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
pub const MAX_WORKERS: usize = 32;
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitError {
    RequestLimit,
    FileLimit,
    ToolLimit,
    IterationLimit,
    TimeLimit,
    OutputLimit,
}

impl LimitError {
    pub fn name(&self) -> &'static str {
        match self {
            LimitError::RequestLimit => "RequestLimit",
            LimitError::FileLimit => "FileLimit",
            LimitError::ToolLimit => "ToolLimit",
            LimitError::IterationLimit => "IterationLimit",
            LimitError::TimeLimit => "TimeLimit",
            LimitError::OutputLimit => "OutputLimit",
        }
    }
    pub fn into_error(self, value: u64, cap: u64) -> Error {
        Error::Blocked(format!("{}: {value} exceeds cap {cap}", self.name()))
    }
}

fn check(error: LimitError, value: u64, cap: u64) -> Result<()> {
    if value > cap {
        Err(error.into_error(value, cap))
    } else {
        Ok(())
    }
}

pub fn check_request(bytes: usize) -> Result<()> {
    check(
        LimitError::RequestLimit,
        bytes as u64,
        MAX_REQUEST_BYTES as u64,
    )
}
pub fn check_file(bytes: u64) -> Result<()> {
    check(LimitError::FileLimit, bytes, MAX_FILE_BYTES)
}
pub fn check_tool_calls(calls: usize) -> Result<()> {
    check(LimitError::ToolLimit, calls as u64, MAX_TOOL_CALLS as u64)
}
pub fn check_iteration(iteration: usize) -> Result<()> {
    check(
        LimitError::IterationLimit,
        iteration as u64,
        MAX_ITERATIONS as u64,
    )
}
pub fn check_time(secs: u64) -> Result<()> {
    check(LimitError::TimeLimit, secs, MAX_TIME_SECS)
}
pub fn check_output(bytes: usize) -> Result<()> {
    check(
        LimitError::OutputLimit,
        bytes as u64,
        MAX_OUTPUT_BYTES as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_every_cap_has_named_error() {
        for (result, name) in [
            (check_request(MAX_REQUEST_BYTES + 1), "RequestLimit"),
            (check_file(MAX_FILE_BYTES + 1), "FileLimit"),
            (check_tool_calls(MAX_TOOL_CALLS + 1), "ToolLimit"),
            (check_iteration(31), "IterationLimit"),
            (check_time(MAX_TIME_SECS + 1), "TimeLimit"),
            (check_output(MAX_OUTPUT_BYTES + 1), "OutputLimit"),
        ] {
            let message = format!("{:?}", result.err());
            assert!(message.contains(name), "{name} missing in {message}");
        }
    }

    #[test]
    fn limits_at_cap_pass() {
        assert!(check_request(MAX_REQUEST_BYTES).is_ok());
        assert!(check_iteration(30).is_ok());
        assert!(check_time(MAX_TIME_SECS).is_ok());
    }
}
