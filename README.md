# agentic-loop — 0.2.0 Host-Agent Edition

**agentic-loop is a host-agent layer that works inside MCP hosts
such as Codex and Claude Code. It is not an independent model and
not a standalone autonomous agent.** The host provides the model
and execution; this layer provides compression, `STATE.md`
discipline, gates, memory recall, and approval-aware tooling
primitives over MCP stdio. Host mode needs no API keys and no
network.

Version **0.2.0**, status: Host Track H01–H10 complete, Main Queue
through step 88 (see [STATE.md](STATE.md)). Rust 2021, standard
library only, zero crates.

## Build from source

```sh
cargo build --release
./target/release/agentic-loop --help
./target/release/agentic-loop version
```

## Use inside an MCP host

Codex, project-local `.codex/config.toml`:

```toml
[mcp_servers.agentic-loop]
command = "./target/release/agentic-loop"
args = ["mcp"]
```

Claude Code:

```sh
claude mcp add agentic-loop -- ./target/release/agentic-loop mcp
```

Generic MCP host (`mcpServers` JSON):

```json
{
  "mcpServers": {
    "agentic-loop": {
      "command": "./target/release/agentic-loop",
      "args": ["mcp"]
    }
  }
}
```

Other hosts are supported only as generic MCP stdio compatibility;
no unverified vendor-specific claims are made. Project-local
examples live in `agent/configs/`; never overwrite global user
config. Canonical rules: [AGENTS.md](AGENTS.md). Host guide:
[docs/HOST_AGENTS.md](docs/HOST_AGENTS.md).

Install thin adapters into a project and check them:

```sh
./target/release/agentic-loop install /path/to/project --agents codex,claude,gemini
./target/release/agentic-loop doctor /path/to/project
```

## MCP tools

| Tool | Purpose |
|---|---|
| `agentic_compress` | Compress text to an estimated-token budget |
| `agentic_context` | Pack context by priority |
| `agentic_skeleton` | Extract a code skeleton |
| `agentic_index` | Index files and find symbols |
| `agentic_rag` | BM25 search over supplied files |
| `agentic_prompt` | Build a quality-gated prompt |
| `agentic_memory_store` | Store a memory record (secrets refused) |
| `agentic_memory_recall` | Recall ranked memory records |
| `agentic_state_read` | Read `STATE.md` with its token estimate |

The same operations are available as JSON stdin/stdout:
`agentic-loop host compress|context|skeleton|index|rag|prompt|memory-store|memory-recall|state`.

## CLI reference

| Command | Flags / arguments | Effect |
|---|---|---|
| `agentic-loop` / `help` / `--help` | — | Host-first help |
| `host <cmd>` | JSON on stdin | Host operation, JSON on stdout |
| `mcp` | — | MCP server over stdio |
| `install <target>` | `--agents a,b`, `--dry-run` | Install thin adapters, preserve `STATE.md` |
| `doctor [target]` | — | JSON host-integration checks with exact fixes |
| `run <goal>` | goal text | Plan with the loop planner |
| `serve [port]` | optional port | OPTIONAL loopback dashboard + API + providers |
| `bench` | `--quick`, `--full`, `--json`, `--check <baseline>`, `--write-baseline <path>`, `--strict-timing` | Offline reproducible bench |
| `version` / `--version` | — | Print version |

## Optional serve dashboard

Providers, server, dashboard, and auth start only with explicit
`serve`, bound to **127.0.0.1 only** (default port 8787):

```sh
./target/release/agentic-loop serve 8787
curl http://127.0.0.1:8787/health
```

Live updates use `GET /api/stream` (SSE, retry 3000, heartbeat
15s, snapshot then deltas, Last-Event-ID resume or explicit
resync, maximum 8 clients, bounded 128-frame queues). Chat calls
the explicitly selected live provider; there is no echo fallback,
and mock is demo only, explicitly selected and labeled.

