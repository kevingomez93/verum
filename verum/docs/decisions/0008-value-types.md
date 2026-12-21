# 0008 · Value types, modules and specialization

Accepted · 2026-12-21

## Context

[ADR 0007](0007-llvm-aot.md) uses a single LLVM module with typed slots. Advanced values must work in both engines without requiring a garbage collector or aliasing rules.

## Decision

Use named, acyclic, by-value structs and tagged enums, and fixed-size arrays. Store fields in declaration order. Reserve one i32 tag and separate payload fields per variant. Keep arrays inline and check dynamic indices. Copies include nested values. String literals remain immutable. Mutation requires an initialized mutable root. No source references or managed heap objects are introduced.

Type-check generic bodies with abstract type parameters, then specialize the reachable call graph by function and concrete type arguments. Keep source spans on the shared syntax. Resolve module names before specialization. Link all declarations into one graph and one LLVM module.

### Layout and identity

An aggregate type ID identifies a declaration and its type argument IDs, or an array length and element type. Reject recursive containment and bound layout expansion before lowering. The interpreter copies nested vectors of values and never exposes host addresses. LLVM uses named, unpacked structs with target ABI padding. Arrays use one inline array field. Enum payload slots follow the i32 tag in declaration order. Inactive fields are unobservable. The compiler extracts only the arm selected by the tag. A dynamic index receives an unsigned comparison against the length before forming an element address, which also rejects negative i32 values. Nested updates read the path once and write copies back outward.

A generic function body has one source identity. Per-instance substitution and call tables preserve spans even when the function appears at several types. Explicit and inferred calls share a cache keyed by definition and arguments. The compiler emits only concrete reachable layouts.

Module items are qualified at resolution. Root file ID 0 and distinct positive sibling IDs preserve byte ranges in separate snapshots. Inline modules share the root snapshot. The CLI and interpreter render paths. Native traps in sibling files use the additive C ABI export `vr1_file_trap(i32 code, i32 file, i64 start, i64 end)` and identify the file by its one-based load ordinal. Existing root traps retain `vr1_trap`.

## Alternatives and consequences

Boxing recursive types requires heap ownership rules. A union payload would require layout and alignment decisions outside the current type system. Separate payload slots consume more space but allow ordinary typed projections. Monomorphization can increase code size and needs a finite expansion limit.

## Validation

[Phase 6 results](../phases/phase-06.md) cover generic code reuse, match coverage, separate file diagnostics, nested copies, negative indices, trap ordering and O0/O2 comparisons.
