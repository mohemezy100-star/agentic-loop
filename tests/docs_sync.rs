#[test]
fn docs_agree_host_only_030() {
    let docs = [
        include_str!("../README.md"),
        include_str!("../docs/ARCH.md"),
        include_str!("../docs/SPEC.md"),
        include_str!("../CHANGELOG.md"),
        include_str!("../docs/RELEASE.md"),
        include_str!("../docs/FINAL_AUDIT.md"),
        include_str!("../STATE.md"),
    ];
    for doc in docs {
        assert!(doc.contains("0.3.2"), "version");
    }
    let spec = include_str!("../docs/SPEC.md");
    assert!(spec.contains("only inside MCP host"));
    assert!(spec.contains("14 MCP tools"));
    assert!(spec.contains("LICENSE"));
    assert!(!spec.contains("optional serve"));
    let changelog = include_str!("../CHANGELOG.md").replace("\r\n", "\n");
    assert!(changelog.starts_with("# Changelog\n\n## 0.3.2"));
    assert!(changelog.contains("Historical: 0.2.0"));
    let readme = include_str!("../README.md");
    assert!(readme.contains("not a standalone"));
    for forbidden in ["serve 8787", "DEEPSEEK_API_KEY=", "ANTHROPIC_API_KEY="] {
        assert!(!readme.contains(forbidden));
    }
    assert!(include_str!("../Cargo.toml").contains("version = \"0.3.2\""));
}

#[test]
fn metadata_and_state_are_current() {
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains("Host-only MCP compression"));
    assert!(!cargo.contains("Full-stack"));
    let state = include_str!("../STATE.md");
    assert!(state.lines().count() <= 120, "STATE line cap");
    assert!(state.split_whitespace().count() <= 700, "STATE word cap");
    assert_eq!(
        state
            .matches("agentic-loop-0.3.0-linux-x86_64.tar.gz")
            .count(),
        1
    );
    let done: u32 = state
        .split("Done through ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.split('.').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert!(done >= 94);
    assert!(state.contains("Next: ") || state.contains(&format!("Next: {}", done + 1)));
}

#[test]
fn license_matches_cargo() {
    assert!(include_str!("../LICENSE").starts_with("MIT License"));
    assert!(include_str!("../Cargo.toml").contains("license = \"MIT\""));
}

#[test]
fn hosts_matrix_honest() {
    let h = include_str!("../docs/HOSTS.md");
    assert!(h.contains("Generic MCP stdio host | VERIFIED"));
    assert!(h.contains("Codex | NOT VERIFIED"));
    assert!(h.contains("Qoder | NOT VERIFIED"));
    assert!(h.contains("cannot force a host"));
}

#[test]
fn docs_consistent_with_cargo() {
    let cargo = include_str!("../Cargo.toml");
    let version = cargo
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("version");
    assert!(cargo.contains("license = \"MIT\""));
    for doc in [
        include_str!("../README.md"),
        include_str!("../docs/SPEC.md"),
        include_str!("../docs/HOSTS.md"),
        include_str!("../STATE.md"),
    ] {
        assert!(doc.contains(version), "version {version}");
        assert!(!doc.contains("missing LICENSE"));
        assert!(!doc.contains("0.3.0 Host-Only"));
    }
    let hosts = include_str!("../docs/HOSTS.md");
    assert!(hosts.contains("Generic MCP stdio host | VERIFIED"));
    assert!(hosts.contains("Codex | NOT VERIFIED"));
    assert!(hosts.contains("Claude Code | NOT VERIFIED"));
    let threat = include_str!("../docs/THREAT_MODEL.md");
    for module in ["mcp", "host_cli", "safe_write", "persist", "sha256"] {
        assert!(threat.contains(module), "{module}");
    }
    assert!(threat.contains("asserted_by_host"));
    assert!(threat.contains("THREAT_MODEL_LEGACY"));
}
