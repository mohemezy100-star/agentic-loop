//! The agent loop: plan, act, observe, verify, reflect, compress,
//! repeat.
//!
//! Stops only on verified completion, budget exhaustion, denied
//! approval, cancellation, a critic stop, or the iteration cap.
//! Budget and cancellation are checked every iteration, before any
//! tool runs. A step advances only when the verifier passes it from
//! recorded evidence; otherwise the loop reflects and retries the
//! same step, bounded by the critic and the cap.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::budget::{estimate_tokens, Budget, Mode};
use crate::compress::compress;
use crate::critic::{action_hash, critique, ActionRecord, Decision};
use crate::error::Error;
use crate::executor::{execute_step, ToolDispatcher};
use crate::json::Value;
use crate::planner::Plan;
use crate::project_gen::{plan as blueprint_plan, Blueprint};
use crate::verifier::verify_step;

// ============================ SETTINGS ============================
// Hard cap on loop iterations, whatever the plan size.
pub const MAX_ITERATIONS: usize = crate::limits::MAX_ITERATIONS;
// Tokens kept when compressing the running log each iteration.
pub const LOG_BUDGET_TOKENS: u64 = 500;
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    VerifiedComplete,
    BudgetExhausted,
    DeniedApproval,
    Cancelled,
    CriticStop,
    MaxIterations,
}

#[derive(Debug, Clone)]
pub struct LoopReport {
    pub stop: StopReason,
    pub iterations: usize,
    pub steps_verified: usize,
    /// Compressed running log: decisions and evidence, not raw noise.
    pub summary: String,
}

/// Generate a project from a blueprint through the loop:
/// blueprint files become ordered plan steps (see project_gen).
pub fn run_blueprint(
    blueprint: &Blueprint,
    dispatcher: &mut dyn ToolDispatcher,
    budget: &mut Budget,
    cancel: &AtomicBool,
    approved: bool,
) -> Result<LoopReport, Error> {
    let plan = blueprint_plan(blueprint)?;
    Ok(run(&plan, dispatcher, budget, cancel, approved))
}

/// Run `plan` to verified completion or a named stop.
/// `approved` covers high-risk steps; without it they deny and stop.
pub fn run(
    plan: &Plan,
    dispatcher: &mut dyn ToolDispatcher,
    budget: &mut Budget,
    cancel: &AtomicBool,
    approved: bool,
) -> LoopReport {
    let mut history: Vec<ActionRecord> = Vec::new();
    let mut log = format!("goal: {}\n", plan.goal);
    let mut index = 0;
    let mut iterations = 0;
    let stop = loop {
        if index >= plan.steps.len() {
            break StopReason::VerifiedComplete;
        }
        if iterations >= MAX_ITERATIONS {
            break StopReason::MaxIterations;
        }
        // Cancellation and budget are checked every iteration.
        if cancel.load(Ordering::Relaxed) {
            break StopReason::Cancelled;
        }
        let step = &plan.steps[index];
        match budget.charge(estimate_tokens(&step.action), 0) {
            Ok(Mode::Stopped) | Err(_) => break StopReason::BudgetExhausted,
            Ok(_) => {}
        }
        // Reflect before acting: repeats, stalls, unsafe plans.
        match critique(&history, plan).decision {
            Decision::Stop => break StopReason::CriticStop,
            Decision::AskApproval if !approved => break StopReason::DeniedApproval,
            _ => {}
        }
        iterations += 1;
        let args = Value::Object(vec![
            ("action".into(), Value::String(step.action.clone())),
            (
                "files".into(),
                Value::Array(
                    step.files
                        .iter()
                        .map(|file| Value::String(file.clone()))
                        .collect(),
                ),
            ),
        ]);
        let outcome = execute_step(plan, index, "step", args, approved, dispatcher);
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(Error::Denied(_)) => break StopReason::DeniedApproval,
            Err(error) => {
                log.push_str(&format!("step {} error: {error}\n", index + 1));
                history.push(ActionRecord {
                    hash: action_hash(&step.action),
                    ok: false,
                    changed: false,
                });
                continue;
            }
        };
        // Observe, then verify from evidence only.
        history.push(ActionRecord {
            hash: action_hash(&step.action),
            ok: outcome.ok,
            changed: !outcome.changed_paths.is_empty(),
        });
        let files: Vec<&str> = step.files.iter().map(String::as_str).collect();
        let verdict = verify_step(&outcome, &files, exit_code(&outcome.output), &[]);
        if verdict.passed {
            log.push_str(&format!("step {} verified: {}\n", index + 1, step.action));
            index += 1;
        } else {
            // Reflect: name the failures, retry the same step.
            log.push_str(&format!(
                "step {} failed checks: {}\n",
                index + 1,
                verdict.failures().join(", ")
            ));
        }
        log = compress(&log, LOG_BUDGET_TOKENS).text;
    };
    LoopReport {
        stop,
        iterations,
        steps_verified: index,
        summary: compress(&log, LOG_BUDGET_TOKENS).text,
    }
}

