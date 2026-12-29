# STATE

## Completed step
09 — `src/json.rs`. Inputs verified: `src/error.rs`, `STATE.md`, marker DONE 08 -> NEXT 09.

## Progress ledger
- 01 `docs/SPEC.md` 568/600 words, 8 features, 12 tests; initial STATE created; pushed `e240aa7`.
- 02 `docs/ARCH.md` 21 files, layers 0-8, 0 cycle violations, 5,560/6,000 lines; pushed `6646203`.
- 03 Scaffold: Cargo 2021, zero deps, unsafe forbidden, fmt/check green, run prints version; pushed `51181ee`.
- 04 `AGENTS.md` 93/180 lines, 0 duplicate rules, 0 vendor syntax; pushed `9335e6e`.
- 05 `docs/STATE_PROTOCOL.md` + STATE rebuilt to template, 97/120 lines; pushed `53c6c7b`.
- 06 `src/config.rs` 167/220 lines, SETTINGS, env-only secrets, 4 tests; pushed `24f0db3`.
- 07 `src/error.rs` 179/180 lines, typed Error + redaction, 8 tests; pushed `bc81c5d`.
- 08 `src/log.rs` 146/160 lines, events capped 240 chars, 12 tests; pushed `509d284`.
- 09 `src/json.rs` 420/420 lines, strict parser/serializer, depth 64, 2 MB cap, 17 tests total pass.

## Files changed
- `src/json.rs` (new), `src/lib.rs` (registers `json`)
- `STATE.md` (updated)

## Decisions
- JSON strict: duplicate keys/trailing commas/leading zeros/lone surrogates/trailing content rejected; errors carry byte position only.
- Events `run=/step=/tool=/tokens=/ms=/ok=`, 240-char cap in `format()`.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, `cargo test json` 5/5, full suite 17/17 pass.
- Tests reject 16 malformed inputs, enforce depth/size limits, roundtrip, surrogate pairs, non-finite serialize error.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- `log.rs`/`json.rs` not in ARCH table yet; add in a docs step. Numbers are f64: integers above 2^53 lose precision.

## Next step
10 — Next chained prompt (do not start until prompt 10 is given).
