# Compatibility — agentic-loop 0.3.2

## Matrix

| Host | Real host run | Conformance simulation | Status |
|---|---|---|---|
| Codex | unrun | SIMULATED | UNVERIFIED |
| Claude Code | unrun | SIMULATED | UNVERIFIED |
| DeepSeek | unrun | SIMULATED | UNVERIFIED |
| Qoder | unrun | SIMULATED | UNVERIFIED |
| generic-MCP | PASS (real binary, stdio) | PASS | PASS |

## Evidence

- Suite: `tests/conformance.rs`, spawning the real binary in a temp workspace.
- Protocol: pre-initialize tools refused; unsupported protocolVersion refused.
- Initialize: server name and version `0.3.2` asserted.
- Tools: tools/list = 14; every schema has `additionalProperties: false`.
- Schema = parser: required fields advertised; 1 valid + 1 invalid call per tool.
- Invalid call: unadvertised `bogus` field rejected as unknown field, `isError: true`.
- Continuity simulation: host A writes plan/state/memory/gate; host B process reads state/memory and handoffs `DONE -> NEXT 05`.
- Simulation labels: codex, claude, deepseek, qoder, generic; identical protocol traffic, no host-specific code.
- Gate evidence in simulation is `asserted_by_host`, never verified execution.

## Status rules

- Named host PASS only from a real run inside that host.
- SIMULATED means protocol fixture traffic only; it is not compatibility.
- UNVERIFIED means the named host has not run the evidence procedure.
- Generic PASS covers MCP stdio transport only, no vendor host.

## Evidence needed per named host

- Host name and host-reported version, plus binary version `0.3.2`.
- Fresh session: initialize result and tools/list count = 14.
- One valid call each: state read/write, plan, gate, handoff.
- Restart in the same workspace; state and memory still readable.
- Record config path actually loaded by the host.

## Deferred host evidence (C01, 2026-12-31)

- Steps 11-14 paused; claims unchanged.
- Codex: DEFERRED UNVERIFIED; codex-cli 0.164.0-alpha.9 registered, codex exec 401 Unauthorized, 0 tools called.
- Claude Code, DeepSeek, Qoder: DEFERRED UNVERIFIED; not run.
- generic-MCP: PASS, stdio transport only.
- Snippets added: 0. README matrix unchanged and equal to this matrix.
- Resume point: 11R inside authenticated Codex.
