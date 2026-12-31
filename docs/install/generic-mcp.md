# Install — generic-MCP

## Status

- Status: VERIFIED for generic MCP stdio transport only.
- Version evidence: `agentic-loop 0.3.2` from `--version`, observed 2026-12-31.
- Transport evidence: initialize, tools/list 14 tools, state_write, restart, state_read, plan, gate, handoff in a temp dir, exit 0 (`docs/HOSTS.md`).
- Doctor evidence: repo `doctor --host generic` = 9 pass, 1 warn (relative command), 0 fail.
- Named hosts remain separately UNVERIFIED; this guide verifies no vendor host.

## Paths

- Config path (doctor default): `agent/configs/generic-mcp.json`.
- Wrapper: `AGENTS.md`, referencing `STATE.md`.
- Binary: `target/release/agentic-loop`, built by `cargo build --release`.
- Scope: project-local only; do not edit home/global host config.
- Keys: 0 API keys; no env key material in the entry.

## Verified snippet

Print it with `agentic-loop install generic-mcp --print` (writes nothing), or copy manually:

```json
{"mcpServers":{"agentic-loop":{"command":"/absolute/path/to/agentic-loop","args":["--workspace","/absolute/path/to/workspace"]}}}
```

- Replace the placeholder with the absolute path to the built binary.
- Relative command paths WARN in doctor: launch cwd can break the entry.

## Checklist

1. Run `cargo build --release` in the project root.
2. Run `./target/release/agentic-loop --version`; expect `agentic-loop 0.4.0`.
3. Back up the target config file to a dated `.bak` copy if it exists.
4. Edit the `agentic-loop` MCP entry only, using the verified snippet shape.
5. Confirm args pin the workspace and no API-key env entries exist.
6. Confirm wrapper `AGENTS.md` exists and is not a symlink.
7. Run `./target/release/agentic-loop doctor --host generic`.
8. Fix every FAIL by its hint; rerun doctor until 0 fail.
9. Start the host; confirm initialize succeeds and tools/list = 14.

## Rollback

- Restore the dated `.bak` copy, or remove only the `agentic-loop` entry.
- Leave the wrapper and all other entries untouched.
- Rerun doctor; expect the entry check to report the removed state.

## Evidence needed

- None for generic stdio transport at 0.4.0.
- Re-verify after any binary, protocol, or tool-count change.
