# Compiler architecture

## Implemented boundary

Twelve workspace crates implement the frontend, MIR, verifier, interpreter, native backend and runtime.

- `verum-diagnostics` owns `SourceFile`, `FileId`, validated `Span` values, structured errors and Ariadne rendering. `SourceFile::span` rejects invalid UTF-8 ranges. `SourceFile::slice` rejects a span from another file ID.
- `verum-lexer` exposes `lex(&SourceFile) -> Lexed`. A forward-only cursor consumes at least one scalar per scan. The output contains ordered tokens with a single final EOF and a separate list of lexical errors. Spans preserve raw spellings, including escapes. Strings also carry decoded values. The lexer performs no I/O.
- `verum-ast` owns the surface syntax and deterministic tree display. `Node<T>` pairs values with source spans. The root covers the full snapshot. Function names, parameters, named types, statements, blocks, expressions and operators preserve their own spans. The AST depends only on diagnostics.
- `verum-parser` exposes `parse(&SourceFile, &Lexed) -> Parsed`. Pass the lexer result for the same snapshot, including EOF. The parser propagates lexical errors without parsing. Otherwise, recursive descent handles functions, blocks and statements. Pratt parsing groups expressions. A partial program can accompany errors for use in tools. Callers must check `errors`.
- `verum-types` exposes `check(&Parsed) -> Result<TypedProgram, Vec<Diagnostic>>`. It rejects any recovered program with errors. A successful result borrows the syntax and stores definition IDs, signatures and local and expression types with substitutions for generic instances. See [ADR 0005](docs/decisions/0005-static-semantics.md).
- `verum-mir` exposes `lower(&TypedProgram) -> Program`. The graph owns functions, local types, constants and source spans. Its text dump is a debugging view.
- `verum-verify` consumes typed HIR and constructs the MIR it checks. It produces source-mapped conditions in a typed expression graph. A separate encoder writes SMT-LIB and a `Solver` implementation invokes Z3. See [ADR 0009](docs/decisions/0009-refinements.md).
- `verum-interpreter` exposes `run(&Program, &mut impl Write, Option<u64>) -> Result<(), Diagnostic>`. It executes the graph and reports the first trap. It has no dependency on a native backend.
- `verum-codegen` accepts the checked MIR graph. `emit` produces verified LLVM IR or native object bytes. `build` emits an object and links a host executable.
- `verum-runtime` implements a small versioned C ABI in Rust. The compiler embeds a static archive to make native builds independent of installation paths.
- `verum-cli` owns argument parsing, file access, output and exit status. Each command loads a root snapshot with ID 0. After parsing, commands that require checking also load sibling modules with distinct file IDs. On error, the CLI withholds the requested dump and renders at most 20 diagnostics. Library callers receive every diagnostic. A module diagnostic uses the corresponding path and snapshot.

[ADR 0003](docs/decisions/0003-lexer.md) covers lexing. [ADR 0004](docs/decisions/0004-parser.md) documents parsing, recovery and resource limits. [ADR 0006](docs/decisions/0006-mir-interpreter.md) covers lowering and execution. [ADR 0007](docs/decisions/0007-llvm-aot.md) specifies LLVM lowering and the native runtime. No solver is linked.

## Semantic passes

1. `resolve` collects function signatures, assigns deterministic source-order function and local IDs, checks annotations and resolves variable and call sites. The resolved high-level intermediate representation (HIR) consists of the original syntax and immutable-by-convention side tables keyed by span. The catalog interns finite nominal and fixed-array layouts and resolves module imports.
2. `flow` tracks definite and possible writes by local ID. Branches copy incoming facts and merge continuing paths. Loop checks handle zero iterations and repeated writes. A block reports whether control can continue after it.
3. `infer` checks expressions against expected types and synthesizes types when context is missing. `unify` merges compatible numeric literal variables and binds them to concrete types. Delayed constraints check operator domains after defaulting. The typed HIR maps each value expression span and local ID to a primitive, parameter or interned layout. A callee is represented by its enclosing call's target.
4. `arithmetic` checks integer subexpressions with checked `i128` operations and explicit target bounds. No supported target exceeds 64 bits. Failure of even the wider operation implies an out-of-range target result. Signed minima are handled before applying positive-literal bounds. A missing constant value leaves dynamic checks required.

