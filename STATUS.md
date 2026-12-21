# Project status · 2026-12-21

**Current milestone** — v0.3.0-alpha.1 with Phase 7 complete. Phase 8 awaits authorization.

**Last completed phase** — [07 · Refinements and Z3](docs/phases/phase-07.md).

## Working features

- All eleven Rust workspace packages and the CLI report 0.3.0-alpha.1. The first native AOT compiler remains the v0.1.0 milestone. See [version milestones](ROADMAP.md).
- `tokens`, `ast`, `check`, `mir`, `run`, `emit-llvm` and `build` remain functional. `build --release` selects LLVM O2. Debug selects O0.
- Structs, enums, generic data and functions, specialization, exhaustive matching, `Option`, `Result`, fixed arrays, checked nested updates and inline and file modules work in both execution paths. See [ADR 0008](docs/decisions/0008-value-types.md).
- `verify` and `emit-smt` operate on a loop-free, scalar and flat-array fragment. Annotations require proofs on every CLI compilation and execution path. [ADR 0009](docs/decisions/0009-refinements.md) explains the bounds and failure policy.
- 136 tests passed in each Cargo profile on macOS ARM64. Six successful examples and three runtime traps matched the interpreter in both Verum profiles. [Terminal transcript](docs/phases/phase-07-terminal.txt)
- The [GitHub repository](https://github.com/kevingomez93/verum) has one workspace at the root of `main`. See [compiler checks](.github/workflows/compiler.yml).

## Broken features and blockers

No known failing local tests or Phase 7 blockers. Z3 is required for proofs and full tests. Verified scopes reject recursion, cyclic MIR and generic functions. Aggregate layouts must be finite. Generic type parameters are unconstrained. Matching covers booleans and flat variants. Modules are one level deep. The compiler needs shared LLVM 20.1 and linking needs `cc`. Linux validation, loop reasoning, termination proofs and managed storage remain pending. See [known limitations](KNOWN_LIMITATIONS.md).

## Resume

From the repository root on this Mac with the dependency cache available, run

```sh
cat AGENTS.md STATUS.md ROADMAP.md LANGUAGE_SPEC.md ARCHITECTURE.md
cat docs/verification/TRUSTED_COMPUTING_BASE.md docs/decisions/*.md docs/language/grammar.ebnf
cat docs/phases/phase-07.md
git status --short
z3 -version
/opt/homebrew/opt/llvm@20/bin/llvm-config --version --shared-mode
CARGO_NET_OFFLINE=true ./scripts/check.sh
cargo test --workspace --release --frozen
CARGO_NET_OFFLINE=true ./scripts/check-native.sh
CARGO_NET_OFFLINE=true ./scripts/check-verification.sh
./target/debug/verum verify examples/verified_arithmetic/main.vrm
./target/debug/verum run examples/verified_arithmetic/main.vrm
./target/debug/verum check tests/verification_fail/positive.vrm || test "$?" -eq 1
./target/debug/verum --version
./target/debug/verum tokens examples/hello_world/main.vrm
./target/debug/verum ast examples/hello_world/main.vrm
./target/debug/verum check examples/fibonacci/main.vrm
./target/debug/verum run examples/fibonacci/main.vrm
./target/debug/verum mir examples/values/main.vrm
./target/debug/verum run examples/values/main.vrm
./target/debug/verum check tests/phase6/non_exhaustive.vrm || test "$?" -eq 1
./target/debug/verum run tests/runtime/bounds.vrm || test "$?" -eq 1
./target/debug/verum build --release examples/modules/main.vrm -o target/modules
file target/modules
otool -L target/modules
./target/modules
```

Expect `55` for Fibonacci, `7 14` for modules and `42 5` for verified arithmetic. The negative checks produce E0401, E0246 and E0306. See the [environment guide](docs/environment.md) for setup on other hosts.

## Pending work

Wait for authorization before Phase 8 of the [master plan](docs/PROJECT_BRIEF.txt). Recheck Phase 7, review the [trust policy](docs/verification/TRUSTED_COMPUTING_BASE.md) and plan the extension to modular contracts, assertions, invariants, old-state expressions, ghost and proof code, decreases clauses and termination. These are the remaining goals of the v0.3.0 milestone.
