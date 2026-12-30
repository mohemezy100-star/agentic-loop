# agentic-loop — Product Specification

Host mode is the default: the host agent provides model and
execution; this layer provides STATE, gates, and compression via
`host`, `mcp`, `install`, and `doctor` — no provider keys or network
required. Providers, server, dashboard, and auth are optional serve
mode, started only by the explicit `serve` command. Chat has no
echo fallback; mock is demo only, explicitly selected and labeled.

## Goal
A beginner-maintainable, full-stack agentic AI system in Rust above Codex, DeepSeek, Claude Code, Qoder, and other CLI agents, delivering whole projects with least code, highest quality. "No errors or vulnerabilities" is enforced as measurable gates, never assumed.

## Users and scope
One local user; CLI plus localhost web UI from the same binary. Agents run as local subprocesses; no cloud account, telemetry, or inbound exposure. Out of scope: multi-user hosting, unapproved risky actions. Live provider HTTPS uses the system curl at a fixed path (std has no TLS): certificate verification on, no redirects, ambient config/proxy disabled, secrets and prompts via stdin config never argv, plain HTTP loopback-only. Chat has no echo fallback; missing keys and provider failures are explicit errors, and mock runs only when explicitly selected and labeled.

## Features and done criteria
1. **Task intake and planning** — goal in, numbered plan out. Done: every step has ID, input, output, and a verification command or "manual" marker.
2. **Agent adapters** — one trait; Codex, DeepSeek, Claude Code, Qoder, generic command. Done: adding an agent = one module + one registry line, zero loop changes.
3. **Loop engine** — PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS until done, blocked, or budget exhausted. Done: typed states make illegal transitions impossible; every exit states its reason.
4. **Tools and approvals** — file/shell tools behind policy: reads free, writes confined to workspace, destructive/network actions need approval. Done: denied actions never execute and are logged with reason.
5. **Verification gates** — configured checks (build, tests, lint) after each ACT. Done: failure blocks progress, feeds back into PLAN, retries capped by settings.
6. **Compression** — context, tool outputs, and code become summaries plus references (path, lines, hash); originals untouched. Done: re-expansion is byte-identical and context fits the token budget.
7. **State and resume** — `STATE.md` (<=700 tokens) + append-only audit log: step, decisions, evidence, next step. Done: kill mid-step, restart, resume without repeating completed steps.
8. **Delivery** — report with diff, gate results, risks, checklist. Done: delivery refused while any gate is red or test unrun.

## Constraints
Rust 2021, std-only, zero crates. No `unsafe`/`unwrap`/`panic` in production. One commented `SETTINGS` block for all tunables. Least code, no duplicated logic, modules registered, always compiling.

## Acceptance tests
1. `cargo build` and `cargo test` pass with zero warnings; `Cargo.toml` lists zero dependencies.
2. Grep of `src/` finds zero `unsafe`, `unwrap(`, or `panic!(` outside tests.
3. A scripted fake agent completes a 3-step task; the log shows PLAN, ACT, OBSERVE, VERIFY, COMPRESS in order for each step.
4. Each named adapter (Codex, DeepSeek, Claude Code, Qoder, generic) passes the same contract test against a fake executable.
5. A write outside the workspace is refused and logged; the target file is unchanged.
6. A destructive command without approval does not run; with approval it runs exactly once.
7. A failing verification command blocks the next step and appears in the following plan.
8. After 3 consecutive gate failures (default limit) the loop stops as BLOCKED with the last failure quoted.
9. A 100 KB tool output compresses to <=2 KB; re-expansion matches the original SHA-256.
10. Compressed context for a 50-step run stays <=700 tokens in `STATE.md` at every step.
11. Kill during step 2 of 3, restart: step 1 is not repeated and the run completes.
12. Final delivery report lists all 12 tests with pass/fail; delivery with any red gate exits non-zero.

CLI adapter truth: generic configured adapters use stdin prompt; Codex/Claude Code/Qoder are discovery-only until their invocation is documented and verified. Fake-executable proof is process mechanics, not vendor compatibility.

Scripted mock task evidence (`tests/scripted_task.rs`) proves the loop phases on a deterministic task; it is not real model autonomy.

## Delivery checklist
- [ ] All 12 acceptance tests pass and are quoted in the report.
- [ ] `STATE.md` <=700 tokens, next step named.
- [ ] No secrets in repo, logs, or compressed context.
- [ ] Beginner README: install, run, add an agent, in <=10 minutes.