5. `specialize` queues every non-generic function and discovers generic instances through call sites. A cache keyed by function and argument types supports ordinary recursion and deduplicates calls. Instance substitutions cover parameters, locals, expressions, results and calls. The language rejects unbounded layout or specialization growth.

Any resolution error blocks dataflow and type inference. Flow and inference can report independent problems together. Only well-typed expressions reach constant checks. The checker sorts errors by file, byte range and code and returns no typed result on failure. There is no solver dependency.

## Aggregate lowering

[ADR 0008](docs/decisions/0008-value-types.md) documents types, imports and layout. A match evaluates its subject once, compares tags in order and extracts payloads inside the selected arm. Exhaustiveness allows a final unconditional arm. Each arm writes a shared result and jumps to a join. `Pack` constructs arrays, records and tagged values in source evaluation order. `Read` and `Write` use a constant field or an index slot and known length. Compound updates evaluate the path and its checks before the right side and rebuild the modified root outward. LLVM uses checked element pointers within local slots. All modules share a single LLVM context and string pool for each invocation.

## MIR and execution

The builder lowers each checked function in source order. The first slots hold parameters. Source bindings retain their `LocalId` and each temporary has a type. Block zero is the entry. Instructions write constants, copies, unary or binary results and call results to slots. Exactly one jump, boolean branch or return closes each block. Instruction and terminator spans identify the originating operation or control-flow site. Integer operations carry checked semantics through the operand types.

Only continuing branches feed a join. Loop back edges reevaluate the condition. Logical operators branch around the right operand, copying the selected result to a shared temporary. Literal boolean conditions use the checker's fallthrough rules. Frame-local slots can be reused on successive iterations because the checker requires initialization before each read.

An iterative dispatch loop maintains a vector of frames. A frame stores the current block, next instruction, optional caller destination and typed slot storage. Calls suspend the caller, copy arguments and push a frame. Returns pop the callee and assign its result. An optional step budget covers the entire stack. The interpreter uses checked machine-width Rust integer operations independently of static constant folding. See the [execution rules](LANGUAGE_SPEC.md) for output, limits and traps.

## Pipeline and planned stages

A future `verum-compiler` driver will own source snapshots, target settings and compilation policy. It will invoke explicit stage functions and return artifacts and structured diagnostics. The CLI and language server will use the same driver. The CLI currently drives all stages below except independent certificate checking. It selects mandatory verification for annotations and explicit verification requests.

| Stage | Input → output | Responsibility |
| --- | --- | --- |
| Source and lexer | UTF-8 snapshot → tokens and diagnostics | Preserve spans and emit EOF even after recoverable errors. |
| Recursive descent and Pratt parser | Tokens → AST | Retain source structure, parse expressions by binding power and recover at safe boundaries. |
| Resolver and lowering | AST → HIR | Resolve names to stable definition IDs, expand surface syntax and preserve origins. |
| Inference and checking | HIR → typed HIR | Unify local types, check signatures and control flow, record machine widths and effects. |
| MIR lowering | Typed HIR → typed control-flow graph | Make evaluation order, short-circuit branches, calls, checks and exits explicit. |
| Refinements and contracts | Typed HIR and MIR → obligations | Derive path conditions and safety obligations using an independent logical representation. |
| Solver adapter | Obligations → per-obligation outcomes | Encode SMT-LIB 2, invoke Z3 with resource limits and decode models. No solver API in the type checker. |
| Proof checking and erasure | Checked program and evidence → executable subset | Apply mode policy. Check required certificates independently. Erase only computationally irrelevant terms. |
| Reference interpreter | MIR → values, effects or traps | Supply an independent execution path for differential tests. |
| Backend | MIR → LLVM IR → native object | Lower types and control flow, verify modules, optimize and emit for the selected target. |
| Linker | Objects and runtime ABI → executable | Link a standalone program using the system toolchain. |

