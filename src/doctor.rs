//! Read-only installation doctor: config, wrapper, workspace, and
//! tool-surface checks for every listed MCP host.
//!
//! Doctor never writes, installs, executes the configured command,
//! or uses the network. It only reads files and runs the in-process
//! MCP `initialize` + `tools/list` handshake (no tool call).

use std::path::{Path, PathBuf};

use crate::json::{self, Value};

// ============================ SETTINGS ============================
// Expected MCP tool count (src/mcp.rs TOOLS table).
pub const EXPECTED_TOOLS: usize = 14;
/// Scan cap for STATE.md: it is a <=700-estimated-token handoff
/// by protocol, so 1 MiB (the state.json cap) is generous while
/// keeping the scan read bounded.
pub const MAX_STATE_MD_SCAN_BYTES: usize = 1024 * 1024;
/// Exit code when a state scan finds secret-pattern findings:
/// distinct from clean (0) and from usage/IO error (1, the
/// existing doctor FAIL code).
pub const SCAN_FINDINGS_EXIT: i32 = 3;
// ==================================================================

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub host: Option<String>,
    pub config: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub scan_state: bool,
}

struct Host {
    id: &'static str,
    config_rel: &'static str,
    wrapper_rel: &'static str,
    toml: bool,
    /// Real-host evidence reference; empty means UNVERIFIED.
    evidence: &'static str,
}

/// Host status from evidence: VERIFIED only with a non-empty
/// evidence reference; default is UNVERIFIED.
pub fn host_status(evidence: &str) -> &'static str {
    if evidence.trim().is_empty() {
        "UNVERIFIED"
    } else {
        "VERIFIED"
    }
}

/// (host, status, evidence) for every listed host.
pub fn host_statuses() -> Vec<(&'static str, &'static str, &'static str)> {
    HOSTS
        .iter()
        .map(|host| (host.id, host_status(host.evidence), host.evidence))
        .collect()
}

const HOSTS: [Host; 5] = [
    Host {
        id: "codex",
        config_rel: ".codex/config.toml",
        wrapper_rel: "AGENTS.md",
        toml: true,
        evidence: "",
    },
    Host {
        id: "claude",
        config_rel: ".mcp.json",
        wrapper_rel: "CLAUDE.md",
        toml: false,
        evidence: "",
    },
    Host {
        id: "deepseek",
        config_rel: "agent/configs/generic-mcp.json",
        wrapper_rel: "agent/DEEPSEEK_SYSTEM.md",
        toml: false,
        evidence: "",
    },
    Host {
        id: "qoder",
        config_rel: "agent/configs/generic-mcp.json",
        wrapper_rel: "agent/QODER.md",
        toml: false,
        evidence: "",
    },
    Host {
        id: "generic",
        config_rel: "agent/configs/generic-mcp.json",
        wrapper_rel: "AGENTS.md",
        toml: false,
        evidence: "tests/conformance.rs real binary stdio: initialize, tools/list=14, gate/handoff",
    },
];

fn host_by_name(name: &str) -> Option<&'static Host> {
    let normalized = name.to_ascii_lowercase();
    let id = match normalized.as_str() {
        "codex" => "codex",
        "claude" | "claude-code" | "claude_code" => "claude",
        "deepseek" => "deepseek",
        "qoder" => "qoder",
        "generic" | "generic-mcp" | "generic_mcp" => "generic",
        _ => return None,
    };
    HOSTS.iter().find(|host| host.id == id)
}

/// Parse `doctor [--host NAME] [--config PATH]`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--host" => {
                let value = args.get(i + 1).ok_or("--host needs a name")?;
                if host_by_name(value).is_none() {
                    return Err(format!(
                        "unknown host: {value} (codex|claude|deepseek|qoder|generic)"
                    ));
                }
                options.host = Some(value.clone());
                i += 2;
            }
            "--workspace" => {
                let value = args.get(i + 1).ok_or("--workspace needs a path")?;
                options.workspace = Some(PathBuf::from(value));
                i += 2;
            }
            "--scan-state" => {
                options.scan_state = true;
                i += 1;
            }
            "--config" => {
                let value = args.get(i + 1).ok_or("--config needs a path")?;
                options.config = Some(PathBuf::from(value));
                i += 2;
            }
            other => return Err(format!("unknown doctor argument: {other}")),
        }
    }
    if options.config.is_some() && options.host.is_none() {
        return Err("--config needs --host".to_string());
    }
    if options.scan_state && (options.host.is_some() || options.config.is_some()) {
        return Err("--scan-state cannot combine with --host or --config".to_string());
    }
    Ok(options)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Pass,
    Warn,
    Fail,
}

