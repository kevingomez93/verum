# Phase 05 · LLVM backend and native AOT compilation

Completed locally on 2026-12-21. [Terminal transcript](phase-05-terminal.txt) · [ADR 0007](../decisions/0007-llvm-aot.md) · [Environment](../environment.md)

## Objective and result

Compile checked Verum programs to standalone native executables. Preserve the reference interpreter as a comparison oracle. All [Phase 5 acceptance criteria](../PROJECT_BRIEF.txt) passed on Apple Silicon.

| Acceptance criterion | Observation |
| --- | --- |
| Standalone Hello World | O0 and O2 each printed `Hello, Verum!` followed by LF and exited 0. |
| Recursive Fibonacci | Both profiles printed `55` followed by LF and exited 0. |
| Verify architecture | `file` reported `Mach-O 64-bit executable arm64` for all six Hello World, Fibonacci and loop executables. |
| Independent execution | `otool -L` listed only `/usr/lib/libSystem.B.dylib` for those six binaries. Process tests moved each compared program into an empty directory and cleared its environment. |
| Compare against the interpreter | Native stdout and status matched for 19 source programs in each Verum profile. Successful programs also matched stderr. Traps matched error codes with the operator byte range checked separately. |
| Preserve arithmetic | Both profiles trapped on overflow, zero divisors and signed minimum with divisor −1 for division and remainder. Checked cases include all eight integer widths, signed zero and NaN. |
| Verify LLVM modules | Inkwell verified each module before emission and again after O2 optimization. LLVM 20.1.7 `opt` separately verified six saved modules. |

## Design and implementation

The CLI uses the existing Phase 4 pipeline through typed MIR. `verum emit-llvm [--release] <FILE>` prints a verified module. `verum build [--release] [-o PATH] [FILE]` defaults to `main.vrm` and `target/verum/<profile>/<stem>`. The selected Verum profile is independent of the Rust compiler build profile.

The backend emits LLVM assembly directly, creates a fresh Inkwell context, parses the module, sets the host triple and data layout and verifies the result. O0 preserves explicit slot loads and stores. Release runs LLVM's O2 pipeline. The target machine emits a position-independent object. A private staging directory holds the object and Rust archive while `cc` invokes the system linker. The final executable replaces the requested destination only after the link succeeds.

Functions have source-order IDs, typed parameters and result values. Slots are allocated at entry. MIR branches, jumps and return terminators retain their control flow. Integer add, subtract, multiply and negation use LLVM overflow intrinsics. Guards precede integer division and remainder. Float instructions have no fast-math flags. Immutable literal contents are interned once in the module and passed as pointer and length. The separately built Rust C ABI runtime prints values and reports fatal arithmetic traps. [ADR 0007](../decisions/0007-llvm-aot.md) records the ABI and safety invariant.

The initial link included CoreFoundation and iconv. Checking the runtime's native library requirements showed these flags were unnecessary. Removing them left only libSystem in the inspected executables. The compiler still links shared LLVM.

## Files created and modified

| Paths | Work |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Added local backend and runtime members. Locked Inkwell 0.8.0, llvm-sys 201.1.2 and their dependencies. |
| `crates/verum-codegen/{Cargo.toml,build.rs,src/lib.rs,src/link.rs}` | Embedded the runtime archive, managed LLVM contexts and target machines, verified modules and linked native programs. |
| `crates/verum-codegen/src/ir/{mod,values,arithmetic}.rs` | Lowered typed slots, functions, blocks, constants, output, checked operators and traps. |
| `crates/verum-runtime/{Cargo.toml,src/lib.rs}` | Added the dependency-free Rust static library with versioned exports. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs,tests/native.rs}` | Added the build and IR commands, options, frontend error handling and native process tests. |
| `scripts/check-native.sh` and `crates/verum-codegen/benches/emit.rs` | Added repeatable architecture, dependency, output and trap comparisons plus object generation benchmarks. |
| `AGENTS.md`, `README.md`, `STATUS.md`, `ROADMAP.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, `LANGUAGE_SPEC.md`, `KNOWN_LIMITATIONS.md` | Documented commands, semantics, limits and handoff. No grammar changes. |
| `docs/decisions/{README,0007-llvm-aot}.md`, `docs/environment.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md`, `docs/phases/phase-05.md` and `docs/phases/phase-05-terminal.txt` | Recorded design, tooling, trust boundaries and evidence. |

