//! Offline end-to-end test: the mock provider builds a small
//! project through the full loop — plan, write, test, repair,
//! verify, summary — deterministic and network-free. The mock
//! project is delivered without internet access.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use agentic_loop::agent_loop::{run, StopReason};
use agentic_loop::budget::{Budget, Limits};
use agentic_loop::compress::compress;
use agentic_loop::executor::StepOutcome;
use agentic_loop::executor::ToolDispatcher;
use agentic_loop::planner::parse_plan;
use agentic_loop::project_gen::{generate, validate, Blueprint};
use agentic_loop::provider::{ChatRequest, Provider};
use agentic_loop::providers::mock::{Mock, Script};
use agentic_loop::repair::{patch_request, validate_patch};
use agentic_loop::tools::write::write_file;
use agentic_loop::types::{Message, Role, ToolCall, ToolResult};
use agentic_loop::verifier::verify_step;

struct Writer {
    workspace: PathBuf,
    files: Vec<(String, String)>,
    index: usize,
}
impl ToolDispatcher for Writer {
    fn dispatch(&mut self, call: &ToolCall) -> agentic_loop::error::Result<ToolResult> {
        let (path, content) = self.files[self.index].clone();
        self.index += 1;
        let diff = write_file(&self.workspace, &path, &content)?;
        Ok(ToolResult::new(
            call,
            true,
            &format!("changed: {path}\nexit=0\n{diff}"),
        ))
    }
}

#[test]
fn e2e_mock_project_full_loop_offline() {
    // PLAN via mock provider (no network).
    let plan_json = r#"{"goal":"inventory api","steps":[
      {"action":"write files","files":["src/lib.rs"],"risk":"low","verification":"cargo test"}]}"#;
    let mut mock = Mock::new(vec![
        Script::Plan(plan_json.into()),
        Script::Final("delivered".into()),
    ]);
    let request = ChatRequest::new(vec![Message::new(Role::User, "build it").expect("msg")]);
    let reply = mock.chat(&request).expect("mock plan");
    let plan = parse_plan(reply.message.content()).expect("plan");
    assert_eq!(plan.steps.len(), 1);

    // WRITE generated project into a temp workspace.
    let blueprint = Blueprint {
        name: "inventory".into(),
        features: vec!["backend".into(), "ui".into()],
    };
    let project = generate(&blueprint).expect("generate");
    validate(&project).expect("complete files only");
    let workspace = std::env::temp_dir().join(format!("agentic-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&workspace);
    std::fs::create_dir_all(workspace.join("src")).expect("src");
    std::fs::create_dir_all(workspace.join("tests")).expect("tests");
    let files: Vec<(String, String)> = project
        .files
        .iter()
        .map(|f| (f.path.clone(), f.content.clone()))
        .collect();
    let steps = files.len();
    let mut writer = Writer {
        workspace: workspace.clone(),
        files,
        index: 0,
    };
    let full_plan = agentic_loop::project_gen::plan(&blueprint).expect("full plan");
    let mut budget = Budget::new(Limits::default());
    let cancel = AtomicBool::new(false);
    let report = run(&full_plan, &mut writer, &mut budget, &cancel, true);
    assert_eq!(report.stop, StopReason::VerifiedComplete);
    assert_eq!(writer.index, steps.min(12));

    // TEST the generated project offline.
    let output = Command::new("cargo")
        .args(["test", "--offline", "--quiet"])
        .current_dir(&workspace)
        .output()
        .expect("cargo test");
    assert!(output.status.success(), "generated tests must pass");

    // REPAIR: a compiler error becomes one minimal patch request,
    // and a test-weakening patch is rejected.
    let patch = patch_request("error[E0502]: cannot borrow\n  --> src/lib.rs:1:1\n", 1)
        .expect("patch request");
    assert_eq!(patch.code, "E0502");
    assert!(validate_patch("-    assert!(true);\n").is_err());
    assert!(validate_patch("+    let x = 1;\n").is_ok());

    // VERIFY from evidence, then SUMMARY compressed.
    let outcome = StepOutcome {
        step_index: 0,
        ok: true,
        output: "exit=0 tests pass".into(),
        changed_paths: vec!["src/lib.rs".into()],
        diff: "+++ b/src/lib.rs".into(),
        verification: "cargo test".into(),
    };
    let verdict = verify_step(&outcome, &["src/lib.rs"], Some(0), &["tests pass"]);
    assert!(verdict.passed);
    let summary = compress(
        &format!("delivered {steps} files, tests pass\n").repeat(20),
        50,
    );
    assert!(summary.after_tokens <= summary.before_tokens);
    let _ = std::fs::remove_dir_all(&workspace);
    let final_reply = mock.chat(&request).expect("mock final");
    assert!(final_reply.message.content().contains("delivered"));
}