struct Report {
    lines: Vec<String>,
    pass: usize,
    warn: usize,
    fail: usize,
}

impl Report {
    fn new() -> Report {
        Report {
            lines: Vec::new(),
            pass: 0,
            warn: 0,
            fail: 0,
        }
    }
    fn add(&mut self, level: Level, check: &str, detail: &str, fix: &str) {
        let tag = match level {
            Level::Pass => {
                self.pass += 1;
                "PASS"
            }
            Level::Warn => {
                self.warn += 1;
                "WARN"
            }
            Level::Fail => {
                self.fail += 1;
                "FAIL"
            }
        };
        if level == Level::Pass {
            self.lines.push(format!("{tag} {check}: {detail}"));
        } else {
            self.lines
                .push(format!("{tag} {check}: {detail}; fix: {fix}"));
        }
    }
    fn render(&self) -> (i32, String) {
        let mut out = self.lines.clone();
        out.push(format!(
            "doctor: {} pass, {} warn, {} fail",
            self.pass, self.warn, self.fail
        ));
        (if self.fail > 0 { 1 } else { 0 }, out.join("\n"))
    }
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn check_package(workspace: &Path, report: &mut Report) {
    let version = env!("CARGO_PKG_VERSION");
    let Some(cargo) = read(&workspace.join("Cargo.toml")) else {
        report.add(
            Level::Warn,
            "version/package",
            &format!("binary {version}; no Cargo.toml in workspace"),
            "run doctor in the project root to verify package metadata",
        );
        return;
    };
    let mut section = "";
    let mut name_ok = false;
    let mut version_ok = false;
    let mut edition_ok = false;
    let mut deps = 0usize;
    for line in cargo.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line;
            continue;
        }
        if section == "[package]" {
            if line == "name = \"agentic-loop\"" {
                name_ok = true;
            }
            if line == format!("version = \"{version}\"") {
                version_ok = true;
            }
            if line == "edition = \"2021\"" {
                edition_ok = true;
            }
        }
        if section == "[dependencies]" && !line.is_empty() && !line.starts_with('#') {
            deps += 1;
        }
    }
    if name_ok && version_ok && edition_ok && deps == 0 {
        report.add(
            Level::Pass,
            "version/package",
            &format!("agentic-loop {version}, Rust2021, 0 dependencies"),
            "",
        );
    } else {
        report.add(
            Level::Fail,
            "version/package",
            &format!(
                "name_ok={name_ok} version_ok={version_ok} edition2021={edition_ok} dependencies={deps}"
            ),
            "match Cargo.toml package to the binary version, edition 2021, empty [dependencies]",
        );
    }
    match read(&workspace.join("README.md")) {
        Some(readme) if readme.contains(version) => report.add(
            Level::Pass,
            "version/readme",
            &format!("README names {version}"),
            "",
        ),
        _ => report.add(
            Level::Warn,
            "version/readme",
            "README missing or version not named",
            "name the binary version in README.md",
        ),
    }
}

