# Migration note — redaction and local state (repair 06)

## What changed

- One shared redactor: `src/redact.rs::redact` for tool output,
  errors, memory, prompts, gate records, STATE.md, local state.
- Mask is now `[REDACTED]` (was `<redacted>`).
- Header forms masked anywhere: Authorization, Cookie,
  Set-Cookie, x-api-key, api-key, Proxy-Authorization.
- Assignments masked: password, secret, client_secret, token,
  access/refresh/auth token, api_key and hyphen forms, session.
- Bearer/Basic credentials, URL credentials, known key prefixes,
  JWTs, and private-key blocks are masked.
- Private keys are rejected, never stored, on state-write,
  memory-store (text and tags), and gate records.
- Memory tags are secret-checked; secret-like memory is refused.
- Corrupt `.agentic/state.json` fails closed on state-write,
  gate, and handoff; it is no longer silently reset.

## Existing local state

- Legacy `state.json` and `memory.jsonl` records are masked on
  read and rewritten masked on the next save.
- Masking on read does not erase copies already committed,
  backed up, or shared; rotate any real secret that was stored.
- Corrupt state recovery is manual: inspect
  `.agentic/state.json`, fix or remove it, then rerun the step.
- `.agentic/`, `.env*`, `*.pem`, `*.key`, `*.p12`, and
  `credentials.json` are gitignored; STATE.md stays tracked and
  is written only with masked text.

## Limits

- Pattern redaction is not a secret scanner guarantee; unknown
  formats can survive. Keep real secrets out of tool input.
- Symlink checks plus exclusive temp files close pre-created
  symlink attacks; std-only TOCTOU race window remains.
- Writes fsync file and parent directory (Unix) before rename
  completes; STATE.md/state.json pair update is not one
  transaction, divergence is reported by state read.
