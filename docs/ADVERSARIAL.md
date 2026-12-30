# Adversarial retest (step 91)

Assets: provider keys, local files, shell execution, persisted
state, dashboard session, host context. Attacker inputs:
environment, base URL, model, provider response, MCP arguments,
HTTP requests, state files, child-process behavior. Offline
only: fake resolvers/curl shapes, loopback, no live provider,
vendor CLI, external network, or real secrets. Current HEAD
tested, not candidate 64ec8fa alone (see STATE.md).

| Area | Test | Severity | Result / fix |
|---|---|---|---|
| SSRF encoded/ambiguous/mapped/zone/userinfo/fragment/localhost/metadata | `ssrf_encoded_and_ambiguous_hosts_rejected` | high | Encoded `%31..`, underscore, empty-label, leading-dash hosts were accepted as hostnames; fixed in `src/ssrf.rs` label validation. Others already rejected. |
| Mixed DNS, empty DNS, mapped, CGNAT, documentation | `ssrf_mixed_dns_and_rebinding_fail_closed` | high | Already fail-closed; pinned `--resolve` prevents rebinding after validation (step 85 tests). |
| Redirect downgrade/private | `redirect_downgrade_and_private_rejected` | high | Already rejected; sensitive headers stripped cross-host (step 85). |
| Curl config injection, secret in argv | `curl_injection_values_never_in_argv_shape` | high | Newline/quote/leading-dash hosts rejected; no `-k`; secrets via stdin config (steps 81/85 fake-curl tests). |
| Auth fixation/logout/expiry/cookie/hash storage | `auth_session_fixation_logout_expiry_cookie` | medium | Already correct; rate limiting + CSRF/Host/Origin in step 86 tests. |
| MCP malformed/duplicate/unknown/oversized | `mcp_malformed_duplicate_unknown_oversized` | medium | Bounded error responses, no panic. |
| Persistence corrupt/truncated | `persistence_symlink_corrupt_and_secret_redaction` | medium | Fails closed, file preserved; symlink/traversal in step 84 tests. |
| SSE cap/queue/frame forgery/XSS payload | `sse_hub_bounds_and_slow_consumer_eviction` | medium | Cap 8, one-line JSON frames, CR/LF cannot forge; CSP + textContent (step 87). |
| Compression marker spoofing/Unicode/huge | `compression_marker_spoofing_and_unicode_bounds` | low | Bounded output; fake DONE/GATE markers are data, never parsed as state. |
| Bench baseline tampering | `bench_baseline_tampering_fails_check` | low | Tampered deterministic section fails check. |
| Provider malformed/duplicate-key/secret-echo/huge | `provider_response_malformed_and_secret_echo` | medium | **Finding fixed:** secret embedded in JSON quotes was not redacted (token-start only); `src/error.rs` now masks embedded `sk-`/`ghp_`/etc. |
| Child timeout grandchild | `timeout_kills_grandchild` | high | **Finding fixed:** timeout killed direct child only; now `process_group(0)` + group kill on Unix, `taskkill /T` on Windows, std-only, no unsafe. |

Findings: 3 fixed (1 high timeout descendants, 1 high encoded
host, 1 medium embedded-secret redaction). Residual low risks:
a descendant that deliberately calls setsid escapes the process
group; redaction remains pattern-based for unknown formats;
cookie Secure omitted on plain-HTTP loopback; live provider and
vendor CLI smoke unrun (untested, not claimed secure).
Windows taskkill path is code-reviewed only, untested on Windows.

Existing suites cover traversal/symlink, shell metacharacters,
approval bypass, Host/CSRF variants, login throttling, SSRF
pinning with fake curl, and dashboard stream bounds; each claim
above names its executed test.