## Verification flow

The resolver keeps base types for ordinary inference and retains source aliases and binding IDs. The verifier validates predicates and tracks symbolic slots through the lowered graph. A worklist carries a path guard and a stack of frames. Branches fork both. Calls without postconditions push a frame. Contracted calls use a fresh result constrained by the verified summary after checking the entry conditions. Each function also has a separate check with arbitrary inputs in its declared domain. Parameter slots are immutable. Flat arrays use symbolic scalar elements and conditional selection for reads and writes. Unsupported operations or resource limits stop generation before any export or executable output.

Each condition stores a span, check kind, guard, goal and optional witness terms. A later guard may include earlier mandatory checks. All results must be Proven. The solver sees a quantifier-free bit-vector query per obligation. `emit-smt` shares definitions with push/pop and resets between functions. The interpreter and backend receive the executable graph after removal of proof metadata and lemma functions and remapping of call targets. They preserve dynamic traps. Direct library users must enforce the CLI policy themselves. Static type checking or obtaining a MIR graph alone supplies no proof.

[ADR 0010](docs/decisions/0010-contracts.md) extends the Phase 7 verifier. Verification lowering records specification events before instructions or terminators, with lexical bindings keyed by their slot or ghost declaration span. Loop checkpoints record written slots and snapshot the scalar environment. Arbitrary values replace initialized writes before checking the invariant-preserving step and exit path. A back edge ends the path only after generating the induction and strict decrease obligations. The call graph excludes mutual recursion. Self-calls require a smaller measure before importing a summary.

## Source identity and errors

- Assign each immutable source snapshot a file ID. A span stores that ID and a half-open UTF-8 byte range `[start, end)` with both offsets on character boundaries. The end of file has an empty span at the byte length.
- Index line starts once. Resolve byte offsets to one-based lines and Unicode scalar columns for CLI presentation. Convert to the negotiated editor encoding only at the LSP boundary.
- Each stage returns data with diagnostics carrying a stable code, severity, primary span, explanation and optional secondary labels or reliable corrections. Sort by file order, range and code. Avoid depending on hash table iteration order.
- Recovery may preserve partial trees for tooling. Any error blocks executable output. Generated nodes retain the originating span so failures can be reported in source terms.

## Runtime and backend

The backend writes LLVM IR directly from MIR. Numeric IDs keep source names out of LLVM syntax. The emitter escapes literal bytes and interns identical decoded strings. Each function allocates its slots once in the entry block. Loads, stores and calls follow MIR order. Overflow intrinsics feed trap branches. Zero and signed-minimum guards precede division and remainder. The emitter uses ordered float comparisons except for unordered-or-unequal `!=`.

Inkwell parses the assembly in a fresh LLVM context, sets the host triple and target data layout and verifies the module. Release runs the O2 pipeline and verifies again. The target machine emits position-independent machine code into an in-memory object buffer. The debug path uses O0. The LLVM verifier validates IR structure. Interpreter comparisons exercise observable semantics.

Cargo builds the locked runtime package in a separate target directory as a static archive for the compiler target. The CLI embeds the archive. The driver stages that archive and the object in a private directory on the output filesystem and invokes `cc` directly. A successful link publishes the executable by rename. The temporary directory is removed on return, including ordinary failure paths. A C `main` wrapper invokes the internal Verum entry function. Only the compiler links shared LLVM.

The current ABI supports printing and arithmetic traps. Define managed representations before adding heap features. The initial collector will use precise roots, a shadow stack and non-moving mark-and-sweep with a single mutator. Record live references across all collection points. Later async work must include roots in suspended futures. Revisit memory ordering, safepoints and the GC model before enabling multiple mutators.

