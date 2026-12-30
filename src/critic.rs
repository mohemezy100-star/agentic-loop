//! Critic: stop the loop when it repeats itself, stalls, plans
//! something unsafe, or forgets tests.
//!
//! The loop records one [`ActionRecord`] per executed action. The
//! critic reads that history plus the current plan and returns a
//! decision: continue, replan, ask approval, or stop. Editing the
//! same line 3 times triggers replan or approval, never a 4th try.

use crate::planner::{Plan, Risk};

// ============================ SETTINGS ============================
// Identical action hashes allowed before the loop must stop.
pub const MAX_IDENTICAL_ACTIONS: usize = 3;
// Consecutive actions with no change allowed before replan.
pub const MAX_NO_PROGRESS: usize = 3;
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Continue,
    Replan,
    AskApproval,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Issue {
    RepeatedAction { hash: u64, count: usize },
    NoProgress { count: usize },
    UnsafePlan { reason: String },
    MissingTests,
}

#[derive(Debug, Clone)]
pub struct Critique {
    pub decision: Decision,
    pub issues: Vec<Issue>,
}

/// One executed action: what was tried, and whether anything changed.
#[derive(Debug, Clone, Copy)]
pub struct ActionRecord {
    pub hash: u64,
    pub ok: bool,
    pub changed: bool,
}

/// Stable FNV-1a hash of an action description (tool + target + args).
pub fn action_hash(action: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in action.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn critique(history: &[ActionRecord], plan: &Plan) -> Critique {
    let mut issues = Vec::new();
    // Repeated identical actions, anywhere in history.
    for record in history {
        let count = history
            .iter()
            .filter(|item| item.hash == record.hash)
            .count();
        let already = issues.iter().any(
            |issue| matches!(issue, Issue::RepeatedAction { hash, .. } if *hash == record.hash),
        );
        if count >= MAX_IDENTICAL_ACTIONS && !already {
            issues.push(Issue::RepeatedAction {
                hash: record.hash,
                count,
            });
        }
    }
    // No progress: trailing actions that changed nothing.
    let stalled = history
        .iter()
        .rev()
        .take_while(|record| !record.changed)
        .count();
    if stalled >= MAX_NO_PROGRESS {
        issues.push(Issue::NoProgress { count: stalled });
    }
    // Unsafe plan: secret files, or high risk without a test step.
    for step in &plan.steps {
        for file in &step.files {
            let lower = file.to_ascii_lowercase();
            if lower.contains(".env") || lower.ends_with(".key") || lower.contains("secret") {
                issues.push(Issue::UnsafePlan {
                    reason: format!("step touches sensitive file {file}"),
                });
            }
        }
        let verify = step.verification.to_ascii_lowercase();
        if step.risk == Risk::High && !verify.contains("test") && !verify.contains("audit") {
            issues.push(Issue::UnsafePlan {
                reason: format!("high-risk step '{}' has no test verification", step.action),
            });
        }
    }
    // Missing tests: no step verifies with a test command.
    let has_tests = plan
        .steps
        .iter()
        .any(|step| step.verification.to_ascii_lowercase().contains("test"));
    if !has_tests {
        issues.push(Issue::MissingTests);
    }
    let decision = if issues
        .iter()
        .any(|issue| matches!(issue, Issue::RepeatedAction { .. }))
    {
        Decision::AskApproval
    } else if issues
        .iter()
        .any(|issue| matches!(issue, Issue::UnsafePlan { .. }))
    {
        Decision::Stop
    } else if issues.is_empty() {
        Decision::Continue
    } else {
        Decision::Replan
    };
    Critique { decision, issues }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::{template_plan, Step};

    fn record(action: &str, changed: bool) -> ActionRecord {
        ActionRecord {
            hash: action_hash(action),
            ok: true,
            changed,
        }
    }

    fn plan() -> Plan {
        match template_plan("add login") {
            Ok(plan) => plan,
            Err(_) => Plan {
                goal: "x".into(),
                steps: vec![Step {
                    action: "test".into(),
                    files: vec!["src/a.rs".into()],
                    risk: Risk::Low,
                    verification: "cargo test".into(),
                }],
            },
        }
    }

    #[test]
    fn same_line_three_times_triggers_approval() {
        let history = vec![
            record("edit src/a.rs line 10", true),
            record("edit src/a.rs line 10", true),
            record("edit src/a.rs line 10", true),
        ];
        let critique = critique(&history, &plan());
        assert_eq!(critique.decision, Decision::AskApproval);
        assert!(critique
            .issues
            .iter()
            .any(|issue| matches!(issue, Issue::RepeatedAction { count: 3, .. })));
    }

    #[test]
    fn two_repeats_still_continue() {
        let history = vec![
            record("edit src/a.rs line 10", true),
            record("edit src/a.rs line 10", true),
            record("edit src/b.rs line 4", true),
        ];
        assert_eq!(critique(&history, &plan()).decision, Decision::Continue);
    }

    #[test]
    fn no_progress_triggers_replan() {
        let history = vec![
            record("try a", false),
            record("try b", false),
            record("try c", false),
        ];
        let critique = critique(&history, &plan());
        assert_eq!(critique.decision, Decision::Replan);
        assert!(critique
            .issues
            .iter()
            .any(|issue| matches!(issue, Issue::NoProgress { count: 3 })));
    }

    #[test]
    fn unsafe_plan_and_missing_tests_detected() {
        let bad = Plan {
            goal: "x".into(),
            steps: vec![Step {
                action: "write env".into(),
                files: vec![".env".into()],
                risk: Risk::High,
                verification: "looks fine".into(),
            }],
        };
        let critique = critique(&[], &bad);
        assert_eq!(critique.decision, Decision::Stop);
        assert!(critique
            .issues
            .iter()
            .any(|issue| matches!(issue, Issue::UnsafePlan { .. })));
        assert!(critique.issues.contains(&Issue::MissingTests));
    }
}