fn check_workspace(workspace: &Path, report: &mut Report) {
    if workspace.is_dir() {
        report.add(
            Level::Pass,
            "workspace",
            &workspace.display().to_string(),
            "",
        );
    } else {
        report.add(
            Level::Fail,
            "workspace",
            &format!("{} is not a directory", workspace.display()),
            "run doctor from the project root",
        );
        return;
    }
    let state = workspace.join("STATE.md");
    if state.is_symlink() {
        report.add(
            Level::Fail,
            "state/symlink",
            "STATE.md is a symlink",
            "replace the symlink with a regular STATE.md file in the workspace",
        );
    } else {
        match read(&state) {
            Some(text) if !text.trim().is_empty() => {
                report.add(Level::Pass, "state", "STATE.md regular file, non-empty", "");
            }
            _ => report.add(
                Level::Fail,
                "state",
                "STATE.md missing or empty",
                "create STATE.md in the workspace root",
            ),
        }
    }
    let agentic = workspace.join(".agentic");
    if agentic.is_symlink() {
        report.add(
            Level::Fail,
            "state/symlink",
            ".agentic is a symlink",
            "replace the symlink with a regular .agentic directory",
        );
        return;
    }
    let state_json = agentic.join("state.json");
    if !state_json.exists() {
        report.add(
            Level::Warn,
            "state/json",
            ".agentic/state.json absent (no MCP state yet)",
            "none required; first state_write creates it",
        );
        return;
    }
    let parsed = read(&state_json).and_then(|raw| json::parse(&raw).ok());
    let schema_ok = parsed
        .as_ref()
        .and_then(|root| root.get("version"))
        .map(|value| matches!(value, Value::Number(n) if *n == 1.0))
        .unwrap_or(false);
    if schema_ok {
        report.add(Level::Pass, "state/json", "schema version 1", "");
        // Migration status, read-only: gate schema from stored
        // evidence plus schema 1 backup file name only, never
        // backup content.
        let evidence = parsed
            .as_ref()
            .and_then(|root| root.get("gate_evidence"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let label = crate::persist::gate_schema_label(evidence);
        let backups: Vec<String> = std::fs::read_dir(&agentic)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .filter(|name| name.starts_with(crate::persist::SCHEMA1_BACKUP_PREFIX))
                    .collect()
            })
            .unwrap_or_default();
        let backup_detail = if backups.is_empty() {
            "schema1_backup=none".to_string()
        } else {
            format!("schema1_backup={}", backups.join(","))
        };
        let level = if label.starts_with('1') {
            Level::Warn
        } else {
            Level::Pass
        };
        report.add(
            level,
            "state/migration",
            &format!("gate_schema={label} {backup_detail}"),
            "",
        );
    } else {
        report.add(
            Level::Fail,
            "state/json",
            ".agentic/state.json corrupt or schema version not 1",
            "repair or remove state.json manually; doctor does not edit it",
        );
    }
}

