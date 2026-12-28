# Project status · 2026-12-28

**Current milestone** — v0.9.0 with Phase 15 complete. Phase 16 is next.

**Last completed phase** — [15 · Experimental proof-carrying code](docs/phases/phase-15.md).

## Working features

- All twelve Rust workspace packages and the CLI report 0.9.0. The first native AOT compiler remains the v0.1.0 milestone. See [version milestones](ROADMAP.md).
- `tokens`, `ast`, `check`, `mir`, `run`, `emit-llvm` and `build` remain functional. `build --release` selects LLVM O2. Debug selects O0.
- Structs, enums, generic data and functions, specialization, exhaustive matching, `Option`, `Result`, fixed arrays, checked nested updates and inline and file modules work in both execution paths. See [ADR 0008](docs/decisions/0008-value-types.md).
- `verify` and `emit-smt` support scalar and flat-array programs, modular function summaries, inductive loop invariants and direct recursion with a decreasing integer measure. Annotations require proofs on every CLI compilation and execution path. [ADR 0009](docs/decisions/0009-refinements.md) explains the arithmetic model. [ADR 0010](docs/decisions/0010-contracts.md) covers assertions, snapshots, ghost bindings and proof erasure.
- 169 tests passed in each Cargo profile on macOS ARM64. Thirteen successful examples and three runtime traps matched the interpreter in both Verum profiles. [Phase report](docs/phases/phase-15.md)
- The [GitHub repository](https://github.com/kevingomez93/verum) has one workspace at the root of `main`. See [compiler checks](.github/workflows/compiler.yml).

## Broken features and blockers

No known failing local tests or Phase 15 blockers. Z3 is required for proofs and full tests. Verified scopes reject mutual recursion, unproved cycles and generic functions. Aggregate layouts must be finite. Generic type parameters are unconstrained. Matching covers booleans and flat variants. Modules are one level deep. The compiler needs shared LLVM 20.1 and linking needs `cc`. Linux validation and implementation refinement proofs remain pending. See [known limitations](KNOWN_LIMITATIONS.md).

## Resume

From the repository root on this Mac with the dependency cache available, run

```sh
cat AGENTS.md STATUS.md ROADMAP.md LANGUAGE_SPEC.md ARCHITECTURE.md
cat docs/verification/TRUSTED_COMPUTING_BASE.md docs/decisions/*.md docs/language/grammar.ebnf
cat docs/phases/phase-15.md
git status --short
z3 -version
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
/opt/homebrew/opt/llvm@20/bin/llvm-config --version --shared-mode
CARGO_NET_OFFLINE=true ./scripts/check.sh
cargo test --workspace --release --frozen
CARGO_NET_OFFLINE=true ./scripts/check-native.sh
CARGO_NET_OFFLINE=true ./scripts/check-verification.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
./target/debug/verum verify examples/contracts/main.vrm
./target/debug/verum run examples/contracts/main.vrm
./target/debug/verum verify tests/contracts/fail/termination.vrm || test "$?" -eq 1
./target/debug/verum verify examples/verified_arithmetic/main.vrm
./target/debug/verum run examples/verified_arithmetic/main.vrm
./target/debug/verum check tests/verification_fail/positive.vrm || test "$?" -eq 1
./target/debug/verum --version
./scripts/check-certificates.sh
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-indices.sh
./target/debug/verum run examples/indexed/main.vrm
./scripts/check-http.py
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
./target/debug/verum run examples/stdlib/main.vrm
VERUM_INPUT=42 ./target/debug/verum run examples/validated_input/main.vrm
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

Expect `55` for Fibonacci, `7 14` for modules, `42 5` for verified arithmetic and `7 9 42 10 5 55 0` for contracts. The negative checks produce E0401, E0246 and E0306. See the [environment guide](docs/environment.md) for setup on other hosts.

## Pending work

Phase 16 of the [master plan](docs/PROJECT_BRIEF.txt) adds local packages, workspaces, version constraints and locked builds.
