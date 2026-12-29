# 0018 Local package graphs

Accepted 2026-12-28.

## Decision

Use TOML manifests, semver requirements and SHA-256 content fingerprints.
Resolve local libraries into the existing module namespace so the compiler
checks their source with the application. Load the full resolved graph and
reject cycles, conflicting locations and incompatible versions. Record the
version, manifest digest and library digest in a deterministic lockfile.
Workspaces list member directories explicitly.

Cache the linked output or library object using the compiler, system linker
version and emitted object digests. Check the output digest on a cache hit.
The frontend, verification and object generation still run. Library builds
produce a relocatable object with compiler private symbols. Applications
compile dependencies from source with their own compilation unit.

## Alternatives and consequences

A separate package compiler ABI and registry resolver would allow independent
linking and remote distribution. They require a stable symbol and distribution
protocol. Source modules preserve the current specialization model and work
offline. Cache records are local build artifacts for trusted projects and
provide no authentication.

[Phase 16](../phases/phase-16.md) records the package and workspace checks.
