# Host compatibility (0.4.0 Host-Only Edition)

| Host | Status | Evidence |
|---|---|---|
| Generic MCP stdio host | VERIFIED | initialize, tools/list 14 tools, state_write, restart, state_read, plan, gate, handoff in temp dir, exit 0 |
| Codex | NOT VERIFIED | not launched/configured in this environment |
| Claude Code | NOT VERIFIED | not launched/configured in this environment |
| DeepSeek-based hosts | NOT VERIFIED | not launched/configured in this environment |
| Qoder | NOT VERIFIED | not launched/configured in this environment |

Generic MCP example (verified transport):
```json
{"mcpServers":{"agentic-loop":{"command":"/path/to/agentic-loop","args":[]}}}
```
Named-host examples in README are unverified configuration syntax, not compatibility claims.
Not compatible with every agent is claimed.

The host owns reasoning, editing, shell, approvals, and provider access.
agentic-loop cannot force a host to follow gate or handoff.
License: MIT. Publish BLOCKED only by owner tag/publish authorization.

## Host smoke procedure (reproducible)

Record: host name, host version, binary version (`--version`),
initialize result, tools/list count (must be 14), one
agentic_state_read call, one agentic_gate call (asserted_by_host).
Mark VERIFIED only with that direct session evidence attached.
CI verified: run 52834811781 (https://github.com/mohemezy100-star/agentic-loop/actions/runs/52834811781) at 752576c — Ubuntu, Windows, macOS success.
