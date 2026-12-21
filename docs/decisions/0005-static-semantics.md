# 0005 · Resolved and typed HIR, flow analysis and arithmetic

Accepted · 2026-12-21

## Context

The parser preserves names and numeric spellings and can recover partial syntax. Phase 3 must identify definitions, make inferred widths concrete and validate reachable control flow before any interpreter or code generator consumes the program. A type annotation cannot establish arithmetic safety for arbitrary inputs.

## Decision

Use a single `verum-types` crate with dedicated resolution, unification, inference, flow and arithmetic modules. The checker accepts a parser result so it can reject recovery errors. It returns a resolved and typed program only when every applicable pass succeeds. The CLI renders diagnostics and controls exit status.

Resolved HIR borrows the spanned AST and adds tables for function signatures, source-order IDs, binding metadata, name uses and call targets. The typed representation adds local types and types for value expressions. This keeps the source structure intact while avoiding another copy of every node. It depends on an immutable single file with distinct expression spans. Introduce separate node IDs when transformations can create overlapping or synthetic nodes.

Collect signatures before checking bodies. Allow files without `main` because functions are independently checkable. Validate its signature when present. Resolve exact UTF-8 spelling. Declarations may shadow enclosing scopes but may not repeat in the same scope. Support one or more non-Unit arguments to `println` to retain the existing multiple-argument control-flow fixture.

Unify integer and float literal variables separately. Default only after considering annotations, operands, assignments, arguments and return types. A plain assignment can initialize an uninitialized immutable binding once. Track definite initialization and possible prior writes separately. Include only continuing paths in joins and reject writes to outer immutable locals that could repeat after a loop back edge.

Use checked `i128` intermediates and explicit bounds for each integer width up to 64 bits. Apply the literal sign as part of the range check, including grouped signed minima. A zero divisor and signed minimum with divisor −1 are errors for both division and remainder. Validate constant subexpressions and require future runtime checks for input-dependent operations.

## Alternatives and consequences

Defaulting numeric literals during parsing would reject later constraints from function calls. Treating every write as initialization would allow repeated immutable assignments. Assuming every loop runs would accept uninitialized reads. Explicit branch-state copies are simple but can become expensive in functions with many live locals and branches. The static checker does not reason about arbitrary predicates.

Separating every semantic module into its own crate would add public interfaces before there are multiple consumers. The current module boundaries allow independent testing and later extraction if needed. A single ordered set of diagnostics is produced per failed check. Invalid resolution blocks dependent analysis, and invalid typing blocks arithmetic validation.

## Evidence

[Phase 3 report](../phases/phase-03.md) includes the compile-pass and compile-fail corpus, cross-profile checks, generated arithmetic comparisons and semantic benchmark. See the [specification](../../LANGUAGE_SPEC.md) for the exact rules.
