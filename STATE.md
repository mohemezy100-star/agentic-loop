# STATE

## Done
83 — CLI adapters run real child processes (fake proof, not vendor compatibility).

## Ledger
- 01 e240aa7.
- 02 6646203.
- 03 51181ee.
- 04 9335e6e.
- 05 53c6c7b.
- 06 24f0db3.
- 07 bc81c5d.
- 08 509d284.
- 09 346ae3c.
- 10 afa5625.
- 11 5cfafc3.
- 12 c264e9d.
- 13 fdde65f.
- 14 5c13550.
- 15 d59a083.
- 16 a756b2e.
- 17 8335bb8.
- 18 c6386d1.
- 19 ef2217f.
- 20 9b39e51.
- 21 ca9b689.
- 22 7d015bf.
- 23 9c1cb8a.
- 24 5518390.
- 25 b3cb3af.
- 26 c0c33c4.
- 27 546c8e2.
- 28 e0aaaac.
- 29 75eddf4.
- 30 1da2e97.
- 31 0701c7c.
- 32 bbb5b8c.
- 33 fd275d0.
- 34 6bd3bec.
- 35 b5a7d42.
- 36 4a66b01.
- 37 fa53241.
- 38 c6fc7a8.
- 39 311d578.
- 40 d7b2dbd.
- 41 da9f732.
- 42 79a71f7.
- 43 0a064c3.
- 44 f03e368.
- 45 3938457.
- 46 6284dd4.
- 47 d03d423.
- 48 cd27afb.
- 49 d934a23.
- 50 789ab15.
- 51 dbd168a.
- 52 4dd4a5c.
- 53 f2af2e5.
- 54 083dffb.
- 55 6fc6e5f.
- 56 111a449.
- 57 659705f.
- 58 ccb7571.
- 59 740fba9.
- 60 3f5fea7.
- 61 e975a6a.
- 62 53a3c8b.
- 63 d437098.
- 64 70d8f12.
- 65 78ea727.
- 66 ebf87e4.
- 67 07f2b80.
- 68 46f49e9.
- 69 6f9cff2.
- 70 3032dc7.
- 71 0d113d9.
- 72 9abc64a.
- 73 0670de4.
- 74 526073d.
- 75 ec41c61.
- 76 2327963.
- 77 1da2788.
- 78 4f1bcf5.
- 79 de6f861.
- 80 0aaf49c.
- 81 live providers 6d409cd.
- 82 scripted task b20a3b9.
- 83 CLI adapters e04a6b0.

## Files
- cli_runner/cli_agents, tests/cli_adapters, SPEC/ARCH/README; STATE

## Decisions
- Generic stdin adapter; Codex/Claude/Qoder discovery-only unverified; cleared env; canonical workspace/cwd.

## Gate
- Tests failed before (no run_adapter). fmt 0; clippy 0; test 0, 268 passed. Codex version probe only; claude/qoder absent.

## Risks
- Vendor smoke unrun; DNS rebinding until 85; ARCH sync until 89; key env + base URL exfiltration review 86/91; timeout kills direct child only, descendants may survive.

## Queue
81 live providers, 82 scripted task end to end, 83 CLI adapters with real child processes, 84 persistence, 85 SSRF pinning, 86 auth hardening, 87 dashboard live stream, 88 reproducible bench, 89 ARCH and README sync, 90 clean clone release, 91 adversarial retest, 92 final audit.

## Next
84 — persistence.
