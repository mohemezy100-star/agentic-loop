# Release

How to cut a release. A release is blocked by failing tests,
warnings, secrets, TODOs, or missing docs. No exceptions, no
broad allow attributes, no weakened tests.

## Versioning

Semantic versioning: MAJOR.MINOR.PATCH. Current version: 0.1.0
(`Cargo.toml`). Bump PATCH for fixes, MINOR for features,
MAJOR for breaking changes. Update `CHANGELOG.md` in the same
change, listing features, limits, and known risks honestly.

## Build

```sh
cargo build --release --offline
./target/release/agentic-loop version
```

Zero crates: `cargo tree --offline` shows exactly one package.
Named system tools only: curl, cargo, git, codex/claude/qoder
(see `docs/SUPPLY_CHAIN.md`).

## Test gate (all must exit 0)

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test e2e
cargo run --bin bench
```

## Security gate

- No secrets in the tree: keys are environment-only; search the
  diff for key material before tagging. Never print a key.
- No TODO/FIXME/placeholder markers in shipped code or docs.
- Docs present and current: README.md, CHANGELOG.md,
  docs/SPEC.md, docs/ARCH.md, docs/THREAT_MODEL.md,
  docs/SUPPLY_CHAIN.md, STATE.md within 700 tokens.
- Dashboard binds 127.0.0.1 only; no new network exposure.

If any check fails, the release stops. Fix, rerun the whole gate.

## Backup

Before tagging, copy the state that matters:

```sh
cp STATE.md STATE.md.bak
cp -r .agentic .agentic.bak 2>/dev/null || true
git status
```

Keep the previous release binary until the new one is verified.

## Tag and publish

```sh
git tag v0.1.0
git push origin main v0.1.0
```

Verify the remote head matches what you sent. Attach the release
binary and the CHANGELOG entry to the release notes.

## Rollback

1. Stop the dashboard (Ctrl-C).
2. Check out the previous tag: `git checkout v0.1.0`
3. Rebuild: `cargo build --release --offline`
4. Restore state if needed: `cp STATE.md.bak STATE.md`
5. Start again: `./run.sh` and check
   `curl http://127.0.0.1:8787/health`

Rollback never rewrites history and never force-pushes.
