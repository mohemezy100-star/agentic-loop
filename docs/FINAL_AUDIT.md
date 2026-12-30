# Final audit (step 92) — agentic-loop 0.2.0

Independent audit of current HEAD. No tag, GitHub Release,
crates.io publish, or license choice in this step.

## Verdicts

- **Code readiness: READY** (Linux x86_64 evidence).
- **Release-candidate readiness: READY** after Phase B clean
  clone + reproducible artifact (docs/RELEASE.md).
- **Publish readiness: BLOCKED** — no LICENSE file; owner must
  choose the license. Never collapse these into one claim.

## Requirements traceability

| Requirement | Status | Evidence |
|---|---|---|
| Host-agent layer inside MCP hosts, not independent agent | PASS | README first screen, docs/HOST_AGENTS.md, docs_sync test |
| MCP tools (9) | PASS | src/mcp.rs, host_agents tests, MCP smoke |
| Context compression | PASS | compress/context, compression_golden, bench |
| Tool-output compression | PASS | tool_output, bench 36204 to 753 est tokens synthetic |
| Code skeleton compression | PASS | skeleton, bench 4450 to 2127 est tokens synthetic |
| Agentic loop and approvals | PASS | agent_loop run_task, scripted_task, policy tests |
| Live provider code | RESIDUAL | live_providers loopback/fake tests; live smoke unrun |
| CLI adapter discovery | RESIDUAL | cli_adapters fake-executable; vendor invocation unverified |
| Persistence | PASS | persist.rs, persistence tests, step 84 |
| SSRF pinning | PASS | ssrf.rs, ssrf + adversarial tests, step 85/91 |
| Key-to-host binding | PASS | api effective_key_env, auth_hardening tests, step 86 |
| Auth hardening | PASS | auth.rs PBKDF2/sessions/CSRF, auth_hardening tests |
| Dashboard SSE | PASS | events Hub, dashboard_stream tests, serve smoke |
| Reproducible bench | PASS | bench.rs, bench tests, baseline check exit 0 |
| ARCH/README sync | PASS | docs_sync tests, step 89 |
| Clean-clone release | PASS | step 90 + Phase B below, RELEASE.md |
| Adversarial retest | PASS | 12 adversarial tests, ADVERSARIAL.md, 3 fixes |
| License file for publishing | BLOCKER | absent; Cargo.toml license=MIT only, owner decision |

Counts: PASS 14, RESIDUAL 2, BLOCKER 1 (publish only).

## Code audit

- Lines: source 15401, tests 3068, docs 864 (pre-audit).
  Largest: src/api.rs 1146, src/bench.rs 520, src/auth.rs 472,
  src/agent_loop.rs 463. api.rs size is a low maintainability
  residual, not a correctness finding.
- Dependencies: 0 crates, `[dependencies]` empty, Cargo.lock
  tracked, Rust edition 2021, rustc 1.100.1, cargo 1.100.1.
  No build.rs, no procedural macros.
- Unsafe: **zero** (`unsafe_code = "forbid"`; grep hits are
  strings/comments/CSP only). Production unwrap/expect/panic:
  zero (hits are json parser `expect` method, detector strings,
  or tests). todo/unimplemented/unreachable: zero.
- Allow attributes: 2 `clippy::too_many_arguments`
  (agent_loop, cli_runner) — justified API shape, low residual.
- Ignored tests: none (`#[ignore]` hits are repair detector).
  Timing-sensitive: adversarial grandchild timeout test and
  dashboard stream tests; both passed in full suite. No
  coverage percentage claimed (no coverage tool run).
- Shell construction: argument arrays only, no shell;
  Command::new sites are fixed curl path, discovered adapter,
  /bin/kill, taskkill. Path handling workspace-confined with
  symlink checks. Environment: adapter env cleared/minimal,
  CARGO_TARGET_DIR not inherited, secrets env-only.
- Concurrency: bounded server workers, bounded SSE queues,
  publisher never blocks, session/event state behind locks;
  slow-consumer eviction tested.
- Secret-pattern scan: no real secrets in repo/package;
  fake-secret fixtures only, redacted in outputs.
- Duplicated logic: single redactor, SSRF, compression, token
  estimator reused; no material duplication found. Dead code:
  clippy -D warnings clean.

## Findings

Critical/high/medium audit findings: **none new** in Phase A
(step 91 fixed 2 high + 1 medium). Low residuals: api.rs size,
2 allow attributes, setsid escape, pattern-based redaction,
cookie Secure omitted on plain-HTTP loopback, offline
estimated-token bench, vendor CLI discovery-only, Windows
untested. Owner decisions: license choice, live provider
smoke with real keys, vendor CLI invocation smoke, Windows
testing, explicit tag/publish authorization.
