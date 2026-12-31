# Provenance — agentic-loop 0.3.2

## Source

- Local `.git`: missing; no init performed.
- Remote: `https://github.com/mohemezy100-star/agentic-loop.git`
- Fresh clone: temp dir, depth 1, 2026-12-31.
- Remote HEAD: `69591d4f3d4259e8727c7365d11f68ba1bbd3aac` (main).
- Clone status: clean, empty porcelain.
- Local status/diff: unavailable without `.git`; SHA-256 manifest used.
- Excluded: `target/`, `.agentic/`, `.git/`.
- Tracked remote files: 67; local files: 82 incl. this file.
- Changed: 17; added: 15 incl. this file; deleted: 0.
- Diff stat (manifest files): +2891 -454 lines.
- Unexplained: 0; unrelated: 0; duplicated logic: 0 (1 redactor).
- Secret files: 0; fake fixtures only in tests.
- Stale-base repair: `.github/workflows/ci.yml` restored from
  remote HEAD (permissions, checkout v7, fail-fast) in step 09.
- This file is added by step 09 and excluded from its own hash.

## File manifest

| File | Class | Lines | SHA-256 (12) | Explanation |
|---|---|---|---|---|
| `.gitignore` | changed | +6 -0 | `0664140445d5` | 06 sensitive-state ignores |
| `README.md` | changed | +108 -28 | `45d1cdb3ed74` | 02 doctor, 05 gate, 07 positioning/matrix |
| `STATE.md` | changed | +28 -10 | `0183857b26f8` | 01-09 repair state |
| `docs/HOSTS.md` | changed | +1 -0 | `1c980feddd40` | 02 Qoder row |
| `docs/HOST_AGENTS.md` | changed | +13 -15 | `e1c24f1fd5c8` | 02 manual install + doctor |
| `src/error.rs` | changed | +2 -195 | `4d20afad7c1a` | 06 duplicate redactor removed |
| `src/host_cli.rs` | changed | +220 -67 | `6235cd37a1cb` | 05 gate, 06 redaction/lock, 07 bench surface |
| `src/lib.rs` | changed | +1 -0 | `be22ee7f7bfc` | 02 doctor module |
| `src/main.rs` | changed | +18 -1 | `83121cb9240d` | 02 doctor dispatch |
| `src/mcp.rs` | changed | +3 -14 | `44d8641f5043` | 05 gate schema |
| `src/memory.rs` | changed | +12 -3 | `153d41e42efb` | 06 tag secret check, legacy masking |
| `src/persist.rs` | changed | +14 -4 | `8647e03453bc` | 05 attempts, 06 legacy masking |
| `src/redact.rs` | changed | +275 -80 | `c8676d947249` | 06 one shared redactor |
| `src/safe_write.rs` | changed | +46 -1 | `68935239d84e` | 06 fsync + write lock |
| `tests/adversarial.rs` | changed | +3 -3 | `71cc0de69bc8` | 06 mask rename |
| `tests/docs_sync.rs` | changed | +3 -1 | `0b771ca9e9e0` | 02 STATE caps, Qoder guard |
| `tests/host_agents.rs` | changed | +100 -32 | `4bcfef55e1c3` | 05 gate contract tests |
| `BENCHMARKS.md` | added | +65 -0 | `89fcedef8130` | 07 benchmark report |
| `docs/COMPATIBILITY.md` | added | +38 -0 | `399d45bbfd6e` | 04 compatibility matrix |
| `docs/MIGRATION-REDACTION.md` | added | +40 -0 | `8985eec0410c` | 06 migration note |
| `docs/install/README.md` | added | +23 -0 | `8f4dfefb23aa` | 03 install matrix |
| `docs/install/claude-code.md` | added | +44 -0 | `c6d172fe8d4c` | 03 UNVERIFIED guide |
| `docs/install/codex.md` | added | +44 -0 | `edebcd682b27` | 03 UNVERIFIED guide |
| `docs/install/deepseek.md` | added | +44 -0 | `25cdf60c6af4` | 03 UNVERIFIED guide |
| `docs/install/generic-mcp.md` | added | +49 -0 | `384cbfd1a9a8` | 03 verified guide |
| `docs/install/qoder.md` | added | +44 -0 | `dacea618b294` | 03 UNVERIFIED guide |
| `examples/repair_bench.rs` | added | +187 -0 | `2ccde957cf29` | 07 benchmark harness |
| `src/doctor.rs` | added | +666 -0 | `d877b002b6ac` | 02 read-only doctor |
| `tests/conformance.rs` | added | +343 -0 | `4d0d394784f2` | 04 conformance suite |
| `tests/doctor.rs` | added | +192 -0 | `36a28abfcbab` | 02 doctor fixtures |
| `tests/redaction.rs` | added | +259 -0 | `215247cb4537` | 06 adversarial redaction |
| `docs/PROVENANCE.md` | added | self | self | 09 provenance audit |

## Verdict

- Provenance audit: PASS, 0 unexplained files.
- Release verdict remains NO-GO: named hosts UNVERIFIED,
  continuity pinning open, publish authorization absent.
- No commit, push, tag, or release performed.
