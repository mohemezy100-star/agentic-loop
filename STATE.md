# STATE

## Main Queue
Done through 85: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0, 84 persistence dba76bc, 85 SSRF pinning 93e43f9.
Full ledger: docs/LEDGER.md. Queue: 86 auth
hardening, 87 dashboard live stream, 88 reproducible bench,
89 ARCH/README sync, 90 clean clone release, 91 adversarial
retest, 92 final audit.
Next: 86 — auth hardening.
Files: src/ssrf.rs (231), src/http_client.rs, src/tools/web.rs,
src/lib.rs, tests/ssrf.rs, tests/live_providers.rs, STATE.md.
Decisions: resolve once per hop, any non-public answer fails
closed, curl pinned via --resolve (hostname kept for SNI/Host),
no -k, no unpinned fallback, manual redirects max 5, Ollama
loopback only via explicit local path.
Gate: fmt/clippy/test exit 0, 292 passed; fake resolver+curl prove
one lookup, pinned arg, IPv6 brackets, mixed/mapped/metadata/
redirect/downgrade rejected.

## Host Track
Complete H01-H10, 0.2.0 Host-Agent Edition cc88981. Evidence:
HOST SMOKE PASS; MCP initialize serverInfo agentic-loop 0.2.0
protocol 2024-11-05; agentic_state_read isError false, STATE 319
tokens; agentic_compress isError false.
Next: HOST-AGENT COMPLETE.

## Risks
Live provider and vendor CLI smoke unrun; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
