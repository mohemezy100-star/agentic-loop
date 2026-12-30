# STATE

## Completed step
15 — `src/tool_output.rs`. Inputs verified: `src/compress.rs`, `STATE.md`, marker DONE 14 -> NEXT 15.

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
- 15 `src/tool_output.rs` 197/220 lines, head/tail/errors/repeat counts, max 120 lines out, 38 tests total pass.

## Files changed
- `src/tool_output.rs` (new), `src/lib.rs` (registers `tool_output`)
- `STATE.md` (updated)

## Decisions
- Tool output: head 20 + distinct errors (first first, max 50) + repeat counts + tail 20, hard cap 120 lines.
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
- `cargo fmt --check` clean, `cargo check` zero warnings, full suite 38/38 pass.
- `cargo test tool_output` 3/3: ~5,000-line log -> <=120 keeping head/first error/repeats/tail; 5,000 errors still capped.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet; add in a docs step. Requires system curl at runtime; self-signed certs fail closed by design.

## Next step
16 — Next chained prompt (do not start until prompt 16 is given).
