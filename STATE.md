# STATE

## Completed step
12 — `src/budget.rs`. Inputs verified: `src/types.rs`, `src/config.rs`, `STATE.md`, marker DONE 11 -> NEXT 12.

## Progress ledger
- 01 `docs/SPEC.md` 568/600 words, 8 features, 12 tests; initial STATE created; pushed `e240aa7`.
- 02 `docs/ARCH.md` 21 files, layers 0-8, 0 cycle violations, 5,560/6,000 lines; pushed `6646203`.
- 03 Scaffold: Cargo 2021, zero deps, unsafe forbidden, fmt/check green, run prints version; pushed `51181ee`.
- 04 `AGENTS.md` 93/180 lines, 0 duplicate rules, 0 vendor syntax; pushed `9335e6e`.
- 05 `docs/STATE_PROTOCOL.md` + STATE rebuilt to template, 97/120 lines; pushed `53c6c7b`.
- 06 `src/config.rs` 167/220 lines, SETTINGS, env-only secrets, 4 tests; pushed `24f0db3`.
- 07 `src/error.rs` 179/180 lines, typed Error + redaction, 8 tests; pushed `bc81c5d`.
- 08 `src/log.rs` 146/160 lines, events capped 240 chars, 12 tests; pushed `509d284`.
- 09 `src/json.rs` 420/420 lines, strict parser/serializer, depth 64, 2 MB cap, 17 tests; pushed `346ae3c`.
- 10 `src/http_client.rs` 258/260 lines, curl no shell, TLS always on, 30s, 4 MB, 21 tests; pushed `afa5625`.
- 11 `src/types.rs` 239/240 lines, validated types + JSON, 23 tests; pushed `5cfafc3`.
- 12 `src/budget.rs` 177/180 lines, tokens/cost/time/steps, 90% summary-only, 100% hard stop, 27 tests total pass.

## Files changed
- `src/budget.rs` (new), `src/lib.rs` (registers `budget`, order deduped)
- `STATE.md` (updated)

## Decisions
- Budget: chars/4 tokens, micro-dollar cost, worst-dimension percent; 90% summary-only, 100% charge errors (hard stop).
- Types: private fields; `ToolResult` only from an existing `ToolCall`.
- HTTP via curl, no shell: https-only (http localhost), TLS 1.2+, headers in 0600 temp config, body on stdin.
- JSON strict: duplicate keys/trailing commas/leading zeros/lone surrogates rejected; position-only errors.
- Events `run=/step=/tool=/tokens=/ms=/ok=`, 240-char cap in `format()`.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 27/27 pass.
- `cargo test budget` 5/5: estimates, 90% summary-only, 100% hard stop, step limit stop.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
13 — Next chained prompt (do not start until prompt 13 is given).
