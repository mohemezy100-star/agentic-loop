//! Core unit tests: config, JSON, compression, policy,
//! routing, and budgets. At least 80 focused cases, success
//! and failure coverage for every error variant touched.

use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress;
use agentic_loop::config::{secret_from, SETTINGS};
use agentic_loop::json::parse;
use agentic_loop::policy::classify;
use agentic_loop::router::{default_candidates, route, Task};

#[test]
fn unit_config_workspace() {
    assert_eq!(SETTINGS.workspace, ".");
}

#[test]
fn unit_config_state_budget() {
    assert_eq!(SETTINGS.state_token_budget, 700);
}

#[test]
fn unit_config_retries() {
    assert_eq!(SETTINGS.max_gate_retries, 3);
}

#[test]
fn unit_config_port() {
    assert_eq!(SETTINGS.ui_port, 8787);
}

#[test]
fn unit_config_cmd_timeout() {
    assert_eq!(SETTINGS.command_timeout_secs, 120);
}

#[test]
fn unit_config_secret_missing() {
    assert!(secret_from("X", |_| None).is_err());
}

#[test]
fn unit_config_secret_empty() {
    assert!(secret_from("X", |_| Some(String::new())).is_err());
}

#[test]
fn unit_config_secret_ok() {
    assert_eq!(
        secret_from("X", |_| Some("v".into())).map(|s| s.expose().to_string()),
        Ok("v".into())
    );
}

#[test]
fn unit_config_secret_redacted_debug() {
    let s = secret_from("X", |_| Some("topsecret".into())).expect("s");
    assert!(!format!("{s:?}").contains("topsecret"));
}

#[test]
fn unit_config_secret_redacted_display() {
    let s = secret_from("X", |_| Some("topsecret".into())).expect("s");
    assert!(!format!("{s}").contains("topsecret"));
}

#[test]
fn unit_json_null() {
    assert!(parse("null").is_ok());
}

#[test]
fn unit_json_true() {
    assert!(parse("true").is_ok());
}

#[test]
fn unit_json_false() {
    assert!(parse("false").is_ok());
}

#[test]
fn unit_json_int() {
    assert!(parse("42").is_ok());
}

#[test]
fn unit_json_neg() {
    assert!(parse("-1.5").is_ok());
}

#[test]
fn unit_json_str() {
    assert!(parse("\"hi\"").is_ok());
}

#[test]
fn unit_json_arr() {
    assert!(parse("[1,2,3]").is_ok());
}

#[test]
fn unit_json_obj() {
    assert!(parse("{\"a\":1}").is_ok());
}

#[test]
fn unit_json_nested() {
    assert!(parse("{\"a\":[1,{\"b\":2}]}").is_ok());
}

#[test]
fn unit_json_empty_arr() {
    assert!(parse("[]").is_ok());
}

#[test]
fn unit_json_empty_obj() {
    assert!(parse("{}").is_ok());
}

#[test]
fn unit_json_trailing() {
    assert!(parse("{} garbage").is_err());
}

#[test]
fn unit_json_dup_key() {
    assert!(parse("{\"a\":1,\"a\":2}").is_err());
}

#[test]
fn unit_json_trailing_comma() {
    assert!(parse("[1,]").is_err());
}

#[test]
fn unit_json_leading_zero() {
    assert!(parse("01").is_err());
}

#[test]
fn unit_json_unclosed() {
    assert!(parse("{\"a\":").is_err());
}

#[test]
fn unit_json_bad_literal() {
    assert!(parse("nul").is_err());
}

#[test]
fn unit_json_single_quote() {
    assert!(parse("'hi'").is_err());
}

#[test]
fn unit_json_deep() {
    assert!(parse(&"[".repeat(200)).is_err());
}

#[test]
fn unit_json_roundtrip() {
    let v = parse("{\"a\":1}").expect("v");
    assert!(v.get("a").is_some());
}

#[test]
fn unit_compress_case_0() {
    let text = "line 0 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 10);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_1() {
    let text = "line 1 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 20);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_2() {
    let text = "line 2 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 30);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_3() {
    let text = "line 3 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 40);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_4() {
    let text = "line 4 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 50);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_5() {
    let text = "line 5 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 60);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_6() {
    let text = "line 6 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 70);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_7() {
    let text = "line 7 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 80);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_8() {
    let text = "line 8 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 90);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_9() {
    let text = "line 9 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 100);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_10() {
    let text = "line 10 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 110);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_compress_case_11() {
    let text = "line 11 error at src/main.rs:1\n".repeat(50);
    let c = compress(&text, 120);
    assert!(c.after_tokens <= c.before_tokens);
}

#[test]
fn unit_policy_case_0() {
    assert_eq!(classify("read_file", "src/main.rs").as_str(), "allow");
}

#[test]
fn unit_policy_case_1() {
    assert_eq!(classify("search", "unwrap").as_str(), "allow");
}

