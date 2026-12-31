# Install — Claude Code

## Status

- Status: UNVERIFIED — not claimed compatible.
- Version evidence: `agentic-loop 0.3.2` from `--version`, observed 2026-12-31.
- Host version evidence: none recorded; record the version the host itself reports.
- Doctor evidence: repo doctor: claude/wrapper PASS, claude/entry FAIL (`.mcp.json` absent); no fresh Claude Code session evidence.
- Snippet: documented syntax only — UNVERIFIED host, not presented as working.
- Caution: example file `agent/configs/claude-mcp.json` exists; host loading of `.mcp.json` is not verified here.

## Print config

Print it with `agentic-loop install claude-code --print` (writes nothing; UNVERIFIED warning on stderr), or copy manually:

```json
{"mcpServers":{"agentic-loop":{"command":"/absolute/path/to/agentic-loop","args":["--workspace","/absolute/path/to/workspace"]}}}
```

## Paths

- Config path (doctor default): `.mcp.json`.
- Wrapper: `CLAUDE.md`, referencing `AGENTS.md` and `STATE.md`.
- Binary: `target/release/agentic-loop`, built by `cargo build --release`.
- Scope: project-local only; do not edit home/global host config.
- Keys: 0 API keys; no env key material in the entry.

## Checklist

1. Run `cargo build --release` in the project root.
2. Run `./target/release/agentic-loop --version`; expect `agentic-loop 0.4.0`.
3. Back up `.mcp.json` to a dated `.bak` copy if it exists.
4. Edit the `agentic-loop` MCP entry only, with `command` set to the absolute binary path and `--workspace` pinned to the absolute workspace path; preserve every other entry and setting.
5. Confirm args pin the workspace and no API-key env entries exist.
6. Confirm wrapper `CLAUDE.md` exists and is not a symlink.
7. Run `./target/release/agentic-loop doctor --host claude`.
8. Fix every FAIL by its hint; rerun doctor until 0 fail.
9. Open a fresh Claude Code session and collect the evidence below.

## Rollback

- Restore the dated `.bak` copy of `.mcp.json`, or remove only the `agentic-loop` entry.
- Leave the wrapper and all other entries untouched.
- Rerun doctor; expect the entry check to report the removed state.

## Evidence needed

- Host name and host-reported version, plus binary version `0.4.0`.
- Proof of the config path the host actually loads.
- Fresh session: initialize result and tools/list count = 14.
- One state read, one gate call, restart, state read, handoff.
- Mark VERIFIED only with that direct session evidence attached.
