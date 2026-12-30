# Project-local host config examples

Copy the example for your host into this project only. Never copy
these over global user config (`~/.codex`, `~/.claude`, `~/.gemini`).
No secrets belong in these files; the MCP server needs no API key.

Every example launches the same command from the project root:

```text
./target/release/agentic-loop mcp
```

Build it first with `cargo build --release`. Canonical rules live
once in `AGENTS.md`; current state lives in `STATE.md`.
