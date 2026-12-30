# agentic-loop — Architecture

Host mode is the default: the host agent provides model and
execution; this layer provides STATE, gates, and compression via
`host`, `mcp`, `install`, and `doctor` — no provider keys or network
required. Providers, server, dashboard, and auth are optional serve
mode, started only by the explicit `serve` command. Chat has no
echo fallback; mock is demo only, explicitly selected and labeled.

One crate, one binary. Rust 2021, std-only, zero dependencies. `src/lib.rs` registers every module; `src/main.rs` only calls `cli::run`. Dependencies point strictly downward by layer: a module may use lower layers only, never its own layer or above. That makes cycles impossible by construction; `agent_loop` calls `provider` and `tools`, never the reverse.

## Module table

| Layer | File | Responsibility | Depends on | Max lines |
|---|---|---|---|---:|
| 0 | `src/settings.rs` | One commented `SETTINGS` block: budgets, limits, ports, commands | — | 120 |
| 0 | `src/error.rs` | Single `Error` enum + `Result<T>` alias | — | 120 |
| 0 | `src/hash.rs` | SHA-256 (std has none) for compression references | — | 180 |
| 1 | `src/types.rs` | `Task`, `Plan`, `Step`, `Phase`, `Outcome`, `GateResult` | error | 250 |
| 2 | `src/compress.rs` | Summarize context/output/code; reference + re-expand | types, hash, settings | 350 |
| 2 | `src/state.rs` | `STATE.md` read/write (<=700 tokens), audit log, resume | types, error, settings | 350 |
| 2 | `src/policy.rs` | Workspace confinement, approval decisions | types, settings | 250 |
| 3 | `src/tools.rs` | File read/write, shell run with timeout + captured output | policy, error, settings | 450 |
| 3 | `src/provider.rs` | `Provider` trait, registry, generic subprocess runner | types, error, settings | 400 |
| 4 | `src/providers/codex.rs` | Codex command construction + output parsing | provider, types | 80 |
| 4 | `src/providers/deepseek.rs` | DeepSeek command construction + output parsing | provider, types | 80 |
| 4 | `src/providers/claude_code.rs` | Claude Code command construction + output parsing | provider, types | 80 |
| 4 | `src/providers/qoder.rs` | Qoder command construction + output parsing | provider, types | 80 |
| 4 | `src/verify.rs` | Run gate commands, collect pass/fail evidence | tools, types, settings | 250 |
| 5 | `src/agent_loop.rs` | PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS state machine | types, provider, tools, verify, compress, state, policy | 600 |
| 5 | `src/report.rs` | Delivery report + checklist; refuses red gates | types, state | 250 |
| 6 | `src/http.rs` | Localhost-only web UI (std `TcpListener`, no TLS) | agent_loop, report, types, settings | 600 |
| 7 | `src/cli.rs` | Argument parsing, terminal approvals, exit codes | agent_loop, http, report, settings | 350 |
| 8 | `src/lib.rs` | Module registry only | all modules | 60 |
| 8 | `src/main.rs` | Entry point only | cli | 60 |
| — | `tests/acceptance.rs` | The 12 SPEC acceptance tests, fake providers | lib | 600 |

Total target: **5,560 lines** (limit 6,000; 440 reserved). Exceeding a file's max means splitting by responsibility, never raising the total silently.

## Public APIs

```rust
// settings.rs — the only place tunables live
pub struct Settings { /* workspace, token_budget, max_retries, gate_commands, ui_port, timeouts */ }
pub const SETTINGS: Settings;

// error.rs
pub enum Error { Io(std::io::Error), Denied(String), Blocked(String), Invalid(String) }
pub type Result<T> = std::result::Result<T, Error>;

// types.rs
pub enum Phase { Plan, Act, Observe, Verify, Compress, Done, Blocked }
pub struct Step { pub id: u32, pub title: String, pub verify: Option<String> }
pub struct Plan { pub goal: String, pub steps: Vec<Step> }
pub struct Outcome { pub phase: Phase, pub summary: String, pub evidence: String }

// provider.rs — one trait for every agent; new agent = one file + one registry line
pub trait Provider {
    fn name(&self) -> &'static str;
    fn run(&self, prompt: &str, workspace: &std::path::Path) -> Result<String>;
}
pub fn registry() -> Vec<Box<dyn Provider>>;

// policy.rs / tools.rs — tools never bypass policy
pub enum Decision { Allow, Deny(String), NeedsApproval(String) }
pub fn check_write(path: &std::path::Path) -> Decision;
pub fn check_command(cmd: &str) -> Decision;
pub fn read_file(path: &std::path::Path) -> Result<String>;
pub fn write_file(path: &std::path::Path, content: &str) -> Result<()>;
pub fn run_shell(cmd: &str, timeout_secs: u64) -> Result<(i32, String)>;

// compress.rs — originals untouched; references re-expand byte-identically
pub struct Ref { pub path: String, pub lines: (u32, u32), pub sha256: String }
pub fn compress(text: &str, budget_bytes: usize) -> (String, Vec<Ref>);
pub fn expand(reference: &Ref) -> Result<String>;

// state.rs / verify.rs / agent_loop.rs / report.rs
pub fn save_state(state: &Outcome, next: &str) -> Result<()>;
pub fn load_state() -> Result<Option<Outcome>>;
pub fn run_gates() -> Vec<GateResult>;
pub fn run_task(goal: &str, provider: &dyn Provider) -> Result<Outcome>;
pub fn delivery_report(outcome: &Outcome, gates: &[GateResult]) -> Result<String>;
```

## Rules for the maintainer
- No `unsafe`, `unwrap`, or `panic` in production code; return `Error` instead.
- Settings exist only in the one commented `SETTINGS` block.
- Shared logic lives in the lowest layer that needs it; never copy it upward.
- Register every new module in `lib.rs` in the same change that adds it.
- The project compiles (`cargo build`, zero warnings) after every step.
- `http` binds `127.0.0.1` only; it has no auth or TLS and must never be exposed.
- `cli_runner::run_adapter`: generic stdin adapter only; Codex/Claude/Qoder unverified invocation. Fake proof != vendor compatibility.
- `agent_loop::run_task` is the provider-driven loop entry (plan, act, observe, verify, compress, events); scripted mock evidence is not real model autonomy.
- Live provider calls go through the router to the selected provider over system curl (fixed path, verified TLS, no redirects/proxy/ambient config, stdin config for secrets/prompts); no echo fallback. Full module-table sync is step 89.
