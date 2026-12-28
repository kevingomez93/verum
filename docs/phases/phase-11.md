# Phase 11 · Standard library

2026-12-28 · v0.5.0

## Scope and design

Supply usable collections, iteration, strings, JSON, error handling, file and environment access, math, clocks and logging in both execution engines. [ADR 0013](../decisions/0013-standard-library.md) describes runtime ownership and the trusted boundary. [std.vrm](../../stdlib/std.vrm) implements bounded value collections, iterators and Result wrappers using the existing type system. The compiler embeds the module, specializes scalar key conversions and lowers primitive calls through MIR. Runtime operations share a locked serde_json parser. Native string comparisons now use actual bytes.

## Reproduction

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
./target/debug/verum run examples/stdlib/main.vrm
./target/debug/verum verify examples/validated_input/main.vrm
VERUM_INPUT=42 ./target/debug/verum run examples/validated_input/main.vrm
VERUM_INPUT=null ./target/debug/verum run examples/validated_input/main.vrm
```

## Evidence

The standard library example printed

```text
0 1 42 true
2 7 9
true false
true 2 1 "Verum"
42 true 9
```

Z3 proved two obligations for the guarded conversion. The verifier treats scalar results as arbitrary. Without the positivity guard the assignment fails with E0401. The runtime accepted 42 and printed `invalid` for negative, zero, null, fractional, boolean, quoted, overflowing and malformed inputs. Five new integration tests exercise these boundaries, unsupported keys (E0251), replacement, collisions, exhaustion, file errors and logging. The interpreter and relocated O0/O2 programs agreed.

## Remaining work

The native text pool retains distinct strings until exit. Collections have eight slots, public fields and no resizing. Generic code remains outside verification. The standard library provides synchronous I/O. Phase 12 adds single-threaded asynchronous scheduling and must account for suspended roots.

Both Cargo profiles passed 155 tests on macOS ARM64. Formatting, Clippy, builds, native examples, negative fixtures, SMT replay, GC stress and the Lean checks passed. A local comparison of 46 historical commands found no debug/release differences.
