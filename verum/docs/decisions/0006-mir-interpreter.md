# 0006 · Typed control flow and reference execution

**Accepted · 2026-12-21**

## Context

[Phase 3](0005-static-semantics.md) resolves calls and variable uses, infers widths and checks initialization and constant arithmetic. Phase 4 must execute dynamic expressions and provide an oracle for the future native backend. Both paths need consistent evaluation order, short-circuit effects and source-level trap locations.

## Decision

- Lower a successful, unchanged `TypedProgram` into an owned graph. Keep source-order functions with parameter slots first, per-frame typed slots for bindings and temporaries, and source spans on instructions and terminators. Retain each lowered binding's `LocalId`. A call refers to the resolved function index or `println`.
- End every block with a jump, boolean branch or return. Build joins only for continuing paths. Select literal branches using the checker's flow rules. Lower short-circuit expressions to branches writing a shared boolean slot. Preserve left-to-right operand and argument order.
- Treat integer operations as checked instructions, including compound assignments. Store values in `i128`, use each slot's machine width for operations and represent a signed-minimum literal with its sign already applied. Use Rust checked primitive operations independently of the checker's wider constant evaluator. Report overflow, zero divisors and both signed-minimum cases at the operator.
- Evaluate floats at their inferred binary32 or binary64 width. Use primitive comparisons and formatting. Keep decoded strings immutable and share their contents. `println` writes space-separated values and LF to a caller-supplied writer.
- Interpret iteratively with an explicit stack. Start at parameterless `main` and cap active frames at 4,096, including the entry frame. A caller may bound total executed instructions and terminators. Halt at the first trap, retaining output already written. The [specification](../../LANGUAGE_SPEC.md) defines observable behavior and diagnostics.

## Alternatives

Walking the AST would duplicate control-flow semantics when lowering for native code. A stack bytecode would require reconstructing typed values and control-flow edges for the backend. Static single assignment would introduce phi nodes and a separate construction algorithm before optimization needs justify it. Recursive dispatch on the host stack would make deep calls dependent on host stack size.

## Consequences

The interpreter runs without a live AST or parser and exposes deterministic graph dumps. Slots cost memory proportional to all locals and temporaries in active functions. The graph assumes valid checker output. No external MIR parser or verifier exists. A future native backend must guard integer operations before invalid results can propagate. Both execution paths will share lowering, so matching output alone cannot establish correct translation from source. The step limit bounds dispatch work only.

## Validation

[Phase 4 results](../phases/phase-04.md) cover snapshots, graph structure, nested control flow, parameter and shadowed binding identity, short-circuit effects, recursion, depth and step guards, output errors, float precision and integer boundaries. Debug and release agreed on the tested CLI corpus.
