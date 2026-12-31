# Install — Codex

## Status

- Status: UNVERIFIED — not claimed compatible.
- Version evidence: `agentic-loop 0.3.2` from `--version`, observed 2026-12-31.
- Host version evidence: none recorded; record the version the host itself reports.
- Doctor evidence: repo doctor: codex/wrapper, codex/entry, codex/command PASS; no fresh Codex session tool evidence.
- Snippet: documented syntax only — UNVERIFIED host, not presented as working.
- Caution: observed once: project config alone did not appear in the host MCP list; which config the host loads is unresolved.

## Print config

Print it with `agentic-loop install codex --print` (writes nothing; UNVERIFIED warning on stderr), or copy manually:

```toml
[mcp_servers.agentic-loop]
command = "/absolute/path/to/agentic-loop"
args = ["--workspace", "/absolute/path/to/workspace"]
```

## Paths

- Config path (doctor default): `.codex/config.toml`.
- Wrapper: `AGENTS.md`, referencing `AGENTS.md` and `STATE.md`.
- Binary: `target/release/agentic-loop`, built by `cargo build --release`.
- Scope: project-local only; do not edit home/global host config.
- Keys: 0 API keys; no env key material in the entry.

## Checklist

1. Run `cargo build --release` in the project root.
2. Run `./target/release/agentic-loop --version`; expect `agentic-loop 0.4.0`.
3. Back up `.codex/config.toml` to a dated `.bak` copy if it exists.
4. Edit the `agentic-loop` MCP entry only, with `command` set to the absolute binary path and `--workspace` pinned to the absolute workspace path; preserve every other entry and setting.
5. Confirm args pin the workspace and no API-key env entries exist.
6. Confirm wrapper `AGENTS.md` exists and is not a symlink.
7. Run `./target/release/agentic-loop doctor --host codex`.
8. Fix every FAIL by its hint; rerun doctor until 0 fail.
9. Open a fresh Codex session and collect the evidence below.

## Rollback

- Restore the dated `.bak` copy of `.codex/config.toml`, or remove only the `agentic-loop` entry.
- Leave the wrapper and all other entries untouched.
- Rerun doctor; expect the entry check to report the removed state.

## Evidence needed

- Host name and host-reported version, plus binary version `0.4.0`.
- Proof of the config path the host actually loads.
- Fresh session: initialize result and tools/list count = 14.
- One state read, one gate call, restart, state read, handoff.
- Mark VERIFIED only with that direct session evidence attached.
