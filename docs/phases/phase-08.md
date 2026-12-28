# Phase 8 · Formal contracts

Compiler v0.3.0 implemented on 2026-12-21 and rechecked on 2026-12-28.

## Objective and decisions

Complete the automatic verification milestone. Verify maximum, absolute value, withdrawal, bounded counters, safe indexing, iterative summation and termination. Reject deliberately incorrect implementations. Preserve earlier CLI behavior, runtime guards and native output.

[ADR 0010](../decisions/0010-contracts.md) extends the previous symbolic executor with modular summaries, loop induction, direct recursive descent and erasure. The [language specification](../../LANGUAGE_SPEC.md#progressive-verification) defines the supported syntax and semantics.

## Changes

- Extended the AST, parser, tree dump and grammar with assertions, invariants, decreases clauses, pure functions, proof functions and ghost bindings.
- Updated the static passes and MIR lowering to separate proof statements from runtime operations and record lexical scopes and loop writes.
- Extended the verifier with old-state expressions, checked ghost values, inductive loops, pure expression expansion, lemma ordering and modular checking of preconditions and postconditions. Only Proven authorizes a required condition.
- Updated Cargo metadata, CLI and native tests, the [replay script](../../scripts/check-verification.sh), [contracts example](../../examples/contracts/main.vrm), [positive cases](../../tests/contracts/pass), [negative cases](../../tests/contracts/fail) and project documentation. No new external Rust dependencies.
- The [compiler commit](https://github.com/kevingomez93/verum/commit/3be43a8099e1e7c41a984ea807a65a996afffb37) passed [GitHub Actions](https://github.com/kevingomez93/verum/actions/runs/50871912128).

## Commands and results

See the [local transcript](phase-08-terminal.txt) for commands, test names, diagnostics, timings and example outputs. Workspace paths are abbreviated. The host used macOS arm64, Rust 1.93.0, shared LLVM 20.1.7 and Z3 4.15.1.

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo build --workspace --release --frozen
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
./target/debug/verum verify examples/contracts/main.vrm
./target/debug/verum run examples/contracts/main.vrm
./target/debug/verum verify tests/contracts/fail/termination.vrm || test "$?" -eq 1
```

| Check | Observed result |
| --- | --- |
| Phase 7 baseline | 136 tests passed in each profile |
| Formatting, Clippy, debug and release builds | Passed with warnings denied |
| Workspace tests | 146 passed, zero failed and zero ignored per profile, including 19 verification and 19 native tests |
| Historical CLI comparisons | 46 matched exit status and both output streams |
| SMT replay | 106 unsat replies across seven positive files, including 50 for the combined example. Invalid Positive replayed as sat |
| Invalid contracts | All 11 Phase 8 negative files rejected, including incorrect assertions, lemmas, overflow, bounds, invariants and descent |
| Runtime parity | Seven programs and three prior traps agreed with the interpreter at O0 and O2. LLVM opt accepted both contract and verified arithmetic IR profiles |
| Fresh replay on 2026-12-28 | Verification script passed. Contracts interpreter and both standalone executables printed the same line |

The initial directed run exposed an AST test expecting the wrong spacing and a mock solver timeout under parallel load. The test now checks the printed label and applies the short deadline only to the deliberately stalled process. Repeated directed tests and both full profiles passed.

The combined example printed `7 9 42 10 5 55 0`. Its sum uses the invariant `total * 2 == i * (i + 1)` and bounds the input to 100. The faulty u8 summation admitted a state with total 253 and next addend 23. The stalled counter failed strict descent. The bounded Nat example printed `42`. Verified arithmetic still printed `42 5` and now proves 10 goals because the caller reuses the withdrawal summary. Fibonacci printed `55`.

Twenty fresh release CLI runs of the 50-goal example after one warmup took 399.23–440.74 ms, median 406.91 ms, measured with Python time.perf_counter including Z3 startup. These are local measurements.

## Limits and remaining work

The proof covers the modeled fragment under the [trust policy](../verification/TRUSTED_COMPUTING_BASE.md). Inconsistent hypotheses can make implications vacuous. Weak invariants and summaries can admit unreachable counterexamples. Mutual recursion, general heap aliasing, arbitrary logical calls and independent native certificates remain outside scope. Termination assumes adequate resources. Linux was not tested.

Stop at Phase 8. The next authorized step after approval is Phase 9, a precise, non-moving, single-mutator mark-and-sweep collector with explicit roots. See [status and resume commands](../../STATUS.md).
