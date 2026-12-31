# agentic-loop — 0.4.0 Host-Only Edition

## Host-only MCP discipline/memory/compression layer

**agentic-loop works only inside MCP host agents.** It is
**not a standalone agent, dashboard, or provider client**.
With no arguments it is only an MCP stdio server launched by
a host; terminal launch is refused. The host owns reasoning,
file editing, shell execution, approvals, and provider
access. This layer provides discipline (plan/gate/handoff),
memory (state/recall), and compression tools over MCP.
No provider keys enter this process; 0 API keys required.

Version **0.4.0 Host-Only Edition**. Rust 2021, std-only, zero
crates. Memory: `.agentic/memory.jsonl` is capped at 4 MiB. Below
the cap it is append-only and existing lines are never
rewritten. When an append would cross the cap, rotation
under the write lock keeps the newest complete lines fitting
the 3 MiB rotation target (75% of the cap, including the new
entry) and drops the oldest entries; there is no archive
file and no summarization, so dropped entries are gone and
memory is not permanent storage. A single entry larger than
the rotation target is rejected with the file unchanged.
Recall reads at most the newest cap-sized line-aligned tail,
so a legacy oversized file never loads unbounded data, and
its first append rotates it back under the cap. The
memory-store response reports `rotated` alongside `stored`.
Back up `.agentic/memory.jsonl` yourself if you need a
permanent record.

License: MIT (see LICENSE). Publish BLOCKED only by
owner tag/publish authorization.

## Build and host configuration

```sh
cargo build --release
./target/release/agentic-loop --help
./target/release/agentic-loop --version
```

### Release artifacts

Artifacts exist only after a version-tag workflow run and owner
publication; until then this release is source-only as above.
The release workflow (`.github/workflows/release.yml`) packages
native builds only: `agentic-loop-0.4.0-x86_64-unknown-linux-gnu.tar.gz`
(Ubuntu x86_64), `agentic-loop-0.4.0-x86_64-pc-windows-msvc.tar.gz`
(Windows x86_64), and `agentic-loop-0.4.0-aarch64-apple-darwin.tar.gz`
(macOS arm64). No Intel Mac or ARM Linux artifact is produced.
Each archive contains the binary, `README.md`, and `LICENSE`,
with a per-artifact `.sha256` file and a combined `SHA256SUMS`.
Verify a download before running it, for example
`sha256sum -c SHA256SUMS` next to the archive. Artifacts are
unsigned; checksums detect corruption or mismatch, not publisher
identity. A tag run creates only a draft GitHub pre-release;
the owner reviews and publishes it manually.

Generic MCP host (the only verified transport; see
Compatibility below):

```json
{"mcpServers":{"agentic-loop":{"command":"/absolute/path/to/agentic-loop","args":["--workspace","/absolute/path/to/workspace"]}}}
```

Named-host install guides, each UNVERIFIED with no snippet:
[docs/install/README.md](docs/install/README.md).

`--help`, `--version`, and `doctor` are diagnostics only; they
execute no tasks, open no server, and mutate no state. Every
other invocation is rejected. MCP `initialize` must complete
before any tool call. `agentic-loop install --list` lists hosts with status;
`agentic-loop install <host> --print` prints the documented
config to stdout (warnings on stderr) and writes nothing;
`--write` is refused. Copy the printed config, use absolute
binary and workspace paths, then verify with doctor.

Workspace pinning: `--workspace PATH` or
`AGENTIC_LOOP_WORKSPACE` pins the canonical workspace at
startup; both set and different is rejected. No pin falls
back to the canonical launch cwd. State, memory, and gate
paths are confined to the pinned root, so the same workspace
from a different cwd continues the same state. The
`initialize` clientInfo name/version is recorded as
`asserted_host`; it is never used for authorization, and a
different host on the same pin is accepted.

## Doctor (read-only)

```sh
./target/release/agentic-loop doctor
./target/release/agentic-loop doctor --host codex
./target/release/agentic-loop doctor --host claude --config .mcp.json
```

- Hosts: `codex`, `claude`, `deepseek`, `qoder`, `generic`;
  no `--host` checks all five. `--workspace PATH` pins the
  doctor workspace; config args must be `[]` (warn: unpinned)
  or `["--workspace", "/absolute/workspace"]` matching it.
- Default configs: Codex `.codex/config.toml`, Claude Code
  `.mcp.json`, DeepSeek/Qoder/generic
  `agent/configs/generic-mcp.json`; `--config PATH` overrides
  (requires `--host`).
- Wrappers required: `AGENTS.md` (Codex, generic),
  `CLAUDE.md`, `agent/DEEPSEEK_SYSTEM.md`, `agent/QODER.md`;
  a bare config entry without its wrapper FAILs.
- Checks: workspace pin, binary/package version, Rust2021, 0 dependencies,
  workspace, `STATE.md` regular file (symlink FAILs),
  `.agentic/state.json` schema, MCP initialize and exactly
  14 tools, host entry, workspace pin, no API-key env, command
  exists and is executable, stale release binary warning.
- Output: one `PASS`/`WARN`/`FAIL` line per check, with a
  fix hint on every WARN/FAIL; any FAIL exits 1, else 0.