## Test results and reproduction

Before implementation, the Phase 4 resume checks passed 99 tests per Cargo profile. The LLVM compatibility probe verified a module with shared LLVM 20.1.7. The saved 46-command debug/release comparison passed both before and after the changes, including token, AST and MIR snapshots and negative diagnostic comparisons.

| Command | Actual result |
| --- | --- |
| `cargo fmt --check` | Passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings |
| `cargo build --workspace` and `cargo test --workspace` | Debug build succeeded, 111 passed, 0 failed or ignored |
| `cargo build --workspace --release --frozen` and `cargo test --workspace --release --frozen` | Release build succeeded, 111 passed, 0 failed or ignored |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Locked formatting, lint, build and tests passed offline |
| `CARGO_NET_OFFLINE=true ./scripts/check-native.sh` | Both Verum profiles matched the interpreter on all three examples and both runtime fixtures |
| `opt -passes=verify -disable-output <module.ll>` | All six modules verified |
| `file <binary>` and `otool -L <binary>` | Confirmed ARM64 executable format and system dependencies |

The 12 [new native tests](../../crates/verum-cli/tests/native.rs) include empty and embedded-NUL strings, Unicode identifiers, stable IR, integer signedness, IEEE comparisons, nested calls, skipped side effects, mutual recursion, loops, traps and CLI errors. The signed 8-bit sweep compares 256 dividends and eight nonzero divisors with wider Rust arithmetic. It tests all 2,047 representable quotient and remainder pairs. The exceptional signed-minimum pair is covered by separate trap cases. Link failure testing removes `cc` from a child process's PATH, checks that the previous executable survives and verifies cleanup. Source and non-executable destinations are protected.

### Native runs

```console
$ ./target/verum/phase5/release/hello_world
Hello, Verum!
$ ./target/verum/phase5/release/fibonacci
55
$ ./target/verum/phase5/release/loops
1 1 odd
2 3 odd
3 6 even
4 10 even
5 15 odd
$ ./target/verum/phase5/release/overflow
[E0301] Error: integer overflow at bytes 41..42
$ ./target/verum/phase5/release/divide_by_zero
4
[E0302] Error: integer division or remainder by zero at bytes 54..55
```

The last two programs returned 1. The division test wrote `4` to stdout before the error on stderr. Run `./scripts/check-native.sh` to regenerate all artifacts below `target/verum/phase5`.

| Program | Debug executable bytes | Release executable bytes |
| --- | ---: | ---: |
| Hello World | 422,824 | 422,808 |
| Fibonacci | 440,856 | 440,840 |
| Loops | 440,936 | 440,200 |

## Benchmark

Run `cargo bench --frozen -p verum-codegen --bench emit -- --measurement-time 5 --sample-size 50`. Criterion 0.7.0 used three seconds of warmup, a five-second measurement target and 50 samples per workload. Host was an Apple M2 Pro running macOS ARM64 with Rust 1.93.0 and LLVM 20.1.7.

| MIR to native object | Estimate | Criterion interval |
| --- | ---: | ---: |
| Fibonacci O0 | 582.93 µs | 566.32–601.53 µs |
| Fibonacci O2 | 1.5098 ms | 1.4779–1.5456 ms |
| Loops O0 | 746.97 µs | 733.38–764.17 µs |
| Loops O2 | 2.8324 ms | 2.8113–2.8542 ms |

The benchmark starts with prebuilt MIR and includes context and target setup, LLVM IR construction, verification, optional optimization and in-memory object emission. It excludes frontend passes, file I/O, linking, startup and execution. These measurements describe the two local workloads only.

## Limitations and next phase

This is a host compiler for the primitive single-file language. Linux and cross-host behavior remain untested. Native code uses the system stack and lacks interpreter budgets and source debugger metadata. The runtime includes no managed heap. LLVM verification and differential tests provide engineering evidence only. Shared lowering may hide common errors. See [limitations](../../KNOWN_LIMITATIONS.md) and [trust inventory](../verification/TRUSTED_COMPUTING_BASE.md).

Phase 6 covers advanced language features. It awaits user authorization. No Phase 6 implementation was started.
