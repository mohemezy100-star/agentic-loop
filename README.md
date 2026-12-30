# agentic-loop — 0.2.0 Host-Agent Edition

A complete full-stack agentic AI system in Rust that works above
Codex, DeepSeek, Claude Code, Qoder, and other AI agents. It runs a
PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS loop, compresses
context, tool outputs, and code, and delivers complete projects
with the least code and highest quality.

Rust 2021, standard library only, zero crates.

## Host mode (default)

The host agent (Codex, Claude Code, Gemini, Qoder, DeepSeek, ...)
provides model and execution; this layer provides `STATE.md`,
gates, and compression. Host mode needs no API keys and no network:

```sh
cargo build --release
./target/release/agentic-loop install /path/to/project --agents codex,claude,gemini
./target/release/agentic-loop doctor /path/to/project
./target/release/agentic-loop mcp        # MCP tools over stdio
echo '{"text":"...","budget_tokens":200}' | ./target/release/agentic-loop host compress
```

Canonical rules: `AGENTS.md`. Current state: `STATE.md`. Config
examples: `agent/configs/`. Running with no arguments prints help
with host mode first.

## Serve mode (optional)

Providers, server, dashboard, and auth are optional and start only
with the explicit `serve` command (the run scripts below use it).
Chat calls the explicitly selected live provider; there is no echo
fallback, and the mock provider is demo only, explicitly selected
and labeled.

## Install

Requirements: Rust (`cargo`) and `curl`. No administrator rights,
no downloads by the run scripts.

macOS / Linux:

```sh
./run.sh
```

Windows (PowerShell):

```powershell
.\run.ps1
```

The script checks cargo and curl, builds release mode offline,
prints the local URL, and serves the dashboard:

```text
Dashboard: http://127.0.0.1:8787/
```

Open that URL in your browser. Health check:

```sh
curl http://127.0.0.1:8787/health
```

Expected: `{"status":"ok","version":"0.1.0"}`

## Providers

Keys live in environment variables only. Never commit a key.
Provider setup shows environment variable names without real keys:

```sh
export DEEPSEEK_API_KEY="your-key-here"
export ANTHROPIC_API_KEY="your-key-here"
```

```powershell
$env:DEEPSEEK_API_KEY = "your-key-here"
$env:ANTHROPIC_API_KEY = "your-key-here"
```

| Provider | Base URL | Model | Key variable |
|---|---|---|---|
| DeepSeek | https://api.deepseek.com | deepseek-chat | DEEPSEEK_API_KEY |
| Anthropic | https://api.anthropic.com | claude-sonnet-4-5 | ANTHROPIC_API_KEY |
| Ollama (local) | http://127.0.0.1:11434/v1 | llama3.1 | none |
| Mock (offline) | none | scripted | none |

Provider settings (provider, base URL, model, temperature, budget)
are editable in the dashboard. Chat calls the selected live
provider through the router; there is no echo fallback, so a
missing key or provider failure is an explicit error. Mock works
only when explicitly selected and is labeled mock. HTTPS uses the
system curl at a fixed path with certificate verification on, no
redirects, and ambient config/proxy disabled; plain HTTP is
loopback-only. The UI shows only the last 4 characters of a key,
never the full key. Ollama is localhost-only by default.

## CLI agents

Discovered in PATH by stat only, never executed during discovery:
Codex (`codex`), Claude Code (`claude`), Qoder (`qoder`). Add your
own with a comma-separated list:

```sh
export AGENTIC_CLI_AGENTS="my-agent,other-agent"
```

Generic configured adapters run through `cli_runner::run_adapter`
with no arguments and the prompt on stdin, a cleared minimal
environment, workspace cwd, timeout, and 1 MB capped, redacted,
untrusted-fenced output. No shell is involved. Codex, Claude Code,
and Qoder are discovery-only: their invocation interfaces are not
documented in this repo, so task invocation returns an explicit
unverified error rather than an invented command. Fake-executable
tests prove process mechanics, not vendor compatibility.

Optional dashboard login:

```sh
export AGENTIC_USER="maintainer"
export AGENTIC_PASSWORD="choose-a-password"
```

## Security

- Dashboard binds 127.0.0.1 only. Never expose it to a network.
- Writes stay inside the workspace; traversal and symlink escapes
  are denied (see `tests/traversal.rs`).
- Commands are allowlisted (cargo/git subcommands, configured test
  programs); chaining and dangerous flags are rejected.
- Web fetch is HTTPS-only with SSRF checks: private, loopback,
  link-local, and cloud-metadata addresses are blocked, redirects
  to private targets fail closed.
- Secrets are environment-only, redacted in logs, memory, prompts,
  and API responses. The dashboard shows masked keys only.
- Untrusted file/web/tool content is fenced as data; it cannot
  grant permission. Risky actions need approval; deletes and
  secret access are denied or approval-gated by policy.
- Full model: `docs/THREAT_MODEL.md`. Supply chain:
  `docs/SUPPLY_CHAIN.md` (std only, named system tools).

## Architecture

Layers, top to bottom (a module uses lower layers only):

- Loop: `agent_loop`, `planner`, `executor`, `verifier`, `critic`
- Providers: `provider`, `providers/` (openai_compat, anthropic,
  ollama, mock), `cli_agents`, `cli_runner`, `router`, `retry`, `sse`
- Tools: `tools/` (read, write, search, run, git, web), `policy`
- Compression: `context`, `compress`, `tool_output`, `prompt`,
  `examples`, `skeleton`, `index`, `rag`
- Quality: `repair`, `testgen`, `review`, `refactor`, `project_gen`
- Safety: `injection`, `redact`, `limits`, `auth`
- Server: `server`, `api`, `frontend`, `events`, `http_headers`
- Core: `config`, `error`, `log`, `json`, `http_client`, `types`,
  `budget`, `memory`, `tasks`

Details: `docs/SPEC.md`, `docs/ARCH.md`, `docs/STATE_PROTOCOL.md`.
Progress ledger: `STATE.md` (at most 700 tokens).

## Commands

Every command below is tested.

```sh
./run.sh                              # dashboard (macOS/Linux)
cargo run --bin agentic-loop -- serve 8787               # dashboard, explicit port
cargo run --bin agentic-loop -- version                  # print version
cargo run --bin agentic-loop -- run "add a login page"   # plan + loop for a goal
cargo run --bin bench                 # benchmarks, median of 20
cargo fmt --check                     # formatting gate
cargo clippy --all-targets -- -D warnings
cargo test                            # full suite
cargo test e2e                        # offline mock full loop
cargo test --test scripted_task       # scripted mock task, not real model autonomy
cargo test compression_golden -- --nocapture
cargo tree --offline                  # exactly one package
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/api/metrics
```

## Troubleshooting

- "Rust (cargo) not found": install Rust from https://rustup.rs,
  open a new terminal, rerun `./run.sh`.
- "curl not found": install curl with your OS package manager;
  provider HTTPS calls need it. The dashboard itself does not.
- Port already in use: pick another port:
  `AGENTIC_PORT=9000 ./run.sh`
- Provider shows "not set": export the key variable above in the
  same terminal that starts the script, then restart.
- Ollama refused: only loopback URLs are allowed by default;
  start Ollama locally and keep the base URL on 127.0.0.1.
- A tool action was denied: policy blocks secrets, escapes, and
  destructive commands; approval cannot override a deny.
- Tests fail after your change: run `cargo test` and read the
  first failure; never weaken a test to make a gate pass.

## License

MIT.
