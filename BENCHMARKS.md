# Benchmarks — historical (0.3.2, old repo-file corpus)

Historical claim with old methodology; superseded by the
reproducible synthetic corpus in bench/corpus and the README
benchmark table. Do not quote these numbers as current.

## Method

- Date: 2026-12-31 (Asia/Riyadh).
- Machine: Linux x86_64, kernel 7.0.0-58-generic, 4 CPUs.
- Toolchain: rustc 1.100.1; release profile; std-only, 0 crates.
- Harness: `examples/repair_bench.rs`.
- Command: `cargo run --release --example repair_bench -- ./target/release/agentic-loop`
- Runs: 2 full harness runs; startup median of 20 spawns per run.
- Tolerance: deterministic metrics identical across both runs;
  startup median within ±50% or ±1 ms, whichever is larger.
- Token counts are estimates (`estimate_tokens`), not billing.
- No network; 0 API keys; named-host overhead UNVERIFIED.

## Fixed corpus

- `README.md` — 5711 bytes, fnv1a64 `7cecdbb8993eb690`
- `STATE.md` — 3173 bytes, fnv1a64 `46a64f550a46ed2a`
- `AGENTS.md` — 6167 bytes, fnv1a64 `f0f1e6b5ef845524`
- `docs/COMPATIBILITY.md` — 1786 bytes, fnv1a64 `3f37c66108959bf1`
- `src/host_cli.rs` — 31643 bytes, fnv1a64 `c3faf4560fc093ad`
- `src/redact.rs` — 9660 bytes, fnv1a64 `d424b7d91cc1d580`
- `src/mcp.rs` — 16187 bytes, fnv1a64 `7f40b7ae71ba675f`
- Corpus edits change hashes and numbers; rerun before quoting.

## Results

| Metric | Run 1 | Run 2 | Unit / definition |
|---|---|---|---|
| Compression before | 18578 | 18578 | estimated tokens, corpus concat |
| Compression after | 1894 | 1894 | estimated tokens, budget 2000 |
| Compression ratio | 0.1019 | 0.1019 | after / before |
| Retrieval hits | 4/4 | 4/4 | expected file in top 3, 4 fixed queries |
| Redaction masks | 11 | 11 | `[REDACTED]` count, 10 fake forms |
| Fake secret remaining | false | false | runtime-built fakes only |
| Gate accept | 1 | 1 | valid PASS evidence record |
| Gate reject generic | 1 | 1 | summary `done` rejected |
| Gate reject incomplete FAIL | 1 | 1 | FAIL without reason/next_action |
| Cross-host continuity | 7/7 | 7/7 | SIMULATED A writes, B reads/handoffs |
| Startup + tools/list median | 1.336 | 1.461 | ms, median of 20 spawns |
| Named-host overhead | UNVERIFIED | UNVERIFIED | not measured in a real host |

## Definitions

- Compression: `compress(corpus, 2000)`; ratio is retained
  fraction, not a savings guarantee on other text.
- Retrieval queries: shared redactor mask; tools list fourteen
  schema; gate evidence reference; compatibility simulated
  unverified.
- Redaction forms: Bearer, Basic, Cookie, x-api-key, api_key,
  client_secret, password, URL credential, prefixed keys (2).
- Continuity steps: plan, state-write, memory-store, gate,
  state read, memory recall, handoff; simulated, not a named
  host run.
- Startup: spawn binary in temp workspace, initialize,
  notifications/initialized, tools/list, read both responses.

## Limits

- One machine, one date; timing is not a cross-machine claim.
- Corpus is this repo at the recorded hashes only.
- Codex, Claude Code, DeepSeek, Qoder: SIMULATED conformance,
  UNVERIFIED real-host status per docs/COMPATIBILITY.md.
- Generic-MCP startup is measured; host overhead is not.
