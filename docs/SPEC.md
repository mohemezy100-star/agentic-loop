# Specification — 0.3.2 Host-Only Edition

agentic-loop works only inside MCP host agents through MCP
stdio. It is not a standalone agent, dashboard, or provider
client. No arguments = MCP stdio server launched by a host;
terminal launch refused; --help/--version diagnostics only;
initialize required before tools. Host owns reasoning, editing,
shell, approvals, and provider access. No provider keys, network,
or vendor spawning in this process.

14 MCP tools with complete inputSchema and validation:
compress, context, skeleton, index, rag, prompt, memory store/
recall, state read/write, tool-output, plan, gate, handoff.
State roundtrip: canonical .agentic/state.json plus rendered
STATE.md with hash, legacy/corrupt fallback, divergence flag.
Plan requires goal and steps with action and gate; gate requires
verdict with evidence; handoff DONE only on pass with persisted
next match. Rust 2021, std-only, zero crates, unsafe forbidden.
Bench is library/test code, synthetic seeded repetitive fixtures,
estimated tokens only. Artifact scope Linux x86_64. Pattern
redaction limits apply. License MIT (see LICENSE). Publish BLOCKED only by owner authorization.
