# Phase 17 · Developer tools

2026-12-28 · v1.0.0-alpha.2

## Objectives

Provide formatting, a language server, VS Code integration, syntax highlighting,
completion, hover documentation, definitions, inline types, verification
diagnostics, counterexample visualization, rename and references.

## Design and changes

[ADR 0019](../decisions/0019-editor-tools.md) records the editor boundary.
The CLI exposes `fmt` and `lsp`. Formatting preserves source tokens, comments
and literal spelling. The language server maps compiler spans to UTF-16
positions and uses resolved binding IDs and call targets for navigation.
It overlays open documents on module files and resolves package graphs without
writing locks. Annotated programs use the existing verifier and Z3 adapter.

The [VS Code client](../../editors/vscode) includes a TextMate grammar,
language configuration, provider registrations and a read-only counterexample
table. Function documentation comes from preceding `///` comments.
[The editor guide](../editor.md) describes setup and the supported requests.

## Reproduce

```sh
export CARGO_NET_OFFLINE=true
export LEAN="$PWD/target/lean419/bin/lean"
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-http.py
./scripts/check-verification.sh
./scripts/check-certificates.sh
./scripts/check-packages.sh
./scripts/check-gc-model.sh
./scripts/check-indices.sh
./scripts/check-ide.py
node --test editors/vscode/test/*.test.js
node --check editors/vscode/extension.js
./target/debug/verum fmt --check examples/fibonacci/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
```

## Evidence

The workspace contains 179 Rust tests, including six new formatter,
coordinate, identifier and framing tests. Six subprocess tests exercise
real LSP requests, formatting, diagnostics, solver models, rename safety
unsaved module overlays, incomplete edits and read-only package resolution. Two Node tests cover protocol framing.
All 18 example source files formatted idempotently in temporary copies.
The existing package demonstration prints `42` and rejects a stale lock.

## Limits and next phase

Navigation requires successful resolution. Rename is confined to one file
and refuses untracked occurrences, including some specification references.
Completion falls back to lexical declarations during incomplete edits.
The server runs verification synchronously and may delay large workloads.
The extension protocol and JavaScript syntax were tested locally. Interactive
VS Code UI behavior still requires an extension development host.

Phase 18 covers reproducible performance measurements. Resume with the
commands above, review `ROADMAP.md` and the Phase 18 requirements in
`docs/PROJECT_BRIEF.txt`, then obtain authorization before starting it.


## Validation results

On macOS ARM64, the offline workspace checks passed with 179 Rust tests in
each of the debug and release profiles. Formatting, Clippy and the workspace
build passed. Native O0/O2 parity, HTTP, SMT replay, certificate checks,
package checks, both Lean 4.19.0 audits and GC stress passed. The six
language-server subprocess tests and two Node framing tests passed.

The contracts example verified 50 obligations and printed `7 9 42 10 5 55 0`.
The arithmetic example verified 10 obligations and printed `42 5`.
Fibonacci printed `55`. The editor tests were repeated after adding checks
for incomplete completion and package lockfile preservation.
