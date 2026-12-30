# Threat Model — STRIDE

Scope: prompts, tools, providers, browser UI, filesystem, and
CLI agents, as built through step 60. Every threat maps to a
mitigation, a concrete named test in this repository, and an
owner module. No generic warning stands without its test:
run `cargo test <name>` to execute the named evidence.

## Trust boundaries

- Maintainer instructions are trusted; model output, tool
  output, web text, and file contents are untrusted data.
- The UI binds 127.0.0.1 only; providers are reached over
  HTTPS through system curl; CLI agents are local subprocesses.
- Secrets live only in environment variables, never in code,
  state, memory, logs, or API responses.

## Prompts

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Prompt injection in file/web text poses as maintainer instruction | Policy checks and approval gates classify every action; deny cannot be approved away | `secret_and_escape_denied` | `src/policy.rs` |
| Tampering | Injected prompt weakens tests to pass a gate | Repair validation rejects removed assertions and added ignore markers | `repair_tests_never_weakened` | `src/repair.rs` |
| Repudiation | Model claims completion without evidence | Verifier requires recorded exit code, diff, and acceptance evidence | `claims_without_evidence_never_complete` | `src/verifier.rs` |
| Information disclosure | Secret pasted into a prompt leaks into logs or memory | Redaction in errors/logs; memory refuses secret-bearing text | `duplicates_collapse_and_secrets_never_stored` | `src/memory.rs` |
| Denial of service | Endless loop burns budget repeating one action | Critic stops repeated actions; budget hard-stops at 100 percent | `same_line_three_times_triggers_approval` | `src/critic.rs` |
| Elevation | Prompt talks the loop into a high-risk step unapproved | High-risk steps deny without approval before dispatch | `high_risk_step_needs_approval` | `src/executor.rs` |

## Tools

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Unknown tool name or extra fields smuggle an action | Strict registry validation rejects unknown tools and fields | `cargo_test_allowed_chained_curl_rejected` | `src/tools/mod.rs` |
| Tampering | Chained shell command hides inside an allowed command | Argument allowlist rejects chaining metacharacters before running | `cargo_test_allowed_chained_curl_rejected` | `src/tools/run.rs` |
| Repudiation | Commit happens without maintainer approval | Git commit requires approval; push is not offered | `commit_requires_approval` | `src/tools/git.rs` |
| Information disclosure | Web fetch reaches cloud metadata or private hosts | SSRF checks reject metadata, private, and local endpoints | `metadata_and_private_endpoints_rejected` | `src/tools/web.rs` |
| Denial of service | Huge log floods context and budget | Tool output compressed to a hard line cap with errors kept | `binary_and_oversize_refused` | `src/tool_output.rs` |
| Elevation | Delete action runs as if it were a read | Policy classifies delete as approval-required | `read_allowed_delete_needs_approval` | `src/policy.rs` |

## Providers

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Plain HTTP or bad certificate impersonates a provider | HTTPS-only except localhost, TLS 1.2+, certificates always verified | `url_policy_is_https_or_localhost` | `src/http_client.rs` |
| Tampering | Header injection through provider settings | Method/header validation rejects injected headers | `bad_method_and_header_injection_rejected` | `src/http_client.rs` |
| Repudiation | Provider error body leaks key material into logs | Errors normalized and redacted; 401/403 become safe auth errors | `errors_are_normalized_and_redacted` | `src/provider.rs` |
| Information disclosure | API key returned by settings endpoint | Keys environment-only; only masked last 4 ever shown | `settings_never_return_full_secret` | `src/api.rs` |
| Denial of service | Provider hangs or retries forever | Timeout, bounded retries, circuit breaker; auth never retried | `auth_errors_are_never_retried` | `src/retry.rs` |
| Elevation | Remote Ollama URL points at an internal service | Loopback-only by default; public and LAN addresses rejected | `metadata_and_private_endpoints_rejected` | `src/providers/ollama.rs` |

## Browser UI

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Session cookie stolen from a database dump | Tokens stored only as hashes; cookie HttpOnly and SameSite=Strict | `cookie_is_httponly_samesite_strict` | `src/auth.rs` |
| Tampering | Model HTML executes as script in the dashboard | Text-only rendering; no innerHTML anywhere | `explorer_blocks_traversal` | `src/frontend.rs` |
| Repudiation | API error exposes stack traces or internals | One redacted error envelope for every failure | `errors_are_normalized_and_redacted` | `src/api.rs` |
| Information disclosure | Explorer reads outside the workspace | Confined paths; traversal and encoded traversal return 403 | `explorer_blocks_traversal` | `src/api.rs` |
| Denial of service | Slow client stalls the whole server | Bounded workers, body cap, timeouts; health stays responsive | `health_responds_while_slow_client_stalls` | `src/server.rs` |
| Elevation | Unauthenticated call reaches protected routes | Session gate on every route except health and login | `cookie_is_httponly_samesite_strict` | `src/auth.rs` |

## Filesystem

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Symlink inside workspace points outside it | Canonical confinement rejects escaping symlinks before opening | `escape_paths_rejected_before_opening` | `src/tools/read.rs` |
| Tampering | Failed patch corrupts the original file | Exact-match patches; failures leave files byte-identical, backups kept | `escape_write_rejected` | `src/tools/write.rs` |
| Repudiation | Crash loses which steps were verified | Atomic checkpoint after every verified step; resume from disk | `crash_at_step_7_resumes_at_step_7` | `src/tasks.rs` |
| Information disclosure | Parent-directory secret read through a relative path | Traversal rejected before the file is opened | `testgen_path_traversal_parent_absolute_symlink` | `src/tools/read.rs` |
| Denial of service | Binary or oversize file exhausts memory | Size caps and binary refusal on read and search | `binary_and_oversize_refused` | `src/tools/read.rs` |
| Elevation | Write escapes the workspace root | New-file parent must resolve inside the workspace | `escape_write_rejected` | `src/tools/write.rs` |

## CLI agents

| STRIDE | Threat | Mitigation | Test | Owner |
|---|---|---|---|---|
| Spoofing | Unknown binary in PATH is executed during discovery | Discovery stats only; never executes unknown binaries | `shell_metacharacters_remain_inert` | `src/cli_agents.rs` |
| Tampering | Prompt text breaks out into shell commands | Argument arrays plus stdin, no shell; metacharacters stay inert | `shell_metacharacters_remain_inert` | `src/cli_runner.rs` |
| Repudiation | Agent runs without maintainer approval | Only approved and available agents run | `commit_requires_approval` | `src/cli_runner.rs` |
| Information disclosure | Agent output echoes a secret into the log | Output compressed and redacted before recording | `message_is_redacted_and_flattened` | `src/log.rs` |
| Denial of service | Agent hangs or floods output | Timeout kills the child; output capped and truncation flagged | `timeout_kills_slow_agent` | `src/cli_runner.rs` |
| Elevation | New unwrap or unsafe slips into production code | Diff review reports new unwrap/unsafe as blocking | `review_new_unwrap_is_blocking` | `src/review.rs` |

## Residual risks (named, with owners)

- DNS-rebinding TOCTOU between web-fetch resolution check and
  curl resolution. Owner: `src/tools/web.rs`.
- Iterated SHA-256 is not a memory-hard password KDF; sessions
  are in-memory only. Owner: `src/auth.rs`.
- Pattern-based redaction can miss unknown secret formats;
  rule remains: never put secrets in messages. Owner:
  `src/error.rs`.
- Policy deny patterns are substring-based and overbroad by
  design. Owner: `src/policy.rs`.
