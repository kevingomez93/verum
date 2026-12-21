# 0004 · Spanned syntax, Pratt parsing and recovery

Accepted · 2026-12-21

## Context

The first syntax consumer needs a stable tree, useful errors and an explicit record of precedence. Future name resolution and type inference need the original syntax and positions. The lexer already retains spelling through file-relative spans and decodes strings.

## Decision

Use an independent `verum-ast` crate with owned syntax and a deterministic text dump. Keep typed nodes and binding information for later stages. A node stores its original half-open span, and names and operators have spans suitable for precise diagnostics. Preserve grouping, numeric spelling, source order and explicit type annotations. The root includes trailing trivia. Dump child expressions in source order, with the callee first for calls and the left operand first for binary operators.

Use recursive descent for functions, lists, blocks and statements. A Pratt loop handles prefix, postfix and infix expressions. Each binary operator parses the right operand at one higher binding power, giving left association. Calls bind most tightly. Assignment has a bare name target and is only allowed as a statement. Require an explicit binding type when an initializer is absent. See the [grammar](../language/grammar.ebnf).

Stop on lexical errors. Within a function, synchronize at semicolons, recognizable statement starts and closing braces. Preserve the next `fn` for top-level recovery. Skip incomplete constructs and retain recovered nodes for diagnostics. Only emit the CLI tree on an error-free parse. Cap statement depth, expression recursion and expression height at 64 to bound recursive work during parsing, printing and destruction. On excessive nesting, abandon the current function and seek the next declaration.

## Alternatives and consequences

A concrete syntax tree would preserve trivia as nodes but would introduce extra structure for this phase. The source remains available by span. An AST borrowing tokens would tie later passes to the token buffer. Owned names and literal spellings add allocations but allow the token buffer to be released. A single expression recursion limit would miss long left-associated trees. The additional height check also bounds these trees, at the cost of rejecting some large valid expressions.

## Evidence

[Phase 2 results](../phases/phase-02.md) record the snapshots, recovery, nesting and generated cases, debug/release comparisons and in-memory measurements.
