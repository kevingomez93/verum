# 0019 Editor tools

Accepted 2026-12-28.

## Context

Editing requires diagnostics and navigation over source snapshots, including
unsaved files. The compiler already owns spans, types and resolved binding IDs.

## Decision

Implement a stdio language server in the CLI using LSP JSON-RPC framing.
Reuse parsing, resolution, type checking and the existing verification policy.
Keep editor state outside the compiler. Resolve local package graphs without
writing lockfiles and overlay open documents on sibling module sources.

Use resolved IDs for navigation and references. Restrict renames to a single
document, reject untracked occurrences and recheck name resolution after edits.
The formatter changes whitespace around tokens and indentation, preserves
comments and literal spelling, and checks that the token stream is unchanged.

Provide a dependency-free VS Code client and TextMate grammar. The client
renders solver counterexamples as a table with escaped text and no scripts.

## Alternatives and consequences

A separate compiler frontend would duplicate language rules. A shared driver
crate may become useful as more tools need the same API. The current CLI
boundary keeps the editor integration small. A third-party language client
would cover more protocol features at the cost of a dependency and packaging
step. The client implements only the advertised features.

Editor results are advisory. Verification remains mandatory on compiler
execution paths. [Phase 17](../phases/phase-17.md) records the checks.
