# Final release candidate 0.2.0 — verified, not tagged or published

**Release candidate verified, not tagged or published.**
Adversarial retest (91) and final audit (92) complete; see docs/FINAL_AUDIT.md. This RELEASE/STATE update is a docs-only descendant of the candidate, not the candidate itself.
No GitHub Release and no crates.io publish in this step.
Platform actually built and smoked: **Linux x86_64 only**; no
other platform support is claimed.

- Candidate commit: `03cdf9c0b2e0ec8ba0fc11214637790580c660c8`
  (local HEAD, origin/main, and clean-clone HEAD identical;
  clone `--no-tags --single-branch --branch main`, clean status
  before and after verification)
- Version: 0.2.0
- rustc 1.100.1, cargo 1.100.1
- Test count in clean clone: **327 passed**
- Bench headline: synthetic seeded repetitive fixture,
  36204 to 370 estimated tokens (estimated tokens only, not
  provider billing, not expected real-world savings)
- Artifact: `agentic-loop-0.2.0-linux-x86_64.tar.gz`, 752482 bytes
- Artifact SHA-256: `3041e4c35a3a54b9f5fe61ef06cc291fc76f5bea35100ffa28f540e3f0d561f2`
- Package file count: 118 (`cargo package --list`)
- Second fresh clone + build with path remapping: binary
  SHA-256 identical, artifact SHA-256 identical —
  bit-for-bit reproducible on this platform/toolchain.

Artifact size and SHA-256 are recorded in `SHA256SUMS` beside
the artifact and in STATE.md; the copy of this file inside the
artifact predates those two values (self-reference).

## Verification commands (clean clone, temporary HOME,
## CARGO_HOME, CARGO_TARGET_DIR, no provider secrets)

```sh
git clone --no-tags --single-branch --branch main \
  https://github.com/mohemezy100-star/agentic-loop.git
cargo fmt --check
cargo clippy --all-targets --locked --offline -- -D warnings
cargo test --locked --offline
cargo build --release --locked --offline
./agentic-loop --help
./agentic-loop --version        # agentic-loop 0.2.0
./agentic-loop bench --quick --json --check bench/baseline.json
cargo package --list --locked --offline
cargo package --locked --offline
```

All exited 0. MCP stdio smoke against the clone-built binary:
initialize (protocol 2024-11-05), tools/list,
`agentic_state_read` isError false, `agentic_compress`
isError false. Loopback serve smoke on an ephemeral port:
`/health` 200 `{"status":"ok","version":"0.2.0"}` with CSP,
nosniff, frame-deny, no-referrer headers; `GET /api/stream`
200 `text/event-stream; charset=utf-8`, Cache-Control no-store,
`retry: 3000`; terminated cleanly. No live provider or vendor
CLI calls.

Package audit: no `.env`, `.agentic` state, target output,
private keys, provider keys, or local absolute paths packaged
or tracked. `Cargo.lock` tracked, `[dependencies]` empty,
version 0.2.0 in Cargo.toml, README, and `--version`.

Release fix in candidate: verification commands no longer
inherit `CARGO_TARGET_DIR` (clean-clone test contamination),
and `.gitignore` covers `.agentic/` and `.env`.

## Publish blockers and known limitations

- **No LICENSE file** in the repository (Cargo.toml declares
  `license = "MIT"` only): publish blocker until the owner adds
  the license text; no license choice invented here.
- Cargo manifest has no repository/homepage/documentation
  metadata (cargo package warning).
- Live provider and vendor CLI smoke unrun; vendor CLI
  discovery-only, invocation unverified.
- Timeout kills direct child only; descendants may survive.
- Cookie Secure omitted on plain-HTTP loopback.
- Token counts are estimates, not provider billing.
- System curl dependency for provider/web HTTPS.
- When login is not configured, loopback dashboard is open to
  local processes.
- Not tagged or published; owner decisions pending (license, live/vendor smoke, Windows, tag/publish authorization).
