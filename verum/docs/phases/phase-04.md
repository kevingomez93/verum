# Phase 04 · Typed MIR and reference interpreter

Completed locally on 2026-12-21. [Terminal transcript](phase-04-terminal.txt) · [Decision 0006](../decisions/0006-mir-interpreter.md) · [Execution rules](../../LANGUAGE_SPEC.md)

## Objective and acceptance

Provide an executable typed middle intermediate representation (MIR) and a reference interpreter for later native comparisons. Preserve Phase 3 and stop before LLVM integration.

| Required behavior | Evidence |
| --- | --- |
| Arithmetic | The [loop example](../../examples/loops/main.vrm) calculates triangular numbers and parity. Tests cover all eight integer widths, binary32 and binary64. |
| Recursive functions | [Fibonacci](../../examples/fibonacci/main.vrm) prints `55`. Mutual recursion also succeeds at 2,000 recursive steps. |
| Conditional logic | [Flow](../../tests/compile_pass/flow.vrm) prints `2`, `1` and `0` on separate lines. Short-circuit tests skip both output and division by zero. |
| Loops | Nested loops reinitialize block locals and reevaluate conditions. The [control fixture](../../crates/verum-parser/tests/fixtures/control.vrm) ends with `41`. |
| Runtime arithmetic errors | Both [overflow](../../tests/runtime/overflow.vrm) and [division by zero](../../tests/runtime/divide_by_zero.vrm) pass static checking, then exit 1 with the operator highlighted at line 2, column 14. |

## Implementation and design

The [builder](../../crates/verum-mir/src/lower.rs) lowers successful typed input to source-ordered functions with typed locals and temporaries. Each basic block ends with a jump, branch or return. Logical operators create control-flow edges so skipped expressions have no effects. Instructions retain source locations, including the precise arithmetic operator.

The [interpreter](../../crates/verum-interpreter/src/lib.rs) executes that graph with separate frames, left-to-right arguments, explicit return destinations and an output writer. Integer operations use the inferred width and trap on overflow or zero divisors. Both signed-minimum division and remainder by −1 trap. Floating-point operations round at the declared width. There is no dependency on the checker's constant evaluator for dynamic arithmetic.

`verum mir` accepts files without a `main`. `verum run` requires an entry point. The CLI reports errors from earlier stages unchanged. Valid programs write only their own output to stdout. Prior output remains visible when a later call fails.

## Files created and modified

