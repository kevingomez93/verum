# Phase 02 · Parser and AST

Completed locally on 2026-12-21. [Terminal transcript](phase-02-terminal.txt) · [Grammar](../language/grammar.ebnf) · [Architecture decision](../decisions/0004-parser.md)

## Objective and acceptance

Parse the Phase 1 token stream with recursive descent and Pratt expression parsing. Preserve source spans, recover from syntax errors, publish the initial grammar and compare valid and invalid programs against snapshots. Require a real Hello World AST from the CLI while preserving the token dump. Stop before name resolution and type checking.

## Delivered behavior

- `verum ast <FILE>` reads one UTF-8 file, lexes it, parses it and renders the tree on stdout only on success. The CLI rejects invalid usage with status 2. File, lexical and syntax failures return status 1.
- The AST includes functions, typed parameters, optional result types, blocks, bindings with optional mutability, assignments, expression statements, returns, conditionals, loops, calls, literals, grouping, unary and binary operations. Nodes preserve byte spans. Binary operators associate left. Calls bind more tightly than unary operations.
- The parser stops on lexical errors. After a syntax error it can resume at a statement boundary or later function. The library exposes recovered nodes and diagnostics separately. The CLI prints up to 20 errors without exposing partial output.
- The grammar allows trailing commas and typed declarations without initializers. Assignment targets are names. Conditions and ordinary blocks use braces. The [language specification](../../LANGUAGE_SPEC.md) records the implemented choices.

## Files added and modified

| Paths | Work |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Registered two local workspace members. External dependencies unchanged. |
| `crates/verum-ast/{Cargo.toml,src/lib.rs,src/dump.rs}` | Defined the owned tree and deterministic display. |
| `crates/verum-parser/{Cargo.toml,src/lib.rs,src/statement.rs,src/expression.rs}` | Implemented parser interface, cursor, declarations, statements, expressions and recovery. |
| `crates/verum-parser/tests/parser.rs`, `tests/fixtures/{control,invalid}.vrm` and `tests/snapshots/{hello.ast,control.ast,fibonacci.ast,invalid.txt}` in that crate | Added fixtures, positive and negative snapshots, generated and targeted tests. |
| `crates/verum-parser/benches/parser.rs`, `examples/fibonacci/main.vrm` | Added isolated Criterion benchmarks and a recursive program to parse. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs}` | Added `ast`, shared the file and diagnostic paths and extended process tests. |
| `crates/verum-diagnostics/src/lib.rs` | Corrected final newline rendering and added a regression test. |
| `AGENTS.md`, `README.md`, `STATUS.md`, `ROADMAP.md`, `CHANGELOG.md`, `LANGUAGE_SPEC.md`, `ARCHITECTURE.md`, `KNOWN_LIMITATIONS.md` | Updated behavior, workflow, limitations and handoff. |
| `docs/language/grammar.ebnf`, `docs/decisions/{README,0004-parser}.md`, `docs/environment.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md`, `docs/phases/phase-02.md` and `docs/phases/phase-02-terminal.txt` | Published grammar, decisions, setup, trust boundaries and evidence. |

## Tests and results

Before editing, `CARGO_NET_OFFLINE=true ./scripts/check.sh` passed the previous 26 tests, and version, help and token output worked. The final Hello World token output matched that saved baseline byte for byte.

| Checks performed | Outcome |
| --- | --- |
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings. |
| `cargo build --workspace`, `cargo test --workspace` | Built successfully. 47 passed, 0 failed, 0 ignored. |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Passed the locked workspace checks offline. |
| `cargo build --workspace --release --frozen`, `cargo test --workspace --release --frozen` | Built successfully. 47 passed, 0 failed, 0 ignored. |
| `./target/debug/verum ast examples/hello_world/main.vrm` | Exit 0. [Seven-line tree](../../crates/verum-parser/tests/snapshots/hello.ast) with a call to println and the decoded string. |
| `./target/debug/verum ast examples/fibonacci/main.vrm` | Exit 0. [Two functions and nested calls](../../crates/verum-parser/tests/snapshots/fibonacci.ast). |
| `./target/debug/verum ast crates/verum-parser/tests/fixtures/invalid.vrm` | Exit 1. Five errors, empty stdout. The [library snapshot](../../crates/verum-parser/tests/snapshots/invalid.txt) retains a later binding and function. |
| `cmp` across debug and release output | Identical ASTs and token streams for Hello World, Fibonacci, the parser control fixture and the lexer mixed fixture. Invalid syntax diagnostics also matched. |

The 47 tests comprise one CLI definition test, 13 process tests, three diagnostic tests, 14 lexer tests and 16 parser tests. Coverage includes operator grouping, assignment forms, UTF-8 spans, every UTF-8 prefix of the control fixture, 4,096 generated token sequences and inputs with 10,000 repeated delimiters, operators or control constructs.

During manual testing, a missing brace after a trailing newline pointed to the previous line. A display-only space now anchors the final empty line without changing source spans. The regression test checks LF, CRLF, CR and U+2028. A missing statement terminator points at the insertion position after the prior token.

## Parser benchmark

Run `cargo bench --frozen -p verum-parser --bench parser -- --measurement-time 10` from the workspace. The default five-second target was too short for Criterion's planned large-input sampling. The reported run used a ten-second target, three seconds of warmup and 100 samples per workload on an Apple M2 Pro, macOS arm64, Rust 1.93.0 and the optimized Cargo bench profile.

| Pre-tokenized input | Tokens excluding EOF | Estimated time per parse | Million tokens/s |
| --- | ---: | ---: | ---: |
| Hello World | 11 | 307.92 ns | 35.723 |
| Fibonacci source repeated 1,024 times | 50,176 | 1.5383 ms | 32.618 |

The benchmark constructs and drops ASTs. It excludes lexing, file access, CLI startup and formatting. Repeating declarations is a synthetic syntax workload. The measurements provide no evidence about runtime performance or whole-program compilation. The [transcript](phase-02-terminal.txt) contains the measurement intervals.

## Limitations and next phase

The parser limits expression height, expression recursion and statement nesting to 64. Recovery can skip damaged syntax. Only macOS arm64 was tested. These examples were parsed, with no execution, type checking or proof checking. Phase 3 covers semantic analysis and the type system after user approval.
