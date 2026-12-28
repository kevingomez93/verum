# Development environment

## Workspace setup through Phase 8

Check `uname -sm`, `cc --version`, `rustup show`, `rustc -Vv` and `cargo -V` first. Skip installation steps for tools already available.

### Apple Silicon macOS

Use a native arm64 shell. Check `xcode-select -p`, `xcrun --find ld` and `xcrun --show-sdk-path`. If the developer tools are missing, run `xcode-select --install` and complete the installer. Either the command line tools or full Xcode can provide the SDK and linker.

### Linux x86_64 and ARM64

Use a native GNU toolchain and development headers. On Debian or Ubuntu, install any missing prerequisites with

```sh
sudo apt-get update
sudo apt-get install build-essential ca-certificates curl
```

### Z3 for verification and tests

Use `brew install z3` on macOS or install the distribution's `z3` executable on Linux. Confirm `z3 -version` on the PATH used to run the CLI. The local run used Z3 4.15.1. Cargo locks the Rust graph. Z3 is an external tool, with no link dependency. Building the CLI, checking ordinary unannotated programs and exporting SMT-LIB work without Z3. Full tests exercise real solver responses and need Z3.

### LLVM and system linker

The CLI links shared LLVM 20.1 through Inkwell 0.8.0 and llvm-sys 201.1.2. Use LLVM 20.1.7 with development headers to reproduce this host. The LLVM embedded in rustc serves Rust compilation separately. Confirm that `cc`, `file` and either `otool` (macOS) or `readelf` (Linux) are available for native checks.

On the tested Mac, Homebrew already supplied `llvm@20`. If missing, install it with `brew install llvm@20`. Select it in the current shell with `export LLVM_SYS_201_PREFIX="$(brew --prefix llvm@20)"`. On Linux, install the matching shared development package and tools for your distribution and set `export LLVM_SYS_201_PREFIX="$(llvm-config-20 --prefix)"`.

```sh
export LLVM_SYS_201_STRICT_VERSIONING=1
"$LLVM_SYS_201_PREFIX/bin/llvm-config" --version --shared-mode
cc --version
```

Expect `20.1.7` and `shared` for the tested configuration. llvm-sys can also discover this Homebrew installation automatically. Ensure the dynamic loader can find the shared library when starting the CLI.

### Both platforms

