# Threat Model — host-only (current, 0.4.0)

Legacy model archived in docs/THREAT_MODEL_LEGACY.md (removed
provider/dashboard/auth/HTTP surfaces). This model covers only
active modules. Host owns reasoning, shell, approvals, providers.
Gate records are asserted_by_host, not proof.

| Module | Boundary | Mitigation | Test |
|---|---|---|---|
| mcp | untrusted stdio frames | bounded framing, protocol check, initialize first | bounded_framing_cases, protocol_version_supported_only |
| host_cli | tool arguments | schema validation, redaction on return | schema_contract_all_14_tools, structured_gate_evidence |
| safe_write | workspace writes | symlink/escape refusal, exclusive temp+rename, token-owned write lock with 300 s stale recovery; residual TOCTOU documented | symlink_writes_refused, lock_tests |
| persist/memory | state files | redacted, gate evidence only in state.json | recorded_gate_enforcement |
| error/redact | secret leakage | shared redactor all families | redaction_all_families_absent |
| sha256 | gate binding | integrity only, not authentication | sha256_known_answers |
| json/limits | oversized input | size caps | adversarial tests |
| compress/context/skeleton/index/rag/prompt/tool_output/budget | untrusted text | no execution, bounded output | contract test minimal calls |

## Secret redaction limits

One shared redactor (`src/redact.rs`, mask `[REDACTED]`) runs
before persistence and display on tool output, compression,
memory, state, gate evidence, handoff, doctor, install,
errors, and stderr. Covered: Authorization Bearer/Basic and
other credential headers, URL credentials, private-key blocks
(including unterminated), JWT shape, assignments for
api_key/apikey/api-key/access_token/auth_token/client_secret/
secret/password/passwd/private_key in env/JSON/TOML/YAML forms,
bare `token=` only for non-numeric values of 12+ chars, and
known prefixes with minimum total lengths (sk- 23, sk-proj- 28,
ghp_/gho_ 40, github_pat_ 30, AKIA/ASIA 20, xoxb-/xoxp- 20,
AIza 35, glpat- 26). Labeled sha256 values, 40-char git heads,
UUIDs, paths, identifiers such as token_count, and prose
mentioning token/secret/password are preserved.

Encoded values are covered only in labeled context: a
secret-like assignment key, credential field, or Authorization
header whose value is base64, base64url, or hex shaped (20+
chars, letter+digit mix; hex 32+). Unlabeled base64 blobs,
labeled sha256 values, git heads, and UUIDs are not flagged.
Split secrets are covered when a known-prefix fragment is
continued on the next line or through simple string
concatenation and the joined length reaches the prefix
minimum; both fragments mask as one finding. Short fragments
and ordinary identifiers are not flagged.

Previously stored secrets: `doctor --scan-state [--workspace
PATH]` scans `.agentic/state.json` (1 MiB cap),
`.agentic/memory.jsonl` (4 MiB cap), and `STATE.md` (1 MiB
cap) with bounded reads through pinned containment; a symlink
pointing outside the workspace is rejected, never scanned
through. Output is per-file status (clean, findings, absent,
error) plus finding counts by pattern category, never a
secret value, fragment, or line content. Exit codes: 0 clean
(absent files are not errors), 3 findings present, 1 usage or
scan error (oversized, symlink escape, invalid UTF-8, IO).
There is no auto-fix: rotate the exposed credential first,
then remove or replace the stored value manually, because
redacting the file does not undo exposure and editing memory
text invalidates its hash.

Schema 1 migration backup: before the first write that
would overwrite a pre-0.4.0 flat gate-evidence record in
`.agentic/state.json`, the exact original bytes are copied
to `.agentic/state.json.schema1-backup-<unix>-<pid>-<seq>`
(unique, never overwritten, 0600 on Unix); backup failure
aborts the write with the original intact. Read-only
operations create no backup and modify nothing. The
migrated record is marked `legacy_unverified`, never PASS
evidence, and no schema 2 evidence is fabricated. Backup
files can contain the same sensitive state and must be
protected like `state.json`. `doctor --scan-state` does not
scan backup files (documented limit). Manual restore for
downgrade: copy the backup over `.agentic/state.json` while
the host is stopped; post-migration 0.4.0 gate records are
not in the backup.

Limits: pattern redaction is not a complete secret scanner.
Unknown-format secrets, encoded values without a credential
label, and splits that do not reach a known-prefix minimum
may not be detected. No entropy-only detection is used.

## TOCTOU residual risk

Pinned reads canonicalize the final target and require
containment; pinned writes canonicalize the parent, reject
symlinked destinations, create the temp file with create_new
in the same parent, recheck before rename, and clean up on
failure. Append rejects symlinked targets and parents.

Residual risk, not eliminated: an attacker who can write
inside the workspace between check and open or rename may
swap a path component. Std only provides no portable openat2
or O_NOFOLLOW equivalent. The workspace must not be writable
by untrusted processes.

## Concurrency and stale-lock limits

The write lock (`.agentic/.agentic-write.lock`) is created
exclusively and carries an ownership token, pid, and creation
time; pid is recorded for diagnosis only, never checked for
liveness. It is held only around bounded load-modify-save
work, never across a host call or session. A lock whose
newest timestamp (creation time when parseable, else file
modification time for empty/old-format/corrupt content) is
older than 300 seconds is recovered as stale from a crashed
holder. Fresh, corrupt-fresh, and future-dated locks fail
closed and are left unchanged. Recovery first claims
exclusive recovery rights with a claim file (a stale claim
from a crashed recoverer is itself recovered), re-inspects
the lock under the claim, renames the stale file to a unique
path, verifies it is the inspected lock before deleting it,
and retries creation exactly once; losers fail closed. Release deletes the lock only when its token
still matches the guard, and a symlinked lock path is never
read, written, or deleted through: recovery removes only
the link itself.

Limits, not perfect locking: clock skew shifts the age
judgment (a clock behind delays recovery and future-dated
locks are respected; a clock ahead by more than the
threshold could misjudge a live lock as stale). Std-only
file locking cannot fully eliminate races: between inspect
and rename a live replacement lock can be displaced and
restored, and between release check and delete a swap is
possible. A holder stalled longer than 300 seconds (for
example a hung filesystem) can lose its lock. The workspace
must not be writable by untrusted processes.

## Private-state permissions

On Unix, private state files under `.agentic/` (state.json,
memory.jsonl, the write lock, and the recovery claim) are
created with mode 0600 at creation time, before any content
is written; existing private files are tightened to 0600
when appended to or atomically replaced. A newly created
`.agentic` directory is 0700; an existing `.agentic`
directory's mode is left unchanged, so a pre-existing
world-readable directory stays that way until the owner
fixes it. `STATE.md` is a user-visible handoff file: created
0600 when new, existing mode preserved on atomic replace.

On Windows, std cannot set Windows ACLs, so state files
inherit the workspace ACLs. No Windows owner-only protection
is claimed; protect the workspace directory itself there.
