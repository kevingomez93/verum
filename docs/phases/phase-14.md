# Phase 14 · Closed natural indices

2026-12-28 · v0.8.0

## Objective and design

Add a terminating dependent fragment with length-indexed data, finite indices and explicit equality evidence. [ADR 0016](../decisions/0016-indices.md) explains the closed index restriction. The parser retains source spans and precedence. The catalog normalizes bounded natural expressions, interns Vector and Matrix as arrays and keeps Fin and Eq distinct from ordinary integer and Unit types. Expected types guide checking of literals and reflexivity. The MIR keeps dynamic bounds checks and emits a Unit constant for reflexivity. LLVM represents finite indices in 32 bits. Also disambiguated hash-key and async diagnostics from existing import and GC errors (E0253 and E0254).

## Checks and evidence

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-http.py
./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
export LEAN="$PWD/target/lean419/bin/lean"
./scripts/check-gc-model.sh
./scripts/check-indices.sh
./target/debug/verum run examples/indexed/main.vrm
```

[The example](../../examples/indexed/main.vrm) printed `42 b` in the interpreter and both native profiles. A mutable vector with normalized size six produced `42`. Tests reject false equalities, overflowing sums and products, out-of-range Fin values, mismatched matrix shape, arbitrary arithmetic on indices and runtime names. A grid of 169 pairs checks finite membership and distributivity. An overlapping rebuild invalidated intermediate crate files for rustdoc during the first check. The sequential rerun is the authoritative result.

[Indices.lean](../../proofs/indices/Indices.lean) proves that normalization preserves the mathematical interpretation on success, gives a u32 bound, validates reflection and transports a finite bound. Lean 4.19.0 checked both guards. The reflection and indexing theorem audits reported propext and Quot.sound.

## Limits and next phase

No symbolic natural binders or unrestricted dependent inference. The example appends vectors of fixed lengths two and one with a generic element type. The model establishes properties of its own evaluator. Runtime checks still guard generated indexing operations. Phase 15 adds independently checkable experimental proof certificates.

The sequential rerun passed 164 tests per Cargo profile plus formatting, Clippy, builds, native comparisons, HTTP probes, SMT replay, 46 historical comparisons, GC stress and both Lean audits.
