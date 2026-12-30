# STATE

## Main Queue
Done through 83: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0. Full ledger: docs/LEDGER.md.
Queue: 84 persistence, 85 SSRF pinning, 86 auth hardening,
87 dashboard live stream, 88 reproducible bench, 89 ARCH/README
sync, 90 clean clone release, 91 adversarial retest, 92 final audit.
Next: 84 — persistence.

## Host Track
Done: H01 host-agents layer abf87f8; H02 canonical AGENTS + thin adapters 5751844.
Files: AGENTS.md (131 lines), CLAUDE.md, GEMINI.md, .github/muse-instructions.md, .cursor/rules/agentic-loop.mdc, agent/SYSTEM.md, STATE.md.
Decisions: AGENTS.md is the only rule source; adapters are pointers + host invocation only; host provides model+execution.
Gate: canonical rules once, adapter overlap with AGENTS = 0 lines, every adapter points to AGENTS.md+STATE.md, cargo check exit 0.
Next: H03.

## Risks
Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
