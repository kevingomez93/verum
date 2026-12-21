# Phase 00 · Environment and architecture

Completed locally on 2026-12-21. [Terminal transcript](phase-00-terminal.txt) · [Environment and reproduction](../environment.md)

## Objective and acceptance

Establish a resumable Rust workspace inside `verum/`. Inspect tools, select compatible versions, document the language and compiler, build a real CLI and run it. Require successful formatting, linting, tests, builds and both informational flags. Leave source processing for Phase 1.

## Changes and decisions

All project files were new. The parent Git repository was empty. No nested Git repository was created.

| Files | Purpose |
| --- | --- |
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `.gitignore` | Pin Rust 1.93.0 and Clap 4.5.54, lock dependencies, set lints and formatting, exclude build products. |
| `crates/verum-cli/{Cargo.toml,src/main.rs,tests/cli.rs}` and `scripts/check.sh` | Build the `verum` binary and exercise its public behavior. |
| `README.md`, `AGENTS.md`, `STATUS.md`, `ROADMAP.md`, `CHANGELOG.md`, `KNOWN_LIMITATIONS.md` | Provide setup, project memory, history and approval boundaries. |
| `ARCHITECTURE.md`, `LANGUAGE_SPEC.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md` | Define planned stage interfaces, initial semantics and verification policy. |
| `docs/PROJECT_BRIEF.txt`, `docs/environment.md`, `docs/decisions/{README,0001-workspace,0002-stage-boundaries}.md` | Retain original requirements, host evidence and architecture decisions. |
| `docs/phases/phase-00.md`, `docs/phases/phase-00-terminal.txt` | Record this handoff and the command output. |

The CLI is the only workspace member. [ADR 0001](../decisions/0001-workspace.md) explains why the backend is outside the dependency graph. [ADR 0002](../decisions/0002-stage-boundaries.md) separates the frontend, semantic analysis, verification, interpreter, code generation and runtime.

## Commands and outcomes

Inspection included `sw_vers`, `uname -srm`, `arch`, `sysctl -n machdep.cpu.brand_string`, `rustup show`, `rustc -vV`, `cargo -V`, `rustfmt -V`, `cargo clippy -V`, `xcodebuild -version`, `clang --version`, `ld -v`, `brew list --versions`, `llvm-config` via its Homebrew path, `z3 -version` and PATH checks for Lean, Lake and elan.

| Check | Actual result |
| --- | --- |
| `cargo fmt --check` | Passed with no output. |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings. |
| `cargo test --workspace` | 1 unit and 4 integration tests passed, 0 failed or ignored. |
| `cargo build --workspace` | Passed. Debug CLI ran locally. |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Passed with locked dependencies. |
| `cargo build --workspace --frozen` and `cargo test --workspace --frozen` | Passed, including all 5 tests. |
| `cargo build --release --workspace --frozen` and `file target/release/verum` | Passed. Mach-O 64-bit executable arm64. |
| `./target/debug/verum --version` and `./target/debug/verum --help` | Exit 0, version `verum 0.1.0` and usage with help and version flags. |
| `./target/debug/verum verify` | Expected exit 2, unexpected argument on stderr. |

The unit test checks Clap's command definition. Process tests check both forms of each flag, version metadata, output channels, missing arguments, unknown flags, malformed values, source filenames and unsupported commands. See the [captured stdout and stderr](phase-00-terminal.txt).

The isolated probe used Rust 1.93.0, Inkwell 0.8.0, llvm-sys 201.1.2 and shared LLVM 20.1.7. It printed `LLVM (20, 1, 7), module verified` for an empty module. `otool -L` confirmed libLLVM linkage for the probe and only libSystem for the release CLI. `z3 -in -smt2` returned `sat` then `unsat` on the two [documented queries](../environment.md).

## CLI timing sample

On the inspected Apple M2 Pro, a default Cargo release build took a median **2.524 ms** per `--version` invocation and **2.417 ms** per `--help` invocation. Python 3.9.6 measured elapsed wall time for a new process, including launch, argument handling and exit with output discarded. Five warmups preceded 100 measurements per flag. These figures describe one local run with uncontrolled system load. They say nothing about compilation speed.

```sh
cargo build --release --workspace --frozen
python3 - <<'PY'
import statistics, subprocess, time
for flag in ("--version", "--help"):
    samples = []
    for i in range(105):
        start = time.perf_counter_ns()
        subprocess.run(["./target/release/verum", flag], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if i >= 5:
            samples.append((time.perf_counter_ns() - start) / 1e6)
    print(f"{flag} n={len(samples)} median={statistics.median(samples):.3f} ms")
PY
```

## Limitations and next phase

Only macOS arm64 was exercised. Lean was absent. There was no existing CI environment. The CLI cannot process Verum programs or prove claims. The optional compatibility probes do not constitute compiler integration. The [next phase](../../ROADMAP.md) is the lexer and requires explicit approval before work begins.
