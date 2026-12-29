# STATE

## Completed step
01 — Product specification (initial STATE.md created in this step, per correction).

## Files changed
- `docs/SPEC.md` (new)
- `STATE.md` (new, this file)

## Decisions
- Rust 2021, std-only, zero crates; agents driven as local CLI subprocesses (Codex, DeepSeek, Claude Code, Qoder, generic adapter).
- Full-stack = CLI + localhost web UI in one binary; no inbound network exposure, no direct HTTPS model APIs (no TLS in std).
- Loop: PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS with typed states; risky actions require approval; writes confined to workspace.
- Compression keeps originals on disk; summaries carry path/line/hash references for byte-identical re-expansion.
- "No errors/vulnerabilities" treated as measurable gates, not a guarantee.

## Gate evidence
- `docs/SPEC.md`: 568 words (limit 600), counted with `wc -w`.
- 12 acceptance tests, each measurable; 8 features, each with a done criterion.
- `STATE.md`: ~350 tokens by chars/4 estimate (limit 700).

## Known risks
- GitHub: repo created manually after connector creation was refused 403; step 01 files then pushed to `main` (commit `e240aa7`) and verified remotely — write access to this repo is proven.
- Adapter CLIs differ per vendor/version; contract tests use fake executables first.
- Std-only HTTP UI must stay localhost-only; no auth/TLS means never expose it.

## Next step
02 — Architecture and project skeleton (do not start until prompt 02 is given).
