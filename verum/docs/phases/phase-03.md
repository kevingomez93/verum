# Phase 03 · Semantic analysis and type system

Completed locally on 2026-12-21. [Terminal transcript](phase-03-terminal.txt) · [Decision 0005](../decisions/0005-static-semantics.md) · [Language specification](../../LANGUAGE_SPEC.md)

## Objective and acceptance

Accept valid Verum source through `verum check main.vrm` and reject invalid programs with precise diagnostics. Implement symbol tables, lexical scoping, name and function resolution, all 13 primitive types, local inference, mutability, function signatures, return types, control flow and definite initialization. Specify integer behavior and reject constant arithmetic violations. Preserve Phase 2 and stop before MIR.

## Implementation

The [checker](../../crates/verum-types/src/lib.rs) validates a parsed file with no recovery errors. It collects signatures, assigns deterministic IDs, resolves scopes, checks path-dependent initialization and function exits, unifies types and validates constant expressions at the inferred widths. It returns the resolved program with side tables for expression and local types. Errors are sorted by source position and code. No erroneous typed result is exposed.

The checker permits function-only files. A present `main` takes no arguments and returns `Unit`. Inference defaults unconstrained numbers only after examining uses. The built-in `println` accepts one or more non-Unit arguments. Binding shadowing is limited to nested scopes. Integer conversion is never implicit. Constant arithmetic checks use target-width bounds on each intermediate, with explicit zero and signed-minimum guards.

## Changes

| Paths | Work |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` and `crates/verum-types/Cargo.toml` | Registered one local crate, with no new third-party dependencies. |
| `crates/verum-types/src/{lib,resolve,unify,infer,flow,arithmetic}.rs` | Added public typed and resolved views, semantic passes, constraints, diagnostics and checked constants. |
| `crates/verum-types/tests/semantics.rs` and `benches/check.rs` in the same crate | Added semantic, boundary, differential and stress tests plus a Criterion benchmark. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs}` | Added `check`, command help, status handling and real process tests. |
| `crates/verum-diagnostics/src/lib.rs`, `crates/verum-lexer/src/lib.rs` and `crates/verum-parser/src/lib.rs` | Added ordered spans and support for owned or borrowed diagnostic messages. Preserved existing lexer and parser behavior. |
| `tests/compile_pass/flow.vrm` and `tests/compile_fail/{names,types,flow,arithmetic}.vrm` | Added positive and negative source fixtures. |
| `README.md`, `STATUS.md`, `ROADMAP.md`, `AGENTS.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, `LANGUAGE_SPEC.md`, `KNOWN_LIMITATIONS.md` | Updated workflow, supported semantics, limitations and handoff. |
| `docs/decisions/{README,0005-static-semantics}.md`, `docs/environment.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md`, `docs/phases/phase-03.md` and `docs/phases/phase-03-terminal.txt` | Recorded decisions, trust boundaries, setup and test evidence. |

## Commands and outcomes

The pre-change offline workspace check passed all 47 Phase 2 tests. The Hello World and Fibonacci AST dumps matched their snapshots. The final token dump for Hello World and ASTs for both examples matched the saved pre-change outputs byte for byte.

| Check | Observed result |
| --- | --- |
| `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings. |
| `cargo build --workspace` and `cargo test --workspace` | Build passed, 72 tests passed, 0 failed or ignored. |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Formatting, locked Clippy, tests and build passed offline. |
| `cargo build --workspace --release --frozen` and `cargo test --workspace --release --frozen` | Release build passed, 72 tests passed, 0 failed or ignored. |
| `verum check main.vrm` from `examples/hello_world` with the local binary on PATH | Printed `Checked main.vrm` and returned 0. |
| `./target/debug/verum check examples/fibonacci/main.vrm` | Printed `Checked examples/fibonacci/main.vrm` and returned 0. |
| `./target/debug/verum check tests/compile_fail/flow.vrm` | Exit 1. E0221 at 6:12 and E0220 at 11:5. No stdout. |
| `cmp` on captured results | Matching stdout, stderr and status in both profiles for all nine files listed below. |

The suite contains one CLI definition test, 17 process tests, three diagnostics tests, 14 lexer tests, 16 parser tests and 21 semantic tests. The semantic suite checks stable IDs, Unicode ranges, forward and recursive calls, type inference through aliases, branch joins, loop writes, all integer widths, very large literals and 64-level nested input. A differential test checks all 256 signed 8-bit left operands against seven representative right operands across five operators, giving 8,960 cases. It compares with Rust checked arithmetic and detects incorrect representable results through a zero-divisor test. This is empirical testing only.

### CLI corpus

- Accepted [Hello World](../../examples/hello_world/main.vrm), [Fibonacci](../../examples/fibonacci/main.vrm), [both branches initializing a variable](../../tests/compile_pass/flow.vrm), the [mixed lexer fixture](../../crates/verum-lexer/tests/fixtures/mixed.vrm) and [parser control fixture](../../crates/verum-parser/tests/fixtures/control.vrm).
- Rejected [name and scope errors](../../tests/compile_fail/names.vrm), [type mismatches](../../tests/compile_fail/types.vrm), [flow and mutability errors](../../tests/compile_fail/flow.vrm) and [constant arithmetic failures](../../tests/compile_fail/arithmetic.vrm). The four failures produced 11 diagnostics and no success output.

## Benchmark

Reproduce with `cargo bench --frozen -p verum-types --bench check -- --measurement-time 10`. The optimized Cargo benchmark ran on an Apple M2 Pro under macOS arm64 with Rust 1.93.0, Criterion 0.7.0, three seconds of warmup, a ten-second measurement target and 100 samples per workload.

| Already parsed input | Estimated time per check | Criterion time interval |
| --- | ---: | ---: |
| Fibonacci, two functions | 2.0020 µs | 1.9696–2.0455 µs |
| 512 generated functions with branch-dependent initialization | 1.6595 ms | 1.6501–1.6721 ms |

Measurements include constructing and dropping the typed result. They exclude lexing, parsing, CLI startup, file access, printing and execution. The [transcript](phase-03-terminal.txt) includes outliers. These small local workloads do not establish general compiler or runtime performance.

## Limitations and next phase

Static acceptance does not guarantee dynamic safety. Calls, mutable reads and parameter-dependent arithmetic still require runtime checks. The semantics are single-file with no numeric cast syntax. The flow analysis is conservative outside literal boolean conditions. Resolution failures suppress dependent passes and type errors suppress constant checking. No Linux runs were made. No proof or execution claims are made.

[Phase 4](../../ROADMAP.md) will cover typed MIR and a reference interpreter after user authorization.
