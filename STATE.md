# STATE

## Completed step
10 — `src/http_client.rs`. Inputs verified: `src/json.rs`, `src/config.rs`, `STATE.md`, marker DONE 09 -> NEXT 10.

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
- 10 `src/http_client.rs` 258/260 lines, curl no shell, TLS verify always on, 30s, 4 MB cap, 21 tests total pass.

## Files changed
- `src/http_client.rs` (new), `src/lib.rs` (registers `http_client`)
- `STATE.md` (updated)

## Decisions
- HTTP via system curl, no shell: https-only (http localhost), TLS 1.2+, no redirect following, headers in 0600 temp config, body on stdin.
- JSON strict: duplicate keys/trailing commas/leading zeros/lone surrogates rejected; position-only errors.
- Events `run=/step=/tool=/tokens=/ms=/ok=`, 240-char cap in `format()`.
- One `Error` enum + `Result<T>`; Display redacts; HTTP 401/403 -> safe `Error::Auth`.
- SETTINGS block in `config.rs`; secrets env-only, named missing/empty errors, redacted `Secret`.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 21/21 pass; grep proves no insecure curl flag in `src/`.
- Tests prove args carry TLS/timeout/cap, secret header absent from argv, URL/method/header injection rejected.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
11 — Next chained prompt (do not start until prompt 11 is given).
