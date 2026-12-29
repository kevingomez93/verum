# Trusted computing base and verification policy

## Current assurance

Phase 8 checks the generated conditions for [the specified fragment](../../LANGUAGE_SPEC.md#progressive-verification). A successful `verify` with goals means Z3 returned unsat for every negated goal under its path assumptions. The claim is conditional on correct lowering, the logic model and trusted solver. An empty set of obligations is explicitly reported. An AST dump establishes only parser acceptance. Unannotated Standard programs can still trap. Recovered syntax never authorizes compilation.

CLI behavior depends on the Rust 1.93.0 compiler, standard library and Cargo, the platform SDK, linker, loader, OS, hardware, and the dependency sources identified by `Cargo.lock`. The CLI depends on Clap 4.5.54, clap_builder 4.5.54, clap_lex 0.7.7 and anstyle 1.0.15. The frontend trusts the local lexer, source-span implementation, recursive descent and Pratt parser, AST representation, tree formatter, name resolver, type unifier, control-flow analysis and constant arithmetic checker, plus unicode-ident 1.0.27 for identifier classification. Rendering depends on Ariadne 0.5.1, unicode-width 0.1.14 and yansi 1.0.1. Criterion 0.7.0 and its development dependencies are outside the shipped binary. See `cargo tree --workspace -e normal --locked` for the active graph. rustup and the distribution channels are trusted during bootstrap. Formatting, linting, integration tests and host timing measurements supply engineering evidence only.

The verification boundary includes resolution of refinements, HIR-to-MIR lowering, the symbolic evaluator, term construction, SMT-LIB encoding, trusted `z3` on PATH (tested locally with 4.15.1), process status, timeout handling and response decoding. Model formatting affects diagnostics. Only the initial unsat response can establish a goal. The CLI rejects an unexpected response, diagnostic or failing process. Export needs no solver and supplies no proof. Z3 results alone have no independent certificate. The separate experimental VProof kernel checks a restricted straight-line MIR fragment.

For each function, parameter refinements and preconditions describe the assumed domain. Contradictory assumptions can give vacuous implications. Every compiled direct call checks the actuals. Entry preconditions are required for `main`. There is no external input API. Future boundary values require runtime validation. Value copies and immutable parameters rule out aliasing in this fragment. Loop and direct recursion claims are conditional on the induction and ranking rules in [ADR 0010](../decisions/0010-contracts.md). Safety of console output, external effects, resource availability, termination of arbitrary source programs and correspondence to the native artifact are outside the claim. See [ADR 0009](../decisions/0009-refinements.md).

The trusted verification code now includes lexical scope capture, loop write-set collection, snapshot semantics, replacement of loop-written slots with arbitrary values, proof of invariant initialization and preservation, and strict descent under the active guard. Function summaries are conditional on every function body passing independently. The verifier checks recursive decreases and rejects mutual recursion. Abstract model values can expose insufficient contracts without demonstrating a reachable runtime error.

Purity checks, expansion of total scalar helpers, checked logical arguments, lemma ordering, ghost isolation and erasure are also trusted. The compiler removes proof-only functions and remaps surviving calls. Assertions do not run in generated code. Safety guards remain. The termination result assumes sufficient stack, memory and time, and that I/O returns. It does not cover interpreter step limits, native stack exhaustion or arbitrary effects.

Static checking assumes the input is from the lexer and parser for immutable source snapshots, with unique file IDs and node spans within each side table. The checker relies on Rust checked integer operations, target-width bounds, float parsing and the declared static signature of `println`. The current flow rules assume no aliasing, no assignment expressions, no loop breaks and no mutable captures. Revisit the rules when introducing those features.

Phase 6 also trusts the module loader, import resolution, interning and substitution of nominal layouts, pattern coverage checks and instance selection. The compiler must preserve field order, tag values, active payload selection, value isolation, index evaluation order and every bounds guard. The interpreter checks the index before indexing its storage. Native code branches to E0306 before computing the address. See [ADR 0008](../decisions/0008-value-types.md). These Phase 6 aggregate layouts exclude managed handles. Module files and executable inputs must come from trusted locations.

Reference execution additionally trusts MIR lowering, including type and span preservation, control-flow edges, function indices and slot initialization. Pass only unchanged successful checker output to lowering. The interpreter trusts that graph, its frame dispatch, Rust checked machine integers, float arithmetic, equality, formatting and the supplied output writer. Its resource limits do not ensure termination or memory safety of arbitrary future backends.

Native compilation additionally trusts the direct IR emitter, Inkwell 0.8.0, llvm-sys 201.1.2, shared LLVM 20.1.7 on the tested host, its optimizer and target machine, the system `cc` driver and linker, and the Rust runtime archive built by `crates/verum-codegen/build.rs`. The compiler expects a trusted toolchain, PATH and output directory. Runtime assumptions include matching calling conventions, native widths, sufficient stack space and immutable literal storage. Each distinct decoded byte string has a unique address in a single module. [ABI v1](../decisions/0007-llvm-aot.md) documents the raw pointer invariant, reserved export names and failure behavior. Generated programs run with the user's OS permissions.

LLVM module verification checks IR structure. It cannot establish source equivalence, absence of poison, arithmetic correctness or runtime ABI safety. The interpreter/native comparison shares the frontend and lowering. Agreement cannot detect all shared defects. The dynamic 8-bit test uses wider arithmetic with explicit bounds and the static tests use checked Rust primitives. These are empirical checks only.

## Implemented modes

| Mode | Required behavior |
| --- | --- |
| Standard | Enforce static typing and mandatory runtime safety checks. Reject unsupported language constructs. |
| Verified | Additionally discharge all required refinement and explicit contract obligations. Reject compilation if any remain unproven. |
| Strict | Apply the declared verification policy to every operation in scope. Fail explicitly if coverage or reasoning is unsupported. |

The unit is the selected scope. An annotation automatically strengthens Standard to Verified. Verified and Strict both check all supported operations in Phase 8. `verify` always selects the full policy. CLI execution, compilation and MIR output require all selected goals. Library consumers must enforce the same policy before using raw MIR. All modes preserve runtime checks.

## Evidence and failure handling

- Each obligation has source provenance, assumptions, a precise goal and a result of **Proven**, **Disproven** (include a counterexample if available), **Unknown**, **Timeout** or **Unsupported**. Only Proven discharges an obligation. Solver errors, invalid responses and missing results fail closed.
- Check satisfiability of path assumptions conjoined with the negated goal. Preserve machine widths through bit-vectors or explicit range and overflow conditions. Account for side effects, aliasing, loops and termination. Reject reasoning outside the supported fragment.
- A solver-based source claim relies on the source semantics, frontend, obligation generator, SMT encoding, solver and result decoder. Record assumptions and versions. Independent proof checking requires a small kernel, validated rules and a binding to the exact artifact. A solver response alone supplies no independent certificate.
- The current verification trusts MIR lowering. Erasure, LLVM optimization, linking, runtime behavior and platform assumptions require separate evidence. Track IR verification, translation validation and machine-code verification separately.
- Separate a Lean heap model, an abstract collector, its Rust implementation and generated root handling. Each transition needs a refinement argument. Model proofs cover only their stated heap, root and concurrency assumptions. Revisit those assumptions for async and multiple mutators.
- Never admit unfinished proofs into production. Keep the trusted logical fragment pure and terminating. Update this inventory with every new trust dependency and every change in claim scope.

## Managed execution

The descriptor, worklist, sweeping, allocator, compiler-generated shadow roots and single-mutator safepoint rules in [ADR 0011](../decisions/0011-managed-heap.md) are trusted. Gc operations are outside the contract verifier. Reference copies alias mutable edges. The scalar verifier's value-isolation assumptions must never be extended to those handles without a heap semantics.

## Abstract collection

[Collector.lean](../../proofs/gc/Collector.lean) trusts Lean 4.19.0, its kernel and imported Std declarations. The printed theorem dependencies are subsets of propext, Classical.choice and Quot.sound. The executable guard examples are tests. The seven universal results concern the finite model and its closure algorithm under fixed roots, complete edge information and no intervening mutation. [ADR 0012](../decisions/0012-finite-heap.md) lists outstanding Rust and compiler simulation obligations. Allocation limits, memory exhaustion, execution time, concurrency and native behavior are outside these theorems.

### Standard library

The compiler trusts the UTF-8 slice ABI, native text lifetimes, primitive signatures, serde_json and OS services. Interpreter and native code share the Rust operations. Verified scalar inputs are fresh arbitrary values even when derived from literals by a parser. Runtime range checks establish the path conditions used for refined bindings. Verification does not establish provenance, parsing success, file permissions or absence of I/O errors.

### Async runtime

Tokio scheduling, file workers and the scope ABI are trusted for asynchronous execution. The verifier rejects async units. A parked Verum call retains ordinary frames and roots. Tokio futures contain owned scalar or text data and cannot trace, allocate or mutate managed cells. The abstract collector model has unchanged assumptions and proves no scheduling or cancellation property.

### HTTP and text lifetimes

Hyper, Tokio, header parsing, connection admission, body limits and application validation are outside the proof kernel. Transport jobs own buffers. Native text lifetime safety depends on value-only parameters, enclosing pools for string-bearing returns and services copying retained inputs. Tests measure behavior without establishing memory safety or protocol correctness.

### Index evaluation

The Rust parser, checked u32 evaluator, finite-literal checks, type equality and lowering are trusted. [The Lean model](../../proofs/indices/Indices.lean) proves that successful evaluation agrees with natural-number interpretation and yields a bounded result. Equal normal forms imply equal denotations. Valid indices remain within the denoted bound. This is independent of SMT and does not prove a correspondence with Rust.

### VProof v1

The [proof kernel](../../crates/verum-proof/src/lib.rs) trusts Rust checked i32 arithmetic, memory safety and the rule definitions. Deserialization trusts serde_json and serde. Source correspondence additionally trusts the frontend, proof erasure and MIR projection. Binary correspondence trusts the local code generator, runtime archive, system linker, byte comparison and stable input files. No executable is run during checking. See [scope and future translation validation](VPROOF.md).

## Local packages

The CLI trusts local manifest and source reads, semver matching and SHA-256
fingerprints for dependency resolution and cache reuse. Lockfiles record
content identities and do not authenticate package authors. Cache records
assume a trusted local project. Mandatory verification runs before cache
lookup. The language proof kernel remains independent of package resolution.


## Editor tools

The language server and VS Code client present advisory results. They reuse
compiler analysis and the existing solver adapter. Editor output cannot
authorize compilation, execution or certificate acceptance. The formatter
checks token preservation, which is a test of its proposed edit and provides
no new language or compiler proof.

## Reference application I/O and release review

Line input, CSV parsing, psql process execution, SQL templates and PostgreSQL
are trusted external operations. Their results require runtime validation.
The psql adapter uses quoted literal variables for values, and trusts the
script and executable. No database transaction or service behavior is
proved by the scalar verifier. See [the release review](RELEASE_ASSURANCE.md).