## Validation strategy

Test each stage against its own input representation. Add snapshots for syntax and diagnostics, properties and fuzzing for frontend progress and spans, compile-pass/fail suites for semantics, interpreter/native comparisons for codegen, negative and timeout cases for verification and stress tests for roots and collections. Every compiler bug gets a regression case. See the [trust boundaries](docs/verification/TRUSTED_COMPUTING_BASE.md) and [phase gates](ROADMAP.md).

## Managed execution

[ADR 0011](docs/decisions/0011-managed-heap.md) extends the runtime ABI with precise slot roots and managed node operations. The native runtime archive and interpreter share the collector. Execution comparisons check root publication and ABI agreement but can miss shared collector errors.

The [Lean collector](proofs/gc/Collector.lean) is independent of Cargo, Z3 and the runtime. [ADR 0012](docs/decisions/0012-finite-heap.md) defines the abstract state and refinement obligations.

[ADR 0013](docs/decisions/0013-standard-library.md) extends ABI v1 with vr1_std (operation name, two UTF-8 slices and an i64 to a pointer and i64 pair) and vr1_equal (two slices to i32). String results use byte length. Scalar results use a null pointer and value bits. Both engines dispatch to verum-runtime. The embedded source goes through the ordinary module pipeline.

[ADR 0014](docs/decisions/0014-async.md) adds async flags to AST and MIR, validates direct awaits during resolution and emits `vr1_async_enter` and `vr1_async_leave` around each async frame. Interpreter frame teardown performs the same cleanup on errors. Scope operations use vr1_std. Tokio's executor polls jobs while the Verum stack is parked.

[ADR 0015](docs/decisions/0015-http.md) routes HTTP primitives through vr1_std to a bounded Tokio/Hyper queue. A channel returns owned response bytes to each connection. New vr1_text_enter and vr1_text_leave calls bracket native functions with string or aggregate slots and scalar results. Functions returning strings or aggregates allocate into an enclosing region. This preserves pointers across value returns and reclaims per-handler text.

[ADR 0016](docs/decisions/0016-indices.md) defines a separate terminating index language. The type catalog evaluates spanned sums and products before layout interning. The checker validates finite literals, projection bounds and equality witnesses before lowering. LLVM represents Fin with 32 bits and Eq as a Unit token. The independent [Lean model](proofs/indices/Indices.lean) checks normalization and reflection.

[ADR 0017](docs/decisions/0017-certificates.md) separates verum-proof, a small integer derivation checker, from the CLI producer, MIR projection and private native rebuild. Checking proof steps needs no SMT engine or LLVM. The CLI also checks artifact correspondence and uses the local backend for that step.

## Local package management

[ADR 0018](docs/decisions/0018-packages.md) places manifest parsing, graph
resolution and lock checking in the CLI. The module loader consumes the
resolved source paths. Library builds emit relocatable LLVM objects with
compiler private symbols. Applications compile their dependency sources in
the same unit. The output cache uses the emitted object and toolchain
fingerprints after normal checking and verification.


## Editor integration

The CLI language server owns document snapshots and reuses the lexer, parser,
type checker and verifier. It maps byte spans to UTF-16 LSP positions.
Resolved local IDs and call targets drive navigation. Rename rechecks the
edited snapshot and refuses untracked occurrences. The editor package supplies
a TextMate grammar and a small stdio client. See [ADR 0019](docs/decisions/0019-editor-tools.md).

## Reference application I/O

[ADR 0020](docs/decisions/0020-reference-io.md) places physical line input,
CSV field parsing and PostgreSQL process integration in the shared runtime.
The compiler routes these operations through the existing standard ABI.
The PostgreSQL adapter invokes psql directly and passes values as quoted
psql variables. External effects remain outside the scalar verifier.
