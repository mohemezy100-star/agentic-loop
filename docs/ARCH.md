# agentic-loop — Architecture

Host mode is the default: a host agent (Codex, Claude Code, or any
generic MCP stdio host) provides model and execution; this layer
provides compression, STATE, gates, and memory. It is not an
independent model or standalone autonomous agent. Providers,
server, dashboard, and auth are optional serve mode, started only
by explicit `serve`. One crate, Rust 2021, std-only, zero
dependencies. `src/lib.rs` registers modules; `src/main.rs` routes
subcommands. Configuration lives in `src/config.rs` (one commented
`SETTINGS` block); there is no `settings.rs`.

```mermaid
flowchart LR
  Host[MCP host: Codex / Claude Code] -->|stdio JSON-RPC| MCP[src/mcp.rs]
  MCP --> HostCLI[src/host_cli.rs]
  HostCLI --> Compress[compress / context / skeleton / rag]
  HostCLI --> State[STATE.md + memory]
  HostCLI --> Tools[tools + policy approvals]
  Browser[Browser] -->|127.0.0.1 only| API[src/api.rs dashboard API]
  API --> SSE[GET /api/stream SSE]
  API --> Providers[providers via pinned curl]
  API --> Persist[.agentic/state.json]
  Providers -->|HTTPS pinned --resolve| Vendor[provider canonical host]
```

## Data flow

1. Host calls an MCP tool; `mcp.rs` validates the schema and
   delegates to `host_cli.rs`, which reuses compression, index,
   rag, prompt, memory, and state modules. Stdout is protocol
   only; logs go to stderr.
2. Optional dashboard: browser to `server.rs` (127.0.0.1 only,
   bounded workers) to `api.rs`. Mutations pass the step 86
   boundary (loopback Host, same-origin, custom header, CSRF when
   auth configured). Events fan out through `events.rs` Hub to
   SSE clients with bounded queues.
3. Provider chat: router selects the explicitly configured
   provider; `http_client.rs` resolves once via `ssrf.rs`,
   validates every address public, pins curl with `--resolve`
   keeping hostname for SNI/Host, certificate verification on,
   secrets in stdin config. Ollama loopback only via its explicit
   local path. No echo fallback; mock only when selected/labeled.
4. Persistence: `persist.rs` writes versioned JSON to
   `.agentic/state.json` atomically (tmp + rename), redacted,
   with retention caps; corrupt data fails closed preserving the
   file. Memory/tasks also keep their `.agentic/` files.

## Module map (actual files)

- Host layer: `mcp.rs`, `host_cli.rs`, `host_install.rs`,
  `host_doctor.rs`, `bench.rs`
- Loop: `agent_loop.rs`, `planner.rs`, `executor.rs`,
  `verifier.rs`, `critic.rs`
- Providers: `provider.rs`, `providers/` (openai_compat,
  anthropic, ollama, mock), `cli_agents.rs`, `cli_runner.rs`,
  `router.rs`, `retry.rs`, `sse.rs`
- Tools and policy: `tools/` (read, write, search, run, git,
  web), `policy.rs`
- Compression: `context.rs`, `compress.rs`, `tool_output.rs`,
  `prompt.rs`, `examples.rs`, `skeleton.rs`, `index.rs`, `rag.rs`
- Quality: `repair.rs`, `testgen.rs`, `review.rs`, `refactor.rs`,
  `project_gen.rs`
- Safety: `injection.rs`, `redact.rs`, `limits.rs`, `auth.rs`,
  `ssrf.rs`
- Server: `server.rs`, `api.rs`, `frontend.rs`, `events.rs`,
  `http_headers.rs`
- Core: `config.rs`, `error.rs`, `log.rs`, `json.rs`,
  `http_client.rs`, `types.rs`, `budget.rs`, `memory.rs`,
  `tasks.rs`, `persist.rs`

## Trust boundaries

- Host process is trusted to call MCP tools; tool arguments are
  untrusted input and schema-validated. Untrusted file/web/tool
  content is fenced as data (`injection.rs`) and cannot grant
  permission.
- Workspace boundary: writes confined, traversal/symlink escapes
  denied, commands allowlisted with no shell, approval cannot
  override a policy deny.
- Network boundary: SSRF pinning for web fetch and providers;
  private/loopback/link-local/metadata/CGNAT/documentation/
  benchmarking/reserved/mapped/embedded addresses fail closed;
  manual redirects max 5 with per-hop revalidation; sensitive
  headers never cross hosts.
- Dashboard boundary: loopback bind and Host allowlist,
  cross-site mutation rejection, CSRF, session handling
  (hashed 256-bit tokens, rotation, idle/absolute expiry),
  no permissive CORS. When login is not configured the loopback
  dashboard is open to local processes.
- Secret boundary: env keys bound to provider canonical host;
  custom host and key-to-custom-host each need explicit opt-in.
  Secrets flow env -> stdin curl config -> canonical host only.
  Secrets never flow to argv, logs, events, persistence, API
  responses (masked status only), MCP tools, or STATE.md.

## Failure modes

- Missing/invalid provider key or base URL: explicit redacted
  error, no echo fallback, no key sent to a changed host.
- DNS returns any non-public address or is empty: fail closed,
  no unpinned fallback. Curl missing: explicit transport error.
- Corrupt persisted state: named error, file preserved, saving
  disabled; no silent reset.
- Slow SSE client: bounded queue fills, client disconnected, can
  resume with Last-Event-ID or receives explicit resync.
- Login throttling: exponential backoff with temporary lockout,
  never permanent owner denial; generic invalid-credentials.
- CLI adapter timeout kills direct child only; descendants may
  survive. Vendor CLI invocation unverified (discovery-only).
- Live provider and vendor CLI smoke unrun; scripted mock
  evidence is not real model autonomy.
- Cookie Secure omitted on plain-HTTP loopback; token counts are
  estimates, not provider billing; system curl is a dependency.

## Evidence

HOST SMOKE PASS (MCP initialize agentic-loop 0.2.0, protocol
2024-11-05, `agentic_state_read`/`agentic_compress` isError
false). 310 tests passed at step 88 gate. Bench headline on a
synthetic seeded repetitive fixture: 36204 to 370 estimated
tokens (99.0% saved on that synthetic repetitive fixture;
estimated tokens only, not expected real-world savings).
