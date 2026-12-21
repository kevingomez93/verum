# Phase 06 · v0.2.0 · Advanced language features

Completed locally on 2026-12-21. [Terminal transcript](phase-06-terminal.txt) · [ADR 0008](../decisions/0008-value-types.md) · [Language specification](../../LANGUAGE_SPEC.md)

## Objective and result

Implement the Phase 6 value language in the checker, interpreter and native compiler. Preserve the first native compiler milestone (v0.1.0). The workspace now reports v0.2.0. This is a local build. No release was published. The [roadmap](../../ROADMAP.md) records the requested version sequence through v1.0.0.

| Requirement | Implementation and evidence |
| --- | --- |
| Structs and generic structs | Nominal declarations, named fields, literals, field reads and checked nested updates. [Values](../../examples/values/main.vrm) retains the original `7` after updating a copied field to `12`. |
| Enums and patterns | Tagged variants with zero or more payloads. An expression match evaluates its subject once, binds the selected payload and executes only the selected arm. The example includes the master plan's `Status` and `describe` form. |
| Exhaustiveness | Enum and boolean cases, discarded payloads and wildcard coverage. Reject missing, repeated, unreachable and invalid cases. The negative fixture identifies `Yellow` by name. |
| Generic functions and monomorphization | Abstract body checking, explicit type arguments, contextual inference and a specialization cache. The example MIR contains distinct `identity<i32>` and `identity<String>` functions. A test verifies reuse through nested generic calls. |
| `Option<T>` and `Result<T, E>` | Built-in tagged layouts with `Some`, `None`, `Ok` and `Err`. The values example exercises successful and failed division results. |
| Fixed arrays | Typed array literals, zero-based i32 indices, compile-time checks and E0306 at runtime. Tests check negative and upper-bound indices, nested arrays and evaluation order. |
| Modules and imports | Root-level inline modules and declared sibling files. [Modules](../../examples/modules/main.vrm) uses both a qualified path and imported items from [geometry](../../examples/modules/geometry.vrm). Separate snapshots retain paths and source positions. |

## Implementation decisions

Check every generic definition once with abstract parameters. A worklist discovers concrete function instances, reuses existing keys and preserves source IDs and spans across substitutions. MIR contains concrete functions and operations for construction, projection and updates. Only layouts used by executable functions reach LLVM. The interpreter and native compiler consume the same graph.

Bindings, calls, returns and pattern captures copy values. Struct fields have declaration order. Enums reserve an i32 tag followed by a separate slot for each payload field. Arrays use inline storage. LLVM uses target padding. An update starts from a mutable, initialized binding, evaluates the target path once and writes modified values back outward. Bounds checks precede element access in both engines. No language-level references, managed heap or garbage collector were introduced. [ADR 0008](../decisions/0008-value-types.md) details representation and tradeoffs.

The CLI assigns file IDs in load order. Root source uses ID 0. Errors in imported files use the corresponding snapshot. Native errors from sibling files include their file ordinal and byte span. All source modules compile into one LLVM module, retaining the existing string interning invariant.

## Files created or modified

| Paths | Changes |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Updated all ten local packages to 0.2.0. No additional dependency. |
| `crates/verum-ast/src/{lib,dump}.rs` | Data types, type arguments, patterns, modules, projections and assignment targets. |
| `crates/verum-parser/src/{lib,items,expression,statement}.rs` and `tests/parser.rs` in that crate | Declarations, contextual type syntax, imports, matches, tail match return, arrays and regression tests. |
| `crates/verum-types/src/{lib,catalog,resolve,flow,infer,infer/values,arithmetic,specialize}.rs` and `tests/values.rs` | Layouts, resolution, flow, inference, static bounds, coverage and instance discovery. |
| `crates/verum-mir/src/{lib,lower,lower/values,dump}.rs` | Specialized graphs, layout display, lazy matching and aggregate instructions. |
| `crates/verum-interpreter/src/lib.rs`, `crates/verum-codegen/src/ir/{mod,values,arithmetic}.rs`, `crates/verum-runtime/src/lib.rs` | Value storage, guarded addressing, updates and native file-aware diagnostics. |
| `crates/verum-cli/src/{main,files}.rs`, `crates/verum-cli/tests/native.rs` | Module loading, diagnostics and cross-engine tests. |
| `examples/values/main.vrm`, `examples/modules/{main,geometry}.vrm`, `tests/runtime/bounds.vrm`, `tests/compile_pass/nested_values.vrm`, `tests/phase6/*.vrm` | Two runnable examples, a generic recursion fixture, five negative semantic fixtures and a dynamic bounds failure. |
| `scripts/check-native.sh`, `crates/verum-codegen/benches/emit.rs` | Extended native corpus and MIR-to-object measurements. |
| `README.md`, `AGENTS.md`, `STATUS.md`, `ROADMAP.md`, `LANGUAGE_SPEC.md`, `ARCHITECTURE.md`, `KNOWN_LIMITATIONS.md`, `CHANGELOG.md` | Usage, milestones, specification, implementation boundaries and handoff. |
| `docs/language/grammar.ebnf`, `docs/decisions/{README,0008-value-types}.md`, `docs/environment.md`, `docs/verification/TRUSTED_COMPUTING_BASE.md` and `docs/phases/phase-06*` | Grammar, decisions, tooling, trust inventory, report and evidence. |

