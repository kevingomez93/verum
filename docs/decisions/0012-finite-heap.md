# 0012 · Finite heap and inductive reachability

Accepted · 2026-12-28

## Context and decision

[ADR 0011](0011-managed-heap.md) uses a mutable worklist and a slot table. To state correctness independently of the implementation, [Collector.lean](../../proofs/gc/Collector.lean) uses finite addresses, optional immutable objects, lists of outgoing edges and a fixed root predicate. A valid heap has allocated roots and no dangling edges. Allocation at an empty address preserves all other cells. Well-formed allocations additionally need valid outgoing edges.

Reachability is inductive. A marking round unions the current marks with successors of marked nodes. Each nonstationary round strictly reduces the count of unmarked addresses. Structural recursion on the address count therefore reaches a fixed point, and induction on discovered edges establishes exactness. Sweep is a total pointwise operation materialized by a finite list traversal. Repeating collection yields the same heap.

## Alternatives and refinement path

Defining marks as reachability would bypass algorithm correctness. Direct modeling of machine pointers would obscure the graph argument. The bounded reference traversal trades performance for a simple proof. It can recompute subgraphs and should be used only on small executable samples.

1. Relate occupied slot i to abstract address i and handle i+1. Treat zero as no edge. Establish a bijection on live objects and show the descriptor enumerates exactly their edges. Prove validity is preserved by checked linking, fresh allocation and slot reuse.
2. Relate the shadow stack to the abstract root set at every safepoint. Prove a simulation for argument evaluation, suspended calls, returns and early exits, including the no-collection return handoff.
3. Model the Rust worklist with marked, pending and scanned sets. Prove sound discovery, closure when pending is empty and a decreasing count of unscanned addresses. Relate the resulting fixed point to exactMark. Show sweeping a slot agrees with the pointwise definition and that accounting and free-list invariants survive.
4. Compare small traces against an executable Lean oracle. Explore extraction of a verified worklist with explicit bounds and a narrow allocator interface. Extraction would still trust the compiler, allocation and ABI. A Rust simulation or verified extraction and separate code-generation evidence remain future work.

## Consequences and validation

Lean 4.19.0 checks the [seven properties](../phases/phase-10.md), fresh allocation and three small computations. This verifies the model and its abstract algorithm. The Rust heap and LLVM root integration remain unverified.
