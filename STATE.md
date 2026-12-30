# STATE

## Main Queue
Done through 84: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0, 84 persistence dba76bc.
Full ledger: docs/LEDGER.md. Queue: 85 SSRF pinning, 86 auth
hardening, 87 dashboard live stream, 88 reproducible bench,
89 ARCH/README sync, 90 clean clone release, 91 adversarial
retest, 92 final audit.
Next: 85 — SSRF pinning.
Files: src/persist.rs (311), tests/persistence.rs (173),
src/api.rs, src/events.rs, src/tasks.rs, src/lib.rs, STATE.md.
Decisions: versioned JSON `.agentic/state.json`, atomic tmp+rename,
redact before write, no keys/passwords/tokens/sessions, corrupt
fails closed preserving file, retention caps enforced.
Gate: fmt/clippy/test exit 0, 289 passed; restart survival with
stable IDs, no test secret on disk, traversal rejected.

## Host Track
Complete H01-H10, 0.2.0 Host-Agent Edition cc88981. Evidence:
HOST SMOKE PASS; MCP initialize serverInfo agentic-loop 0.2.0
protocol 2024-11-05; agentic_state_read isError false, STATE 319
tokens; agentic_compress isError false.
Next: HOST-AGENT COMPLETE.

## Risks
Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
