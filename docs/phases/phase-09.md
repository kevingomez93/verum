# Phase 9 · Managed runtime

2026-12-28 · v0.4.0-alpha.1

## Objective and design

Implement a precise single-mutator, non-moving stop-the-world collector and preserve managed values across calls and allocation. [ADR 0011](../decisions/0011-managed-heap.md) specifies the protocol. The runtime crate adds descriptors, cell headers, slot reuse, root frames, iterative mark and sweep, accounting, adaptive thresholds, stress collection, validation and E0307 failures. The checker, MIR, interpreter and LLVM emitter support direct Gc handles and seven built-ins. The codegen build watches runtime source changes.

## Validation

The Phase 8 baseline passed. Phase 9 passed formatting, Clippy, 150 tests in each Cargo profile, 46 CLI regression comparisons, native parity and SMT replay on macOS arm64. Run from the repository root with CARGO_NET_OFFLINE=true.

```sh
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
./target/debug/verum build --release examples/gc/main.vrm -o target/p9app
VERUM_GC_STRESS=1 leaks --atExit -- target/p9app
```

The [example](../../examples/gc/main.vrm) printed three lines in the interpreter and both native profiles.

```text
42 7
0
32 31 33
```

The runtime tests preserve a 50,000-node rooted cycle at stable addresses, exhaust the configured limit, release the cycle and distinguish a scalar from an edge across 1,002 stress collections. CLI tests cover nested allocation, early returns, recursion, empty edges, type errors and one-object exhaustion. A first test tried to reuse an executable removed by a relocation helper. The corrected test builds both profiles before stress execution. macOS leaks reported 0 leaked bytes in the release stress example. This observation covers that execution only.

## Limits and next phase

One node layout, one mutator and frame-lifetime roots. There is no source exception feature. Generic aggregate storage of handles is rejected. No correctness proof of Rust or generated roots is claimed. Phase 10 models the abstract algorithm in Lean.
