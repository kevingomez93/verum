# 0016 Closed natural indices

Choose a closed index language with structural evaluation instead of general type-level Verum execution. Keep all index arithmetic independent of SMT. Normalize before comparing types. Reuse arrays for indexed vectors and matrices, and check literal Fin inhabitants and explicit reflexivity witnesses against expected types. Preserve runtime bounds checks. Keep symbolic natural binders outside the initial trust boundary.

Accepted 2026-12-28. Closed u32 normal forms keep evaluation decidable, eliminate solver dependence and preserve existing array semantics. Generic elements remain possible. Adding symbolic binders would require explicit substitution and a larger definitional equality procedure. [Phase 14](../phases/phase-14.md) includes negative checks and the model audit.
