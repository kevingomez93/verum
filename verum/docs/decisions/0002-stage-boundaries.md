# 0002 · Compiler stages and assurance boundaries

Accepted · 2026-12-21

## Context

Diagnostics, formal reasoning and code generation need consistent source and arithmetic semantics. An LLVM-only representation loses important source context. Passing solver expressions through type inference would make obligations difficult to test independently.

## Decision

Use file-relative UTF-8 byte spans through all stages. Keep AST, resolved HIR, typed HIR and MIR separate. Derive backend-independent verification conditions from typed code. Isolate solver translation and independent certificate checking. Interpret MIR as a testing oracle before implementing LLVM lowering. Keep the runtime behind an explicit ABI.

## Consequences and validation

Each representation adds lowering and source-mapping work. Test boundaries with small fixtures and preserve diagnostic origins through lowering. Compare interpreter and native results including traps. Record the assumptions behind every verification claim. These are architecture constraints for future work. Phase 0 supplies no evidence of compiler correctness.
