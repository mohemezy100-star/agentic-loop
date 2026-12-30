# Bench

`agentic-loop bench` is a reproducible, fully offline benchmark.
No network, provider calls, shell, environment secrets, or real
user files. Fixtures are generated in code from one fixed seed.

## Usage

```sh
cargo run --release -- bench --quick
cargo run --release -- bench --full --json
cargo run --release -- bench --quick --json --check bench/baseline.json
cargo run --release -- bench --quick --write-baseline bench/baseline.json
cargo run --release -- bench --quick --check bench/baseline.json --strict-timing
```

Default output is a compact human table. `--json` emits a stable
versioned schema with sorted keys. Quick targets under 10 seconds
and full under 60 seconds in release on the development machine.

## Workloads

- Context compression on synthetic logs, code skeleton, and STATE.
- Tool-output compression on noisy logs.
- Deterministic scripted mock task: success and tool-call count.
- Event publish, progress coalescing, sequence, bounded queue.
- Persistence save/load/restart IDs and persisted bytes.

Every workload has correctness assertions: required markers
retained after compression, idempotence, monotonic event
sequence, stable persisted IDs, fake-secret redaction.

## Metrics and baseline gate

Deterministic section: input/output bytes, estimated tokens
before/after, compression ratio, saved percent, lines, event
counts, persisted bytes, success counts. Tokens are estimates
from the existing estimator, never exact provider tokens or cost.

Timing uses fixed warmup/sample/batch counts, `Instant`, and
`std::hint::black_box`; it reports median, minimum, p95, spread,
and coefficient of variation. Version, OS, architecture, profile,
seed, sample counts, and optional commit
(`AGENTIC_BENCH_COMMIT`) are recorded. Timestamp and timing are
excluded from deterministic comparison.

`--check` fails on correctness failure, success-count drop, or
deterministic regression over 2 percent in output bytes,
estimated tokens, persisted bytes, or compression ratio. Timing
is report-only (warnings above 25 percent median regression or
15 percent variation); `--strict-timing` fails timing only for
the same environment class above both 50 percent and the
absolute floor in `src/bench.rs` SETTINGS.

Two same-seed quick runs produce byte-identical deterministic
sections even if median timings differ.
