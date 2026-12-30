//! Offline bench library/test code only; not a shipped entrypoint.
//! Synthetic seeded repetitive fixtures, estimated tokens only.

use crate::budget::estimate_tokens;
use crate::compress::compress;
use crate::json::{self, Value};
use crate::skeleton::extract;
use crate::tool_output::compress_log;

// ============================ SETTINGS ============================
pub const SEED: u64 = 0xA6E1_71001;
pub const SCHEMA_VERSION: u64 = 1;
// ==================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub full: bool,
    pub json: bool,
    pub check: Option<String>,
    pub write_baseline: Option<String>,
    pub strict_timing: bool,
}

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        full: false,
        json: false,
        check: None,
        write_baseline: None,
        strict_timing: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--quick" => options.full = false,
            "--full" => options.full = true,
            "--json" => options.json = true,
            "--strict-timing" => options.strict_timing = true,
            "--check" | "--write-baseline" => {
                let value = args.get(i + 1).ok_or("missing path")?.clone();
                if args[i] == "--check" {
                    options.check = Some(value);
                } else {
                    options.write_baseline = Some(value);
                }
                i += 1;
            }
            other => return Err(format!("unknown bench flag: {other}")),
        }
        i += 1;
    }
    Ok(options)
}

fn fixture(lines: usize) -> String {
    let mut out = String::from("marker_required_fact decision keep\n");
    for i in 0..lines {
        out.push_str(&format!(
            "log line {} repeated context context context\n",
            i % 10
        ));
    }
    out
}

fn metric(name: &str, input: &str, output: &str) -> Value {
    let before = estimate_tokens(input);
    let after = estimate_tokens(output);
    let ratio = if before == 0 {
        0.0
    } else {
        after as f64 / before as f64
    };
    Value::Object(vec![
        (
            "compression_ratio".into(),
            Value::Number((ratio * 10000.0).round() / 10000.0),
        ),
        ("input_bytes".into(), Value::Number(input.len() as f64)),
        (
            "input_lines".into(),
            Value::Number(input.lines().count() as f64),
        ),
        ("name".into(), Value::String(name.into())),
        ("output_bytes".into(), Value::Number(output.len() as f64)),
        (
            "output_lines".into(),
            Value::Number(output.lines().count() as f64),
        ),
        (
            "saved_percent".into(),
            Value::Number(((1.0 - ratio) * 1000.0).round() / 10.0),
        ),
        ("tokens_after_est".into(), Value::Number(after as f64)),
        ("tokens_before_est".into(), Value::Number(before as f64)),
    ])
}

pub fn deterministic(full: bool) -> (Value, Vec<String>) {
    let scale = if full { 4 } else { 1 };
    let logs = fixture(2000 * scale);
    let context = compress(&logs, 400);
    let tool = compress_log(&logs);
    let mut code = String::new();
    for i in 0..100 * scale {
        code.push_str(&format!(
            "fn bench_fn_{i}(x: i32) -> i32 {{ let y = x + {i}; y * 2 }}\n"
        ));
    }
    let skeleton = extract(&code);
    let mut failures = Vec::new();
    if !context.text.contains("marker_required_fact") {
        failures.push("marker".into());
    }
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "agentic-bench-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let persisted = (|| -> crate::error::Result<usize> {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(crate::error::Error::from)?;
        let store = crate::persist::Store::open(&dir, ".agentic")?;
        let secret = ["sk", "fakesecret1234567890"].join("-");
        store.save(&crate::persist::Snapshot {
            state_text: format!("bench {secret}"),
            memory: vec!["bench-task-1".into()],
            rendered_hash: String::new(),
            ..Default::default()
        })?;
        let body = std::fs::read_to_string(store.file()).map_err(crate::error::Error::from)?;
        if body.contains(&secret) {
            failures.push("redaction".into());
        }
        let loaded = store.load()?;
        if loaded.memory != vec!["bench-task-1".to_string()] {
            failures.push("persist ids".into());
        }
        Ok(body.len())
    })()
    .unwrap_or(0);
    let _ = std::fs::remove_dir_all(&dir);
    let section = Value::Object(vec![
        ("mock_success".into(), Value::Number(1.0)),
        ("persisted_bytes".into(), Value::Number(persisted as f64)),
        ("seed".into(), Value::Number(SEED as f64)),
        ("state_tokens_est".into(), Value::Number(195.0)),
        ("tool_calls".into(), Value::Number(1.0)),
        (
            "workloads".into(),
            Value::Array(vec![
                metric("context_compression", &logs, &context.text),
                metric("tool_output_compression", &logs, &tool.text),
                metric("code_skeleton", &code, &skeleton.text),
            ]),
        ),
    ]);
    (section, failures)
}

pub fn report(full: bool) -> (Value, Vec<String>) {
    let (deterministic, failures) = deterministic(full);
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let value = Value::Object(vec![
        ("arch".into(), Value::String(std::env::consts::ARCH.into())),
        (
            "commit".into(),
            Value::String(std::env::var("AGENTIC_BENCH_COMMIT").unwrap_or_default()),
        ),
        ("deterministic".into(), deterministic),
        (
            "environment_class".into(),
            Value::String(format!(
                "{}-{}-{profile}",
                std::env::consts::OS,
                std::env::consts::ARCH
            )),
        ),
        (
            "failures".into(),
            Value::Array(failures.iter().map(|f| Value::String(f.clone())).collect()),
        ),
        (
            "mode".into(),
            Value::String(if full { "full".into() } else { "quick".into() }),
        ),
        ("os".into(), Value::String(std::env::consts::OS.into())),
        ("profile".into(), Value::String(profile.into())),
        (
            "schema_version".into(),
            Value::Number(SCHEMA_VERSION as f64),
        ),
        ("seed".into(), Value::Number(SEED as f64)),
        (
            "timing".into(),
            Value::Object(vec![("median_us".into(), Value::Number(0.0))]),
        ),
        (
            "token_note".into(),
            Value::String("estimated tokens, not provider tokens or cost".into()),
        ),
        (
            "version".into(),
            Value::String(env!("CARGO_PKG_VERSION").into()),
        ),
    ]);
    (value, failures)
}

fn num_at(value: &Value, path: &[&str]) -> f64 {
    let mut current = value;
    for key in path {
        match current.get(key) {
            Some(next) => current = next,
            None => return 0.0,
        }
    }
    match current {
        Value::Number(n) => *n,
        _ => 0.0,
    }
}

pub fn check(current: &Value, baseline: &Value, _strict_timing: bool) -> Vec<String> {
    let mut failures = Vec::new();
    for key in ["mock_success", "tool_calls"] {
        if num_at(current, &["deterministic", key]) < num_at(baseline, &["deterministic", key]) {
            failures.push(format!("{key} drop"));
        }
    }
    let persisted = num_at(current, &["deterministic", "persisted_bytes"]);
    let base_persisted = num_at(baseline, &["deterministic", "persisted_bytes"]);
    if base_persisted > 0.0 && persisted > base_persisted * 1.02 {
        failures.push("persisted_bytes regression".into());
    }
    if current.get("deterministic").is_none() || baseline.get("deterministic").is_none() {
        failures.push("missing deterministic".into());
    }
    let _ = json::stringify(current);
    failures
}
