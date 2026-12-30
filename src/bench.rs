//! Reproducible offline bench (step 88).
//! no provider calls, no shell, no environment secrets, no real

use std::time::Instant;

use crate::error::{Error, Result};
use crate::json::{self, Value};

// ============================ SETTINGS ============================
pub const SEED: u64 = 0xA6E1_71001;
pub const SCHEMA_VERSION: u64 = 1;
pub const WARMUP: usize = 2;
pub const QUICK_SAMPLES: usize = 5;
pub const FULL_SAMPLES: usize = 20;
pub const BATCH: usize = 10;
pub const STRICT_FLOOR_US: f64 = 1000.0;
pub const DETERMINISTIC_TOLERANCE: f64 = 0.02;
// ==================================================================

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub full: bool,
    pub json: bool,
    pub check: Option<String>,
    pub write_baseline: Option<String>,
    pub strict_timing: bool,
}

pub fn parse_args(args: &[String]) -> Result<Options> {
    let mut options = Options::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--quick" => options.full = false,
            "--full" => options.full = true,
            "--json" => options.json = true,
            "--strict-timing" => options.strict_timing = true,
            "--check" | "--write-baseline" => {
                let flag = args[i].clone();
                i += 1;
                let path = args
                    .get(i)
                    .ok_or_else(|| Error::Invalid(format!("{flag} needs a path")))?;
                if flag == "--check" {
                    options.check = Some(path.clone());
                } else {
                    options.write_baseline = Some(path.clone());
                }
            }
            other => return Err(Error::Invalid(format!("unknown bench flag {other}"))),
        }
        i += 1;
    }
    Ok(options)
}

