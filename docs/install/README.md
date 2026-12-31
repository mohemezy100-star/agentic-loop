# Install guides — agentic-loop 0.4.0

## Matrix

| Host | Status | Config (doctor default) | Wrapper | Snippet | Guide |
|---|---|---|---|---|---|
| Codex | UNVERIFIED | `.codex/config.toml` | `AGENTS.md` | none | [codex.md](codex.md) |
| Claude Code | UNVERIFIED | `.mcp.json` | `CLAUDE.md` | none | [claude-code.md](claude-code.md) |
| DeepSeek | UNVERIFIED | `agent/configs/generic-mcp.json` | `agent/DEEPSEEK_SYSTEM.md` | none | [deepseek.md](deepseek.md) |
| Qoder | UNVERIFIED | `agent/configs/generic-mcp.json` | `agent/QODER.md` | none | [qoder.md](qoder.md) |
| generic-MCP | VERIFIED (transport) | `agent/configs/generic-mcp.json` | `AGENTS.md` | verified | [generic-mcp.md](generic-mcp.md) |

## Rules

- Version evidence: `agentic-loop 0.4.0` from `--version`, observed 2026-12-31.
- Build: `cargo build --release`; binary `target/release/agentic-loop`. No package-registry install is proven or documented.
- Host-only MCP stdio; Rust2021 std-only; 0 API keys.
- Project-local config only; never edit home/global host config from these guides.
- Back up the config before editing; edit the `agentic-loop` entry only.
- Verify with `./target/release/agentic-loop doctor --host NAME`; any FAIL exits 1 with a fix hint.
- Doctor is read-only and verifies config shape only; it does not verify a vendor host.
- UNVERIFIED hosts get no snippet; each guide lists the session evidence required.
- Rollback: restore the backup or remove only the `agentic-loop` entry.