- Doctor is read-only: no network, no install, no edits, it
  never executes the configured command, and needs 0 API keys.

## MCP tools

`agentic_compress`, `agentic_context`, `agentic_skeleton`,
`agentic_index`, `agentic_rag`, `agentic_prompt`,
`agentic_memory_store`, `agentic_memory_recall`,
`agentic_state_read`, `agentic_state_write`,
`agentic_tool_output`, `agentic_plan`, `agentic_gate`,
`agentic_handoff`. Persistence is under `.agentic/state.json`
when invoked through MCP tools.

## Gate and handoff contract

Identical schema on Codex, Claude Code, DeepSeek, Qoder, and
generic-MCP; no host-specific fields. Records are
`asserted_by_host`, never verified execution.

PASS example (`agentic_gate` arguments):

```json
{"schema_version":2,"goal":"ship gate",
 "steps":[{"action":"run tests","gate":"cargo test"}],
 "verdict":"pass",
 "evidence":[{"kind":"test","summary":"cargo test 42 passed",
              "reference":"tests/gate.rs"}]}
```

FAIL example:

```json
{"schema_version":2,"goal":"ship gate",
 "steps":[{"action":"run tests","gate":"cargo test"}],
 "verdict":"fail",
 "evidence":[{"kind":"log","summary":"cargo test 1 failed in gate",
              "reference":"STATE.md"}],
 "reason":"cargo test 1 failed in gate",
 "next_action":"fix the failing gate test"}
```

- `schema_version: 2` is required. Missing, version 1
  (the pre-0.4.0 unversioned schema), and unknown versions
  are rejected with a clear error.
- Evidence must be a non-empty array for every verdict;
  each item has exactly `kind`/`summary`/`reference`,
  all non-empty.
- Kinds: `test`, `build`, `lint`, `file`, `log`, `review`.
- Generic summaries (`done`, `ok`, `passed`, …) are rejected.
- Reference must be an existing workspace-relative file;
  absolute paths, `..`, and symlink escapes are rejected.
  Windows `\` and Unix `/` separators both resolve.
- FAIL and BLOCKED need specific `reason` and `next_action`.
- Steps must be non-empty, each with `action` and `gate`.
- Maximum 3 gate attempts per goal/steps fingerprint.
- Fingerprint is FNV-1a, labeled `fnv1a64-non-cryptographic`;
  it is an identity check, not proof or integrity protection.
- Handoff is rejected with no recorded PASS or after FAIL;
  a PASS recorded by one host process is accepted by another
  process in the same workspace with unchanged goal/steps.

Architecture: [docs/ARCH.md](docs/ARCH.md). Audit:
[docs/FINAL_AUDIT.md](docs/FINAL_AUDIT.md). Release:
[docs/RELEASE.md](docs/RELEASE.md). State: [STATE.md](STATE.md).
Benchmarks: [BENCHMARKS.md](BENCHMARKS.md).

## Compatibility

Exact status from [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md):

| Host | Real host run | Conformance simulation | Status |
|---|---|---|---|
| Codex | unrun | SIMULATED | UNVERIFIED |
| Claude Code | unrun | SIMULATED | UNVERIFIED |
| DeepSeek | unrun | SIMULATED | UNVERIFIED |
| Qoder | unrun | SIMULATED | UNVERIFIED |
| generic-MCP | PASS (real binary, stdio) | PASS | PASS |

- Named-host PASS requires a real run inside that host.
- Host overhead for named hosts is UNVERIFIED, unmeasured.
- Generic PASS covers MCP stdio transport only.

## Limitations

Host-only by design; no standalone operation. Token counts are
estimates, not provider billing. Benchmark numbers are dated
measurements on a fixed repo corpus (BENCHMARKS.md), not
expected real-world savings. Gate records are asserted_by_host,
never verified execution. Publish BLOCKED only by owner
tag/publish authorization.

Concurrency: writes take a cross-process lock file
(`.agentic/.agentic-write.lock`) held only around bounded
load-modify-save work. A lock older than 300 seconds is
treated as stale (crashed holder) and recovered; a fresh or
future-dated lock is never stolen and callers fail closed
after a bounded spin. Clock skew shifts recovery: a clock
behind delays it, a clock ahead by more than the threshold
could misjudge a live lock. This is not perfect locking:
std-only file operations leave a residual race (see
docs/THREAT_MODEL.md), so the workspace must not be writable
by untrusted processes.

Permissions: on Unix, private state under `.agentic/`
(state.json, memory.jsonl, write lock, recovery claim) is
created owner-only (0600) before content is written, existing
private files are tightened to 0600 on write/append, and a
newly created `.agentic` directory is 0700; an existing
`.agentic` directory mode is left unchanged. `STATE.md` is a
user-visible handoff: newly created 0600, existing mode
preserved on replace. On Windows, std cannot set ACLs, so
state files inherit the workspace ACLs; there is no Windows
owner-only protection claim.

License: MIT (see LICENSE). Publish BLOCKED only by owner tag/publish authorization.

## Breaking change in 0.4.0: gate evidence schema 2

Gate evidence changed from flat fields to an evidence array.
Old (schema 1, unversioned, rejected):

```json
{"goal":"ship gate","steps":[{"action":"run tests","gate":"cargo test"}],
 "verdict":"pass","command":"cargo test","exit_code":0,
 "output_sha256":"<hash>","git_head":"<sha>",
 "summary":"cargo test 42 passed"}
