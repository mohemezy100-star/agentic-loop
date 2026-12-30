# STATE

## Main Queue
Done through 86: 81 live providers 6d409cd, 82 scripted task
b20a3b9, 83 CLI adapters e04a6b0, 84 persistence dba76bc, 85 SSRF pinning 93e43f9, 86 auth hardening fa81072.
Full ledger: docs/LEDGER.md. Queue: hardening, 87 dashboard live stream, 88 reproducible bench,
89 ARCH/README sync, 90 clean clone release, 91 adversarial
retest, 92 final audit.
Next: 87 — dashboard live stream.
Files: src/auth.rs, src/api.rs, src/main.rs, src/frontend.rs,
Cargo.toml, tests/auth_hardening.rs, tests/live_providers.rs.
Decisions: loopback Host allowlist, cross-site mutation rejected,
X-Agentic-Request + per-session CSRF, PBKDF2-HMAC-SHA256 600k,
throttling/backoff, 256-bit hashed sessions idle 30m/abs 8h,
env key bound to canonical host; custom host + key need both
opt-ins (AGENTIC_ALLOW_CUSTOM_PROVIDER_URL / _KEY_TO_CUSTOM_HOST).
Gate: fmt/clippy/test exit 0, 297 passed; rebinding/cross-site/
missing-header, generic login, throttle recovery, PBKDF2 vector,
weak password, cookie/rotation/expiry/logout, headers, key
stripping all proved offline.

## Host Track
Complete H01-H10, 0.2.0 Host-Agent Edition cc88981. Evidence:
HOST SMOKE PASS; MCP initialize serverInfo agentic-loop 0.2.0
protocol 2024-11-05; agentic_state_read isError false, STATE 319
tokens; agentic_compress isError false.
Next: HOST-AGENT COMPLETE.

## Risks
Live provider and vendor CLI smoke unrun; ARCH sync until 89;
key/base URL controls implemented, adversarial retest pending 91;
cookie Secure omitted on plain-HTTP loopback (would break access); timeout kills direct
child only, descendants may survive; vendor CLI invocation
unverified (discovery-only).
