# Phase 15 · Experimental proof-carrying code

2026-12-28 · v0.9.0

## Implementation

[ADR 0017](../decisions/0017-certificates.md) chooses finite, checkable derivations of straight-line MIR. [verum-proof](../../crates/verum-proof/src/lib.rs) validates each register transition, checked i32 operation and intended output. The CLI producer uses wider arithmetic. Replay also reconstructs the MIR projection from the embedded source and relinks the executable in a private directory. The supplied program never executes during verification. The linker omits temporary Darwin debug paths that initially made two otherwise identical builds differ.

## Commands and evidence

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-http.py
./scripts/check-verification.sh
./scripts/check-certificates.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
export LEAN="$PWD/target/lean419/bin/lean"
./scripts/check-gc-model.sh
./scripts/check-indices.sh
./scripts/package-release.sh
```

The [example](../../examples/certificate/main.vrm) yielded `Checked 7 i32 MIR proof steps. Executable matches local rebuild.` and printed `42 21`. Tests cover missing premises, traps, invalid destinations, forged conclusions, changed source, malformed formats, binary substitution, existing sidecars, unsupported code, and observable erasure of an explicit equality witness.

## Limits and next phase

[VProof v1](../verification/VPROOF.md) excludes user contracts, external data, control flow and general calls. A reproducible artifact comparison cannot establish machine-code correctness. Identical compiler, host and linker behavior is required. The next phase adds local packages and workspace builds.

Both profiles passed 169 tests. Formatting, Clippy, builds, native parity, HTTP, SMT replay, 46 historical comparisons, stress examples and both Lean audits passed. Both CLI profiles replayed both Verum profiles. The packaged macOS arm64 CLI passed Fibonacci, certificate replay, execution and checksum checks. Its signature is ad hoc.
