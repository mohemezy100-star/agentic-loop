# STATE.md Compression Protocol

Purpose: any agent, in any session, resumes from `STATE.md` alone.
Hard limit: **700 tokens**. Estimate tokens as `bytes / 4`; when in
doubt, cut. A state file over budget is a failed gate, not a style issue.

## Fixed template (never add sections)
```markdown
# STATE
## Completed step
<NN — name. Inputs verified: <files>, marker DONE <NN-1> -> NEXT <NN>.>
## Progress ledger
- 01 <one line: artifact + key number + commit>
- 02 <...>
## Files changed
- <this step only>
## Decisions
- <only decisions that bind future steps>
## Gate evidence
- <command + real number + limit>
## Known risks
- <open risks only; delete closed ones>
## Next step
<NN+1 — name (do not start until prompt NN+1 is given).>
```

## What survives compression
Keep, in this order of priority:
1. Step number, artifact paths, commit hashes.
2. Decisions that constrain future work (architecture, security, scope).
3. Gate evidence as numbers: counts, limits, pass/fail, test totals.
4. Open risks and blockers, with the exact unblocking action.
5. The next step, named exactly.

Drop always: narration, reasoning traces, repeated rules (they live in
`AGENTS.md`), full logs, file contents, praise, and closed risks.
Example: 40 tool logs become 5 bullets with paths and test status —
`- cargo test: 12/12 pass; src/tools.rs written; push verified 9335e6e.`

## Ledger rule
One line per completed step, forever. Each line: step, artifact, one
key number, commit. The ledger is the only history `STATE.md` keeps;
detail lives in git history and the artifacts themselves. If the
ledger alone threatens the budget, shorten older lines first — never
delete a step line.

## Secrets rule
`STATE.md` never contains secrets, tokens, passwords, keys, private
URLs, or personal data — not even redacted fragments. If a secret
appears in tool output, record only: `secret seen in <source>, redacted,
maintainer warned`. Before every handoff, scan for `token`, `password`,
`secret`, `api_key`, `BEGIN`, and long hex/base64 strings; any hit
that is not a commit hash or file hash fails the gate.

## References, not copies
Point to evidence instead of pasting it: `docs/SPEC.md` (568 words),
`src/tools.rs:120-180`, commit `9335e6e`, `cargo test 12/12`.
A reference must let the next agent re-expand the original exactly;
if it cannot, keep the fact itself and drop something else.

## Handoff checklist (run before ending any step)
- [ ] Template sections unchanged, in order.
- [ ] Bytes/4 <= 700; ledger has one line per completed step.
- [ ] Every number quoted was measured this step, not remembered.
- [ ] Secrets scan clean; risks are open ones only.
- [ ] Next step named; current step not overstated.