fn check_tools(workspace: &Path, report: &mut Report) {
    let mut session = crate::mcp::Session::default();
    let init = crate::mcp::handle_line_session(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        workspace,
        &mut session,
    )
    .unwrap_or_default();
    let list = crate::mcp::handle_line_session(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        workspace,
        &mut session,
    )
    .unwrap_or_default();
    let names: Vec<String> = json::parse(&list)
        .ok()
        .and_then(|root| {
            root.get("result")
                .and_then(|result| result.get("tools"))
                .cloned()
        })
        .and_then(|tools| match tools {
            Value::Array(items) => Some(
                items
                    .iter()
                    .filter_map(|tool| tool.get("name").and_then(Value::as_str).map(str::to_string))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let required = ["agentic_state_read", "agentic_gate", "agentic_handoff"];
    let ok = init.contains("agentic-loop")
        && names.len() == EXPECTED_TOOLS
        && required.iter().all(|name| names.iter().any(|n| n == name));
    if ok {
        report.add(
            Level::Pass,
            "tools",
            &format!("initialize ok, tools/list = {EXPECTED_TOOLS}"),
            "",
        );
    } else {
        report.add(
            Level::Fail,
            "tools",
            &format!("initialize/tools/list returned {} tools", names.len()),
            "rebuild from source; expected exactly 14 MCP tools",
        );
    }
}

struct Entry {
    command: String,
    args: Vec<String>,
    env_keys: Vec<String>,
    version: Option<String>,
}

fn json_entry(text: &str) -> Option<Entry> {
    let root = json::parse(text).ok()?;
    let entry = root.get("mcpServers")?.get("agentic-loop")?;
    let command = entry.get("command")?.as_str()?.to_string();
    let args = match entry.get("args") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    let env_keys = match entry.get("env") {
        Some(Value::Object(fields)) => fields.iter().map(|(key, _)| key.clone()).collect(),
        _ => Vec::new(),
    };
    let version = entry
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(Entry {
        command,
        args,
        env_keys,
        version,
    })
}

fn toml_value(line: &str) -> Option<String> {
    let (_, value) = line.split_once('=')?;
    let value = value.trim().trim_matches('"').trim_matches('\'');
    Some(value.to_string())
}

fn toml_entry(text: &str) -> Option<Entry> {
    let mut in_section = false;
    let mut command: Option<String> = None;
    let mut args: Vec<String> = Vec::new();
    let mut env_keys: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_section = line == "[mcp_servers.agentic-loop]";
            if line.starts_with("[mcp_servers.agentic-loop.env]") {
                in_section = false;
                continue;
            }
            continue;
        }
        if !in_section || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("command") {
            if rest.trim_start().starts_with('=') {
                command = toml_value(line);
            }
        } else if let Some(rest) = line.strip_prefix("args") {
            if rest.trim_start().starts_with('=') {
                let value = toml_value(line).unwrap_or_default();
                let inner = value.trim_start_matches('[').trim_end_matches(']');
                args = inner
                    .split(',')
                    .map(|item| item.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|item| !item.is_empty())
                    .collect();
            }
        } else if line.contains("API_KEY") || line.contains("_TOKEN") {
            env_keys.push(line.to_string());
        }
    }
    Some(Entry {
        command: command?,
        args,
        env_keys,
        version: None,
    })
}

fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn check_host(workspace: &Path, host: &Host, config_override: Option<&Path>, report: &mut Report) {
    let prefix = host.id;
    // Wrapper: host instruction entry pointing at AGENTS.md/STATE.md.
    let wrapper = workspace.join(host.wrapper_rel);
    if wrapper.is_symlink() {
        report.add(
            Level::Fail,
            &format!("{prefix}/wrapper"),
            &format!("{} is a symlink", host.wrapper_rel),
            "replace the symlink with a regular wrapper file",
        );
    } else {
        match read(&wrapper) {
            Some(text) if text.contains("AGENTS.md") || text.contains("STATE.md") => {
                report.add(
                    Level::Pass,
                    &format!("{prefix}/wrapper"),
                    host.wrapper_rel,
                    "",
                );
            }
            Some(_) => report.add(
                Level::Fail,
                &format!("{prefix}/wrapper"),
                &format!(
                    "{} does not reference AGENTS.md or STATE.md",
                    host.wrapper_rel
                ),
                "insert wrapper reference to AGENTS.md and STATE.md",
            ),
            None => report.add(
                Level::Fail,
                &format!("{prefix}/wrapper"),
                &format!("bare entry: wrapper missing ({})", host.wrapper_rel),
                &format!("insert wrapper file {}", host.wrapper_rel),
            ),
        }
    }
    // Config entry.
    let config_path = match config_override {
        Some(path) if path.is_absolute() => path.to_path_buf(),
        Some(path) => workspace.join(path),
        None => workspace.join(host.config_rel),
    };
    let Some(text) = read(&config_path) else {
        report.add(
            Level::Fail,
            &format!("{prefix}/entry"),
            &format!("config missing: {}", config_path.display()),
            &format!(
                "create {} with an agentic-loop MCP entry, or pass --config PATH",
                host.config_rel
            ),
        );
        return;
    };
    let entry = if host.toml {
        toml_entry(&text)
    } else {
        json_entry(&text)
    };
    let Some(entry) = entry else {
        report.add(
            Level::Fail,
            &format!("{prefix}/entry"),
            &format!(
                "no agentic-loop entry with command in {}",
                config_path.display()
            ),
            "insert mcpServers.agentic-loop entry with absolute command and --workspace pin",
        );
        return;
    };
    report.add(
        Level::Pass,
        &format!("{prefix}/entry"),
        &format!("{} in {}", entry.command, config_path.display()),
        "",
    );
    match entry.args.as_slice() {
        [] => report.add(
            Level::Warn,
            &format!("{prefix}/args"),
            "workspace not pinned; launch cwd decides state location",
            "set args to [--workspace, /absolute/workspace/path]",
        ),
        [flag, pin] if flag == "--workspace" => {
            let pin_path = Path::new(pin);
            if !pin_path.is_absolute() {
                report.add(
                    Level::Warn,
                    &format!("{prefix}/args"),
                    &format!("workspace pin is relative: {pin}"),
                    "use an absolute workspace path",
                );
            } else if pin_path.canonicalize().ok().as_deref() != Some(workspace) {
                report.add(
                    Level::Fail,
                    &format!("{prefix}/args"),
                    &format!(
                        "workspace pin {pin} != doctor workspace {}",
                        workspace.display()
                    ),
                    "pin the workspace this config serves, or run doctor there",
                );
            } else {
                report.add(
                    Level::Pass,
                    &format!("{prefix}/args"),
                    &format!("workspace pinned: {pin}"),
                    "",
                );
            }
        }
        _ => report.add(
            Level::Fail,
            &format!("{prefix}/args"),
            &format!(
                "args must be [] or [--workspace, PATH], found {:?}",
                entry.args
            ),
            "remove other args; only the workspace pin is allowed",
        ),
    }
    let key_like: Vec<&String> = entry
        .env_keys
        .iter()
        .filter(|key| {
            let upper = key.to_ascii_uppercase();
            upper.contains("API_KEY") || upper.contains("_TOKEN") || upper.contains("SECRET")
        })
        .collect();
    if !key_like.is_empty() {
        report.add(
            Level::Fail,
            &format!("{prefix}/keys"),
            "config entry carries API key material; 0 API keys required",
            "remove env keys from the entry; the host owns provider access",
        );
    }
    if let Some(version) = &entry.version {
        if version != env!("CARGO_PKG_VERSION") {
            report.add(
                Level::Warn,
                &format!("{prefix}/version"),
                &format!(
                    "entry pins version {version}, binary is {}",
                    env!("CARGO_PKG_VERSION")
                ),
                "update the entry version or remove the pin",
            );
        }
    }
    // Command resolution: never executed, only stat-checked.
    let command_path = Path::new(&entry.command);
    if !entry.command.contains('/') && !entry.command.contains('\\') {
        report.add(
            Level::Fail,
            &format!("{prefix}/command"),
            &format!("bare command name: {}", entry.command),
            "insert wrapper path: use the absolute path to the agentic-loop binary",
        );
        return;
    }
    let resolved = if command_path.is_absolute() {
        command_path.to_path_buf()
    } else {
        report.add(
            Level::Warn,
            &format!("{prefix}/command"),
            &format!("relative command path: {}", entry.command),
            "use an absolute command path so launch cwd cannot break the entry",
        );
        workspace.join(command_path)
    };
    if !resolved.exists() {
        report.add(
            Level::Fail,
            &format!("{prefix}/command"),
            &format!("command not found: {}", resolved.display()),
            "run cargo build --release, then point command at target/release/agentic-loop",
        );
        return;
    }
    if !executable(&resolved) {
        report.add(
            Level::Fail,
            &format!("{prefix}/command"),
            &format!("command not executable: {}", resolved.display()),
            "chmod +x the binary or rebuild with cargo build --release",
        );
        return;
    }
    report.add(
        Level::Pass,
        &format!("{prefix}/command"),
        &resolved.display().to_string(),
        "",
    );
    // Stale release binary: older than the package manifest.
    let binary_mtime = std::fs::metadata(&resolved)
        .and_then(|meta| meta.modified())
        .ok();
    let cargo_mtime = std::fs::metadata(workspace.join("Cargo.toml"))
        .and_then(|meta| meta.modified())
        .ok();
    if let (Some(binary), Some(cargo)) = (binary_mtime, cargo_mtime) {
        if binary < cargo && entry.command.contains("target/release") {
            report.add(
                Level::Warn,
                &format!("{prefix}/version"),
                "release binary older than Cargo.toml; may be a stale version",
                "run cargo build --release and re-check --version",
            );
        }
    }
}

/// Scan workspace state files for stored secret patterns.
/// Read-only, bounded reads through pinned containment, counts
/// by category only: no secret value, fragment, or line
/// content is ever printed. Exit 0 clean (absent files are not
/// errors), 3 findings present, 1 scan error (oversized,
/// symlink escape, invalid UTF-8, IO).
pub fn scan_state(workspace: &Path) -> (i32, String) {
    let canonical = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let workspace = &canonical;
    let targets: [(&str, usize); 3] = [
        (".agentic/state.json", crate::persist::MAX_STATE_BYTES),
        (".agentic/memory.jsonl", crate::memory::MAX_MEMORY_BYTES),
        ("STATE.md", MAX_STATE_MD_SCAN_BYTES),
    ];
    let mut lines = Vec::new();
    let mut findings = 0usize;
    let mut errors = 0usize;
    for (rel, cap) in targets {
        let path = workspace.join(rel);
        // Bounded tail read: at most cap+1 bytes are loaded, so
        // an oversized file is an error, never an unbounded read
        // and never a partial scan. Canonical containment
        // rejects a symlink pointing outside the workspace.
        match crate::safe_write::read_checked_tail(workspace, &path, cap + 1) {
            Ok(None) => lines.push(format!("scan {rel}: absent")),
            Ok(Some((_, total))) if total > cap as u64 => {
                errors += 1;
                lines.push(format!(
                    "scan {rel}: error oversized bytes={total} cap={cap}"
                ));
            }
            Ok(Some((bytes, _))) => match String::from_utf8(bytes) {
                Ok(text) => {
                    let counts = crate::redact::scan(&text);
                    if counts.total() == 0 {
                        lines.push(format!("scan {rel}: clean findings=0"));
                    } else {
                        findings += counts.total();
                        let by_category: Vec<String> = counts
                            .categories()
                            .iter()
                            .map(|(name, count)| format!("{name}={count}"))
                            .collect();
                        lines.push(format!(
                            "scan {rel}: findings total={} {}",
                            counts.total(),
                            by_category.join(" ")
                        ));
                    }
                }
                Err(_) => {
                    errors += 1;
                    lines.push(format!("scan {rel}: error invalid_utf8"));
                }
            },
            Err(_) => {
                errors += 1;
                lines.push(format!("scan {rel}: error unreadable_or_escapes_workspace"));
            }
        }
    }
    lines.push(format!(
        "doctor scan-state: {findings} findings, {errors} errors"
    ));
    if findings > 0 {
        lines.push(
            "guidance: rotate the exposed credential first, then remove or replace the stored value manually; redacting the file does not undo exposure, and editing memory text invalidates its hash. No auto-fix is performed."
                .to_string(),
        );
    }
    let code = if errors > 0 {
        1
    } else if findings > 0 {
        SCAN_FINDINGS_EXIT
    } else {
        0
    };
    (code, crate::redact::redact(&lines.join("\n")))
}

/// Run all doctor checks. Returns (exit code, report text).
/// Exit 1 when any check FAILs, else 0. Read-only. With
/// `--scan-state`, runs only the state secret scan instead.
pub fn run(workspace: &Path, options: &Options) -> (i32, String) {
    if options.scan_state {
        return scan_state(workspace);
    }
    let canonical = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let workspace = &canonical;
    let mut report = Report::new();
    for (host, status, evidence) in host_statuses() {
        let detail = if evidence.is_empty() {
            format!("host={host} status={status} evidence=none")
        } else {
            format!("host={host} status={status} evidence={evidence}")
        };
        report.add(Level::Pass, &format!("{host}/status"), &detail, "");
    }
    check_package(workspace, &mut report);
    check_workspace(workspace, &mut report);
    check_tools(workspace, &mut report);
    match &options.host {
        Some(name) => match host_by_name(name) {
            Some(host) => check_host(workspace, host, options.config.as_deref(), &mut report),
            None => report.add(
                Level::Fail,
                "host",
                &format!("unknown host: {name}"),
                "use --host codex|claude|deepseek|qoder|generic",
            ),
        },
        None => {
            for host in &HOSTS {
                check_host(workspace, host, None, &mut report);
            }
        }
    }
    let (code, text) = report.render();
    (code, crate::redact::redact(&text))
}
