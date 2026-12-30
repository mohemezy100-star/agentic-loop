//! Execute exactly one validated plan step through a tool dispatcher.
//!
//! This module has no direct shell or filesystem access: it cannot
//! run commands or touch files itself. It validates the plan, checks
//! approval for high-risk steps, hands one [`ToolCall`] to the
//! dispatcher, and compresses whatever comes back. The dispatcher
//! (a later module) owns all real effects and their policy checks.

use crate::error::{Error, Result};
use crate::json::Value;
use crate::planner::{Plan, Risk};
use crate::tool_output::compress_log;
use crate::types::{ToolCall, ToolResult};

// ============================ SETTINGS ============================
// High-risk steps refuse to run without explicit approval.
pub const HIGH_RISK_NEEDS_APPROVAL: bool = true;
// ==================================================================

/// The only way the executor can affect the world. Implementations
/// run tools under policy; tests use a counting fake.
pub trait ToolDispatcher {
    fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult>;
}

/// What one executed step produced, ready for the observe phase.
#[derive(Debug, Clone)]
pub struct StepOutcome {
    pub step_index: usize,
    pub ok: bool,
    /// Tool output compressed to at most 120 lines.
    pub output: String,
    /// Paths the tool reported changing (write steps).
    pub changed_paths: Vec<String>,
    /// Unified diff lines only, when the tool produced a diff.
    pub diff: String,
    pub verification: String,
}

/// Execute step `index` of `plan` as tool `tool` with JSON `args`.
/// Exactly one dispatch happens, and only after validation passes.
pub fn execute_step(
    plan: &Plan,
    index: usize,
    tool: &str,
    args: Value,
    approved: bool,
    dispatcher: &mut dyn ToolDispatcher,
) -> Result<StepOutcome> {
    plan.validate()?;
    let step = plan
        .steps
        .get(index)
        .ok_or_else(|| Error::Invalid(format!("step index {index} out of range")))?;
    if HIGH_RISK_NEEDS_APPROVAL && step.risk == Risk::High && !approved {
        return Err(Error::Denied(format!(
            "step {} is high risk and needs approval",
            index + 1
        )));
    }
    let detail = crate::json::stringify(&args).unwrap_or_default();
    if crate::policy::classify(tool, &detail) == crate::policy::Decision::Deny {
        return Err(Error::Denied("policy: action denied".into()));
    }
    let call = ToolCall::new(&format!("step-{}", index + 1), tool, args)?;
    let result = dispatcher.dispatch(&call)?;
    if result.tool_call_id() != call.id() {
        return Err(Error::Invalid(
            "dispatcher returned result for a different tool call".into(),
        ));
    }
    let compressed = compress_log(result.output());
    Ok(StepOutcome {
        step_index: index,
        ok: result.ok(),
        changed_paths: extract_changed_paths(result.output()),
        diff: extract_diff(result.output()),
        output: compressed.text,
        verification: step.verification.clone(),
    })
}

/// Paths from `changed: <path>` lines and `+++ b/<path>` diff headers.
fn extract_changed_paths(output: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for line in output.lines() {
        let path = line
            .strip_prefix("changed: ")
            .or_else(|| line.strip_prefix("+++ b/"));
        if let Some(path) = path {
            let path = path.trim().to_string();
            if !path.is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// Unified diff lines only: headers, hunks, additions, removals.
fn extract_diff(output: &str) -> String {
    output
        .lines()
        .filter(|line| {
            line.starts_with("diff --git")
                || line.starts_with("--- ")
                || line.starts_with("+++ ")
                || line.starts_with("@@")
                || (line.starts_with('+') && !line.starts_with("+++"))
                || (line.starts_with('-') && !line.starts_with("---"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::template_plan;

    struct Fake {
        calls: usize,
        reply: String,
        ok: bool,
    }

    impl ToolDispatcher for Fake {
        fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult> {
            self.calls += 1;
            Ok(ToolResult::new(call, self.ok, &self.reply))
        }
    }

    fn args() -> Value {
        Value::Object(vec![("path".into(), Value::String("src/api.rs".into()))])
    }

    #[test]
    fn executes_exactly_one_step() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let mut fake = Fake {
                calls: 0,
                reply: "done".into(),
                ok: true,
            };
            let outcome = execute_step(&plan, 1, "write", args(), false, &mut fake);
            assert!(outcome.is_ok());
            assert_eq!(fake.calls, 1);
            if let Ok(outcome) = outcome {
                assert_eq!(outcome.step_index, 1);
                assert!(outcome.ok);
                assert_eq!(outcome.verification, "cargo test api passes");
            }
        }
    }

    #[test]
    fn high_risk_step_needs_approval() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let mut fake = Fake {
                calls: 0,
                reply: "audited".into(),
                ok: true,
            };
            // Step 5 is the high-risk security audit.
            let denied = execute_step(&plan, 4, "audit", args(), false, &mut fake);
            assert!(matches!(denied, Err(Error::Denied(_))));
            assert_eq!(fake.calls, 0);
            let allowed = execute_step(&plan, 4, "audit", args(), true, &mut fake);
            assert!(allowed.is_ok());
            assert_eq!(fake.calls, 1);
        }
    }

    #[test]
    fn write_step_returns_changed_paths_and_diff_only() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let reply = "lots of log noise\nchanged: src/api.rs\n\
                         diff --git a/src/api.rs b/src/api.rs\n\
                         --- a/src/api.rs\n+++ b/src/api.rs\n@@ -1 +1 @@\n-old\n+new\nmore noise";
            let mut fake = Fake {
                calls: 0,
                reply: reply.into(),
                ok: true,
            };
            let outcome = execute_step(&plan, 1, "write", args(), false, &mut fake);
            assert!(outcome.is_ok());
            if let Ok(outcome) = outcome {
                assert_eq!(outcome.changed_paths, vec!["src/api.rs".to_string()]);
                assert!(outcome.diff.contains("+new"));
                assert!(outcome.diff.contains("-old"));
                assert!(!outcome.diff.contains("noise"));
            }
        }
    }

    #[test]
    fn out_of_range_step_dispatches_nothing() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let mut fake = Fake {
                calls: 0,
                reply: String::new(),
                ok: true,
            };
            assert!(execute_step(&plan, 99, "write", args(), true, &mut fake).is_err());
            assert_eq!(fake.calls, 0);
        }
    }
}
