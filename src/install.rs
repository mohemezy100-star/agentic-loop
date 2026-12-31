//! Safe install command: list hosts and print documented MCP
//! config. Never writes files; `--write` is a clear error.

use std::path::Path;

use crate::doctor::host_statuses;

pub const HOST_IDS: [&str; 5] = ["codex", "claude-code", "deepseek", "qoder", "generic-mcp"];
const PLACEHOLDER: &str = "/absolute/path/to/agentic-loop";
const USAGE: &str = "usage: agentic-loop install --list | install <codex|claude-code|deepseek|qoder|generic-mcp> --print";

fn doctor_id(host: &str) -> &str {
    match host {
        "claude-code" => "claude",
        "generic-mcp" => "generic",
        other => other,
    }
}

fn status_of(host: &str) -> (&'static str, &'static str) {
    host_statuses()
        .into_iter()
        .find(|(id, _, _)| *id == doctor_id(host))
        .map(|(_, status, evidence)| (status, evidence))
        .unwrap_or(("UNVERIFIED", ""))
}

fn escape_json(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out
}

/// Documented config block for a host, binary path substituted.
/// Formats match docs/install guides exactly (docs_sync test).
pub fn config_block(host: &str, binary: &str) -> Option<String> {
    let escaped = escape_json(binary);
    match host {
        "codex" => Some(format!(
            "[mcp_servers.agentic-loop]\ncommand = \"{escaped}\"\nargs = [\"--workspace\", \"/absolute/path/to/workspace\"]\n"
        )),
        "claude-code" | "deepseek" | "qoder" | "generic-mcp" => Some(format!(
            "{{\"mcpServers\":{{\"agentic-loop\":{{\"command\":\"{escaped}\",\"args\":[\"--workspace\",\"/absolute/path/to/workspace\"]}}}}}}\n"
        )),
        _ => None,
    }
}

/// Pure renderer: returns (exit code, stdout, stderr).
pub fn render(args: &[String], executable: Option<&Path>) -> (i32, String, String) {
    let (code, stdout, stderr) = render_inner(args, executable);
    (
        code,
        crate::redact::redact(&stdout),
        crate::redact::redact(&stderr),
    )
}

fn render_inner(args: &[String], executable: Option<&Path>) -> (i32, String, String) {
    match args {
        [flag] if flag == "--list" => {
            let mut stdout = String::new();
            for host in HOST_IDS {
                let (status, evidence) = status_of(host);
                let evidence = if evidence.is_empty() { "none" } else { evidence };
                stdout.push_str(&format!("{host} {status} evidence={evidence}\n"));
            }
            (0, stdout, String::new())
        }
        [host, flag] if flag == "--write" && HOST_IDS.contains(&host.as_str()) => (
            2,
            String::new(),
            format!(
                "install {host} --write: refused; install never writes files. Use install {host} --print and paste the config yourself.\n"
            ),
        ),
        [host, flag] if flag == "--print" && HOST_IDS.contains(&host.as_str()) => {
            let (status, _) = status_of(host);
            let mut stderr = if status == "VERIFIED" {
                format!(
                    "host={host} status=VERIFIED verified transport only, not named host compatibility\n"
                )
            } else {
                format!(
                    "host={host} status=UNVERIFIED not tested in the real host; config is documented syntax only\n"
                )
            };
            let binary = match executable {
                Some(path) => path.display().to_string(),
                None => {
                    stderr.push_str(
                        "warning: executable path unresolved; keeping documented placeholder\n",
                    );
                    PLACEHOLDER.to_string()
                }
            };
            let stdout = config_block(host, &binary).unwrap_or_default();
            (0, stdout, stderr)
        }
        _ => (2, String::new(), format!("{USAGE}\n")),
    }
}
