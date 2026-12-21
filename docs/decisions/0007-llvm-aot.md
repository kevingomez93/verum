# 0007 · Native compilation and runtime ABI v1

Accepted · 2026-12-21

## Context

[ADR 0001](0001-workspace.md) selected shared LLVM 20.1. [ADR 0006](0006-mir-interpreter.md) defines the checked graph used by both execution paths. Native code must preserve operator widths, traps and observable evaluation order.

## Decision

Lower checked MIR directly to LLVM IR, parse it through Inkwell in a fresh context and verify it before and after optimization. Use the host triple, data layout and position-independent object code. Debug uses O0, release uses O2. The host C driver links a separate Rust static runtime. Keep LLVM out of the generated executable.

Name functions by source-order numeric index. Use native integer widths, i1 booleans, a zero i1 for Unit, float and double for binary32 and binary64, and a pointer and i64 length for immutable UTF-8 literals. Intern identical decoded strings once per module. Function calls use the LLVM C calling convention internally. A C main wrapper returns zero after the Verum entry point returns.

Use overflow intrinsics and checked branches for add, subtract, multiply and negation. Guard division and remainder before either instruction. Avoid fast math, no-wrap flags and unvalidated inbounds assumptions. Emit calls to versioned Rust C ABI functions for output and fatal traps.

### Runtime ABI v1

| Symbol | Arguments | Effect |
| --- | --- | --- |
| `vr1_i64`, `vr1_u64` | i64 bits, sign or zero extended as appropriate | Print one decimal integer |
| `vr1_f32`, `vr1_f64` | float, double respectively | Print with Rust primitive Display |
| `vr1_bool` | i32, zero or one | Print a boolean |
| `vr1_bytes` | ptr, i64 length in bytes | Write a decoded literal, including embedded zeroes |
| `vr1_space`, `vr1_newline` | None | Write one ASCII space or LF |
| `vr1_trap` | i32 code, i64 start and i64 end | Flush prior stdout, report E0301 or E0302 on stderr and exit 1 |

All runtime exports use the C ABI with void results. The trap never returns. Names beginning with `vr1_` are reserved for these exports. Write errors reported by Rust produce E0305. The caller of `vr1_bytes` must supply one non-null, initialized, immutable allocation covering the requested slice. Private constant byte arrays include a trailing sentinel even for an empty string. The length excludes the sentinel and fits in `isize` on supported hosts. This invariant justifies the runtime's sole unsafe block.

## Alternatives

A JIT requires an execution engine to launch programs. Direct object emission supports standalone binaries. Using C varargs for formatting would change float rendering and mishandle embedded NUL bytes. Rust formatting follows the reference interpreter.

## Consequences

The compiler needs a compatible shared LLVM installation and a platform linker for builds. Programs use the host stack and operating system libraries. Revisit literal interning when adding constructed strings or linking multiple modules.

## Validation

[Phase 5 results](../phases/phase-05.md) cover LLVM verification, native executable inspection, interpreter comparisons, UTF-8 and NUL bytes, checked operations and link failure recovery.
