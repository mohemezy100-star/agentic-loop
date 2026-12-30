# Architecture — 0.3.0 Host-Only Edition

One runtime path only:

```mermaid
flowchart LR
  Host[Host agent: Codex / Claude Code] -->|MCP stdio| MCP[src/mcp.rs]
  MCP --> Tools[host_cli compression/state/plan/gate/handoff]
  Tools --> Persist[.agentic/state.json]
```

No arguments = MCP stdio server; terminal stdin/stdout refused.
`--help`/`--version` diagnostics only. Initialize required
before tools. Removed: serve, dashboard, HTTP API, SSE, auth,
provider calls/keys/base URLs, curl/SSRF fetch, vendor CLI
spawning, standalone task execution, operational bench command
(bench remains library/test code). No hidden flags or env
switches re-enable standalone operation. Host owns reasoning,
editing, shell, approvals, provider access; secrets never enter
this process. Modules: mcp, host_cli, compress, context,
tool_output, skeleton, index, rag, prompt, memory, persist,
bench, budget, json, error, limits, injection, redact, examples.
