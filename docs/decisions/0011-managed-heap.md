# 0011 · Precise single-mutator collector

Accepted · 2026-12-28

## Context and decision

[ABI v1](0007-llvm-aot.md) needs allocation points that preserve managed values in suspended callers and nested argument expressions. The first managed type is an opaque node with an i64 payload and one optional strong edge. A descriptor lists word 1 alone. The collector never interprets the payload as an address. One-based handles index individually allocated cells. Empty roots and edges use zero internally.

The interpreter owns a heap per run. Native code uses a thread-local heap on the one mutator. The extended C ABI on 64-bit hosts consists of vr1_gc_enter(slot_count) returning a base, vr1_gc_root(base + slot, handle), vr1_gc_leave(base) and vr1_gc_op(opcode, a, b) returning i64. The operation code is i32, all other ABI words are 64 bits. The opcode order is the MANAGED table in verum-types. Generated code reserves a zeroed shadow frame, publishes managed parameters and every managed destination, and pops before each return. No managed safepoint intervenes between popping and publishing a return. Only allocation and explicit collection are safepoints. This protocol trusts the compiler and excludes foreign handle injection.

## Alternatives and consequences

Conservative stack scans could confuse integers with references. Moving cells would require a relocation protocol. Slot roots are type precise but may retain dead values until overwritten or the frame exits. Aggregate storage is rejected until composite pointer maps exist. A synchronous iterative worklist marks once per object before sweeping all slots. The collector reserves scratch space first. Its live threshold starts at 256 and becomes max(256, twice the survivor count). Heap limits count objects. Statistics count cell bytes and exclude table and allocator overhead.

## Validation

See the [Phase 9 report](../phases/phase-09.md) for cycles, address stability, recursive and temporary roots, stress, exhaustion and memory diagnostics. These are tests. The Rust implementation and LLVM rooting protocol remain trusted.
