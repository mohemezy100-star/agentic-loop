# STATE

## Completed step
19 — `src/critic.rs`. Inputs verified: `src/verifier.rs`, `STATE.md`, marker DONE 18 -> NEXT 19.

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
- 19 `src/critic.rs` 215/220 lines, repeat/no-progress/unsafe/missing-tests critic, 53 tests total pass.

## Files changed
- `src/critic.rs` (new), `src/lib.rs` (registers `critic`)
- `STATE.md` (updated)

## Decisions
- Critic: 3 identical action hashes -> approval; 3 no-change -> replan; unsafe plan -> stop; missing tests flagged.
- Verifier: no pass without evidence, exit 0 required.
- Executor: one validated dispatch, high-risk needs approval.
- Planner: action/files/risk/verification per step, max 12.
- Tool output: head/tail/errors/repeats, cap 120 lines.
- Compress: verbatim lines, fact-scored, dedup, metrics.
- Context priority: rules > state > code > recent > old chat; drops reported.
- Budget: chars/4, micro-dollar cost; 90% summary-only, 100% hard stop.
- Types: private fields; `ToolResult` only from an existing `ToolCall`.
- HTTP via curl, no shell: https-only (http localhost), TLS 1.2+, headers in 0600 temp config, body on stdin.
- JSON strict: duplicate keys/trailing commas/leading zeros/lone surrogates rejected; position-only errors.
- Events `run=/step=/tool=/tokens=/ms=/ok=`, 240-char cap in `format()`.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 53/53 pass.
- `cargo test critic` 4/4: same line 3x -> approval, 2x continues, no-progress replans, unsafe/missing-tests detected.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
20 — Next chained prompt (do not start until prompt 20 is given).
