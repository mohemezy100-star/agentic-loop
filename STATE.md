# STATE

## Completed step
04 — Universal `AGENTS.md`. Inputs verified: `docs/SPEC.md`, `docs/ARCH.md`, prior `STATE.md`, marker DONE 03 -> NEXT 04.

## Files changed
- `AGENTS.md` (new)
- `STATE.md` (updated)

## Decisions
- Plain Markdown only, no vendor-specific syntax, so Codex, Claude Code, DeepSeek, Qoder, and unknown agents all read the same rules.
- Sections: read-first, the PLAN->ACT->OBSERVE->VERIFY->COMPRESS loop, build, test, security, compression, delivery, when-unsure.
- Hard rules carried from SPEC/ARCH: std-only, no unsafe/unwrap/panic, one SETTINGS block, layer discipline, approval for risky actions, STATE.md <=700 tokens, complete files only, no completion claim on a red gate.

## Gate evidence
- `AGENTS.md`: 93 lines (limit 180), counted with `wc -l`.
- Script check: 37 rule bullets, 0 exact duplicates; 0 vendor-syntax hits (frontmatter, @-mentions, template braces, system tags).
- All five required sections present (build, test, security, compression, delivery); `cargo check` still green.

## Known risks
- Rules are only as strong as each agent's obedience; the loop engine must enforce gates in code, not just in prose.
- Adapter CLI flags differ per vendor/version; fake-executable contract tests come first.

## Next step
05 — Next chained prompt (do not start until prompt 05 is given).