If rustup is missing, follow the [Rust installation guide](https://rust-lang.org/tools/install/). Then, from the Verum workspace, run

```sh
rustup toolchain install 1.93.0 --profile minimal --component rustfmt --component clippy
rustc -Vv
cargo fetch --locked
./scripts/check.sh
./target/debug/verum --help
./target/debug/verum tokens examples/hello_world/main.vrm
./target/debug/verum ast examples/hello_world/main.vrm
./target/debug/verum check examples/fibonacci/main.vrm
./target/debug/verum mir examples/fibonacci/main.vrm
./target/debug/verum run examples/fibonacci/main.vrm
./target/debug/verum run --max-steps 10000 examples/loops/main.vrm
./scripts/check-native.sh
```

The checked-in `rust-toolchain.toml` selects Rust locally. Keep the default toolchain unchanged. After bootstrap, `cargo build --workspace --frozen` and `cargo test --workspace --frozen` use the installed toolchain, lockfile and local Cargo cache. Set `RUSTUP_TOOLCHAIN` only if deliberately testing an override. The example binary paths assume Cargo's default target directory.

The Phase 1 lockfile adds Ariadne for diagnostics, unicode-ident for Unicode properties and Criterion for development benchmarks. Run `cargo fetch --locked` again when moving from Phase 0. No system dependencies were added. Reproduce the optimized lexer benchmark with `cargo bench --frozen -p verum-lexer --bench lexer`.

Phase 2 adds two local crates without additional third-party dependencies. Run `cargo bench --frozen -p verum-parser --bench parser` to time parsing of pre-tokenized source. The parser benchmark excludes lexing and tree formatting.

Phase 3 adds the local `verum-types` crate with no new external dependencies. Reproduce its in-memory benchmark with `cargo bench --frozen -p verum-types --bench check -- --measurement-time 10`. It starts from an already parsed source file and measures resolution, flow, type inference and constant validation.

Phase 4 adds `verum-mir` and `verum-interpreter` using the existing dependency set. Run `cargo bench --frozen -p verum-interpreter --bench execute -- --measurement-time 5` for separate lowering and execution measurements on Fibonacci and summation. Lowering starts with checked input. Execution starts with the graph in memory and writes to a sink. Use `cargo test --workspace --release --frozen` to test optimized builds.

Phase 5 adds the LLVM backend and native Rust static library. Refresh the dependency cache with `cargo fetch --locked`. After bootstrap, `CARGO_NET_OFFLINE=true ./scripts/check-native.sh` compiles the release CLI and generates both O0 and O2 examples in `target/verum/phase6`. It checks architecture, dependencies, observable output and arithmetic traps. Use `"$LLVM_SYS_201_PREFIX/bin/opt" -passes=verify -disable-output target/verum/phase6/release/fibonacci.ll` for a second structural check. Reproduce the MIR-to-object benchmark with `cargo bench --frozen -p verum-codegen --bench emit -- --measurement-time 5 --sample-size 50`.

Phase 6 updates all ten packages to 0.2.0 and keeps the toolchain and dependency set. Run `./target/debug/verum run examples/values/main.vrm` and `./target/debug/verum run examples/modules/main.vrm`. Sibling files are resolved relative to the root source path. The native check covers all five example programs and three runtime traps. To measure object emission for the values example, run `cargo bench --frozen -p verum-codegen --bench emit -- object/values --measurement-time 5 --sample-size 50`.

Phases 7 and 8 add `verum-verify` using workspace dependencies. From the repository root run `CARGO_NET_OFFLINE=true ./scripts/check-verification.sh`. This checks positive and negative examples, an independent SMT replay, the interpreter, and both native profiles. The release executable, IR and queries are under `target/verum/phase8`. Run `./target/debug/verum verify examples/contracts/main.vrm` to check the full contracts example. The workflow exercises the same script on macOS.

## Inspection on 2026-12-21

| Component | Observed on the development host |
| --- | --- |
| OS and hardware | macOS 26.6.2 (25G83), Darwin 25.6.0, Apple M2 Pro, arm64, 16 GiB RAM |
| Development tools | Xcode 26.1.1, Apple Clang 17.0.0, ld 1230.1, macOS SDK available |
| Rust outside the workspace | stable rustc and Cargo 1.94.0 |
| Selected existing toolchain | rustc and Cargo 1.93.0, aarch64-apple-darwin, rustfmt 1.8.0, Clippy 0.1.93 |
| LLVM | rustc reports 21.1.8 internally. Homebrew provides LLVM and Clang 20.1.7 at `/opt/homebrew/opt/llvm@20`. `llvm-config` is outside PATH. |
| Solver | Homebrew Z3 4.15.1, 64-bit |
| Formal tools | `lean`, `lake` and `elan` absent from PATH |
| Other tools | Git 2.44.0, Homebrew, Python 3.9.6 for timing |

No system packages, global Rust defaults or shell profiles were changed. Cargo downloaded workspace and probe dependencies. Phase 7 places Cargo.toml at repository root. The [GitHub Actions workflow](../.github/workflows/compiler.yml) runs the three local check scripts on macOS for compiler changes.

## Reproduce the optional compatibility checks

These probes exercise the compiler's LLVM dependency and Z3 in isolation. They are independent of CLI builds and tests. Use a shared LLVM 20.1.7 installation with development headers. On the inspected Mac, set `LLVM_SYS_201_PREFIX=/opt/homebrew/opt/llvm@20`. On Linux set it to the output of the matching `llvm-config-20 --prefix`. Check versions explicitly before using a different package build.

[Inkwell 0.8.0](https://docs.rs/crate/inkwell/0.8.0/features) supplies the `llvm20-1-force-dynamic` feature. [llvm-sys](https://docs.rs/crate/llvm-sys/201.0.0) maps the 201 series to LLVM 20.1 and supports selecting a local prefix. To retry the link and module check from this directory in a POSIX shell, set the prefix as above and run

```sh
(
    set -eu
    export LLVM_SYS_201_PREFIX
    export LLVM_SYS_201_STRICT_VERSIONING=1
    "$LLVM_SYS_201_PREFIX/bin/llvm-config" --version --shared-mode
    mkdir -p target
    probe=$(mktemp -d target/llvm-probe.XXXXXX)
    cd "$probe"
    mkdir src
    cat >Cargo.toml <<'TOML'
[workspace]

[package]
name = "llvm-probe"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
inkwell = { version = "=0.8.0", default-features = false, features = ["llvm20-1-force-dynamic", "target-aarch64", "target-x86"] }
TOML
    cat >src/main.rs <<'RS'
fn main() {
    let context = inkwell::context::Context::create();
    let module = context.create_module("compatibility");
    module.verify().unwrap();
    println!("LLVM {:?}, module verified", inkwell::support::get_llvm_version());
}
RS
    cargo generate-lockfile
    cargo update -p llvm-sys --precise 201.1.2
    cargo run --locked
)
```

Expected on this machine, `LLVM (20, 1, 7), module verified`. This exercises linking and LLVM's structural verifier on an empty module. The probe stays in the ignored build directory. The workspace lockfile now pins the backend dependencies.

For Z3, run

```sh
z3 -version
z3 -in -smt2 <<'SMT'
(set-logic QF_LIA)
(declare-const x Int)
(assert (> x 0))
(check-sat)
(assert (< x 0))
(check-sat)
SMT
```

The answers should be `sat` followed by `unsat`. The formal heap model uses Lean 4.19.0. Recheck the LLVM version on new hosts and the solver version before verification.

## Collector checks

Set `VERUM_GC_STRESS=1` to collect before each allocation. Unset it for the adaptive threshold. Set `VERUM_GC_LIMIT` to a decimal object count to force a managed allocation limit. Run `cargo test --frozen -p verum-runtime` and `cargo test --frozen -p verum-cli --test native gc_stress`. On macOS use `VERUM_GC_STRESS=1 leaks --atExit -- target/p9app` after building the example with `./target/debug/verum build --release examples/gc/main.vrm -o target/p9app`.

## Lean 4 heap model

Run `./scripts/check-gc-model.sh` with elan and the toolchain pinned in `proofs/gc/lean-toolchain`, or set LEAN to an absolute Lean 4.19.0 executable path. The model uses Std only. On the tested Mac the official Darwin AArch64 archive was unpacked under ignored `target/lean419`. Reproduce from the root with

```sh
mkdir -p target/lean419
curl -fL https://github.com/leanprover/lean4/releases/download/v4.19.0/lean-4.19.0-darwin_aarch64.tar.zst -o target/lean419.tar.zst
zstd -dc target/lean419.tar.zst | tar xf - --strip-components 1 -C target/lean419
LEAN="$PWD/target/lean419/bin/lean" ./scripts/check-gc-model.sh
```

No global defaults are changed. Cargo clean removes this local toolchain.
