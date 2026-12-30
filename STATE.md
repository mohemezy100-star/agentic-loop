# STATE

## Main Queue
Done through 88: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0, 84 persistence dba76bc, 85 SSRF pinning 93e43f9, 86 auth hardening fa81072, 87 dashboard live stream add10d6, 88 reproducible bench e61980c.
Full ledger: docs/LEDGER.md. Queue: 89 ARCH/README sync, 90 clean clone release, 91 adversarial
retest, 92 final audit.
Next: 89 — ARCH/README sync.
Files: src/bench.rs (520), tests/bench.rs, docs/BENCH.md,
bench/baseline.json, src/lib.rs, src/main.rs, Cargo.toml, STATE.md.
Decisions: offline seeded fixtures, deterministic section
byte-identical same-seed, timing report-only unless strict same
env class, baseline gate >2% deterministic regression fails.
Headline: context 36204->370 est tokens (99.0% saved), tool
output 36204->753, skeleton 4450->2127, persisted 398 bytes.
Gate: fmt/clippy/test exit 0, 310 passed; release bench --quick
--json --check bench/baseline.json exit 0; schema/determinism/
baseline/strict-timing/markers/redaction/CLI proved offline.

## Host Track
Complete H01-H10, 0.2.0 Host-Agent Edition cc88981. Evidence:
HOST SMOKE PASS; MCP initialize serverInfo agentic-loop 0.2.0
protocol 2024-11-05; agentic_state_read isError false, STATE 319
tokens; agentic_compress isError false.
Next: HOST-AGENT COMPLETE.

## Risks
Offline estimated-token bench only; live provider smoke unrun; ARCH sync until 89;
key/base URL controls implemented, adversarial retest pending 91;
cookie Secure omitted on plain-HTTP loopback (would break access); timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
