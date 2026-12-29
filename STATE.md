# STATE

## Completed step
02 — Architecture (`docs/ARCH.md`). Inputs verified: `docs/SPEC.md`, prior `STATE.md`, marker DONE 01 -> NEXT 02.

## Files changed
- `docs/ARCH.md` (new)
- `STATE.md` (updated)

## Decisions
- One crate, one binary; `lib.rs` registers modules, `main.rs` only calls `cli::run`.
- Strict downward layers 0-8: a module uses lower layers only, so cycles are impossible; `agent_loop` calls `provider`/`tools`, never the reverse.
- One `Provider` trait; Codex/DeepSeek/Claude Code/Qoder/generic are thin files (80 lines max each) over a shared subprocess runner.
- SHA-256 implemented in `hash.rs` (std has none) for compression references.
- Tools always pass through `policy`; HTTP UI binds 127.0.0.1 only.

## Gate evidence
- Module table parsed by script: 21 files, total max 5,560 lines (limit 6,000).
- Same script checked every dependency's layer < dependent's layer: 0 violations, no cycles.
- Public APIs listed for settings, error, types, provider, policy, tools, compress, state, verify, agent_loop, report.

## Known risks
- Line budgets are targets, not yet code; step 03 skeleton must prove the split compiles.
- Adapter CLI flags differ per vendor/version; contract tests with fake executables come first.
- Std-only HTTP has no auth/TLS: localhost only, never expose.

## Next step
03 — Project skeleton that compiles (do not start until prompt 03 is given).
