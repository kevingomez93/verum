# Verum

**Prove it. Compile it. Run it.**

Verum is a proof-oriented language project for reliable services and native applications. The design combines static types, checked arithmetic and optional contracts with ahead-of-time compilation and automatic memory management.

**Verum 1.0.0 is the first stable language release.** Use `verum build` for a host binary, `verum emit-llvm` for verified LLVM IR and `verum run` for the reference interpreter. You can also inspect tokens, abstract syntax trees (ASTs) and the typed middle intermediate representation (MIR).

## Build and run

From this directory, with [Rust, shared LLVM 20.1 and the system linker installed](docs/environment.md), run

```sh
cargo build --workspace --locked
./target/debug/verum --version
./target/debug/verum --help
./target/debug/verum tokens examples/hello_world/main.vrm
./target/debug/verum ast examples/hello_world/main.vrm
./target/debug/verum ast examples/fibonacci/main.vrm
./target/debug/verum check examples/fibonacci/main.vrm
```

The version command prints `verum 1.0.0`. Successful commands write to stdout and return 0. Use `-V` or `-h` for short forms. Running without arguments prints help on stderr and exits 2. Unsupported commands and flags also exit 2.

## Verify a program

With `z3` on PATH, try the [withdrawal and indexing example](examples/verified_arithmetic/main.vrm) from the repository root.

```console
$ ./target/debug/verum verify examples/verified_arithmetic/main.vrm
Verified examples/verified_arithmetic/main.vrm (10 obligations proven)
$ ./target/debug/verum run examples/verified_arithmetic/main.vrm
42 5
$ ./target/debug/verum check tests/verification_pass/positive.vrm
Checked tests/verification_pass/positive.vrm
```

Change `42` to `-1` or run `./target/debug/verum check tests/verification_fail/positive.vrm`. Expect E0401 with `value = -1` and exit 1. The CLI automatically verifies annotated programs before checking succeeds, printing MIR, running, emitting LLVM IR or building. Ordinary unannotated programs retain static checks and runtime guards. Use `verify` or `--mode strict` to require safety proofs for those programs too.

```sh
./target/debug/verum emit-smt examples/verified_arithmetic/main.vrm > target/example.smt2
z3 target/example.smt2
```

