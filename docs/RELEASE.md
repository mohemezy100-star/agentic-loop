# Release candidate 0.4.0 alpha — not tagged or published

Current version: 0.4.0 (gate evidence schema 2).

## Current release status (0.4.0 alpha)

- GO ALPHA: evidence exists for a 0.4.0 alpha (pre-1.0,
  source-only) release.
- Merge and tag are paused by owner decision while problem
  fixes F1 to F5 are completed. No release date is set yet.
- 5-host stable release: NO-GO.
- Codex, Claude Code, DeepSeek, and Qoder remain UNVERIFIED.
- generic-MCP: VERIFIED for stdio transport only
  (evidence: tests/conformance.rs).

## Artifact packaging (P07)

`.github/workflows/release.yml` builds and packages native
artifacts on pull requests that touch the workflow itself and on
manual dispatch (short-retention workflow artifacts, dry-run
only), and on `v*` tag pushes. Covered targets only:
`agentic-loop-0.4.0-x86_64-unknown-linux-gnu.tar.gz`,
`agentic-loop-0.4.0-x86_64-pc-windows-msvc.tar.gz`, and
`agentic-loop-0.4.0-aarch64-apple-darwin.tar.gz` (binary,
`README.md`, `LICENSE` in each). No Intel Mac or ARM Linux
artifact. Each artifact has a `.sha256` checksum file; verify
with `sha256sum -c SHA256SUMS` (combined file on the release)
or `sha256sum -c <artifact>.tar.gz.sha256`. The tag job
verifies checksums and that the tag matches the Cargo version,
then creates a draft pre-release only — it never publishes
automatically. Artifacts exist only after a tag workflow run
and owner publication; no artifact exists yet for 0.4.0.

## Historical record: 0.3.2 Host-Only — not tagged or published

Candidate `5e95cc073a51b72c7e64e2262ae5c6073cb500e4` clean-clone
verified, 63 tests, package 62 files, Linux x86_64 only.
Artifact `agentic-loop-0.3.2-linux-x86_64.tar.gz`, 385702 bytes,
SHA-256 `2bbf49567d08e761449d748335518c0fe2c1e5419f499ba1265b189b5219cc73`,
second clone identical bit-for-bit. Candidate 026c069 and its
artifact superseded. Publish BLOCKED: owner
must choose license and authorize tag/publish.

License: MIT (see LICENSE). Publish BLOCKED only by owner tag/publish authorization.

Step 102: candidate 8cee457, artifact 384198 bytes, SHA-256 868055d1dd63c595cdd0a23f3a3bb8d3b1a852d635e642b800c4b227ebcb6747, bit-for-bit reproducible, package 64 files incl LICENSE, tests 66, generic MCP VERIFIED, publish BLOCKED only by owner authorization. Version 0.3.2.

CI verified: run 52834811781 (https://github.com/mohemezy100-star/agentic-loop/actions/runs/52834811781) at 752576c — Ubuntu, Windows, macOS success.

## Host status (0.4.0)

- Codex: UNVERIFIED. Claude Code: UNVERIFIED.
- DeepSeek: UNVERIFIED. Qoder: UNVERIFIED.
- generic-MCP: VERIFIED, stdio transport only
  (evidence: tests/conformance.rs).
