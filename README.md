# agentic-loop — 0.3.2 Host-Only Edition

**agentic-loop works only inside MCP host agents** such as Codex
and Claude Code. It is **not a standalone agent, dashboard, or
provider client**. With no arguments it is only an MCP stdio
server launched by a host; terminal launch is refused. The host
owns reasoning, file editing, shell execution, approvals, and
provider access. This layer provides compression, state, plan,
gate, and handoff tools over MCP. No provider keys enter this
process.

Version **0.3.2 Host-Only Edition**. Rust 2021, std-only, zero
crates. License: MIT (see LICENSE). Publish BLOCKED only by
owner tag/publish authorization.

## Build and host configuration

```sh
cargo build --release
./target/release/agentic-loop --help
./target/release/agentic-loop --version
```

Codex `.codex/config.toml`:

```toml
[mcp_servers.agentic-loop]
command = "./target/release/agentic-loop"
args = []
```

Claude Code:

```sh
claude mcp add agentic-loop -- ./target/release/agentic-loop
```

Generic MCP host:

```json
{"mcpServers":{"agentic-loop":{"command":"./target/release/agentic-loop","args":[]}}}
```

`--help` and `--version` are installation diagnostics only; they
execute no tasks, open no server, and mutate no state. Every
other invocation is rejected. MCP `initialize` must complete
before any tool call.

## MCP tools

`agentic_compress`, `agentic_context`, `agentic_skeleton`,
`agentic_index`, `agentic_rag`, `agentic_prompt`,
`agentic_memory_store`, `agentic_memory_recall`,
`agentic_state_read`, `agentic_state_write`,
`agentic_tool_output`, `agentic_plan`, `agentic_gate`,
`agentic_handoff`. Persistence is under `.agentic/state.json`
when invoked through MCP tools.

Architecture: [docs/ARCH.md](docs/ARCH.md). Audit:
[docs/FINAL_AUDIT.md](docs/FINAL_AUDIT.md). Release:
[docs/RELEASE.md](docs/RELEASE.md). State: [STATE.md](STATE.md).

## Limitations

Host-only by design; no standalone operation. Token counts are
estimates. Bench is library/test code on synthetic seeded
repetitive fixtures, not an operational subcommand and not
expected real-world savings. Publish BLOCKED only by owner tag/publish authorization.

License: MIT (see LICENSE). Publish BLOCKED only by owner tag/publish authorization.