| Paths | Changes |
| --- | --- |
| `Cargo.toml`, `Cargo.lock`, both new crate manifests | Registered two local crates. No additional external dependency or toolchain change. |
| `crates/verum-mir/src/{lib,lower,dump}.rs`, `tests/lowering.rs` and `tests/snapshots/{hello,fibonacci}.mir` in that crate | Graph types, lowering, display, structural checks and snapshots. |
| `crates/verum-interpreter/src/{lib,arithmetic}.rs`, `tests/execution.rs` and `benches/execute.rs` in that crate | Dispatch, checked operations, runtime diagnostics, execution tests and Criterion measurements. |
| `crates/verum-types/src/{arithmetic,lib}.rs` | Exposed the existing integer magnitude decoder to lowering. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs}` | Added commands, step limit, status handling and process tests. |
| `examples/loops/main.vrm` and `tests/runtime/{overflow,divide_by_zero}.vrm` | Added executable success and failure cases. |
| `README.md`, `AGENTS.md`, `STATUS.md`, `ROADMAP.md`, `CHANGELOG.md`, `LANGUAGE_SPEC.md`, `ARCHITECTURE.md`, `KNOWN_LIMITATIONS.md` | Updated usage, behavior, architecture and handoff. Syntax and EBNF are unchanged. |
| `docs/decisions/{README,0006-mir-interpreter}.md`, `docs/environment.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md`, `docs/phases/phase-04.md` and `docs/phases/phase-04-terminal.txt` | Recorded decisions, trust assumptions, reproduction steps and results. |

## Commands and actual results

Before implementation, `CARGO_NET_OFFLINE=true ./scripts/check.sh` passed all 72 Phase 3 tests. Five valid files passed and four negative fixtures failed as expected. The final Hello World token stream, both AST snapshots and all four negative diagnostic streams matched the Phase 3 baseline byte for byte.

| Command | Outcome |
| --- | --- |
| `cargo fmt --check` | Passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings |
| `cargo build --workspace` and `cargo test --workspace` | Debug build succeeded, 99 passed, 0 failed, 0 ignored |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Locked checks, 99 tests and debug build passed offline |
| `cargo build --workspace --release --frozen` and `cargo test --workspace --release --frozen` | Optimized build succeeded, 99 passed, 0 failed, 0 ignored |

The suite includes one CLI definition test, 22 CLI process tests, three diagnostics tests, 14 lexer tests, 16 parser tests, 21 semantic tests, five MIR tests and 17 interpreter tests. The 27 additional tests include exact budget and call-depth boundaries, an infinite loop with a budget, a failing output writer, recursion, Unicode, shadowed locals, compound assignment and float rounding.

The [dynamic arithmetic test](../../crates/verum-interpreter/tests/execution.rs) passes parameters to a Verum function for every signed 8-bit left operand and seven right operands (−128, −2, −1, 0, 1, 2, 127) across five arithmetic operators. All 8,960 results or trap codes agreed with a wider `i32` calculation using explicit target bounds and exceptional cases. This test complements Phase 3's separate static comparisons.

A local subprocess comparison captured exit status, stdout and stderr separately for each debug and release invocation. All 46 matched. The [transcript](phase-04-terminal.txt) lists each command and status, including missing `main`, budget exhaustion, both runtime traps, malformed input and previous negative fixtures. These are two builds of the Rust interpreter. Native Verum comparisons remain pending.

### Example output

```console
$ ./target/debug/verum run examples/hello_world/main.vrm
Hello, Verum!
$ ./target/debug/verum run examples/fibonacci/main.vrm
55
$ ./target/debug/verum run examples/loops/main.vrm
1 1 odd
2 3 odd
3 6 even
4 10 even
5 15 odd
```

`./target/debug/verum run tests/runtime/overflow.vrm` produced E0301 for `i8` addition with empty stdout. `./target/debug/verum run tests/runtime/divide_by_zero.vrm` printed `4` before E0302. `./target/debug/verum run --max-steps 1 examples/fibonacci/main.vrm` stopped with E0304. All three returned 1.

## Benchmark

Reproduce with `cargo bench --frozen -p verum-interpreter --bench execute -- --measurement-time 5`. Criterion 0.7.0 ran 100 samples per workload with three seconds of warmup and a five-second measurement target on Apple M2 Pro, macOS arm64, Rust 1.93.0.

| Workload | Time estimate | Criterion interval |
| --- | ---: | ---: |
| Lower Fibonacci | 1.0197 µs | 1.0138–1.0261 µs |
| Execute Fibonacci at 10 | 17.219 µs | 17.047–17.498 µs |
| Lower iterative sum | 700.24 ns | 697.65–702.82 ns |
| Execute sum from 1 through 1,000 | 50.587 µs | 50.398–50.801 µs |

Lowering includes graph construction and drop from prechecked input. Execution reuses the graph and writes to a sink. Neither measurement includes file access, frontend passes, terminal I/O or CLI startup. See the [benchmark source](../../crates/verum-interpreter/benches/execute.rs) and transcript for inputs and outliers. These measurements describe this host and workload only.

## Limitations and next phase

Execution covers single-file programs and the existing primitive types. The interpreter limits calls to 4,096 active frames and leaves the step count unbounded unless requested. It supplies no memory or output quota. It trusts the checker's side tables and the builder's graph invariants. Testing took place on macOS arm64. Linux runs, standalone executables, native comparisons and formal verification remain pending.

All Phase 4 acceptance criteria passed. [Phase 5](../../ROADMAP.md) covers LLVM native ahead-of-time compilation and awaits user authorization.