Each `unsat` discharges one negated goal. Export alone proves nothing. The [language specification](LANGUAGE_SPEC.md#progressive-verification) explains the supported fragment and the [trust policy](docs/verification/TRUSTED_COMPUTING_BASE.md) explains the scope of the result.

## Verify a loop

A loop invariant describes every visit to the loop header. The compiler checks it before the loop and after an arbitrary iteration. A `decreases` expression supplies an integer measure that must be nonnegative when the body runs and strictly smaller on every back edge.

```text
fn count(n: u8) -> u8
    ensures result == n
{
    let mut i: u8 = 0;
    while i < n
        invariant i <= n
        decreases n - i
    {
        i += 1;
    }
    return i;
}
```

The [contracts example](examples/contracts/main.vrm) combines a counter, iterative summation, a recursive countdown, maximum, absolute value, withdrawal, safe indexing and proof-only statements.

```console
$ ./target/debug/verum verify examples/contracts/main.vrm
Verified examples/contracts/main.vrm (50 obligations proven)
$ ./target/debug/verum run examples/contracts/main.vrm
7 9 42 10 5 55 0
```

Try `./target/debug/verum verify tests/contracts/fail/termination.vrm` for a stalled counter. The verifier rejects its unchanged measure. [Phase 8](docs/phases/phase-08.md) describes the complete local checks and [limitations](KNOWN_LIMITATIONS.md).

## Try the v0.2.0 features

[Values](examples/values/main.vrm) copies a generic pair into an array, updates a nested field and matches `Option` and `Result` values. [Modules](examples/modules/main.vrm) imports a struct and function from [geometry.vrm](examples/modules/geometry.vrm) and uses an inline module.

```console
$ ./target/debug/verum run examples/values/main.vrm
7 12
42 Active
4
zero divisor
$ ./target/debug/verum build --release examples/modules/main.vrm -o target/modules
Built target/modules
$ ./target/modules
7 14
```

Run `./target/debug/verum mir examples/values/main.vrm` to inspect the concrete `identity<i32>` and `identity<String>` functions. Try `./target/debug/verum check tests/phase6/non_exhaustive.vrm` to see the missing variant diagnostic. [Value semantics](LANGUAGE_SPEC.md) covers layout, copies and mutations. The [roadmap](ROADMAP.md) maps versions from the first native compiler at v0.1.0 to the planned v1.0.0 guarantees.

## Build a native executable

```console
$ ./target/debug/verum build examples/hello_world/main.vrm -o target/hello
Built target/hello
$ ./target/hello
Hello, Verum!
$ ./target/debug/verum build --release examples/fibonacci/main.vrm -o target/fib
Built target/fib
$ ./target/fib
55
```

`build` defaults to `main.vrm` in the working directory. The default output is `target/verum/debug/<stem>` or `target/verum/release/<stem>`. Use `-o` or `--output` to distinguish programs with the same filename. A successful build can replace an existing executable at that path. Link failures leave the previous executable intact.

The default profile uses LLVM O0. Pass `--release` for O2 independently of Cargo's compiler build profile. Both profiles enforce checked integer arithmetic. Native programs run without the compiler, LLVM or the source file on a compatible host.

Inspect the generated module with `./target/debug/verum emit-llvm examples/fibonacci/main.vrm`. Add `--release` for optimized IR. Run `./scripts/check-native.sh` to compare outputs, traps and executable architectures in both profiles.

## Run with the interpreter

```console
$ ./target/debug/verum run examples/hello_world/main.vrm
Hello, Verum!
$ ./target/debug/verum run examples/fibonacci/main.vrm
55
$ ./target/debug/verum run --max-steps 10000 examples/loops/main.vrm
1 1 odd
2 3 odd
3 6 even
4 10 even
5 15 odd
```

[The loop example](examples/loops/main.vrm) computes triangular numbers and prints their parity. Use `./target/debug/verum mir examples/fibonacci/main.vrm` to see [the typed graph](crates/verum-mir/tests/snapshots/fibonacci.mir). Each `bb` label starts a basic block, `%` identifies a typed slot and `@` precedes an instruction's source byte range.

`run` requires `fn main()`. It writes program output to stdout. The optional positive step limit counts instructions and block terminators across all calls. Without a limit a loop can run indefinitely. The interpreter allows 4,096 active calls including `main`.

Try `./target/debug/verum run tests/runtime/divide_by_zero.vrm`. The first call prints `4`. The second stops with E0302 on stderr and exit status 1. Both `mir` and `run` stop on any frontend error.

## Check a program

```console
$ ./target/debug/verum check examples/hello_world/main.vrm
Checked examples/hello_world/main.vrm
$ ./target/debug/verum check tests/compile_pass/flow.vrm
Checked tests/compile_pass/flow.vrm
```

The [flow example](tests/compile_pass/flow.vrm) initializes an immutable variable on both branches, then reads it. The [failing version](tests/compile_fail/flow.vrm) leaves one path uninitialized. Try `./target/debug/verum check tests/compile_fail/flow.vrm`. Expect E0221 and E0220 on stderr, no success line and exit status 1.

The checker accepts function-only files. A declared `main` must take no arguments and return `Unit`. Numeric literals take their type from context where available. `let limit: i8 = 127 + 1;` is a compile-time overflow. A calculation such as `n + 1` for an arbitrary `i8` parameter still needs a runtime check. See the [static semantics](LANGUAGE_SPEC.md) for the complete rules and error codes.

## Inspect syntax

For Hello World, `verum ast` prints the following tree. The program span covers the entire file. The function span ends at its closing brace, just before the final newline.

```text
Program  @0..44
  Function main  @0..43
    Block  @10..43
      ExprStmt  @16..41
        Call  @16..40
          Name println  @16..23
          String "Hello, Verum!"  @24..39
```

Try [Fibonacci](examples/fibonacci/main.vrm) for typed parameters and recursive calls or the [control-flow fixture](crates/verum-parser/tests/fixtures/control.vrm) for loops, assignments and branches. The [EBNF grammar](docs/language/grammar.ebnf) defines the accepted syntax.

For a failing example, run `./target/debug/verum ast crates/verum-parser/tests/fixtures/invalid.vrm`. This reports five syntax errors to stderr, omits the partial tree and exits 1. Lexical errors stop parsing.

## Inspect tokens

The [Hello World example](examples/hello_world/main.vrm) produces 11 source tokens and one EOF token. Each line shows a half-open UTF-8 byte range and a token kind. Identifiers and numbers show their original spelling. Strings show the decoded value with escapes for display.

```text
0..2  Fn
3..7  Identifier  "main"
7..8  LeftParen
```

For a negative example, run `./target/debug/verum tokens crates/verum-lexer/tests/fixtures/invalid.vrm`. This intentionally exits 1 and prints four diagnostics to stderr. The CLI suppresses partial token streams and shows at most 20 errors. File access and UTF-8 decoding failures also exit 1.

## Check the workspace

```sh
./scripts/check.sh
```

This runs formatting, Clippy with warnings denied, tests and a debug build. After fetching dependencies, run `CARGO_NET_OFFLINE=true ./scripts/check.sh` for an offline check with the installed toolchain. The [CLI](crates/verum-cli) uses the [lexer](crates/verum-lexer), [parser](crates/verum-parser), [AST](crates/verum-ast), [static checker](crates/verum-types), [MIR](crates/verum-mir), [interpreter](crates/verum-interpreter), [LLVM backend](crates/verum-codegen) and [diagnostics](crates/verum-diagnostics) libraries. Run `cargo bench --frozen -p verum-types --bench check -- --measurement-time 10` for the static checker. The [environment guide](docs/environment.md) also covers the lexer, parser, MIR, interpreter and object generation benchmarks. The [native runtime](crates/verum-runtime) is built locally. The [verifier](crates/verum-verify) uses a local Z3 executable. Install Z3 for verification and the test suite. Run `./scripts/check-native.sh` and `./scripts/check-verification.sh` for native parity and independent SMT replay.

## Project guide

- [Current status](STATUS.md), [Phase 8 results](docs/phases/phase-08.md) and [known limitations](KNOWN_LIMITATIONS.md)
- [Language specification](LANGUAGE_SPEC.md), [compiler architecture](ARCHITECTURE.md) and [trust boundaries](docs/verification/TRUSTED_COMPUTING_BASE.md)
- [Roadmap](ROADMAP.md), [decisions](docs/decisions/README.md), [development instructions](AGENTS.md) and [changelog](CHANGELOG.md)
- [Original project brief](docs/PROJECT_BRIEF.txt) preserves the full design examples and phase requirements. Check the status file for current scope.

## Managed heap

The [GC example](examples/gc/main.vrm) creates a cycle, discards its frame and builds a rooted chain recursively. Run it under allocation stress with `VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm`. Expected lines are `42 7`, `0` and `32 31 33`. See [Phase 9](docs/phases/phase-09.md).

The [Lean model](proofs/gc/Collector.lean) establishes seven properties of the abstract collector. Run `./scripts/check-gc-model.sh` with [Lean 4.19.0](docs/environment.md). The [refinement plan](docs/decisions/0012-finite-heap.md) explains why the Rust runtime and generated root handling still need separate evidence.

## Standard library and checked input

Declare `mod std;` to use the [Verum library](stdlib/std.vrm). Try these commands after building.

```sh
./target/debug/verum run examples/stdlib/main.vrm
./target/debug/verum verify examples/validated_input/main.vrm
VERUM_INPUT=42 ./target/debug/verum run examples/validated_input/main.vrm
VERUM_INPUT=null ./target/debug/verum run examples/validated_input/main.vrm
```

The last two runs print `42` and `invalid`. The [input example](examples/validated_input/main.vrm) checks parsing and positivity before introducing a refined value. Code can now read environment variables and read or overwrite files with the invoking user's permissions. Run trusted programs only.

## Async example

Run `VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm`. The [example](examples/async/main.vrm) joins a timer, receives a message, cancels work and retains a managed value across waits. The [scope rules](LANGUAGE_SPEC.md#async-functions-and-scoped-operations) describe which jobs can run concurrently.

## A local HTTP API

Build with `./target/debug/verum build --release examples/http/main.vrm -o target/api`, then run `./target/api`. Copy the printed loopback address into a second shell as `ADDR`. The example echoes validated data and keeps no database.

```sh
curl "http://$ADDR/health"
curl -d '{"age":42}' "http://$ADDR/users"
curl -d '{"age":121}' "http://$ADDR/users"
curl -X POST "http://$ADDR/shutdown"
```

Run `./scripts/check-http.py` for a self-contained check of all routes and profiles. The [example](examples/http/main.vrm) includes a local shutdown route with no authentication. Keep it on loopback.

## Indexed data

Run `./target/debug/verum run examples/indexed/main.vrm` to see `42 b`. The [example](examples/indexed/main.vrm) uses a generic function over three-element vectors, a finite row index and an explicit proof of `Eq<2 + 1, 3>`. [The type rules](LANGUAGE_SPEC.md#closed-natural-indices) explain the distinction from the eight-slot standard library collection.

## Experimental proof-carrying code

Build into a fresh destination. The certificate contains the source text.

```sh
./target/debug/verum build --proof examples/certificate/main.vrm -o target/cert-demo
./target/debug/verum verify-certificate target/cert-demo.vproof
./target/cert-demo
```

The example certifies seven MIR steps and prints `42 21`. [VProof v1](docs/verification/VPROOF.md) covers straight-line i32 code. The checker compares bytes with an independent local rebuild. This provides no machine-code proof or publisher authentication.

## Local packages

From the repository root, run `./scripts/check-packages.sh` for a temporary
workspace demonstration. The [example workspace](examples/packages/README.md)
contains an application and a local library.

Create a package with `verum new my-api`, enter the directory and run
`verum add ../my-library`, `verum build`, `verum run` or `verum test`.
Use `verum remove my-library` to remove the dependency and `verum update`
to refresh the lock after reviewing changes. See the
[package rules](LANGUAGE_SPEC.md#local-packages-and-workspaces).


## Editor tools

```sh
./target/debug/verum fmt --check examples/fibonacci/main.vrm
./target/debug/verum lsp
./scripts/check-ide.py
node --test editors/vscode/test/*.test.js
```

`fmt FILE` formats a syntactically valid file in place. `--check` returns
exit 1 when formatting would change it. The language server uses stdio
Content-Length framing and is intended to be started by an LSP client.

For VS Code, build the compiler, then open an extension development window.

```sh
code --extensionDevelopmentPath="$PWD/editors/vscode" "$PWD"
```

Set `verum.executablePath` to the absolute path of `target/debug/verum`
in VS Code settings. Open a `.vrm` file for completion, hover, definitions,
references, rename, formatting and inferred type hints. Use
**Verum: Show Verification Counterexamples** from the command palette for
solver model values. Z3 must be on PATH for verification diagnostics.
See [the editor guide](docs/editor.md) and [Phase 17](docs/phases/phase-17.md).


## Reference applications and benchmarks

Run the [calculator](examples/calculator/main.vrm) by supplying three lines,
with the first operand, operator and second operand in that order.

```sh
printf '6\n*\n7\n' | ./target/debug/verum run examples/calculator/main.vrm
./target/debug/verum verify examples/banking/main.vrm
./target/debug/verum run examples/banking/main.vrm
./target/debug/verum run examples/scheduler/main.vrm
./target/debug/verum run examples/streaming/main.vrm < examples/streaming/input.csv
./scripts/check-reference-apps.py
./scripts/bench-phase18.py --output target/phase18-results.json
```

The PostgreSQL API uses local `psql`. The reference check starts a private
PostgreSQL cluster and requires server tools on PATH and a non-root user.
See [Phase 19](docs/phases/phase-19.md) for all three execution profiles.
[Phase 18](docs/phases/phase-18.md) explains benchmark methodology and
[recorded measurements](benchmarks/results/macos-arm64.json).

## Stability and guarantees

The documented language and CLI are the 1.x compatibility surface.
The [release assurance review](docs/verification/RELEASE_ASSURANCE.md)
and [trust inventory](docs/verification/TRUSTED_COMPUTING_BASE.md) define
the conditional verification claims and remaining implementation trust gaps.
Run `./scripts/check-release.sh` for the local release gate.
