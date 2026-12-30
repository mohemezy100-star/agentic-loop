#[test]
fn docs_host_only_version_and_no_standalone_instructions() {
    let readme = include_str!("../README.md");
    assert!(readme.contains("0.3.0"));
    assert!(readme.contains("only inside MCP host"));
    assert!(readme.contains("not a standalone"));
    for forbidden in ["serve 8787", "DEEPSEEK_API_KEY=", "ANTHROPIC_API_KEY="] {
        assert!(!readme.contains(forbidden), "{forbidden}");
    }
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains("version = \"0.3.0\""));
}
