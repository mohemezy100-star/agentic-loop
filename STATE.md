# STATE

## Main Queue
Done through 83: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0. Full ledger: docs/LEDGER.md.
Queue: 84 persistence, 85 SSRF pinning, 86 auth hardening,
87 dashboard live stream, 88 reproducible bench, 89 ARCH/README
sync, 90 clean clone release, 91 adversarial retest, 92 final audit.
Next: 84 — persistence.

## Host Track
Done: H01 host-agents layer abf87f8; H02 canonical AGENTS + adapters 5751844; H03 host CLI 1bf6c92; H04 MCP stdio 3962423.
Files: src/mcp.rs (333 lines), src/main.rs, src/lib.rs, STATE.md.
Decisions: `mcp` newline JSON-RPC initialize/tools/list/tools/call/ping; 9 agentic_* tools delegate to host_cli; stdout protocol only, logs stderr.
Gate: fmt/clippy/test exit 0, 273 passed; live handshake+tools/call on stdout only, logs on stderr.
Next: H05.

## Risks
Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89;
key env + base URL exfiltration review 86/91; timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
