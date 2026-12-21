# Working on Verum

1. At the beginning of each session, read this file, [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), [LANGUAGE_SPEC.md](LANGUAGE_SPEC.md), [ARCHITECTURE.md](ARCHITECTURE.md), the [trust policy](docs/verification/TRUSTED_COMPUTING_BASE.md) and relevant [decisions](docs/decisions/README.md). Consult the [archived brief](docs/PROJECT_BRIEF.txt) for exact phase requirements. Its initial task is historical.
2. Inspect the implementation and `git status --short` before changes. Work inside this Cargo workspace. Preserve unrelated files and user edits. No publishing, pushing, deployment or destructive changes without explicit authorization.
3. Work on one authorized phase at a time. State acceptance criteria and briefly explain the plan before implementation. Split large phases if needed. Record blockers and continue independent work within scope.
4. Use pinned stable Rust and add crates only for working stages. Keep dependencies minimal, lock versions and preserve offline builds. Document decisions before replacing working components. Keep unsafe code isolated, justified and documented with invariants.
5. Expose commands only when functional. Preserve spans and deterministic diagnostics. Keep the parser independent of LLVM, type checking independent of solver APIs, and the proof kernel independent of SMT. Use checked machine arithmetic. Never treat tests as proofs or unproven results as success.
6. Add feature and regression tests. Run the following commands from this directory, or use `./scripts/check.sh` for their locked equivalents.

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

7. Preserve the Phase 1 token snapshot with `./target/debug/verum tokens examples/hello_world/main.vrm`. Keep the lexer independent of parsing. Run `./target/debug/verum ast examples/hello_world/main.vrm` and preserve the parser snapshots. Keep [the EBNF](docs/language/grammar.ebnf) aligned with accepted syntax. Reject recovered trees with diagnostics before further compilation. Run `./target/debug/verum check examples/fibonacci/main.vrm` and preserve `tests/compile_pass` and `tests/compile_fail`. Run `./target/debug/verum mir examples/fibonacci/main.vrm` and `./target/debug/verum run examples/fibonacci/main.vrm`. Preserve the MIR snapshots, the output `55` and the traps under `tests/runtime`. Execution stages must consume checked MIR, enforce dynamic safety checks and agree with the reference interpreter on results, effects and arithmetic traps. For native builds, use [the LLVM setup](docs/environment.md) and run `CARGO_NET_OFFLINE=true ./scripts/check-native.sh`. Preserve the host architecture, independent executables, O0/O2 parity and [runtime ABI](docs/decisions/0007-llvm-aot.md). Preserve v0.2.0 value semantics, the two examples under `examples/values` and `examples/modules`, the negative `tests/phase6` corpus and E0306 in `tests/runtime/bounds.vrm`. Use the [version milestones](ROADMAP.md) when updating Cargo metadata. Run the phase demonstrations, record actual output, fix failures and repeat. Keep README, roadmap, status, changelog, specifications, limitations and trust inventory current. Create `docs/phases/phase-XX.md` with objectives, design decisions, changes, commands, test counts, results, limitations, remaining work and next phase. Leave resume commands even when blocked.
8. Report the phase outcome and wait for the user's instruction before starting the next major phase.
