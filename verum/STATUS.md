# Project status · 2026-12-21

**Current milestone** — v0.2.0 complete, awaiting authorization for Phase 7.  
**Last completed phase** — [06 · Advanced language features](docs/phases/phase-06.md).

## Working features

- All ten Rust workspace packages and the CLI report 0.2.0. The first native AOT compiler remains the v0.1.0 milestone. See [version milestones](ROADMAP.md).
- `tokens`, `ast`, `check`, `mir`, `run`, `emit-llvm` and `build` remain functional. `build --release` selects LLVM O2. Debug selects O0.
- Structs, enums, generic data and functions, specialization, exhaustive matching, `Option`, `Result`, fixed arrays, checked nested updates and inline and file modules work in both execution paths. See [ADR 0008](docs/decisions/0008-value-types.md).
- 126 tests passed in each Cargo profile on macOS ARM64. Five successful examples and three runtime traps matched the interpreter in both Verum profiles. [Terminal transcript](docs/phases/phase-06-terminal.txt)

## Broken features and blockers

No known failing tests or Phase 6 blockers. Aggregate layouts must be finite. Generic type parameters are unconstrained. Matching covers booleans and flat variants. Modules are one level deep. The compiler needs shared LLVM 20.1 and linking needs `cc`. Linux, formal verification and managed storage remain pending. See [known limitations](KNOWN_LIMITATIONS.md).

## Resume

From the parent checkout on this Mac with the dependency cache available, run

```sh
cd verum
cat AGENTS.md STATUS.md ROADMAP.md LANGUAGE_SPEC.md ARCHITECTURE.md
cat docs/verification/TRUSTED_COMPUTING_BASE.md docs/decisions/*.md docs/language/grammar.ebnf
cat docs/phases/phase-06.md
git status --short
/opt/homebrew/opt/llvm@20/bin/llvm-config --version --shared-mode
CARGO_NET_OFFLINE=true ./scripts/check.sh
cargo test --workspace --release --frozen
CARGO_NET_OFFLINE=true ./scripts/check-native.sh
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

Skip `cd verum` inside the workspace. Expect `55` for Fibonacci and `7 14` for modules. The negative checks produce E0246 and E0306. See the [environment guide](docs/environment.md) for setup on other hosts.

## Pending work

Wait for user authorization. The next version milestone is v0.3.0, automatic verification with Z3. Resume at Phase 7 of the [master plan](docs/PROJECT_BRIEF.txt). Read the [trust policy](docs/verification/TRUSTED_COMPUTING_BASE.md), restate acceptance criteria and recheck local solver compatibility. The recommended first implementation step is a solver-independent verification condition representation preserving source spans and machine arithmetic bounds. Phase 7 has not started.
