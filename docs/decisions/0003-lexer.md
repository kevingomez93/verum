# 0003 · Lexical rules, source identity and recovery

Accepted · 2026-12-21

## Context

The first source-consuming command needs the exact spelling of numeric literals, precise UTF-8 positions and useful output on malformed input. The future parser needs tokens without depending on terminal rendering or file access.

## Decision

Use a custom forward-only Rust scanner. Give each immutable source snapshot a driver-assigned ID. Validate half-open byte ranges with the source before constructing a span. The span identifies the raw text of each token. Decode strings during scanning and leave numeric values in source form until the expected type is available. Keep unary signs separate. Recognize Unicode XID identifiers with pinned `unicode-ident` tables, preserving the original spelling. See the [lexical specification](../../LANGUAGE_SPEC.md) for the exact rules.

Skip whitespace and comments, count nested block comments iteratively and return one EOF even after recovery. Return structured diagnostics alongside recovered tokens. Render using Ariadne in byte-index mode at the CLI boundary. A failed command shows diagnostics only and exits 1. Never treat a recovered token stream as successful input to executable generation.

## Alternatives and consequences

A generated lexer would still need custom code for nested comments, escape decoding and recovery. The custom scanner makes those transitions explicit and requires direct tests for progress and longest operator matching. Converting every integer to a fixed width while lexing would lose information needed for signed minima and contextual typing. Skipping trivia simplifies consumers. A future formatter can use source gaps or add a trivia API.

## Evidence

[Phase 1 tests and measurements](../phases/phase-01.md) cover UTF-8 span validation, CRLF diagnostics, malformed input, deep nesting, large numbers, generated streams, CLI behavior and debug/release parity.
