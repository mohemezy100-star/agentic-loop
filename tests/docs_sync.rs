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
        assert!(doc.contains("0.3.0"), "version");
    }
    let spec = include_str!("../docs/SPEC.md");
    assert!(spec.contains("only inside MCP host"));
    assert!(spec.contains("14 MCP tools"));
    assert!(spec.contains("LICENSE"));
    assert!(!spec.contains("optional serve"));
    let changelog = include_str!("../CHANGELOG.md");
    assert!(changelog.starts_with("# Changelog\n\n## 0.3.0"));
    assert!(changelog.contains("Historical: 0.2.0"));
    let readme = include_str!("../README.md");
    assert!(readme.contains("not a standalone"));
    for forbidden in ["serve 8787", "DEEPSEEK_API_KEY=", "ANTHROPIC_API_KEY="] {
        assert!(!readme.contains(forbidden));
    }
    assert!(include_str!("../Cargo.toml").contains("version = \"0.3.0\""));
}
