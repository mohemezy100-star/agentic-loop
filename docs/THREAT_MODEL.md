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
