//! Step 88 reproducible bench: schema, determinism, baseline gate.

use agentic_loop::bench::{check, deterministic, parse_args, report};
use agentic_loop::json::{self, Value};

fn deterministic_json() -> String {
    let (section, failures) = deterministic(false);
    assert!(failures.is_empty(), "{failures:?}");
    json::stringify(&section).expect("json")
}

#[test]
fn deterministic_identical_across_same_seed_runs() {
    assert_eq!(deterministic_json(), deterministic_json());
}

#[test]
fn stable_json_schema_sorted_keys() {
    let (value, failures) = report(false);
    assert!(failures.is_empty(), "{failures:?}");
    let body = json::stringify(&value).expect("json");
    for key in [
        "\"schema_version\":1",
        "\"deterministic\"",
        "\"timing\"",
        "\"seed\"",
        "\"environment_class\"",
        "estimated tokens, not provider tokens",
    ] {
        assert!(body.contains(key), "missing {key}");
    }
    // Sorted top-level keys: arch before commit before deterministic.
    assert!(body.find("\"arch\"") < body.find("\"commit\""));
    assert!(body.find("\"commit\"") < body.find("\"deterministic\""));
    assert!(!body.contains("sk-fakesecret"), "no secret in report");
}

#[test]
fn baseline_check_passes_matching_fails_regression() {
    let (value, _) = report(false);
    assert!(check(&value, &value, false).is_empty());
    // Deterministic regression: inflate output_bytes by 10%.
    let mut regressed = value.clone();
    if let Value::Object(fields) = &mut regressed {
        for (key, field) in fields.iter_mut() {
            if key == "deterministic" {
                if let Value::Object(det) = field {
                    for (k, v) in det.iter_mut() {
                        if k == "persisted_bytes" {
                            *v = Value::Number(100_000.0);
                        }
                        if k == "mock_success" {
                            *v = Value::Number(0.0);
                        }
                    }
                }
            }
        }
    }
    let failures = check(&regressed, &value, false);
    assert!(
        failures.iter().any(|f| f.contains("persisted_bytes")),
        "{failures:?}"
    );
    assert!(
        failures.iter().any(|f| f.contains("mock_success")),
        "{failures:?}"
    );
}

#[test]
fn strict_timing_decision_logic() {
    let (value, _) = report(false);
    let mut slow = value.clone();
    if let Value::Object(fields) = &mut slow {
        for (key, field) in fields.iter_mut() {
            if key == "timing" {
                if let Value::Object(timing) = field {
                    for (k, v) in timing.iter_mut() {
                        if k == "median_us" {
                            if let Value::Number(n) = v {
                                *n = *n * 3.0 + 5000.0;
                            }
                        }
                    }
                }
            }
        }
    }
    // Report-only without strict; fails with strict same env class.
    assert!(check(&slow, &value, false).is_empty());
    assert!(check(&slow, &value, true)
        .iter()
        .any(|f| f.contains("strict timing")));
}

#[test]
fn cli_parsing_and_no_secret_access() {
    let args: Vec<String> = ["--quick", "--json", "--check", "bench/baseline.json"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let options = parse_args(&args).expect("parse");
    assert!(!options.full && options.json);
    assert_eq!(options.check.as_deref(), Some("bench/baseline.json"));
    assert!(parse_args(&["--bogus".to_string()]).is_err());
    assert!(parse_args(&["--check".to_string()]).is_err());
    // Bench source: no network/shell/secret env access.
    let source = include_str!("../src/bench.rs");
    for forbidden in [
        "TcpStream",
        "Command::new",
        "DEEPSEEK_API_KEY",
        "ANTHROPIC_API_KEY",
    ] {
        assert!(
            !source.contains(forbidden),
            "bench must not use {forbidden}"
        );
    }
}

#[test]
fn correctness_markers_and_redaction() {
    let (section, failures) = deterministic(false);
    assert!(failures.is_empty(), "{failures:?}");
    let body = json::stringify(&section).expect("json");
    assert!(body.contains("\"mock_success\":1"), "{body}");
    assert!(body.contains("\"tool_calls\":1"), "{body}");
    assert!(!body.contains("sk-fakesecret"), "{body}");
}
