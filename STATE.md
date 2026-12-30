# STATE

## Completed step
29 — `src/retry.rs`. Inputs verified: `src/error.rs`, provider files, `STATE.md`, marker DONE 28 -> NEXT 29.

## Progress ledger
- 01 `docs/SPEC.md` pushed `e240aa7`.
- 02 `docs/ARCH.md` pushed `6646203`.
- 03 Scaffold: pushed `51181ee`.
- 04 `AGENTS.md` pushed `9335e6e`.
- 05 `docs/STATE_PROTOCOL.md` pushed `53c6c7b`.
- 06 `src/config.rs` pushed `24f0db3`.
- 07 `src/error.rs` pushed `bc81c5d`.
- 08 `src/log.rs` pushed `509d284`.
- 09 `src/json.rs` pushed `346ae3c`.
- 10 `src/http_client.rs` pushed `afa5625`.
- 11 `src/types.rs` pushed `5cfafc3`.
- 12 `src/budget.rs` pushed `c264e9d`.
- 13 `src/context.rs` pushed `fdde65f`.
- 14 `src/compress.rs` pushed `5c13550`.
- 15 `src/tool_output.rs` pushed `d59a083`.
- 16 `src/planner.rs` pushed `a756b2e`.
- 17 `src/executor.rs` pushed `8335bb8`.
- 18 `src/verifier.rs` pushed `c6386d1`.
- 19 `src/critic.rs` pushed `ef2217f`.
- 20 `src/agent_loop.rs` pushed `9b39e51`.
- 21 `src/provider.rs` pushed `ca9b689`.
- 22 `src/providers/openai_compat.rs` pushed `7d015bf`.
- 23 `src/providers/anthropic.rs` pushed `9c1cb8a`.
- 24 `src/providers/ollama.rs` pushed `5518390`.
- 25 `src/cli_agents.rs` pushed `b3cb3af`.
- 26 `src/cli_runner.rs` pushed `c0c33c4`.
- 27 `src/router.rs` pushed `546c8e2`.
- 28 `src/sse.rs` pushed `e0aaaac`.
- 29 `src/retry.rs` 195/200 lines, bounded backoff/jitter/breaker, 85 tests pass.

## Files changed
- `src/retry.rs` (new), `src/lib.rs` (registers `retry`)
- `STATE.md` (updated)

## Decisions
- Retry: 429/5xx/timeout/io retry max 3, auth never; backoff capped+jitter; breaker 5/30s.
- SSE: raw-byte buffer, decode complete events only, 256KB cap.
- Router: compression cheapest, security strongest, fallback on failures/context.
- CLI runner: approved only, argv+stdin, no shell.
- Anthropic: tool_use -> ToolCall, 30s timeout.
- OpenAI-compat: base URL+model switch; strict JSON.
- Provider: same `ChatResponse`, normalized errors.
- Tool output cap 120 lines; compress verbatim/fact-scored; context priority rules>state>code>recent>old.
- Budget chars/4, 90% summary-only, 100% hard stop; types private fields.
- HTTP via curl no shell https-only; JSON strict; one redacting `Error` enum.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 85/85 pass.
- `cargo test retry` 4/4: 429 retries 3x, 401 once, backoff bounded, breaker opens.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet. Requires system curl; self-signed certs fail closed.

## Next step
30 — Next chained prompt (do not start until prompt 30 is given).
