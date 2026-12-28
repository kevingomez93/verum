# 0013 Standard library and external input

Use an embedded Verum module for bounded generic collections and Result wrappers. A sibling std.vrm still takes precedence. Keep generic key operations restricted to integer, Bool and String specializations. Compare strings by UTF-8 bytes, including embedded zeros.

Build the embedded static archive using Cargo in a private target directory to link the same locked JSON parser as the interpreter. Native dynamic strings initially lived in a thread-local intern pool until program exit. [ADR 0015](0015-http.md) revises the lifetime. The runtime returns primitive values and a thread-local error message for immediate inspection. High-level wrappers capture that message before any other fallible call. Treat each external scalar result as a fresh arbitrary input in verification. Require a runtime guard before refinement. Parsing and I/O themselves remain trusted runtime operations.

Accepted 2026-12-28. The previous direct rustc build could not resolve the JSON dependency. A custom parser would add another trusted implementation. Embedded Verum source reuses specialization and avoids opaque untyped collection handles at the cost of fixed capacity. [Phase 11](../phases/phase-11.md) records validation.
