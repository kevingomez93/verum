# Phase 13 · Native HTTP API

2026-12-28 · v0.7.0

## Objective and design

Build and exercise a local HTTP service. [ADR 0015](../decisions/0015-http.md) describes a current-thread Hyper server with bounded admission, deadlines, body checks and owned responses. [http.rs](../../crates/verum-runtime/src/http.rs) supplies the transport and queue. [The application](../../examples/http/main.vrm) uses ordinary Verum functions for routing, middleware, response headers and JSON age validation. Routes include GET health and user details, POST creation, PUT and PATCH updates, DELETE and graceful shutdown. The example demonstrates responses without persistence.

## Commands

```sh
cargo fetch --locked
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
VERUM_MEASURE_HEAP=1 ./scripts/check-http.py
```

On macOS, the last command measures RSS with ps and live allocations with heap. Omit VERUM_MEASURE_HEAP on other hosts. [The harness](../../scripts/check-http.py) invokes curl and a Python HTTP client. It checks headers, parameters, all five verbs, ages 0 and 120, out-of-range and wrong-type ages, malformed JSON, oversize input, missing routes, concurrent replies, structured logs and process exit. The release probe also opens a partial request and observes connection closure.

## Results and memory investigation

Each of the interpreter, O0 and O2 runs logged 149 responses, including 128 requests with 16 workers, and exited normally on shutdown. Statuses included 200, 201, 400, 404, 413 and 422. On this ARM64 Mac, the release measurements before and after the workload were

| Native string retention | Live allocations | RSS in KiB |
| --- | --- | --- |
| Process-wide | 255 → 891 | 2608 → 3008 |
| Nested regions | 221 → 222 | 2576 → 2944 |

Per-handler strings are now released on scalar return. An aggregate return regression checks that nested calls retain escaping text. These are snapshots of live memory from one run, with no claim about maximum usage or total allocations.

## Limitations and next phase

HTTP is unencrypted and Verum handlers execute sequentially. The deadline does not preempt CPU-bound application code. Closing stops admission and drains connections for up to five seconds. The example shutdown endpoint is unauthenticated and listens only on loopback. Runtime JSON validation does not prove HTTP handlers correct. Phase 14 introduces a restricted dependent core.

The final offline run passed 160 tests in each Cargo profile, formatting, Clippy, native parity, SMT replay, 46 historical comparisons, GC stress and the Lean model checks.
