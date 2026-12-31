# STATE

- Done through 95.6; Repair 10 pinning done; C01 deferral recorded. Next: C02.
- Version 0.4.0 Host-Only Edition; MIT; tests 93.
- CI 52834811781 at 752576c: Ubuntu, Windows, macOS success.
- Historical artifact agentic-loop-0.3.0-linux-x86_64.tar.gz superseded.
- Publish BLOCKED pending owner tag/publish authorization.

## Summary

- Pinning 10 done; step 11 BLOCKED 2026-12-31: codex-cli 0.164.0-alpha.9 present, agentic-loop registered absolute binary+workspace pin (global config backed up), but codex exec failed 401 Unauthorized (no Codex auth in this environment); 0 tools called, Codex remains UNVERIFIED, no snippet. Next: 11 inside authenticated Codex.

## Repair Plan

| ID | Claim | Status | Evidence | Measurable test | Fix |
|---|---|---|---|---|---|
| R01 | Constraints: Rust2021, std-only, 0 crates/keys, host-only | CONFIRMED | Cargo.toml:4,11; src/main.rs:8 | `cargo test`; deps=0; terminal launch exit2 | Keep |
| R02 | Doctor read-only for 5 hosts; install intentionally manual, documented | CONFIRMED | src/doctor.rs:1; tests/doctor.rs:1; README.md:51 | Correct fixture/host exit0; bare entry exit1; fmt/clippy/test clean, 81 tests | Keep |
| R03 | Codex host | UNVERIFIED | docs/HOSTS.md:6; README.md:24 | Fresh Codex: initialize, tools=14, state/gate/restart/handoff exit0 | 09 |
| R04 | Claude Code host | UNVERIFIED | docs/HOSTS.md:7; README.md:35 | Fresh Claude Code: same 6 checks exit0 | 09 |
| R05 | DeepSeek host | UNVERIFIED | docs/HOSTS.md:8; agent/DEEPSEEK_SYSTEM.md:5 | Fresh DeepSeek host: same 6 checks exit0 | 09 |
| R06 | Qoder host; matrix row present | UNVERIFIED | docs/HOSTS.md:9; agent/QODER.md:5 | Fresh Qoder: same 6 checks exit0 | 09 |
| R07 | Generic MCP: initialize, 14 tools, restart state | CONFIRMED | docs/HOSTS.md:5; src/mcp.rs:35 | Two processes, one workspace: write/read/gate/handoff exit0 | Keep |
| R08 | Gate evidence enforced; handoff after FAIL/no PASS rejected; cross-host PASS accepted | CONFIRMED | src/host_cli.rs:112; src/mcp.rs:146; tests/host_agents.rs:326 | Generic/missing/escape/symlink evidence exit2; valid PASS exit0; 85 tests | Keep |
| R09 | One shared redactor; secrets absent output/memory/STATE/local state | CONFIRMED | src/redact.rs:9; tests/redaction.rs:1 | Runtime-built fakes masked/rejected on every surface; 90 tests | Keep |
| R10 | State integrity: corrupt fails closed, fsync, symlink confinement, gitignored local state | CONFIRMED | src/persist.rs:56; src/safe_write.rs:44; .gitignore:7 | git check-ignore exit0; pair update not one transaction, divergence reported | Keep |
| R11 | Workspace pinned canonical; asserted_host recorded; canonical fingerprint | CONFIRMED | src/workspace.rs:1; src/mcp.rs:250; tests/workspace_pin.rs:1 | Same pin different cwd PASS; different pin FAIL; arg/env mismatch exit2; 92 tests | Keep |
| R12 | Reproducible benchmark; host overhead UNVERIFIED unless real host measured | CONFIRMED | BENCHMARKS.md:1; examples/repair_bench.rs:1 | 2 runs identical deterministic metrics; startup median historical 1.336/1.461 ms, superseded by bench/corpus benchmark | Keep |
| R13 | STATE caps: 120 lines, 700 words | CONFIRMED | tests/docs_sync.rs:37 | docs_sync 5/5 with plan present | Keep |

## Deferred host evidence (C01)

| Host | Step | Status | Reason |
|---|---|---|---|
| Codex | 11 | DEFERRED UNVERIFIED | codex exec 401, no auth here, 0 tools called |
| Claude Code | 12 | DEFERRED UNVERIFIED | not run |
| DeepSeek | 13 | DEFERRED UNVERIFIED | not run |
| Qoder | 14 | DEFERRED UNVERIFIED | not run |
| generic-MCP | - | PASS | real binary, stdio transport only |

- Claims unchanged: named hosts UNVERIFIED, 0 snippets added, README = matrix.
- Resume point: 11R inside authenticated Codex; then 12-14 in order.
- No local login, install, commit, push, or tag performed for deferral.

DONE C01 -> NEXT C02
