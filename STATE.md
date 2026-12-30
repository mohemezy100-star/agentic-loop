# STATE

## Main Queue
Done through 83: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0. Full ledger: docs/LEDGER.md.
Queue: 84 persistence, 85 SSRF pinning, 86 auth hardening,
87 dashboard live stream, 88 reproducible bench, 89 ARCH/README
sync, 90 clean clone release, 91 adversarial retest, 92 final audit.
Next: 84 — persistence.

## Host Track
Done: H01 host-agents layer abf87f8; H02 canonical AGENTS + adapters 5751844; H03 host CLI 1bf6c92; H04 MCP stdio 3962423; H05 host configs 9bc29fb; H06 host install e325541; H07 host doctor f8d83d7; H08 host default c45f091; H09 host tests 75282e0; H10 0.2.0 Host-Agent Edition cc88981.
Files: Cargo.toml/lock (0.2.0), README.md, CHANGELOG.md, docs/HOST_AGENTS.md, STATE.md.
Decisions: 0.2.0 Host-Agent Edition; host default, serve optional; per-agent usage + gate table in docs/HOST_AGENTS.md.
Gate: fmt/clippy/test exit 0, 283 passed; TODO comments 0; doctor ok:true 5/5; version prints 0.2.0.
Next: HOST-AGENT COMPLETE. Resume Main Queue 84 only when user asks.

## Risks
Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