```

New (schema 2, required):

```json
{"schema_version":2,"goal":"ship gate",
 "steps":[{"action":"run tests","gate":"cargo test"}],
 "verdict":"pass",
 "evidence":[{"kind":"test","summary":"cargo test 42 passed",
              "reference":"tests/gate.rs"}]}
```

Migration: drop `command`, `exit_code`, `output_sha256`, and
`git_head`; move `summary` into one evidence item with a
`kind` and a workspace-relative `reference` file; add
`"schema_version":2`. FAIL and BLOCKED also need 1+ evidence
items plus specific `reason` and `next_action`.

Stored state migration: the persist `version` in
`.agentic/state.json` is 1 in both releases; a schema 1 gate
record is the flat rendered evidence above. Read-only
operations (load, doctor, scan, recall) never modify state
files or create backups. Before the first write that would
overwrite a schema 1 gate record, the exact original bytes
are backed up inside `.agentic/` as
`state.json.schema1-backup-<unix>-<pid>-<seq>` (unique, never
overwriting an existing backup, 0600 on Unix through the
private atomic write path); if backup creation fails the
write aborts with the original intact. Normal schema 2
writes and later writes create no backup. The migrated
record is marked `legacy_unverified` and is never PASS
evidence; no schema 2 kind/summary/reference is fabricated
from the flat fields, which survive verbatim in the backup
and in the marked record. Corrupt or unknown-version state
fails closed and is never overwritten or backed up as
schema 1. Doctor reports `gate_schema=...` and the backup
file name only, never backup content.

Downgrade to 0.3.2: stop the host, copy the backup over
`.agentic/state.json` manually (for example
`cp .agentic/state.json.schema1-backup-<...> .agentic/state.json`),
then run 0.3.2; gate records written by 0.4.0 after migration
are not in the backup and are lost on downgrade. Backup
files can contain the same sensitive state as `state.json`
and must be protected like it. `doctor --scan-state` does
not scan backup files; that is a documented limit, so scan
or remove backups manually if a secret may be stored there.

## Secret redaction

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

## Benchmarks (reproducible)

Corpus: synthetic fixtures in `bench/corpus/` (code, logs,
documentation, chat, English, Arabic; corpus_version=2, at
least 10 KiB per category, 140160 bytes total), manifest with
sha256 in `bench/corpus/MANIFEST.txt`. Fact retention: six
key facts per category in `bench/corpus/FACTS.txt`, checked
verbatim in the compressed output; extractive compression can
drop semantic facts. Scoring uses general signals only
(severity, root cause, status codes, units, key=value,
decisions and constraints in English and Arabic, rare
tokens, near-duplicate penalties, diversity selection);
no corpus-specific text is recognized. Token estimator: estimated
internal tokens = ceil(chars/4), counting Unicode characters,
not bytes; Arabic UTF-8 bytes are therefore not overcounted,
but the estimate is not comparable to external tokenizers.
Production path: redact, then compress to 35%.

| Category | Input bytes | Input tokens (est.) | Output bytes | Output tokens (est.) | Ratio | Facts retained |
|---|---:|---:|---:|---:|---:|---:|
| code | 21746 | 5437 | 7077 | 1770 | 0.3255 | 6/6 |
| logs | 30718 | 7680 | 10286 | 2572 | 0.3349 | 5/6 |
| documentation | 27323 | 6831 | 9000 | 2250 | 0.3294 | 5/6 |
| chat | 23472 | 5868 | 7890 | 1973 | 0.3362 | 5/6 |
| english | 17778 | 4445 | 6096 | 1524 | 0.3429 | 5/6 |
| arabic | 19123 | 2645 | 5977 | 828 | 0.3130 | 6/6 |
| total | 140160 | 32906 | 46326 | 10917 | 0.3318 | 32/36 |

Reproduce exactly:

```text
cargo build --release
cargo run --release --example repair_bench -- ./target/release/agentic-loop
```

Superseded historical synthetic-corpus result (corpus_version
1): 20235 input bytes, 4573 estimated internal tokens in,
6491 output bytes, 1464 estimated internal tokens out, ratio
0.3201, no fact-retention measurement. On the same
corpus_version=2, the previous scoring retained 28/36 facts
at ratio 0.3292; the current general scoring retains 32/36
at ratio 0.3318, slightly worse (higher) by 0.0026, with no
category retention below its previous value. All numbers
above are synthetic-corpus measurements with estimated
internal tokens.

Startup timing is machine-specific and not a headline claim;
the benchmark prints median/min/max over 21 runs (3 warmup)
for spawn to tools/list response (14 tools asserted) with OS,
architecture, and profile. Historical numbers in
BENCHMARKS.md (18578 to 1894, 1.336 ms) used the old repo-file
corpus and are labeled historical, not current claims.
