# STATE

## Completed step
23 — `src/providers/anthropic.rs`. Inputs verified: `src/provider.rs`, `src/http_client.rs`, `STATE.md`, marker DONE 22 -> NEXT 23.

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
- 23 `src/providers/anthropic.rs` 251/300 lines, messages/tools/usage/errors mapped, 30s timeout, 66 tests pass.

## Files changed
- `src/providers/anthropic.rs` (new), `src/providers/mod.rs` (registers it)
- `STATE.md` (updated)

## Decisions
- Anthropic: system top-level, tool_use -> ToolCall, usage mapped, key env-only never logged, 30s timeout.
- OpenAI-compat: base URL+model switch; strict JSON.
- Provider: same `ChatResponse`, normalized errors.
- Loop: budget+cancel every iteration; verified-only completion.
- Critic: 3 identical hashes -> approval; unsafe -> stop.
- Verifier: no pass without evidence, exit 0 required.
- Executor: one validated dispatch, high-risk needs approval.
- Tool output cap 120 lines; compress verbatim/fact-scored; context priority rules>state>code>recent>old.
- Budget chars/4, 90% summary-only, 100% hard stop; types private fields.
- HTTP via curl no shell, https-only/TLS 1.2+; JSON strict; log events capped 240 chars.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 66/66 pass.
- `cargo test anthropic` 3/3: tool_use mapped, system top-level/no key in body, errors normalized without key.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
24 — Next chained prompt (do not start until prompt 24 is given).
