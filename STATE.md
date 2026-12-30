# STATE

## Completed step
47 — explorer + diff. Inputs verified: dashboard files, `src/tools/read.rs`, `STATE.md`, marker DONE 46 -> NEXT 47.

## Progress ledger
- 01 `docs/SPEC.md` pushed `e240aa7`.
- 02 `docs/ARCH.md` pushed `6646203`.
- 03 Scaffold: pushed `51181ee`.
- 04 `AGENTS.md` pushed `9335e6e`.
- 05 `docs/STATE_PROTOCOL.md` pushed `53c6c7b`.
- 06 `src/config.rs` pushed `24f0db3`.
- 07 `src/error.rs` pushed `bc81c5d`.
- 08 `src/log.rs` pushed `509d284`.
- 09 `src/json.rs` pushed `346ae3c`.
- 10 `src/http_client.rs` pushed `afa5625`.
- 11 `src/types.rs` pushed `5cfafc3`.
- 12 `src/budget.rs` pushed `c264e9d`.
- 13 `src/context.rs` pushed `fdde65f`.
- 14 `src/compress.rs` pushed `5c13550`.
- 15 `src/tool_output.rs` pushed `d59a083`.
- 16 `src/planner.rs` pushed `a756b2e`.
- 17 `src/executor.rs` pushed `8335bb8`.
- 18 `src/verifier.rs` pushed `c6386d1`.
- 19 `src/critic.rs` pushed `ef2217f`.
- 20 `src/agent_loop.rs` pushed `9b39e51`.
- 21 `src/provider.rs` pushed `ca9b689`.
- 22 `src/providers/openai_compat.rs` pushed `7d015bf`.
- 23 `src/providers/anthropic.rs` pushed `9c1cb8a`.
- 24 `src/providers/ollama.rs` pushed `5518390`.
- 25 `src/cli_agents.rs` pushed `b3cb3af`.
- 26 `src/cli_runner.rs` pushed `c0c33c4`.
- 27 `src/router.rs` pushed `546c8e2`.
- 28 `src/sse.rs` pushed `e0aaaac`.
- 29 `src/retry.rs` pushed `75eddf4`.
- 30 `src/providers/mock.rs` pushed `1da2e97`.
- 31 `src/tools/mod.rs` pushed `0701c7c`.
- 32 `src/tools/read.rs` pushed `bbb5b8c`.
- 33 `src/tools/write.rs` pushed `fd275d0`.
- 34 `src/tools/search.rs` pushed `6bd3bec`.
- 35 `src/tools/run.rs` pushed `b5a7d42`.
- 36 `src/tools/git.rs` pushed `4a66b01`.
- 37 `src/tools/web.rs` pushed `fa53241`.
- 38 `src/memory.rs` pushed `c6fc7a8`.
- 39 `src/tasks.rs` pushed `311d578`.
- 40 `src/policy.rs` pushed `d7b2dbd`.
- 41 `src/server.rs` pushed `da9f732`.
- 42 `src/api.rs` pushed `79a71f7`.
- 43 `src/auth.rs` pushed `0a064c3`.
- 44 `src/frontend.rs` pushed `f03e368`.
- 45 chat + run controls pushed `3938457`.
- 46 dashboard metrics pushed `6284dd4`.
- 47 read-only explorer + diff viewer, max 500 listed, 120 tests pass.

## Files changed
- `src/frontend.rs`, `src/api.rs` (explorer/file/diff)
- `STATE.md` (updated)

## Decisions
- Explorer: workspace-only paths, read-only, numbered lines, diff viewer.
- Secrets env-only, redacted.
- STATE budget 700 units (bytes/4), fixed template, one ledger line per step.

## Gate evidence
- `cargo fmt --check` clean, full suite 120/120 pass.
- `cargo test explorer` 1/1: traversal/encoded/absolute paths 403.

## Known risks
- `docs/ARCH.md` still says `settings.rs`; rename to `config.rs` in a docs step.
- New modules not in ARCH table yet. Requires system curl; self-signed certs fail closed.

## Next step
48 — Next chained prompt (do not start until prompt 48 is given).
