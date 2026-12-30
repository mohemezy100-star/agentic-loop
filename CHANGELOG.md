# Changelog

All notable changes. Format: version, features, limits, risks.

## 0.1.0

First release. Version 0.1.0 lists features, limits, and known
risks honestly.

### Features

- PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS agent loop with
  planner, executor, verifier, critic, budgets, cancellation.
- Providers: DeepSeek and any OpenAI-compatible API, Anthropic,
  local Ollama (localhost-only), offline scripted mock.
- CLI agents above Codex, Claude Code, Qoder, and configured
  agents: discovery by stat, approved runs, no shell.
- Tools: read, write/patch with diffs and backups, search,
  allowlisted run, git status/diff/branch/commit, SSRF-safe
  web fetch. Policy allow/approve/deny on every action.
- Compression: context packing, extractive text compression,
  tool-output logs, prompt building, few-shot examples, code
  skeletons, incremental index, BM25 retrieval.
- Quality: repair requests, test generation, diff review,
  refactor proposals, complete project generation.
- Dashboard on 127.0.0.1: login, chat, runs, metrics, explorer,
  diff viewer, provider settings with masked keys, events.
- Security: injection fencing, one redactor, hard limits,
  traversal/command-injection/SSRF/fuzz test suites.
- Run scripts `run.sh` / `run.ps1`, benchmarks `bench`,
  252 tests, fmt/clippy/test gates all green.

### Limits

- Chat replies offline echo until a live provider is wired in
  the dashboard; provider settings are stored, keys env-only.
- Agent loop dispatches plan steps; real registry tool wiring
  per step is partial.
- No TLS in the binary; provider HTTPS goes through system curl.
- Sessions and events are in-memory; restart logs users out.
- Skeleton/index/retrieval are line/term heuristics, no embeddings.

### Known risks

- DNS-rebinding TOCTOU between web-fetch resolution check and
  curl resolution.
- Iterated SHA-256 password hashing is not memory-hard.
- Pattern-based redaction and policy substrings can miss or
  over-block; never put secrets in messages.
- docs/ARCH.md module table lags newer modules.
