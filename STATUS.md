# Project status

**Current milestone** — v1.0.0 stable. Phases 0–19 are implemented.

**Last completed phase** — [19 · Reference applications](docs/phases/phase-19.md).

## Working features

- Native AOT compilation, reference interpretation, value types, modules,
  local packages and editor tools.
- Scalar verification with Z3, contracts, inductive loops and recursion
  measures. Required unproven obligations reject compilation.
- Managed heap, standard library, scoped async operations and HTTP.
- Closed indices and experimental VProof replay.
- [Performance measurements](docs/phases/phase-18.md) and five reference
  applications, including a PostgreSQL CRUD service.

## Guarantees and limitations

The [release assurance review](docs/verification/RELEASE_ASSURANCE.md)
defines the stable compatibility surface and conditional guarantees.
The compiler, runtime and external I/O are not formally verified end to end.
The tested host is macOS ARM64. See [known limitations](KNOWN_LIMITATIONS.md).

## Release checks

From the repository root, with the pinned Rust toolchain, LLVM 20.1, Z3,
Lean 4.19, Node and PostgreSQL 14+ server tools on PATH, run as a non-root user

```sh
cat AGENTS.md ROADMAP.md LANGUAGE_SPEC.md ARCHITECTURE.md
cat docs/verification/RELEASE_ASSURANCE.md docs/verification/TRUSTED_COMPUTING_BASE.md
export LEAN="$PWD/target/lean419/bin/lean"
./scripts/check-release.sh
./scripts/bench-phase18.py --output target/phase18-results.json
cargo build --release --locked -p verum-cli
./scripts/package-release.sh
./target/debug/verum --version
```

## Next work

Improve incremental frontend compilation, persistent database connections,
durable scheduling and implementation refinement proofs. Any future breaking
change to the documented 1.x surface requires a major version.
