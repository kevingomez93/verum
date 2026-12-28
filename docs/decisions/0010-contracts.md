# 0010 · Inductive contracts, modular calls and proof erasure

Accepted · 2026-12-28

## Context

[ADR 0009](0009-refinements.md) established the checked MIR and exact arithmetic model. Its inlining strategy repeated work and rejected cycles. Phase 8 needs proofs over arbitrary iteration counts, modular use of postconditions and a separation between executable values and proof terms.

## Decision

Retain symbolic execution and quantifier-free bit-vectors. Attach lexical proof checkpoints to MIR positions during verification lowering. Preserve immutable ghost terms separately from executable slots. Capture the function-entry scalar environment and a new snapshot before each annotated loop.

Prove invariants on entry. Replace initialized bindings that the loop may write with fresh values of their types, including their refinements. Assume the invariants on this arbitrary state. Evaluate the test and keep its false branch for the continuation. The true branch must have a nonnegative integer measure. Every back edge must reestablish all invariants and strictly lower the measure. Return paths prove the function contract directly.

Check every function independently. A call proves the input conditions before consuming an explicit postcondition on a fresh result. Calls without postconditions retain the earlier inline strategy. Reject mutual recursion. Direct recursive calls must have a nonnegative, strictly smaller measure before using the summary. The argument relies on value semantics, immutable parameters and the absence of writable shared state.

Check purity against resolved calls, including discarded branches. Restrict logical helper expansion to the total expression fragment. Lemmas can use earlier lemmas only. Prove argument representability and preconditions. Erase proof functions and metadata, remap executable call targets and reject surviving references to erased functions. All generated obligations must succeed before the CLI releases an executable artifact.

## Alternatives and consequences

Bounded unrolling covers only a finite prefix. General recursive axioms risk circular justification. The inductive rules require user-supplied invariants, contracts and ranks. An abstract counterexample may expose missing information in a summary or invariant. The trusted code now includes write tracking, snapshots, induction, call graph analysis and erasure. Retain runtime safety checks and revisit these rules before adding references or shared mutation.

## Validation

The [Phase 8 report](../phases/phase-08.md) records positive and negative proofs, SMT replay, effect preservation and interpreter/native parity. See the [trust inventory](../verification/TRUSTED_COMPUTING_BASE.md).
