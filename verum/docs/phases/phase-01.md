# Phase 01 · Lexer

Completed locally on 2026-12-21. [Captured terminal output](phase-01-terminal.txt) · [Lexical rules](../../LANGUAGE_SPEC.md) · [Decision 0003](../decisions/0003-lexer.md)

## Objective and acceptance

Implement the initial token stream, source spans and diagnostics. Require correct output from `verum tokens examples/hello_world/main.vrm`, passing tests for valid and malformed inputs and continued support for Phase 0. Stop before parsing.

## Implementation

The custom Rust lexer accepts a UTF-8 source snapshot and returns ordered tokens and errors. Its cursor advances by Unicode scalar values and records UTF-8 byte ranges. It handles identifiers, keywords, boolean and numeric literals, escaped strings, operators, punctuation, line comments and nested block comments. The original spelling remains available by span. Numeric types and bounds are deliberately unresolved. EOF is present exactly once.

Ariadne renders errors with one-based scalar columns, a snippet and correction guidance. The CLI suppresses partial output after any lexical error. It renders up to 20 errors, reports further errors by count and exits 1. Missing files and invalid UTF-8 also exit 1. Clap usage errors exit 2. The existing help test now expects `tokens` and the unsupported-command test still rejects `ast`, `build` and `verify`.

## Changed files

| Paths | Changes |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Two new members, pinned dependencies and lockfile. |
| `crates/verum-diagnostics/{Cargo.toml,src/lib.rs}` | Added source identity, checked spans, diagnostics, rendering and unit tests. |
| `crates/verum-lexer/Cargo.toml`, `src/{lib,literal,token}.rs` within that crate | Added the scanner, keyword and token definitions, literal recognition and recovery. |
| `crates/verum-lexer/tests/lexer.rs`, `tests/fixtures/{mixed,invalid}.vrm` and `benches/lexer.rs` within that crate | Added lexer tests, fixtures and reproducible Criterion workloads. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs}` and `examples/hello_world/main.vrm` | Added the tokens command, CLI regression cases and sample input. |
| `README.md`, `STATUS.md`, `ROADMAP.md`, `AGENTS.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, `LANGUAGE_SPEC.md`, `KNOWN_LIMITATIONS.md` | Updated scope, development workflow, rules and handoff. |
| `docs/environment.md`, `docs/decisions/{README,0003-lexer}.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md`, `docs/phases/phase-01.md` and `docs/phases/phase-01-terminal.txt` | Documented dependencies, decisions and evidence. |

## Validation

Before editing, `./scripts/check.sh` passed all five Phase 0 tests. Help and version ran successfully. During development, an early bench build encountered a missing entry point while the harness was incomplete. Adding the Criterion benchmark entry point resolved it. No tests remain failing.

| Commands executed from the workspace | Result |
| --- | --- |
| `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` | Passed. |
| `cargo build --workspace` and `cargo test --workspace` | Built successfully. 26 passed, 0 failed, 0 ignored. |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Formatting, locked Clippy, all 26 tests and build passed offline. |
| `cargo build --workspace --release --frozen` and `cargo test --workspace --release --frozen` | Passed. 26 passed, 0 failed, 0 ignored. |
| `./target/debug/verum --version`, `--help` and `tokens examples/hello_world/main.vrm` | Version 0.1.0, updated command help and 12 output rows. The final row was `44..44  Eof`. |
| `./target/debug/verum tokens crates/verum-lexer/tests/fixtures/invalid.vrm` | Expected exit 1. Four ordered diagnostics at 2:13, 3:17, 4:5 and 5:5. Empty stdout. |
| `cmp` on debug and release token dumps | Byte-identical results for Hello World and `mixed.vrm`. |
| `file target/release/verum` | Mach-O 64-bit executable arm64. |

The 26 tests comprise one command-definition test, nine CLI process tests, two diagnostics tests and 14 lexer tests. A deterministic generator checked 4,096 inputs for repeatability, valid non-overlapping spans, progress and EOF placement. Additional cases include a 100,000-digit integer, 20,000 nested comments, invalid scalars in escapes, signed boundaries, malformed exponents, Unicode columns and unexpected EOF.

## Lexer benchmark

Run `cargo bench --frozen -p verum-lexer --bench lexer` after fetching dependencies. The harness uses Criterion 0.7.0, the optimized default Cargo bench profile, Rust 1.93.0, Apple M2 Pro and macOS arm64. The source is already in memory. Each invocation lexes the entire source, allocates token storage and drops the result. CLI startup, file reading and rendering are excluded. Each workload used three seconds of warmup and 100 samples.

| Input | Size | Time estimate | Throughput estimate |
| --- | ---: | ---: | ---: |
| Hello World | 44 B | 344.81 ns | 121.69 MiB/s |
| Mixed fixture repeated 1,024 times | 220,160 B | 837.89 µs | 250.58 MiB/s |

The [raw report](phase-01-terminal.txt) includes intervals and outliers from the final run. These are local measurements on synthetic inputs under uncontrolled system load. They provide no evidence about full compilation speed.

## Remaining work

Linux targets have not been exercised. Tokens do not establish program validity or enable execution. The next major phase is [Phase 2, parser and AST](../../ROADMAP.md), pending user approval.
