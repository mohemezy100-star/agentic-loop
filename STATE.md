# STATE

## Completed step
20 — `src/agent_loop.rs`. Inputs verified: planner/executor/verifier/critic/compress, `STATE.md`, marker DONE 19 -> NEXT 20.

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
- 20 `src/agent_loop.rs` 259/360 lines, plan-act-observe-verify-reflect-compress, max 30 iterations, 57 tests pass.

## Files changed
- `src/agent_loop.rs` (new), `src/lib.rs` (registers `agent_loop`)
- `STATE.md` (updated)

## Decisions
- Loop: budget+cancel checked every iteration; stops only verified/budget/denied/cancel/critic/cap; `exit=<code>` evidence.
- Critic: 3 identical hashes -> approval; unsafe -> stop.
- Verifier: no pass without evidence, exit 0 required.
- Executor: one validated dispatch, high-risk needs approval.
- Planner: action/files/risk/verification per step, max 12.
- Tool output: head/tail/errors/repeats, cap 120 lines.
- Compress: verbatim lines, fact-scored, dedup, metrics.
- Context priority: rules > state > code > recent > old chat; drops reported.
- Budget: chars/4, micro-dollar cost; 90% summary-only, 100% hard stop.
- Types: private fields; `ToolResult` only from an existing `ToolCall`.
- HTTP via curl no shell, https-only/TLS 1.2+; JSON strict; log events capped 240 chars.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 57/57 pass.
- `cargo test agent_loop` 4/4: verified completion, denied high-risk, cancel/budget stop first, claims never complete.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
21 — Next chained prompt (do not start until prompt 21 is given).
