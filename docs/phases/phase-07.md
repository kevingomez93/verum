# Phase 7 · Refinement types and Z3

Completed locally on 2026-12-21 · v0.3.0-alpha.1

## Objective and scope

Discharge refinement, contract, integer safety and bounds obligations automatically. Preserve prior programs and dynamic checks. Export reproducible SMT-LIB and distinguish counterexamples from incomplete reasoning. Phase 7 delivers the first part of [v0.3.0](../../ROADMAP.md). Phase 8 remains pending.

## Design decisions

[ADR 0009](../decisions/0009-refinements.md) records the architecture and alternatives. Each function is checked symbolically on its declared input domain. Direct calls are checked again with concrete or symbolic actual arguments. All paths carry separate local values and path guards. The verifier uses the same MIR as the interpreter and backend. A separate typed term graph preserves signedness and widens specification operations exactly. Z3 runs locally through a solver interface. Only Proven satisfies a goal. The [trust inventory](../verification/TRUSTED_COMPUTING_BASE.md) lists dependencies and assumptions.

## Changes

- Moved the workspace to the root of [the GitHub repository](https://github.com/kevingomez93/verum) while retaining the v0.2.0 baseline in history. Excluded Cargo artifacts and local metadata. Added [compiler CI](../../.github/workflows/compiler.yml).
- Updated Cargo metadata and lockfile for eleven packages. Added [verum-verify](../../crates/verum-verify) with symbolic execution, logic, SMT export, solver integration, deadlines and model decoding. Added no external Rust dependencies.
- Extended `verum-ast`, `verum-parser` and `verum-types` with spanned predicates, contracts and scalar aliases. Extended `verum-cli` with `verify`, `emit-smt`, mode selection, timeouts, module checks and proof gates on checking, execution and compilation.
- Added [ten CLI verification tests](../../crates/verum-cli/tests/verification.rs), [positive](../../tests/verification_pass) and [negative](../../tests/verification_fail) fixtures, [verified arithmetic](../../examples/verified_arithmetic/main.vrm) and a [verification check script](../../scripts/check-verification.sh). Updated parser and CLI expectations for the supported syntax and flags.
- Updated README, development guide, status, roadmap, changelog, architecture, limitations, language specification, grammar, environment setup, trust policy and decision index.

## Commands and evidence

The [terminal transcript](phase-07-terminal.txt) includes baseline results, commands, local tests, example outputs, negative diagnostics, native checks, timing and a clean-clone summary. Local workspace paths are abbreviated. Host configuration was macOS arm64, Rust 1.93.0, shared LLVM 20.1.7 and Z3 4.15.1. Reproduce the checks from the repository root after [setup](../environment.md).

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo build --workspace --release --frozen
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-verification.sh
./target/debug/verum check tests/verification_pass/positive.vrm
./target/debug/verum check tests/verification_fail/positive.vrm || test "$?" -eq 1
./target/debug/verum verify examples/verified_arithmetic/main.vrm
./target/debug/verum run examples/verified_arithmetic/main.vrm
./target/debug/verum emit-smt examples/verified_arithmetic/main.vrm > target/example.smt2
z3 target/example.smt2
```

| Check | Local result |
| --- | --- |
| Before changes | 126 tests passed in each Cargo profile, 46 CLI comparisons passed |
| Formatting, Clippy and builds | `cargo fmt --check`, workspace Clippy with warnings denied, debug and release builds passed |
| Final workspace tests | 136 passed, zero failures and zero ignored in each profile |
| Clean clone of compiler commit `66721de` | Root Cargo workspace, 136 debug tests passed offline, 13 goals proven and output `42 5` |
| Previous comparisons | All 46 matched stdout, stderr and status across debug and release, including historical snapshot checks |
| Native comparisons | Five prior programs and three traps matched the interpreter in O0 and O2. Fibonacci printed `55` and modules printed `7 14` |
| Verified arithmetic | 13 goals proven. Interpreter, O0 and O2 printed `42 5`. LLVM `opt -passes=verify` accepted both IR files. Both Mach-O arm64 binaries linked only libSystem |
| Positive and paths fixtures | One and twelve goals proven respectively. All 26 exported positive queries including the example replayed as unsat. Invalid Positive replayed as sat |
| Differential arithmetic | 125 combinations of five boundary operands for each side and five i8 operators checked against Rust checked arithmetic |
| Solver and scope failures | Missing solver, unknown, malformed output, stderr, failed process, reported timeout, watchdog timeout, unsupported recursion and cyclic MIR all blocked success |

During implementation, Rust rejected a conflicting stack borrow. The traversal now reads stack depth before borrowing the active frame. An old CLI test expected `check <FILE>` and now checks `check [OPTIONS] <FILE>`. Repeated formatting, linting and both test profiles succeeded.

### Counterexamples

`type Positive = i64 where self > 0;` accepted `42` and rejected `-1` with E0401 at the binding. Other witnesses included `x = 127` for i8 increment, `balance = 3, amount = 4` for an invalid withdrawal, `b = 0` for division, `a = -2147483648, b = -1` for signed overflow and `i = 3` in a three-element array. Unsupported control flow emitted E0400. Solver error and timeout tests checked E0402 and E0403 behavior through the outcome labels.

### Measurement

After one warmup, 20 fresh invocations of `./target/release/verum verify examples/verified_arithmetic/main.vrm` measured with Python `time.perf_counter` took 86.36–105.10 ms, median 91.32 ms, including local Z3 startup for 13 obligations. These numbers describe this machine and input only.

## Limitations and next phase

The policy covers the full compilation unit and conservatively rejects unsupported operations. Symbolic path expansion has explicit limits. Inconsistent assumptions can make conditional proofs vacuous. No proof certificate, output guarantee, independent verification of the native executable or Linux validation is claimed. See [known limitations](../../KNOWN_LIMITATIONS.md).

Stop after Phase 7. On authorization, Phase 8 extends the contract system to modular reasoning, assertions, loops, invariants, old state, pure functions, ghost variables, proof functions and supported termination proofs. See [resume commands](../../STATUS.md).
