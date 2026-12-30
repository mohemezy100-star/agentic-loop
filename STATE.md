# STATE

## Done
79 — release docs. Inputs: README, gates, STATE.md, DONE 78 -> NEXT 79.

## Ledger
- 01 docs/SPEC.md e240aa7.
- 02 docs/ARCH.md 6646203.
- 03 Scaffold: 51181ee.
- 04 `AGENTS.md 9335e6e.
- 05 docs/STATE_PROTOCOL.md 53c6c7b.
- 06 src/config.rs 24f0db3.
- 07 src/error.rs bc81c5d.
- 08 src/log.rs 509d284.
- 09 src/json.rs 346ae3c.
- 10 src/http_client.rs afa5625.
- 11 src/types.rs 5cfafc3.
- 12 src/budget.rs c264e9d.
- 13 src/context.rs fdde65f.
- 14 src/compress.rs 5c13550.
- 15 src/tool_output.rs d59a083.
- 16 src/planner.rs a756b2e.
- 17 src/executor.rs 8335bb8.
- 18 src/verifier.rs c6386d1.
- 19 src/critic.rs ef2217f.
- 20 src/agent_loop.rs 9b39e51.
- 21 src/provider.rs ca9b689.
- 22 src/providers/openai_compat.rs 7d015bf.
- 23 src/providers/anthropic.rs 9c1cb8a.
- 24 src/providers/ollama.rs 5518390.
- 25 src/cli_agents.rs b3cb3af.
- 26 src/cli_runner.rs c0c33c4.
- 27 src/router.rs 546c8e2.
- 28 src/sse.rs e0aaaac.
- 29 src/retry.rs 75eddf4.
- 30 src/providers/mock.rs 1da2e97.
- 31 src/tools/mod.rs 0701c7c.
- 32 src/tools/read.rs bbb5b8c.
- 33 src/tools/write.rs fd275d0.
- 34 src/tools/search.rs 6bd3bec.
- 35 src/tools/run.rs b5a7d42.
- 36 src/tools/git.rs 4a66b01.
- 37 src/tools/web.rs fa53241.
- 38 src/memory.rs c6fc7a8.
- 39 src/tasks.rs 311d578.
- 40 src/policy.rs d7b2dbd.
- 41 src/server.rs da9f732.
- 42 src/api.rs 79a71f7.
- 43 src/auth.rs 0a064c3.
- 44 src/frontend.rs f03e368.
- 45 chat + run controls 3938457.
- 46 dashboard metrics 6284dd4.
- 47 explorer + diff d03d423.
- 48 provider settings cd27afb.
- 49 src/events.rs d934a23.
- 50 headers + main 789ab15.
- 51 src/prompt.rs dbd168a.
- 52 src/examples.rs 4dd4a5c.
- 53 src/skeleton.rs f2af2e5.
- 54 src/index.rs 083dffb.
- 55 src/rag.rs 6fc6e5f.
- 56 src/repair.rs 111a449.
- 57 src/testgen.rs 659705f.
- 58 src/review.rs ccb7571.
- 59 src/refactor.rs 740fba9.
- 60 src/project_gen.rs 3f5fea7.
- 61 docs/THREAT_MODEL.md e975a6a.
- 62 src/injection.rs 53a3c8b.
- 63 src/redact.rs d437098.
- 64 tests/traversal.rs 70d8f12.
- 65 tests/command_injection.rs 78ea727.
- 66 tests/ssrf.rs ebf87e4.
- 67 src/limits.rs 07f2b80.
- 68 tests/fuzz.rs 46f49e9.
- 69 concurrency audit 6f9cff2.
- 70 docs/SUPPLY_CHAIN.md 3032dc7.
- 71 tests/core_units.rs 0d113d9.
- 72 tests/e2e.rs 9abc64a.
- 73 tests/compression_golden.rs 0670de4.
- 74 src/bin/bench.rs 526073d.
- 75 fmt/clippy/test ec41c61.
- 76 cross-platform 2327963.
- 77 run scripts 1da2788.
- 78 README.md 4f1bcf5.
- 79 RELEASE + CHANGELOG, gate defined.

## Files
- docs/RELEASE.md, CHANGELOG.md
- `STATE.md (updated)

## Decisions
- 0.1.0 features/limits/risks listed honestly.

## Gate
- `cargo fmt --check` clean, full suite 151+101 pass.
- Release blocked by tests/warnings/secrets/TODOs/docs.

## Risks
- ARCH stale; DNS TOCTOU.

## Next
80 — Next chained prompt (do not start until prompt 80 is given).
