# 0001 · Incremental workspace and dependency pins

Accepted · 2026-12-21

## Context

The parent repository is empty. The host already has stable Rust 1.94.0 and an exact 1.93.0 installation with formatting and lint tools. The first deliverable needs only argument handling.

## Decision

Use one virtual Cargo workspace with resolver 3, edition 2024 and a single `verum-cli` member producing `verum`. Select Rust 1.93.0 through rustup's directory-local toolchain file. Centralize metadata, dependency versions and lints. Pin Clap 4.5.54 with a minimal feature set, and retain `Cargo.lock`. Forbid unsafe code in this crate. Reassess that lint at explicit FFI boundaries.

For the later backend, select Inkwell 0.8.0, llvm-sys 201.1.2 and shared LLVM 20.1.7. Select Z3 4.15.1 as an SMT-LIB 2 subprocess. Keep these tools out of the active Cargo graph until needed. Pin Lean when the formal project starts.

## Alternatives and consequences

A floating stable channel would vary across machines. Creating every crate now would add empty interfaces with no tests or consumers. Linking LLVM into the CLI now would impose an unnecessary native dependency. The selected approach allows offline checks after fetching four locked packages. It requires explicit review when updating pins.

## Evidence

The [environment report](../environment.md) records the local toolchain, dynamic linking probe and solver check. Revalidate on each target before enabling backend or verification features.