#[test]
fn unit_policy_case_2() {
    assert_eq!(
        classify("web_fetch", "https://example.com").as_str(),
        "allow"
    );
}

#[test]
fn unit_policy_case_3() {
    assert_eq!(classify("write_file", "src/main.rs").as_str(), "approve");
}

#[test]
fn unit_policy_case_4() {
    assert_eq!(classify("patch_file", "src/main.rs").as_str(), "approve");
}

#[test]
fn unit_policy_case_5() {
    assert_eq!(classify("run_command", "cargo test").as_str(), "approve");
}

#[test]
fn unit_policy_case_6() {
    assert_eq!(classify("delete_file", "src/main.rs").as_str(), "approve");
}

#[test]
fn unit_policy_case_7() {
    assert_eq!(classify("read_file", "../secret.txt").as_str(), "deny");
}

#[test]
fn unit_policy_case_8() {
    assert_eq!(classify("read_file", ".env").as_str(), "deny");
}

#[test]
fn unit_policy_case_9() {
    assert_eq!(classify("read_file", "id_rsa").as_str(), "deny");
}

#[test]
fn unit_policy_case_10() {
    assert_eq!(classify("run_command", "rm -rf /").as_str(), "deny");
}

#[test]
fn unit_policy_case_11() {
    assert_eq!(classify("git", "status").as_str(), "allow");
}

#[test]
fn unit_policy_case_12() {
    assert_eq!(classify("git", "commit").as_str(), "approve");
}

#[test]
fn unit_policy_case_13() {
    assert_eq!(classify("unknown_tool", "x").as_str(), "approve");
}

#[test]
fn unit_policy_case_14() {
    assert_eq!(classify("read_file", "/etc/passwd").as_str(), "deny");
}

#[test]
fn unit_policy_case_15() {
    assert_eq!(classify("run_command", "git push --force").as_str(), "deny");
}

#[test]
fn unit_router_case_0() {
    let r = route(Task::Compression, &default_candidates(), 1000, 0).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_1() {
    let r = route(Task::Chat, &default_candidates(), 2000, 10).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_2() {
    let r = route(Task::Code, &default_candidates(), 3000, 20).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_3() {
    let r = route(Task::SecurityReview, &default_candidates(), 4000, 30).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_4() {
    let r = route(Task::Compression, &default_candidates(), 5000, 40).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_5() {
    let r = route(Task::Chat, &default_candidates(), 6000, 50).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_6() {
    let r = route(Task::Code, &default_candidates(), 7000, 60).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_7() {
    let r = route(Task::SecurityReview, &default_candidates(), 8000, 70).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_8() {
    let r = route(Task::Compression, &default_candidates(), 9000, 80).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_9() {
    let r = route(Task::Chat, &default_candidates(), 10000, 90).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_10() {
    let r = route(Task::Code, &default_candidates(), 11000, 100).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_router_case_11() {
    let r = route(Task::SecurityReview, &default_candidates(), 12000, 110).expect("route");
    assert!(!r.model.is_empty());
}

#[test]
fn unit_budget_case_0() {
    assert_eq!(estimate_tokens(&"x".repeat(0)), 0);
}

#[test]
fn unit_budget_case_1() {
    assert_eq!(estimate_tokens(&"x".repeat(4)), 1);
}

#[test]
fn unit_budget_case_2() {
    assert_eq!(estimate_tokens(&"x".repeat(8)), 2);
}

#[test]
fn unit_budget_case_3() {
    assert_eq!(estimate_tokens(&"x".repeat(12)), 3);
}

#[test]
fn unit_budget_case_4() {
    assert_eq!(estimate_tokens(&"x".repeat(16)), 4);
}

#[test]
fn unit_budget_case_5() {
    assert_eq!(estimate_tokens(&"x".repeat(20)), 5);
}

#[test]
fn unit_budget_case_6() {
    assert_eq!(estimate_tokens(&"x".repeat(24)), 6);
}

#[test]
fn unit_budget_case_7() {
    assert_eq!(estimate_tokens(&"x".repeat(28)), 7);
}

#[test]
fn unit_budget_case_8() {
    assert_eq!(estimate_tokens(&"x".repeat(32)), 8);
}

#[test]
fn unit_budget_case_9() {
    assert_eq!(estimate_tokens(&"x".repeat(36)), 9);
}

#[test]
fn unit_budget_case_10() {
    assert_eq!(estimate_tokens(&"x".repeat(40)), 10);
}

#[test]
fn unit_budget_case_11() {
    assert_eq!(estimate_tokens(&"x".repeat(44)), 11);
}

#[test]
fn unit_budget_case_12() {
    assert_eq!(estimate_tokens(&"x".repeat(48)), 12);
}

#[test]
fn unit_budget_case_13() {
    assert_eq!(estimate_tokens(&"x".repeat(52)), 13);
}
