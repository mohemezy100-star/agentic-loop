# STATE

## Completed step
22 — `src/providers/openai_compat.rs`. Inputs verified: `src/provider.rs`, `src/http_client.rs`, `STATE.md`, marker DONE 21 -> NEXT 22.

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
- 22 `src/providers/openai_compat.rs` 266/320 lines, DeepSeek/OpenAI-compat, env-only keys, strict JSON, 63 tests pass.

## Files changed
- `src/providers/openai_compat.rs` + `mod.rs` (new), `src/lib.rs` (registers `providers`)
- `STATE.md` (updated)

## Decisions
- OpenAI-compat: base URL+model switch provider; key env-only at call time; strict response validation.
- Provider: same `ChatResponse`, normalized errors.
- Loop: budget+cancel every iteration; verified-only completion.
- Critic: 3 identical hashes -> approval; unsafe -> stop.
- Verifier: no pass without evidence, exit 0 required.
- Executor: one validated dispatch, high-risk needs approval.
- Planner: action/files/risk/verification per step, max 12.
- Tool output cap 120 lines; compress verbatim/fact-scored; context priority rules>state>code>recent>old.
- Budget chars/4, 90% summary-only, 100% hard stop; types private fields.
- HTTP via curl no shell, https-only/TLS 1.2+; JSON strict; log events capped 240 chars.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 63/63 pass.
- `cargo test openai_compat` 3/3: URL/model switch, strict JSON rejects dup keys/trailing commas, tool calls validated.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
23 — Next chained prompt (do not start until prompt 23 is given).
