# Phase 12 · Scoped asynchronous execution

2026-12-28 · v0.6.0

## Design and implementation

Implement direct async calls, futures and structured cancellation with a single Verum mutator. [ADR 0014](../decisions/0014-async.md) records why suspended frames retain their existing roots. The parser and AST preserve async and await. The resolver enforces E0252. MIR marks scope owners, and LLVM and the interpreter bracket their lifetime with runtime calls. [tasks.rs](../../crates/verum-runtime/src/tasks.rs) implements current-thread Tokio scheduling, timer-local snapshots, file futures, bounded channels and cancellation on scope exit. Proof generation rejects async units and await in logical expressions.

## Commands

```sh
cargo fetch --locked
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
./target/debug/verum build --release examples/async/main.vrm -o target/p12
VERUM_GC_STRESS=1 ./target/p12
```

## Results

The [async example](../../examples/async/main.vrm) printed

```text
ready
child
false parent
snapshot
42 true
```

The child returned with an unfinished 60-second timer. Its handle was invalid in the parent. The parent's timer retained its original local string. The live cell survived explicit collection. Both profiles passed 158 tests. New tests exercised scoped cancellation, channel saturation, file errors, invalid handles, double join, async context and logical exclusion. After tightening the logical check, the 19-test debug verifier integration suite and Clippy passed again.

## Limits and next phase

Verum user functions run by direct await. Concurrency is limited to built-in futures. The executor runs when Verum waits for a job or message. Workers may finish already dispatched reads after cancellation. No other thread sees Verum heap values. The Lean model remains a single-mutator model with no async theorem. Phase 13 adds a native HTTP API.

Native parity, all 46 historical comparisons, SMT replay, the GC stress example and Lean checks passed on macOS ARM64.