## Validation

The Phase 5 resume sequence succeeded before edits. Both Cargo profiles passed 111 tests, including native examples and runtime failures. The earlier 46-command CLI comparison passed before and after implementation, including token, AST and MIR snapshots and the saved negative diagnostic streams.

| Command | Observed result |
| --- | --- |
| `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` | Passed without warnings |
| `cargo build --workspace` and `cargo test --workspace` | Debug build passed, 126 tests passed, 0 failed or ignored |
| `cargo build --workspace --release --frozen` and `cargo test --workspace --release --frozen` | Release build passed, 126 tests passed, 0 failed or ignored |
| `CARGO_NET_OFFLINE=true ./scripts/check.sh` | Locked checks, build and all 126 tests passed offline |
| `CARGO_NET_OFFLINE=true ./scripts/check-native.sh` | Five successful programs and three expected traps matched the interpreter in each native profile |
| `opt -passes=verify -disable-output <module.ll>` | All ten saved modules verified |
| `file` and `otool -L` | Ten ARM64 Mach-O example executables with only libSystem as a dynamic dependency |
| `cargo metadata --no-deps --frozen --format-version 1` | All ten local packages report 0.2.0 |

The 15 added tests consist of three parser tests, six semantic tests and six native/CLI tests. The parser regressions cover type arguments next to comparisons and assignment, nesting and malformed syntax. Tests also cover malformed sibling files, unbounded specialization, generic bodies without callers, aggregate copies, indexing side effects, negative bounds and native errors in a sibling source. See the [terminal transcript](phase-06-terminal.txt) for commands, individual tests and diagnostics.

### Observed output

```console
$ ./target/debug/verum --version
verum 0.2.0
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

An additional [generic recursion fixture](../../tests/compile_pass/nested_values.vrm) passed through both native profiles and the interpreter. Its nested `Option<Option<i32>>`, generic records holding arrays and recursive calls at two types produced `8 32 13 fallback 6` in all three runs. The transcript includes the commands.

The five [negative fixtures](../../tests/phase6) reported E0220 for immutable updates, E0250 for a missing import, E0246 for omitted `Yellow`, E0242 for a recursive layout and E0210 for the wrong field type. The [bounds program](../../tests/runtime/bounds.vrm) passed checking, printed `30` and then stopped with E0306 and exit status 1. The interpreter highlighted line 2, column 14. Native execution identified bytes 51..52. Prior overflow and zero-divisor failures retained E0301 and E0302.

## Benchmark

Run `cargo bench --frozen -p verum-codegen --bench emit -- object/values --measurement-time 5 --sample-size 50`. Criterion 0.7.0 ran 50 samples per profile with a three-second warmup and five-second measurement target on Apple M2 Pro, macOS ARM64, Rust 1.93.0 and LLVM 20.1.7.

| Values example | Estimate | Criterion interval |
| --- | ---: | ---: |
| MIR to object O0 | 1.4627 ms | 1.4605–1.4655 ms |
| MIR to object O2 | 2.0072 ms | 1.9256–2.1225 ms |

Timing starts at already specialized MIR. It includes LLVM setup, IR emission, verification, profile-specific passes and object emission. It excludes parsing, checking, specialization, linking, file I/O and execution. The results describe this workload on one host.

## Remaining work and boundary

[Limitations](../../KNOWN_LIMITATIONS.md) include finite layouts, flat patterns, fixed arrays, unconstrained generics and one level of modules. Linux validation remains pending. These tests provide no formal guarantee. Phase 6 ends at the local v0.2.0 milestone. The next authorized work would begin with Phase 7 toward v0.3.0, automatic verification with Z3. No verification implementation started.