/// Test evidence convention: tool output records `exit=<code>`.
fn exit_code(output: &str) -> Option<i32> {
    let start = output.find("exit=")? + "exit=".len();
    let digits: String = output[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '-')
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::Limits;
    use crate::error::Result;
    use crate::planner::template_plan;
    use crate::types::{ToolCall, ToolResult};

    struct Good;
    impl ToolDispatcher for Good {
        fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult> {
            let mut reply = String::from("exit=0\n");
            if let Some(Value::Array(files)) = call.args().get("files") {
                for file in files {
                    if let Some(path) = file.as_str() {
                        reply.push_str(&format!("changed: {path}\n+++ b/{path}\n+done\n"));
                    }
                }
            }
            Ok(ToolResult::new(call, true, &reply))
        }
    }

    struct Silent;
    impl ToolDispatcher for Silent {
        fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult> {
            Ok(ToolResult::new(call, true, "tests pass, trust me"))
        }
    }

    fn plan() -> Plan {
        match template_plan("add login") {
            Ok(plan) => plan,
            Err(_) => Plan {
                goal: "x".into(),
                steps: Vec::new(),
            },
        }
    }

    #[test]
    fn verified_completion_stops_loop() {
        let mut budget = Budget::new(Limits::default());
        let report = run(
            &plan(),
            &mut Good,
            &mut budget,
            &AtomicBool::new(false),
            true,
        );
        assert_eq!(report.stop, StopReason::VerifiedComplete);
        assert_eq!(report.steps_verified, 5);
        assert_eq!(report.iterations, 5);
    }

    #[test]
    fn unapproved_high_risk_denies() {
        let mut budget = Budget::new(Limits::default());
        let report = run(
            &plan(),
            &mut Good,
            &mut budget,
            &AtomicBool::new(false),
            false,
        );
        assert_eq!(report.stop, StopReason::DeniedApproval);
        assert_eq!(report.steps_verified, 4);
    }

    #[test]
    fn cancellation_and_budget_stop_before_acting() {
        let mut budget = Budget::new(Limits::default());
        let cancelled = run(
            &plan(),
            &mut Good,
            &mut budget,
            &AtomicBool::new(true),
            true,
        );
        assert_eq!(cancelled.stop, StopReason::Cancelled);
        assert_eq!(cancelled.iterations, 0);
        let tiny = Limits {
            tokens: 1,
            ..Limits::default()
        };
        let mut budget = Budget::new(tiny);
        let exhausted = run(
            &plan(),
            &mut Good,
            &mut budget,
            &AtomicBool::new(false),
            true,
        );
        assert_eq!(exhausted.stop, StopReason::BudgetExhausted);
    }

    #[test]
    fn claims_without_evidence_never_complete() {
        let mut budget = Budget::new(Limits::default());
        let report = run(
            &plan(),
            &mut Silent,
            &mut budget,
            &AtomicBool::new(false),
            true,
        );
        assert_ne!(report.stop, StopReason::VerifiedComplete);
        assert_eq!(report.steps_verified, 0);
        assert!(report.iterations <= MAX_ITERATIONS);
    }
}
