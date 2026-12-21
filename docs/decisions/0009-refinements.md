# 0009 · Loop-free MIR verification with bit-vectors and Z3

Accepted · 2026-12-21

## Context

Phase 7 needs automatic scalar refinement checks, preconditions, postconditions and machine safety checks. The [stage boundaries](0002-stage-boundaries.md) require solver-independent conditions. The [MIR](0006-mir-interpreter.md) already represents branch decisions, evaluation order, temporary slots and checked arithmetic. Typed HIR retains declared predicates and binding identities.

## Decision

Keep the static checker independent of Z3. Resolve root aliases to primitive representations while recording their declarations and local bindings. Verify whole compilation units whenever they contain annotations. Explicit Verified and Strict requests both require all supported safety checks. This conservative scope avoids trusting an unchecked caller or importing an unverified summary.

Use acyclic symbolic execution of the same MIR graph that can subsequently run. Check each function on its declared domain and inline calls with the actual arguments, proving the input conditions first. A guard is the conjunction of the root domain, branch decisions and previously required checks on a path. Every earlier obligation must succeed. Check entry requirements for `main` without assumptions. Reject cyclic graphs, recursive calls and unsupported reasoning before producing any output.

Build a separate typed term graph with boolean and finite bit-vector sorts, source-mapped obligations and witness terms. Widen machine operands by one bit for sums and differences and double the width for products. Check projection and re-extension for equality. Guard both signed division failure cases, including remainder. For predicates, reserve a sign bit for unsigned values and widen each intermediate enough to represent the exact mathematical answer. Use pointwise selection for flat arrays.

The `Solver` interface accepts a condition group and a goal. The Z3 adapter runs a local process for each query, with a solver timeout and a wall-clock watchdog. A satisfiable query may trigger a second run for selected model values using the remaining budget. Only unsat from a successful, well-formed response discharges a goal. Export is separate and deterministic. Source identifiers never become SMT code.

## Alternatives and consequences

Unbounded integer machine operations can conceal overflow. Per-path AST interpretation would duplicate control-flow lowering. Direct solver bindings would couple the build to an additional native ABI. Modular summaries require explicit treatment of effects, recursion and termination and remain Phase 8 work.

Inlining can grow exponentially. Explicit analysis limits reject large programs. Conditional proofs can be vacuous on empty domains. The compiler keeps runtime guards, including in optimized builds. A trusted solver answer provides no independently checkable certificate or source-to-binary correctness proof.

## Validation

See the [phase report](../phases/phase-07.md), [cross-stage tests](../../crates/verum-cli/tests/verification.rs) and [replay script](../../scripts/check-verification.sh) for negative models, solver failures, bound checks, interpreter comparisons and native runs.
