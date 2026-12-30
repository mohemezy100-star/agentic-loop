# Supply chain

Only Rust std and named system tools are used. Zero crates are
present in the dependency tree, and no remote code is downloaded
to build, test, or run this project.

## Rust dependencies: none

`Cargo.toml` keeps `[dependencies]` empty forever (std-only by
design, docs/SPEC.md). Edition 2021, `unsafe_code = "forbid"`.

Verification (expected: exactly one package):

```sh
cargo tree --offline
# agentic-loop v0.1.0 (/path/to/agentic-loop)
grep -A2 '^\[dependencies\]' Cargo.toml
cargo build --offline && cargo test --offline
```

`--offline` proves the build needs no network: with zero
crates there is nothing to download, vendor, or audit upstream.

## Named system tools (runtime, optional)

| Tool | Used by | Why | If missing |
|---|---|---|---|
| `curl` (fixed system path, never PATH) | `src/http_client.rs` | Live provider/web HTTPS with verified TLS (std has no TLS); `-q`, no proxy, no redirects, stdin config | calls fail closed, no echo/plain-HTTP fallback |
| `cargo` | `src/tools/run.rs` allowlist | build/test commands | command rejected/not found |
| `git` | `src/tools/git.rs`, run allowlist | status/diff/commit | git tool fails closed |
| `codex`, `claude`, `qoder` | `src/cli_agents.rs` discovery | optional CLI agents | reported unavailable |

Rules for every system tool:

- Executed directly with argument arrays, never through a shell
  (`grep -rn 'Command::new' src` shows only `curl` and the
  discovered agent path; no `sh -c` anywhere).
- Discovery only stats PATH entries; unknown binaries are never
  executed to probe them.
- Only maintainer-approved, allowlisted programs run
  (`src/tools/run.rs`, `src/cli_runner.rs`).
- Secrets travel via environment or a 0600 temp config file,
  never in argv.

## What is NOT used

- No crates.io packages, git dependencies, or path dependencies.
- No build scripts (`build.rs`), proc macros, or code generation.
- No downloaded code is executed; web content is data, never
  instructions (docs/THREAT_MODEL.md).
- No package manager installs at runtime; nothing self-updates.

## Re-verify after any change

```sh
cargo tree --offline          # exactly one package
cargo fmt --check
cargo test --offline
grep -rn 'Command::new' src   # only named tools above
```

If `cargo tree` ever shows a second package, the change broke
the std-only rule and must not merge.
