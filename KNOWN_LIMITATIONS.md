# Known limitations

## Managed runtime · v0.4.0

- The verified scope covers the entire compilation unit. An unrelated unsupported function can prevent verification of an annotated program. Explicit Verified and Strict currently enforce the same safety checks. Unannotated Standard supports the wider executable language.
- Verified programs can use integer and boolean values and flat arrays of 1–256 scalars. Generic functions, general aggregate operations, floats and string reasoning remain unsupported in this scope. Predicates exclude division, remainder, indexing and arbitrary calls. Logical pure helpers must be total single-expression definitions in the supported fragment. Scalar aliases are restricted to root bindings, parameters and results.
- Loops need an integer measure on cyclic paths and sufficiently strong inductive invariants. Direct recursion requires a postcondition and a decreasing measure. Mutual recursion, tuple measures and general termination inference are unavailable. Termination assumes sufficient resources and returning external operations.
- An abstract counterexample can be a state admitted by a weak invariant or contract. Check reachability before treating it as an executable failure. Ghost values are immutable. Lemmas are root Unit functions and can only invoke earlier lemmas. Proof statements in statically discarded branches are rejected.
- Per-function analysis limits include 512 scalar symbols including abstract inputs, 2,048 slots per frame, 32 frames, 64 pending paths, 16,384 steps, 32,768 graph nodes 1,024 source proof checkpoints and 1,024 goals. Path growth is exponential in the worst case. The compiler rejects excessive analyses as Unsupported. Exact predicate arithmetic is limited to 512 bits.
- Z3 is external and trusted. The time budget applies per goal, including process overhead. A second query retrieves values after sat when possible. No total verification deadline is imposed. A missing solver, malformed answer or timeout cannot authorize a required goal. A contradictory function domain can give vacuous proofs. Check domain feasibility separately.

- See `verum --help` for commands. AST output confirms syntax only. Execution uses the reference interpreter or a native host executable.
- One compilation unit consists of a root file and explicitly declared sibling or inline modules. Imports name one function or data type. Nested modules, visibility controls and reexports are unsupported. Calls must name functions or constructors. First-class functions and casts are unsupported. `run` and `emit-llvm` require `main`; package builds also support `lib.vrm`. Built-ins include `println` and managed node operations. There is no input API.
- The interpreter caps the stack at 4,096 frames including `main`. Each frame allocates space for all local and temporary slots. There is no tail-call optimization, memory quota or output quota. Use `--max-steps` to bound MIR operations. By default there is no step limit. The interpreter provides no sandbox.
- Initialization analysis accounts for control flow and literal boolean conditions. It does not solve predicates or infer correlations between separate conditions. It can reject programs whose safety needs such reasoning. All branches and operands receive static checks.
- Static evaluation covers integer constant subexpressions and immutable constant initializers. Dynamic integer checks trap at execution time. Float operations may produce infinities or NaNs. NaN payloads and native representations are unspecified.
- Resolution errors stop dependent checks. Type errors prevent constant arithmetic checks. Correct earlier diagnostics and rerun to surface any remaining errors.
- The [grammar](docs/language/grammar.ebnf) supports flat variant patterns with payload bindings, boolean patterns and wildcards. No nested patterns, guards, destructuring declarations, or arbitrary tail expressions. A final match without a semicolon returns its value.
- Generic parameters have no trait bounds or overloaded operations. Inference uses result context and arguments in source order. Add explicit type arguments or annotations when inference lacks information. Only primitive values support equality and printable primitives exclude Unit.
- Arrays have fixed length and i32 indices. Structs and enums require nonempty declarations and finite inline layouts. Managed nodes are single-mutator and limited to a scalar and one edge. No managed aggregate fields, concurrent collection, slicing or user-defined memory layouts. Slot lifetime may retain dead nodes. Managed allocation errors are trapped but arbitrary host memory exhaustion is outside this guarantee. Layout depth is capped at 48, the size estimate at 65,536 scalar slots and the layout table at 16,384 entries. Specialization stops when adding an instance would exceed the number of source functions plus 1,024.
- Statement nesting, recursive expression parsing and tree height are each limited to 64. Deep inputs yield E0106. Syntax recovery is best effort and may skip malformed regions or generate secondary diagnostics.
- Input must be UTF-8. The CLI reads each source file into memory. Tokens, AST nodes and diagnostics also occupy memory proportional to input size. Rendering stops after 20 errors.
- Strings are single-line. Numeric suffixes, raw strings and character literals are unsupported. Identifiers compare by exact spelling without normalization.
- Token, AST and MIR dumps are intended for debugging. Their text formats may evolve. Whitespace and comments remain available in source gaps and have no tokens.
- Native targets are host-only. There is no cross-compilation, debug symbol generation or external library ABI for Verum functions. Native recursion uses the system stack. Deep recursion and large frames can exhaust it. Native programs have no step budget. Arithmetic traps report a code and operator byte range. Console I/O failures can depend on OS signal behavior.
- The compiler embeds a Rust static archive and needs shared LLVM 20.1. A native build also needs `cc` and a writable output directory. The generated binary depends on the host OS libraries. Dynamic native strings live through the enclosing text region. Loops within a single region can retain distinct values.
- LLVM verification checks IR structure. Both execution paths share lowering and can share defects. The Z3 results concern the modeled conditions only. There is no independent proof checking or compiler correctness proof.
- The Lean proofs cover a finite mathematical heap and bounded closure algorithm. Rust worklist equivalence, allocator behavior and generated roots remain unproved.
- Only macOS arm64 was exercised. Linux x86_64 and ARM64 setup remains untested. Windows is a future target.
- Offline development requires the [local toolchain](docs/environment.md) and locked Cargo dependencies. The compiler is built locally and is not installed on PATH.
- The GitHub workflow covers macOS. Run `./scripts/check.sh`, `./scripts/check-native.sh` and `./scripts/check-verification.sh` locally.

