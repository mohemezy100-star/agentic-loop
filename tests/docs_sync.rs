//! Step 89 docs sync: README/ARCH match code, baseline, limits.

use std::path::Path;

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|_| panic!("missing {path}"))
}

#[test]
fn version_matches_cargo_toml() {
    let cargo = read("Cargo.toml");
    let version = cargo
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("version");
    assert!(read("README.md").contains(version), "README version");
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
}

#[test]
fn every_mcp_tool_cli_and_env_var_documented() {
    let docs = format!("{}\n{}", read("README.md"), read("docs/ARCH.md"));
    for tool in [
        "agentic_compress",
        "agentic_context",
        "agentic_skeleton",
        "agentic_index",
        "agentic_rag",
        "agentic_prompt",
        "agentic_memory_store",
        "agentic_memory_recall",
        "agentic_state_read",
    ] {
        assert!(docs.contains(tool), "MCP tool {tool} undocumented");
        assert!(read("src/mcp.rs").contains(tool), "tool {tool} not in code");
    }
    for command in [
        "host",
        "mcp",
        "install",
        "doctor",
        "run",
        "serve",
        "bench",
        "version",
        "--quick",
        "--full",
        "--json",
        "--check",
        "--write-baseline",
        "--strict-timing",
        "--agents",
        "--dry-run",
        "--help",
    ] {
        assert!(docs.contains(command), "CLI {command} undocumented");
    }
    for var in [
        "DEEPSEEK_API_KEY",
        "ANTHROPIC_API_KEY",
        "AGENTIC_USER",
        "AGENTIC_PASSWORD",
        "AGENTIC_PASSWORD_HASH",
        "AGENTIC_ALLOW_CUSTOM_PROVIDER_URL",
        "AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST",
        "AGENTIC_CLI_AGENTS",
        "AGENTIC_TEST_COMMANDS",
        "AGENTIC_PORT",
        "AGENTIC_BENCH_COMMIT",
    ] {
        assert!(docs.contains(var), "env var {var} undocumented");
    }
}

#[test]
fn relative_links_exist() {
    for doc in ["README.md", "docs/ARCH.md"] {
        let text = read(doc);
        let base = Path::new(doc).parent().unwrap_or(Path::new(""));
        for part in text.split("](").skip(1) {
            let Some(link) = part.split(')').next() else {
                continue;
            };
            if link.starts_with("http") || link.starts_with('#') {
                continue;
            }
            let target = Path::new(env!("CARGO_MANIFEST_DIR")).join(base).join(link);
            assert!(target.exists(), "{doc} broken link {link}");
        }
    }
}

#[test]
fn bench_numbers_match_baseline_and_limitations_present() {
    let baseline: agentic_loop::json::Value =
        agentic_loop::json::parse(&read("bench/baseline.json")).expect("baseline");
    let deterministic = baseline.get("deterministic").expect("deterministic");
    let workloads = match deterministic.get("workloads") {
        Some(agentic_loop::json::Value::Array(items)) => items.clone(),
        _ => panic!("workloads"),
    };
    let context = &workloads[0];
    let before = match context.get("tokens_before_est") {
        Some(agentic_loop::json::Value::Number(n)) => *n as u64,
        _ => panic!("tokens_before_est"),
    };
    let after = match context.get("tokens_after_est") {
        Some(agentic_loop::json::Value::Number(n)) => *n as u64,
        _ => panic!("tokens_after_est"),
    };
    let readme = read("README.md");
    assert!(readme.contains(&format!("{before} to {after} estimated tokens")));
    for phrase in [
        "not an independent model",
        "not a standalone autonomous agent",
        "synthetic seeded repetitive fixture",
        "not expected",
        "Live provider and vendor CLI smoke unrun",
        "discovery-only",
        "descendants may survive",
        "Cookie Secure omitted",
        "estimates, not provider billing",
        "System curl dependency",
        "login is not configured",
        "HOST SMOKE PASS",
        "2024-11-05",
    ] {
        assert!(readme.contains(phrase), "missing limitation: {phrase}");
    }
}

#[test]
fn forbidden_stale_claims_absent() {
    let docs = format!("{}\n{}", read("README.md"), read("docs/ARCH.md"));
    for stale in [
        "complete full-stack agentic AI system",
        "works above",
        "src/settings.rs` |",
        "src/hash.rs",
        "src/state.rs",
        "src/http.rs",
        "src/cli.rs",
        "tests/acceptance.rs",
        "0.1.0",
        "cargo run --bin bench",
        "highest quality",
    ] {
        assert!(!docs.contains(stale), "stale claim present: {stale}");
    }
    // 99 percent must always be labeled synthetic/estimated nearby.
    for line in docs.lines() {
        if line.contains("99.0%") {
            assert!(
                line.contains("synthetic") || docs.contains("synthetic seeded repetitive"),
                "unlabeled 99 percent: {line}"
            );
        }
    }
}
