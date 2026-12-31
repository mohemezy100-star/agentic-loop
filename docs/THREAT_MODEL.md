# Threat Model — host-only (current, 0.4.0)

Legacy model archived in docs/THREAT_MODEL_LEGACY.md (removed
provider/dashboard/auth/HTTP surfaces). This model covers only
active modules. Host owns reasoning, shell, approvals, providers.
Gate records are asserted_by_host, not proof.

| Module | Boundary | Mitigation | Test |
|---|---|---|---|
| mcp | untrusted stdio frames | bounded framing, protocol check, initialize first | bounded_framing_cases, protocol_version_supported_only |
| host_cli | tool arguments | schema validation, redaction on return | schema_contract_all_14_tools, structured_gate_evidence |
| safe_write | workspace writes | symlink/escape refusal, exclusive temp+rename; residual TOCTOU documented | symlink_writes_refused |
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

Limits: pattern redaction is not a complete secret scanner.
Encoded, split, unknown-format, or previously stored secrets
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