## Standard library

Collections are fixed-capacity values with public fields and no deletion or resizing. Build them through library functions to maintain their invariants. String storage, JSON and file reads have no application-specific quota. I/O is synchronous and unsandboxed. The verifier models external scalar results conservatively. It cannot prove JSON parser correctness, I/O success, string properties or the generic library itself. Programs with refinements should use the scalar primitives directly.

## Asynchronous execution

Only built-in jobs can run concurrently. User-defined async calls are immediately awaited. Integer handles are scope-checked at runtime and provide no isolation from other code in that scope. Cancellation cannot interrupt an already started OS file read. Tokio may use a blocking worker for filesystem operations. The executor, all Verum code and the collector remain on one thread. No async correctness proof is available.

## HTTP

HTTP/1 closes each connection. There is no TLS, authentication, persistence or streaming API. The 64 connection slots, 64 KiB body cap and five-second connection timeout bound transport operations when Tokio is polled. Blocking Verum code can stall all clients. Shutdown drains submitted responses and rejects queued work. Request and response text is UTF-8. The example's shutdown route is for local testing. Native strings created within a long-running frame may remain until that frame exits.

## Closed indices

No symbolic Nat parameters, value-dependent functions over runtime arguments, general type-level evaluation or unrestricted equality rewriting. Vectors and matrices use fixed inline layouts. Equality witnesses occupy a Unit placeholder until optimization. The Lean model covers the abstract evaluator and excludes compiler implementation details.

## Certificates

VProof v1 handles a single straight-line i32 main, Unit placeholders and integer printing. Branches, general calls, contracts and external data are excluded. Rebuilding depends on local compiler, linker, target and runtime versions. A mismatch fails closed. The proof includes source and assumes no secrecy or authenticity. Reserve a new destination for each proof build.

## Local packages

Dependencies use local paths and a single module namespace. Remote registries,
multiple versions of one package and a public native library ABI are outside
the current design. A library object includes only functions instantiated
in that compilation. Cache entries save linking, while the compiler still
checks source and generates an object. Absolute dependency paths tie a lock
to the original location. The cache assumes a trusted local project.


## Editor tools

Navigation requires successful name and type checking. Rename is limited to
one file and refuses untracked occurrences, including some specification
references. Completion during incomplete edits uses lexical declarations.
The server runs verification synchronously and can delay responses on large
programs. The VS Code client implements a limited LSP feature set.

## Stable release boundaries

PostgreSQL queries spawn psql per call. The caller must trust SQL scripts and
the local executable. Parameters may be visible to other local processes.
The example API has no authentication and binds to loopback. The scheduler
has no durable queue or cross-process idempotency. CSV input is line-based
and excludes embedded newlines.

The benchmark cache measures reuse of linked outputs. Frontend checking and
code generation still run on a cache hit. Benchmark results are single-host
observations. The native compiler and collector implementation have no
end-to-end formal correctness proof. See the
[assurance review](docs/verification/RELEASE_ASSURANCE.md).
