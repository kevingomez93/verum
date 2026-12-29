# Phase 16 · Local packages

2026-12-28 · v1.0.0-alpha.1

## Objectives and design

Implement local project creation, dependency resolution, version constraints,
content locks, workspace commands and reusable build outputs. [ADR 0018](../decisions/0018-packages.md)
defines the package graph and cache boundary.

The CLI reads TOML manifests and resolves local libraries using semver.
It rejects cycles, conflicting package locations and incompatible versions.
The module loader compiles the resolved source graph with the application.
A lock records source and manifest fingerprints. Library builds emit
relocatable objects with compiler private symbols.

## Reproduce

```sh
export CARGO_NET_OFFLINE=true
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-http.py
./scripts/check-verification.sh
./scripts/check-certificates.sh
./scripts/check-packages.sh
export LEAN="$PWD/target/lean419/bin/lean"
./scripts/check-gc-model.sh
./scripts/check-indices.sh
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
```

The package demonstration uses a temporary copy of the example workspace.
It builds and tests the application, observes a cache hit and prints `42`.
It changes the library, checks that the stale lock fails, updates the lock
and confirms a fresh build followed by a cache hit.

## Evidence

Four integration tests cover creation and initialization, transitive imports,
version rejection, cycles, lock drift, cache invalidation and workspace
application and library builds. Library tests can import their own package. A failing test program propagates failure to
the workspace command.

## Limits and next phase

The resolver supports local paths and one location per package name. Remote
distribution and public native library linking remain future work. Cache
hits still perform checking, verification and object emission. Cache records
assume a trusted local project. Phase 17 covers formatting and editor tools.

## Validation results

The final offline run passed 173 tests in each Cargo profile on macOS ARM64,
with formatting, Clippy and workspace builds. Native parity, HTTP requests,
SMT replay, certificate replay, both Lean audits and GC stress examples
passed. The package demonstration printed `42`, rejected a stale lock with
E0601 and reported cache hits. The local package tests were repeated after
adding support for importing the package library from its own tests.
