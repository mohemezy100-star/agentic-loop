# Changelog

## 0.4.0 — Unreleased — gate evidence schema 2 (breaking).

- `agentic_gate` requires `"schema_version":2`; missing,
  version 1 (pre-0.4.0 unversioned), and unknown versions
  are rejected.
- Evidence is a non-empty array of exactly
  `kind`/`summary`/`reference`, all non-empty, for every
  verdict. Old flat fields `command`, `exit_code`,
  `output_sha256`, `git_head`, `summary` no longer pass.
- Migration example: see README "Breaking change in 0.4.0".
- Safe install command: `install --list` and
  `install <host> --print` print documented config and write
  nothing; `--write` is refused.
- Host statuses unchanged: Codex, Claude Code, DeepSeek,
  Qoder UNVERIFIED; generic-MCP PASS (stdio transport).

## 0.3.2 — CI matrix and host evidence pack (95.6).

## 0.3.1 — trust fixes 94.1-94.5: schema contract, redaction, recorded gate, protocol, CI.

## 0.3.0 — Host-Only Edition (historical)

Works only inside MCP host agents; not a standalone agent,
dashboard, or provider client. 14 MCP tools with complete
schemas, state roundtrip via canonical JSON plus rendered
STATE.md, plan/gate/handoff enforcement. Linux x86_64 artifact
scope, synthetic estimated-token bench, pattern redaction.
License MIT (see LICENSE). Publish BLOCKED only by owner authorization.

## Historical: 0.2.0 — Host-Agent Edition

Historical only: optional serve/dashboard/provider surfaces
existed then and were removed in 0.3.0.

## Historical: 0.1.0

Historical only: initial full-stack prototype, superseded.