Providers: `deepseek` (https://api.deepseek.com), `anthropic`
(https://api.anthropic.com), `ollama` (loopback only), `mock`
(offline, labeled). Provider HTTPS goes through the system curl
at a fixed path with certificate verification on, SSRF pinning
(resolve once, validate every address public, pin with
`--resolve`, hostname kept for SNI/Host), no redirects, no proxy
or ambient config, secrets in stdin config never argv.

## Configuration reference

| Variable | Default | Secret | Purpose |
|---|---|---|---|
| `DEEPSEEK_API_KEY` | unset | secret | DeepSeek provider key |
| `ANTHROPIC_API_KEY` | unset | secret | Anthropic provider key |
| `AGENTIC_USER` | unset | no | Dashboard login user |
| `AGENTIC_PASSWORD` | unset | secret | Dashboard password, at least 12 characters, verifier derived in memory |
| `AGENTIC_PASSWORD_HASH` | unset | verifier | `pbkdf2-sha256$iterations$salt_hex$hash_hex`, at least 600000 iterations |
| `AGENTIC_ALLOW_CUSTOM_PROVIDER_URL` | unset | no | `1` allows a custom provider host setting |
| `AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST` | unset | no | `1` additionally allows sending the env key to a custom host |
| `AGENTIC_CLI_AGENTS` | unset | no | Comma-separated generic CLI adapter names |
| `AGENTIC_TEST_COMMANDS` | unset | no | Comma-separated configured test programs |
| `AGENTIC_PORT` | `8787` | no | Port used by run scripts |
| `AGENTIC_BENCH_COMMIT` | unset | no | Optional commit label recorded by bench |

An environment API key is bound to its provider canonical host
and is never sent to a changed host by default; both opt-ins
above are required. Settings, logs, events, persistence, and API
responses expose only key set/masked status, never the full key.

When login is not configured (`AGENTIC_USER` unset), the
dashboard is in local open mode on loopback: anyone who can reach
127.0.0.1 can use it. Configure login before trusting it.

## Bench

```sh
cargo run --release -- bench --quick --json --check bench/baseline.json
```

Headline deterministic result on a **synthetic seeded repetitive
fixture**: context compression **36204 to 370 estimated tokens**
(99.0% saved on that synthetic repetitive fixture; estimated
tokens, not provider tokens or cost). This is not expected
real-world savings. Details: [docs/BENCH.md](docs/BENCH.md).

## Security summary

- Approvals: policy classify allow/approve/deny is wired into
  tool dispatch; approval cannot override a deny.
- Path and shell boundaries: workspace-confined writes, traversal
  and symlink escapes denied, allowlisted commands, no shell.
- SSRF pinning for web fetch and providers; manual redirects
  (max 5) with per-hop revalidation; sensitive headers never
  cross hosts. Ollama loopback only via its explicit local path.
- Dashboard: loopback Host allowlist (DNS-rebinding defense),
  cross-site Origin/Sec-Fetch-Site mutation rejection,
  `X-Agentic-Request: 1` plus per-session CSRF token for
  mutations, no permissive CORS, restrictive CSP, nosniff,
  no-referrer, frame denial, no-store for sensitive responses.
- Sessions: generic login errors, throttling with backoff,
  256-bit tokens stored only as SHA-256 hashes, rotated on
  login, idle 30 minutes / absolute 8 hours, logout invalidation.
- Persistence at `.agentic/state.json`: versioned JSON, atomic
  writes, redaction before write, never keys/passwords/tokens/
  sessions, corrupt data fails closed preserving the file.
- SSE bounds: maximum 8 clients, 128-frame / 256 KiB queues,
  slow client disconnected, progress coalesced within 100 ms.
- Full model: [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md).
  Supply chain: [docs/SUPPLY_CHAIN.md](docs/SUPPLY_CHAIN.md).

## Evidence

- HOST SMOKE PASS: MCP `initialize` returned serverInfo
  agentic-loop 0.2.0, protocol 2024-11-05;
  `agentic_state_read` isError false; `agentic_compress`
  isError false.
- Test suite: 310 tests passed at the step 88 gate
  (`cargo fmt --check`, clippy `-D warnings`, `cargo test`).
- Bench: synthetic seeded repetitive fixture, 36204 to 370
  estimated tokens; baseline gate in `bench/baseline.json`.

## Limitations

- Live provider and vendor CLI smoke unrun: no live vendor call
  has been verified.
- Vendor CLI discovery-only: Codex/Claude Code/Qoder invocation
  is unverified and returns an explicit error; generic configured
  adapters run real child processes.
- Timeout kills direct child only; descendants may survive.
- Cookie Secure omitted on plain-HTTP loopback (it would break
  dashboard access); documented risk.
- Token counts are estimates, not provider billing.
- System curl dependency for provider/web HTTPS.
- When login is not configured, the loopback dashboard is open
  to local processes.
- Scripted mock evidence is not real model autonomy.

Architecture: [docs/ARCH.md](docs/ARCH.md). Specification:
[docs/SPEC.md](docs/SPEC.md). Ledger: [docs/LEDGER.md](docs/LEDGER.md).

## License

MIT.