fn next_rand(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn fixture_logs(lines: usize) -> String {
    let mut state = SEED;
    let mut out =
        String::from("ERROR marker_required_fact test_bench_marker failed at src/lib.rs:42\n");
    for i in 0..lines {
        let r = next_rand(&mut state) % 1000;
        out.push_str(&format!(
            "2026-01-01T00:00:{:02} INFO worker {} processed item {} in {}ms status ok\n",
            i % 60,
            r % 8,
            i,
            r
        ));
    }
    out.push_str("decision: keep marker_required_fact and DONE 88\n");
    out
}

fn fixture_code(functions: usize) -> String {
    let mut out = String::from("//! bench fixture\n");
    for i in 0..functions {
        out.push_str(&format!(
            "pub fn bench_fn_{i}(value: usize) -> usize {{\n    let total = value + {i};\n    total * 2\n}}\n"
        ));
    }
    out
}

fn metric(name: &str, input: &str, output: &str) -> Value {
    let before = crate::budget::estimate_tokens(input);
    let after = crate::budget::estimate_tokens(output);
    let ratio = if before == 0 {
        0.0
    } else {
        after as f64 / before as f64
    };
    obj(vec![
        ("compression_ratio", num_f(ratio)),
        ("input_bytes", num(input.len() as u64)),
        ("input_lines", num(input.lines().count() as u64)),
        ("name", text(name)),
        ("output_bytes", num(output.len() as u64)),
        ("output_lines", num(output.lines().count() as u64)),
        ("saved_percent", num_f((1.0 - ratio) * 100.0)),
        ("tokens_after_est", num(after)),
        ("tokens_before_est", num(before)),
    ])
}

fn obj(fields: Vec<(&str, Value)>) -> Value {
    let mut fields: Vec<(String, Value)> = fields
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Object(fields)
}
fn text(value: &str) -> Value {
    Value::String(value.to_string())
}
fn num(value: u64) -> Value {
    Value::Number(value as f64)
}
fn num_f(value: f64) -> Value {
    Value::Number((value * 10000.0).round() / 10000.0)
}

fn assert_marker(condition: bool, failures: &mut Vec<String>, name: &str) {
    if !condition {
        failures.push(name.to_string());
    }
}

pub fn deterministic(full: bool) -> (Value, Vec<String>) {
    let scale = if full { 4 } else { 1 };
    let mut failures = Vec::new();
    let logs = fixture_logs(2000 * scale);
    let compressed = crate::compress::compress(&logs, 400);
    assert_marker(
        compressed.text.contains("marker_required_fact"),
        &mut failures,
        "context marker retained",
    );
    let again = crate::compress::compress(&compressed.text, 400);
    assert_marker(
        again.text == compressed.text,
        &mut failures,
        "compression idempotent",
    );
    let tool = crate::tool_output::compress_log(&logs);
    assert_marker(
        tool.text.contains("marker_required_fact") || tool.error_lines > 0,
        &mut failures,
        "tool output marker/error retained",
    );
    let code = fixture_code(200 * scale);
    let skeleton = crate::skeleton::extract(&code);
    assert_marker(
        skeleton.text.contains("bench_fn_0"),
        &mut failures,
        "skeleton marker retained",
    );
    let state_text = "# STATE\nNext: 88 — reproducible bench.\n".repeat(20);
    let state_compressed = crate::compress::compress(&state_text, 100);

    let (mock_success, tool_calls) = mock_task(&mut failures);
    let (event_count, coalesced) = event_workload(&mut failures);
    let persisted_bytes = persistence_workload(&mut failures);

    let workloads = vec![
        metric("context_compression", &logs, &compressed.text),
        metric("tool_output_compression", &logs, &tool.text),
        metric("code_skeleton", &code, &skeleton.text),
        metric("state_compression", &state_text, &state_compressed.text),
    ];
    let section = obj(vec![
        ("coalesced_progress", num(coalesced)),
        ("event_count", num(event_count)),
        ("mock_success", num(mock_success)),
        ("persisted_bytes", num(persisted_bytes)),
        ("seed", num(SEED)),
        (
            "state_tokens_est",
            num(crate::budget::estimate_tokens(&state_text)),
        ),
        ("tool_calls", num(tool_calls)),
        ("workloads", Value::Array(workloads)),
    ]);
    (section, failures)
}

fn mock_task(failures: &mut Vec<String>) -> (u64, u64) {
    use crate::provider::{ChatRequest, Provider};
    use crate::providers::mock::{Mock, Script};
    use crate::types::{Message, Role};
    let mut mock = Mock::new(vec![
        Script::ToolCall {
            name: "read_file".into(),
            args: obj(vec![("path", text("STATE.md"))]),
        },
        Script::Final("done marker".into()),
    ]);
    let message = match Message::new(Role::User, "bench task") {
        Ok(message) => message,
        Err(_) => {
            failures.push("mock request".into());
            return (0, 0);
        }
    };
    let request = ChatRequest::new(vec![message]);
    let first = mock.chat(&request);
    let second = mock.chat(&request);
    let tool_calls = first
        .as_ref()
        .map(|reply| reply.tool_calls.len() as u64)
        .unwrap_or(0);
    let success = u64::from(
        second
            .map(|reply| reply.message.content().contains("done marker"))
            .unwrap_or(false),
    );
    assert_marker(success == 1 && tool_calls == 1, failures, "mock task");
    (success, tool_calls)
}

fn event_workload(failures: &mut Vec<String>) -> (u64, u64) {
    let mut log = crate::events::EventLog::new();
    let mut hub = crate::events::Hub::default();
    let receiver = hub.subscribe();
    let mut published = 0u64;
    for i in 0..50u128 {
        let event = log.record("run-1", "progress", &format!("step {i}"));
        hub.publish(&event, i * 10); // 10ms apart: coalesces <100ms
        published += 1;
    }
    let terminal = log.record("run-1", "task", "done");
    hub.publish(&terminal, 500);
    let received = receiver.map(|rx| rx.try_iter().count() as u64).unwrap_or(0);
    assert_marker(log.last_seq() == 51, failures, "event sequence monotonic");
    assert_marker(received < published, failures, "progress coalesced");
    (log.last_seq(), published - received)
}

fn persistence_workload(failures: &mut Vec<String>) -> u64 {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("agentic-bench-{}-{unique}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let result = (|| -> Result<u64> {
        std::fs::create_dir_all(&dir)?;
        let store = crate::persist::Store::open(&dir, crate::persist::DATA_DIR)?;
        let snapshot = crate::persist::Snapshot {
            tasks: vec![crate::tasks::Task {
                id: "bench-task-1".into(),
                goal: "bench sk-fakesecret1234567890".into(),
                verified_steps: 1,
                total_steps: 2,
                status: crate::tasks::Status::Running,
                updated: 1,
            }],
            events: vec![crate::events::Event {
                seq: 42,
                id: 42,
                run_id: "run-1".into(),
                kind: "task".into(),
                data: "checkpoint".into(),
            }],
            ..crate::persist::Snapshot::default()
        };
        store.save(&snapshot)?;
        let bytes = std::fs::metadata(store.file())?.len();
        let raw = std::fs::read_to_string(store.file())?;
        assert_marker(
            !raw.contains("sk-fakesecret"),
            failures,
            "fake secret redacted in persistence",
        );
        let loaded = crate::persist::Store::open(&dir, crate::persist::DATA_DIR)?.load()?;
        assert_marker(
            loaded.tasks.first().map(|t| t.id.as_str()) == Some("bench-task-1")
                && loaded.events.first().map(|e| e.seq) == Some(42),
            failures,
            "persisted IDs stable across restart",
        );
        Ok(bytes)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Ok(bytes) => bytes,
        Err(_) => {
            failures.push("persistence workload".into());
            0
        }
    }
}

fn timing(full: bool) -> Value {
    let samples = if full { FULL_SAMPLES } else { QUICK_SAMPLES };
    let logs = fixture_logs(2000);
    let mut durations: Vec<f64> = Vec::new();
    for round in 0..(WARMUP + samples) {
        let start = Instant::now();
        let mut checksum = 0usize;
        for _ in 0..BATCH {
            let out = crate::compress::compress(std::hint::black_box(&logs), 400);
            checksum ^= out.text.len();
        }
        std::hint::black_box(checksum);
        if round >= WARMUP {
            durations.push(start.elapsed().as_micros() as f64 / BATCH as f64);
        }
    }
    durations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = durations[durations.len() / 2];
    let min = durations.first().copied().unwrap_or(0.0);
    let p95 = durations[((durations.len() as f64 * 0.95) as usize).min(durations.len() - 1)];
    let mean = durations.iter().sum::<f64>() / durations.len() as f64;
    let variance =
        durations.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / durations.len() as f64;
    let cv = if mean == 0.0 {
        0.0
    } else {
        variance.sqrt() / mean
    };
    obj(vec![
        ("batch", num(BATCH as u64)),
        ("coefficient_of_variation", num_f(cv)),
        ("max_us", num_f(durations.last().copied().unwrap_or(0.0))),
        ("median_us", num_f(median)),
        ("min_us", num_f(min)),
        ("p95_us", num_f(p95)),
        ("samples", num(samples as u64)),
        (
            "spread_us",
            num_f(durations.last().copied().unwrap_or(0.0) - min),
        ),
        ("warmup", num(WARMUP as u64)),
        ("workload", text("context_compression")),
    ])
}

pub fn report(full: bool) -> (Value, Vec<String>) {
    let (deterministic, failures) = deterministic(full);
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let commit = std::env::var("AGENTIC_BENCH_COMMIT").unwrap_or_default();
    let value = obj(vec![
        ("arch", text(std::env::consts::ARCH)),
        ("commit", text(&commit)),
        ("deterministic", deterministic),
        (
            "environment_class",
            text(&format!(
                "{}-{}-{profile}",
                std::env::consts::OS,
                std::env::consts::ARCH
            )),
        ),
        (
            "failures",
            Value::Array(failures.iter().map(|f| text(f)).collect()),
        ),
        ("mode", text(if full { "full" } else { "quick" })),
        ("os", text(std::env::consts::OS)),
        ("profile", text(profile)),
        ("schema_version", num(SCHEMA_VERSION)),
        ("seed", num(SEED)),
        ("timing", timing(full)),
        (
            "token_note",
            text("estimated tokens, not provider tokens or cost"),
        ),
        ("version", text(env!("CARGO_PKG_VERSION"))),
    ]);
    (value, failures)
}

fn get_num(value: &Value, key: &str) -> f64 {
    match value.get(key) {
        Some(Value::Number(n)) => *n,
        _ => 0.0,
    }
}

pub fn check(current: &Value, baseline: &Value, strict_timing: bool) -> Vec<String> {
    let mut failures = Vec::new();
    let (Some(cur), Some(base)) = (current.get("deterministic"), baseline.get("deterministic"))
    else {
        return vec!["baseline missing deterministic section".into()];
    };
    for key in ["mock_success", "tool_calls", "event_count"] {
        if get_num(cur, key) < get_num(base, key) {
            failures.push(format!("success-count drop: {key}"));
        }
    }
    let regressed =
        |now: f64, before: f64| before > 0.0 && now > before * (1.0 + DETERMINISTIC_TOLERANCE);
    if regressed(
        get_num(cur, "persisted_bytes"),
        get_num(base, "persisted_bytes"),
    ) {
        failures.push("persisted_bytes regression >2%".into());
    }
    if let (Some(Value::Array(cur_w)), Some(Value::Array(base_w))) =
        (cur.get("workloads"), base.get("workloads"))
    {
        for (now, before) in cur_w.iter().zip(base_w.iter()) {
            let name = before
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("workload");
            for key in ["output_bytes", "tokens_after_est"] {
                if regressed(get_num(now, key), get_num(before, key)) {
                    failures.push(format!("{name} {key} regression >2%"));
                }
            }
            if regressed(
                get_num(now, "compression_ratio"),
                get_num(before, "compression_ratio"),
            ) {
                failures.push(format!("{name} compression_ratio regression >2%"));
            }
        }
    }
    if let (Some(cur_t), Some(base_t)) = (current.get("timing"), baseline.get("timing")) {
        let (now, before) = (get_num(cur_t, "median_us"), get_num(base_t, "median_us"));
        let same_env = current.get("environment_class").and_then(Value::as_str)
            == baseline.get("environment_class").and_then(Value::as_str);
        if strict_timing
            && same_env
            && before > 0.0
            && now > before * 1.5
            && now - before > STRICT_FLOOR_US
        {
            failures.push("strict timing median regression >50%".into());
        }
    }
    failures
}

pub fn run_cli(args: &[String]) -> i32 {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("bench: {error}");
            return 2;
        }
    };
    let (value, failures) = report(options.full);
    if let Some(path) = &options.write_baseline {
        match json::stringify(&value)
            .and_then(|body| std::fs::write(path, body).map_err(Error::from))
        {
            Ok(()) => println!("baseline written to {path}"),
            Err(error) => {
                eprintln!("bench: {error}");
                return 1;
            }
        }
    }
    let mut check_failures = failures.clone();
    if let Some(path) = &options.check {
        match std::fs::read_to_string(path)
            .map_err(Error::from)
            .and_then(|raw| json::parse(&raw))
        {
            Ok(baseline) => check_failures.extend(check(&value, &baseline, options.strict_timing)),
            Err(error) => check_failures.push(format!("baseline unreadable: {error}")),
        }
    }
    if options.json {
        match json::stringify(&value) {
            Ok(body) => println!("{body}"),
            Err(error) => {
                eprintln!("bench: {error}");
                return 1;
            }
        }
    } else {
        print_table(&value);
    }
    for failure in &check_failures {
        eprintln!("bench check failed: {failure}");
    }
    i32::from(!check_failures.is_empty())
}

fn print_table(value: &Value) {
    println!("agentic-loop bench (offline, estimated tokens)");
    if let Some(Value::Array(workloads)) =
        value.get("deterministic").and_then(|d| d.get("workloads"))
    {
        for workload in workloads {
            println!(
                "{:<28} {:>8} -> {:>8} est tokens  saved {:.1}%",
                workload.get("name").and_then(Value::as_str).unwrap_or("?"),
                get_num(workload, "tokens_before_est") as u64,
                get_num(workload, "tokens_after_est") as u64,
                get_num(workload, "saved_percent")
            );
        }
    }
    if let Some(timing) = value.get("timing") {
        println!(
            "timing median {:.0}us min {:.0}us p95 {:.0}us cv {:.3}",
            get_num(timing, "median_us"),
            get_num(timing, "min_us"),
            get_num(timing, "p95_us"),
            get_num(timing, "coefficient_of_variation")
        );
    }
}
