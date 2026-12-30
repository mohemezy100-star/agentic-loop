//! Step 82: scripted mock task end to end through the real agent loop.
//! This is a scripted mock task, not real model autonomy.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use agentic_loop::agent_loop::{run_task, StopReason, MAX_ITERATIONS};
use agentic_loop::budget::{Budget, Limits};
use agentic_loop::events::EventLog;
use agentic_loop::json;
use agentic_loop::provider::{ChatRequest, Provider};
use agentic_loop::providers::mock::{Mock, Script};
use agentic_loop::tools;
use agentic_loop::types::{Message, Role};

struct TempProject {
    root: PathBuf,
    workspace: PathBuf,
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn temp_project(tag: &str) -> TempProject {
    let root = std::env::temp_dir().join(format!("agentic-scripted-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let workspace = root.join("project");
    std::fs::create_dir_all(workspace.join("src")).expect("src dir");
    std::fs::write(
        workspace.join("Cargo.toml"),
        "[package]\nname = \"scripted-task\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n",
    )
    .expect("manifest");
    std::fs::write(
        workspace.join("src/lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 {\n    a - b\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {\n        assert_eq!(super::add(2, 2), 4);\n    }\n}\n",
    )
    .expect("buggy lib");
    TempProject { root, workspace }
}

fn tool(name: &str, args: &str) -> Script {
    Script::ToolCall {
        name: name.into(),
        args: json::parse(args).expect("tool args"),
    }
}

fn plan() -> Script {
    Script::Plan(
        r#"{"goal":"fix add","steps":[{"action":"read, fix, verify","files":["src/lib.rs"],"risk":"medium","verification":"cargo test --offline"}]}"#
            .into(),
    )
}

#[test]
fn scripted_mock_task_fixes_bug_end_to_end() {
    let project = temp_project("fix");
    // Same verification command the loop runs later, before the loop.
    let before = tools::run::run_in(&project.workspace, "cargo", &["test", "--offline"])
        .expect("verification runs");
    assert_ne!(before.exit_code, Some(0), "bug must fail first");

    let mut provider = Mock::new(vec![
        plan(),
        tool("read_file", r#"{"path":"src/lib.rs"}"#),
        tool(
            "write_file",
            r#"{"path":"../outside.txt","content":"escape","approved":true}"#,
        ),
        tool(
            "patch_file",
            r#"{"path":"src/lib.rs","old":"a - b","new":"a + b","approved":true}"#,
        ),
        tool(
            "run_command",
            r#"{"program":"cargo","args":["test","--offline"],"approved":true}"#,
        ),
        Script::Final("fixed and verified".into()),
    ]);
    let mut dispatcher = tools::workspace_registry(&project.workspace);
    let mut budget = Budget::new(Limits::default());
    let mut events = EventLog::new();
    let report = run_task(
        "fix add",
        &mut provider,
        &mut dispatcher,
        &mut budget,
        &AtomicBool::new(false),
        true,
        &mut events,
        "run-82",
    );

    assert_eq!(report.stop, StopReason::VerifiedComplete, "{report:?}");
    assert_eq!(report.steps_verified, 1);
    assert!(report.iterations <= MAX_ITERATIONS);
    assert!(budget.tokens_used() <= Limits::default().tokens);
    assert!(!project.root.join("outside.txt").exists());
    let fixed = std::fs::read_to_string(project.workspace.join("src/lib.rs")).expect("fixed");
    assert!(fixed.contains("a + b"), "{fixed}");

    let after = tools::run::run_in(&project.workspace, "cargo", &["test", "--offline"])
        .expect("verification reruns");
    assert_eq!(after.exit_code, Some(0), "verification passes after");

    let recorded = events.replay("run-82", 0);
    let kinds: Vec<&str> = recorded.iter().map(|event| event.kind.as_str()).collect();
    let positions: Vec<usize> = ["plan", "act", "observe", "verify", "compress"]
        .iter()
        .map(|kind| {
            kinds
                .iter()
                .position(|seen| seen == kind)
                .unwrap_or_else(|| panic!("missing {kind} in {kinds:?}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{kinds:?}"
    );
    assert!(
        recorded
            .iter()
            .any(|event| event.kind == "observe" && event.data.contains("denied")),
        "{recorded:?}"
    );
}

#[test]
fn repeated_failing_verification_never_claims_success() {
    let project = temp_project("stuck");
    let verify = || {
        tool(
            "run_command",
            r#"{"program":"cargo","args":["test","--offline"],"approved":true}"#,
        )
    };
    let mut provider = Mock::new(vec![
        plan(),
        verify(),
        verify(),
        verify(),
        verify(),
        verify(),
    ]);
    let mut dispatcher = tools::workspace_registry(&project.workspace);
    let mut budget = Budget::new(Limits::default());
    let mut events = EventLog::new();
    let report = run_task(
        "fix add",
        &mut provider,
        &mut dispatcher,
        &mut budget,
        &AtomicBool::new(false),
        true,
        &mut events,
        "run-82-negative",
    );
    assert_ne!(report.stop, StopReason::VerifiedComplete, "{report:?}");
    assert_eq!(report.steps_verified, 0);
    assert!(report.iterations <= MAX_ITERATIONS);
    assert!(report.summary.contains("incomplete"), "{report:?}");
}

#[test]
fn exhausted_script_errors_without_echo() {
    let mut provider = Mock::new(vec![Script::Final("only reply".into())]);
    let request = ChatRequest::new(vec![Message::new(Role::User, "unique input").expect("msg")]);
    assert!(provider.chat(&request).is_ok());
    let exhausted = provider.chat(&request);
    assert!(exhausted.is_err());
    assert!(!format!("{exhausted:?}").contains("unique input"));
    assert!(!format!("{exhausted:?}").contains("only reply"));
}
