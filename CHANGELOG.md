# Changelog

## v1.0.0 · 2026-12-28 · Stable release

Completed performance measurements and five reference applications. Added line input, CSV field parsing and a local PostgreSQL adapter. [Phase 18](docs/phases/phase-18.md) · [Phase 19](docs/phases/phase-19.md) · [Assurance review](docs/verification/RELEASE_ASSURANCE.md)


## v1.0.0-alpha.2 · 2026-12-28 · Phase 17

Added a formatter, stdio language server, VS Code support and verification counterexample views. [Report](docs/phases/phase-17.md)

## v1.0.0-alpha.1 · 2026-12-28 · Phase 16

Added local packages, version constraints, content locks, workspace commands and native output caching. [Report](docs/phases/phase-16.md)

## v0.9.0 · 2026-12-28 · Phase 15

Verum checks replayable integer proofs and compares native artifacts with a local rebuild. [Report](docs/phases/phase-15.md)

## v0.8.0 · 2026-12-28 · Phase 14

Verum checks indexed vectors, finite indices and explicit equality witnesses. [Report](docs/phases/phase-14.md)

## v0.7.0 · 2026-12-28 · Phase 13

Verum serves HTTP/1 requests with Hyper and Verum handlers. [Report](docs/phases/phase-13.md)

## v0.6.0 · 2026-12-28 · Phase 12

Verum supports direct async calls and scoped Tokio tasks. [Report](docs/phases/phase-12.md)

## v0.5.0 · 2026-12-28 · Phase 11

Added bounded generic collections, iterators, dynamic strings, checked JSON input, file and environment access, time, integer math and logging. [Report](docs/phases/phase-11.md)

## v0.4.0 · 2026-12-28 · Phase 10

Added a finite heap model, seven Lean theorems, fresh allocation, executable checks and an implementation refinement plan. [Report](docs/phases/phase-10.md)

## v0.4.0-alpha.1 · 2026-12-28 · Phase 9

Added precise mark-and-sweep collection, managed nodes and shadow-stack integration in the interpreter and native compiler. [Report](docs/phases/phase-09.md)

## v0.3.0 · 2026-12-21 · Phase 8 · Formal contracts

- Added modular function summaries, `assert`, `old`, `invariant` and `decreases`, including induction for annotated loops and direct recursion.
- Added `pure fn`, mathematical and typed `ghost let` bindings, `proof fn` lemmas and erased proof calls. Kept executable calls and runtime guards intact.
- Added [contracts examples](examples/contracts/main.vrm), positive and deliberately invalid fixtures, SMT replay, native checks and abstract counterexample labels.
- The original arithmetic example now has 10 obligations. Reusing the withdrawal contract removes three duplicate checks. All function bodies still require verification.

[Phase 8 report](docs/phases/phase-08.md)

## v0.3.0-alpha.1 · 2026-12-21 · Phase 7

- Added scalar refinements, preconditions, postconditions and automatic Z3 checks for annotated compilation units. Added `verify`, `emit-smt`, verification modes and per-obligation timeouts.
- Added path-sensitive machine arithmetic and bounds checks, counterexamples, independent SMT replay, native comparisons and fail-closed solver tests.
- Moved the workspace to the root of the GitHub repository and added compiler checks for GitHub Actions. The v0.3.0 milestone also includes Phase 8.

[Phase 7 report](docs/phases/phase-07.md)

## v0.2.0 · 2026-12-21 · Phase 6 · local build

- Added by-value structs, tagged enums, generic functions and data types, concrete specializations, `Option<T>`, `Result<T, E>`, expression matches and exhaustiveness diagnostics.
- Added checked fixed arrays, nested mutation, inline modules, sibling files and imports across the interpreter and native compiler.
- Added positive examples, negative fixtures, cross-engine tests and object emission benchmarks. Updated [version milestones](ROADMAP.md) through v1.0.0.

[Phase 6 report](docs/phases/phase-06.md)

## v0.1.0 · 2026-12-21 · Phase 5 · first native AOT compiler

- Added `verum build [--release] [-o PATH] [FILE]` and `verum emit-llvm [--release] <FILE>` for the single-file executable subset. The local version remains 0.1.0.
- Added an LLVM 20.1 backend, checked arithmetic, O0 and O2 profiles, object generation, system linking and a statically linked Rust print and trap runtime. Building and running the CLI now requires shared LLVM. Generated executables use system libraries.
- Added native comparisons, architecture and dependency checks, object emission benchmarks and an ABI decision.

[Phase 5 report](docs/phases/phase-05.md)

## Unreleased · 2026-12-21 · Phase 4

- Added `verum mir <FILE>` to display typed basic blocks and `verum run [--max-steps N] <FILE>` to execute them.
- Implemented calls, recursion, branching, loops, short-circuit logic, `println`, checked integer operations and floating-point execution. Runtime errors retain source spans.
- Added a loop example, runtime failure fixtures, MIR snapshots, interpreter and CLI tests, and Criterion benchmarks. The local package version remains 0.1.0.

[Phase 4 report](docs/phases/phase-04.md)

## Unreleased · 2026-12-21 · Phase 3

- Added `verum check <FILE>` with single-file symbol resolution, primitive types, local inference, call and return validation.
- Added scope-aware initialization and mutability checks, control-flow analysis, checked integer constant arithmetic and float literal range checking.
- Added resolved and typed program data, contextual diagnostics, acceptance fixtures, arithmetic comparisons and an isolated semantic benchmark. The local package version remains 0.1.0.

[Phase 3 report](docs/phases/phase-03.md)

## Unreleased · 2026-12-21 · Phase 2

- Added a spanned AST and parser, `verum ast <FILE>`, [EBNF](docs/language/grammar.ebnf) and a Fibonacci source example.
- Added syntax recovery, AST and diagnostic snapshots, generated test cases, nesting checks and a parser benchmark.
- Corrected EOF diagnostic locations after a final line break. Preserved the existing CLI version and token stream.

[Phase 2 report](docs/phases/phase-02.md)

## Unreleased · 2026-12-21 · Phase 1

- Added `verum tokens <FILE>`, the Hello World example, and CLI tests for the token stream and errors.
- Added UTF-8 source spans, Unicode identifiers, numeric and string literals, operators, punctuation, nested comments and error recovery.
- Added Ariadne diagnostics, generated test cases and Criterion lexer benchmarks. Kept the local package version at 0.1.0.

[Phase 1 report](docs/phases/phase-01.md)

## 0.1.0 · 2026-12-21 · local Phase 0 build

- Added the Cargo workspace, pinned toolchain, dependency lockfile and workspace checks.
- Added `verum --help` and `verum --version` with CLI integration tests and nonzero exits for invalid usage.
- Recorded the initial language design, compiler architecture, trust boundaries, environment probes and roadmap.

[Phase 0 report](docs/phases/phase-00.md)
