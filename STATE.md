# STATE

## Main Queue
Done through 83: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0. Full ledger: docs/LEDGER.md.
Queue: 84 persistence, 85 SSRF pinning, 86 auth hardening,
87 dashboard live stream, 88 reproducible bench, 89 ARCH/README
sync, 90 clean clone release, 91 adversarial retest, 92 final audit.
Next: 84 — persistence.

## Host Track
Done: H01 host-agents layer definition abf87f8.
Files: docs/HOST_AGENTS.md (169 lines), docs/LEDGER.md, STATE.md.
Decisions: host provides model+execution; layer provides STATE,
gates, compression; tiers A file+terminal+MCP, B file+terminal,
C chat/API text only; tracks never renumber each other.
Gate: 81-83 preserved, Main Next 84 unchanged, no renumbering,
no core host workflow requires providers/server/dashboard/auth/
API keys, cargo check exit 0.
Next: H02.

## Risks
Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
