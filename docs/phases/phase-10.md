# Phase 10 · Abstract garbage collection

2026-12-28 · v0.4.0

## Objective and implementation

Verify a finite heap model and collection algorithm. [Collector.lean](../../proofs/gc/Collector.lean) defines addresses, objects, references, allocation, roots, reachability, validity, bounded marking and sweep. The [decision and refinement plan](../decisions/0012-finite-heap.md) distinguishes the functional closure algorithm from the imperative Rust worklist. Added a pinned toolchain and [check script](../../scripts/check-gc-model.sh), updated Cargo versions, setup, assurance inventory and milestone documents.

## Checks and results

Run with the [local Lean setup](../environment.md).

```sh
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
```

The Rust workspace passed formatting, Clippy, builds, 150 tests in each profile, 46 historical comparisons, native examples and SMT replay. GC stress output remained `42 7`, `0`, `32 31 33`.

Lean 4.19.0 accepted all seven theorems with warnings treated as errors.

| Theorem | Result |
| --- | --- |
| survives | Every reachable address in a valid heap remains allocated |
| reclaimed | Every unreachable address becomes empty |
| preserved | Each reachable cell retains the exact object and edges |
| wellFormed | Collection preserves validity for the same roots |
| markTerminates | Marking reaches a fixed point within n rounds on n addresses |
| sweepTerminates | Structural finite traversal materializes exactly n cells |
| idempotent | Recollection with unchanged roots returns the identical heap |

The exactMark lemma proves equality between computed marks and inductive reachability. freshAllocation proves successful allocation at an empty address preserves all other cells. Three executable guards checked a rooted cycle with unreachable garbage, an empty root set and a zero-size heap. Initial proof attempts used tactics and order lemma names unavailable in core Std. Explicit contradiction and natural-number lemmas resolved those errors. No admitted obligations remain. Axiom output is recorded in the [trust inventory](../verification/TRUSTED_COMPUTING_BASE.md).

## Limitations and next step

The Rust implementation and LLVM integration are tested separately. No simulation theorem links them to the abstract model. Phase 11 introduces the standard library and external validation boundary.
