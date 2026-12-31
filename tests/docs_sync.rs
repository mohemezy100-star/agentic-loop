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
        assert!(doc.contains("0.4.0"), "version");
    }
    let spec = include_str!("../docs/SPEC.md");
    assert!(spec.contains("only inside MCP host"));
    assert!(spec.contains("14 MCP tools"));
    assert!(spec.contains("LICENSE"));
    assert!(!spec.contains("optional serve"));
    let changelog = include_str!("../CHANGELOG.md").replace("\r\n", "\n");
    assert!(changelog.starts_with("# Changelog\n\n## 0.4.0"));
    assert!(changelog.contains("Historical: 0.2.0"));
    let readme = include_str!("../README.md");
    assert!(readme.contains("not a standalone"));
    for forbidden in ["serve 8787", "DEEPSEEK_API_KEY=", "ANTHROPIC_API_KEY="] {
        assert!(!readme.contains(forbidden));
    }
    assert!(include_str!("../Cargo.toml").contains("version = \"0.4.0\""));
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
    assert!(h.contains("Codex | UNVERIFIED"));
    assert!(h.contains("Qoder | UNVERIFIED"));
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
    assert!(hosts.contains("Codex | UNVERIFIED"));
    assert!(hosts.contains("Claude Code | UNVERIFIED"));
    let threat = include_str!("../docs/THREAT_MODEL.md");
    for module in ["mcp", "host_cli", "safe_write", "persist", "sha256"] {
        assert!(threat.contains(module), "{module}");
    }
    assert!(threat.contains("asserted_by_host"));
    assert!(threat.contains("THREAT_MODEL_LEGACY"));
}

#[test]
fn host_status_docs_match_doctor() {
    use agentic_loop::doctor::{host_status, host_statuses};
    // VERIFIED without evidence is impossible.
    assert_eq!(host_status(""), "UNVERIFIED");
    assert_eq!(host_status("   "), "UNVERIFIED");
    assert_eq!(host_status("tests/conformance.rs"), "VERIFIED");
    let statuses = host_statuses();
    for host in ["codex", "claude", "deepseek", "qoder"] {
        let (_, status, evidence) = statuses
            .iter()
            .find(|(id, _, _)| *id == host)
            .expect("host listed");
        assert_eq!(*status, "UNVERIFIED", "{host}");
        assert!(evidence.is_empty(), "{host}");
    }
    let (_, status, evidence) = statuses
        .iter()
        .find(|(id, _, _)| *id == "generic")
        .expect("generic listed");
    assert_eq!(*status, "VERIFIED");
    assert!(!evidence.is_empty());
    // Docs agree: named hosts UNVERIFIED, generic VERIFIED/PASS.
    let compatibility = include_str!("../docs/COMPATIBILITY.md");
    let hosts = include_str!("../docs/HOSTS.md");
    let readme = include_str!("../README.md");
    for name in ["Codex", "Claude Code", "DeepSeek", "Qoder"] {
        assert!(
            compatibility.contains(&format!("| {name} | unrun | SIMULATED | UNVERIFIED |")),
            "{name} compatibility"
        );
        assert!(hosts.contains(&format!("| {name}")), "{name} hosts");
    }
    assert!(hosts.contains("UNVERIFIED"));
    assert!(!hosts.contains("NOT VERIFIED"));
    assert!(readme.contains("| generic-MCP | PASS (real binary, stdio) | PASS | PASS |"));
    // Install guides warn UNVERIFIED before any config block.
    for guide in [
        include_str!("../docs/install/codex.md"),
        include_str!("../docs/install/claude-code.md"),
        include_str!("../docs/install/deepseek.md"),
        include_str!("../docs/install/qoder.md"),
    ] {
        let warning = guide.find("UNVERIFIED").expect("warning present");
        assert!(warning < 200, "warning at top");
        if let Some(config) = guide.find("```") {
            assert!(warning < config, "warning before config");
        }
    }
}

#[test]
fn printed_config_matches_install_guides() {
    use agentic_loop::install::config_block;
    let guides = [
        ("codex", include_str!("../docs/install/codex.md")),
        (
            "claude-code",
            include_str!("../docs/install/claude-code.md"),
        ),
        ("deepseek", include_str!("../docs/install/deepseek.md")),
        ("qoder", include_str!("../docs/install/qoder.md")),
        (
            "generic-mcp",
            include_str!("../docs/install/generic-mcp.md"),
        ),
    ];
    for (host, guide) in guides {
        let printed = config_block(host, "/absolute/path/to/agentic-loop").expect("config");
        assert!(
            guide.replace("\r\n", "\n").contains(printed.trim_end()),
            "{host} guide drifted from printed config:\n{printed}"
        );
        assert!(
            guide.contains(&format!("install {host} --print")),
            "{host} guide missing print command"
        );
    }
}

#[test]
fn release_doc_names_current_candidate_and_unreleased_changelog() {
    let release = include_str!("../docs/RELEASE.md").replace("\r\n", "\n");
    let title = release.lines().next().expect("release title");
    assert!(title.contains("0.4.0"), "title names 0.4.0: {title}");
    assert!(!title.contains("0.3.2"), "title not 0.3.2: {title}");
    assert!(
        release.contains("## Historical record: 0.3.2"),
        "0.3.2 section labeled historical"
    );
    let changelog = include_str!("../CHANGELOG.md").replace("\r\n", "\n");
    let heading = changelog
        .lines()
        .find(|l| l.starts_with("## 0.4.0"))
        .expect("0.4.0 changelog heading");
    assert!(
        heading.contains("Unreleased"),
        "0.4.0 marked Unreleased: {heading}"
    );
}
