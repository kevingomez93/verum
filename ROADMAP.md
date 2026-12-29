# Development roadmap

Implement one phase at a time. Phases 0 through 19 are complete. The requested target is v1.0.0. The [original requirements](docs/PROJECT_BRIEF.txt) give the full scope, examples and acceptance criteria for each numbered phase.

## Version milestones

| Version | Milestone | Plan |
| --- | --- | --- |
| v0.1.0 | First native AOT compiler | Through Phase 5 |
| v0.2.0 | Structs, enums and generics | Phase 6 |
| v0.3.0 | Automatic verification with Z3 | Phases 7–8 |
| v0.4.0 | Functional garbage collector | Phases 9–10 |
| v0.5.0 | Standard library | Phase 11 |
| v0.6.0 | Async/await | Phase 12 |
| v0.7.0 | First HTTP API | Phase 13 |
| v0.8.0 | Dependent types | Phase 14 |
| v0.9.0 | Experimental proof-carrying code | Phase 15 |
| v1.0.0 | Stable language with documented and verified guarantees | Phases 16–19 and [release assurance review](docs/verification/RELEASE_ASSURANCE.md) |

Version milestones group the engineering phases below. A version number alone makes no verification claim. Historical phase reports record the local package version at the time.

## Engineering phases

| Phase | Deliverable | Evidence required to finish |
| --- | --- | --- |
| 00 | Environment, architecture and CLI | Build, format, lint and tests pass. Help and version run locally. [Report](docs/phases/phase-00.md) |
| 01 | Lexer, spans and diagnostics | `verum tokens examples/hello_world/main.vrm` produces the expected stream. Test malformed literals, comments, Unicode, numeric boundaries and EOF. [Report](docs/phases/phase-01.md) |
| 02 | Parser and AST | Publish EBNF. Check Pratt precedence, recovery and valid/invalid snapshots. Dump Hello World with `verum ast`. [Report](docs/phases/phase-02.md) |
| 03 | Semantic analysis | `verum check` accepts and rejects fixtures covering scopes, initialization, primitive types, inference, mutation and returns. Specify checked arithmetic. [Report](docs/phases/phase-03.md) |
| 04 | Typed MIR and reference interpreter | Execute recursive calls, branches, loops and arithmetic. Detect invalid operations. [Report](docs/phases/phase-04.md) |
| 05 | LLVM native AOT | Link standalone Hello World and Fibonacci binaries. Verify architecture, output 55 and debug/release agreement with the interpreter. [Report](docs/phases/phase-05.md) |
| 06 | Value types and modules | Check aggregates, exhaustive matches, generics, Option, Result, arrays and imports. Document layout and mutation. [Report](docs/phases/phase-06.md) |
| 07 | Refinements and SMT | Export obligations. Prove and reject Positive examples. Test machine bounds, counterexamples, unknowns, timeouts and unsupported cases. [Report](docs/phases/phase-07.md) |
| 08 | Contracts and termination | Verify both correct and deliberately faulty examples for functions, array access, loops and decreases clauses. [Report](docs/phases/phase-08.md) |
| 09 | Precise single-mutator GC | Exercise roots, cycles, deep graphs, frequent collections, accounting and failure paths. [Report](docs/phases/phase-09.md) |
| 10 | Lean GC model | Prove the seven model properties and document the refinement gap to Rust and generated roots. [Report](docs/phases/phase-10.md) |
| 11 | Standard library | Test collections, I/O, math, strings, time and validation at JSON boundaries. [Report](docs/phases/phase-11.md) |
| 12 | Async and concurrency | Exercise tasks, timers, cancellation, channels and suspended roots with a single-threaded Tokio executor first. [Report](docs/phases/phase-12.md) |
| 13 | HTTP | Compile a Hyper-based service. Exercise actual requests, validation failures, concurrent load and graceful shutdown. [Report](docs/phases/phase-13.md) |
| 14 | Restricted dependent types | Check indexed vectors, Fin, equality and explicit proofs under documented normalization and termination rules. [Report](docs/phases/phase-14.md) |
| 15 | Proof-carrying code | Validate independently checkable certificates, artifact binding and erasure. Document source-to-native assurance gaps. [Report](docs/phases/phase-15.md) |
| 16 | Package manager | Reproduce local dependency builds with Verum.toml, lockfiles, workspace support and caching. [Report](docs/phases/phase-16.md) |
| 17 | Developer tools | Demonstrate formatting, editor navigation, language server features and actionable verification diagnostics. [Report](docs/phases/phase-17.md) |
| 18 | Performance | Publish reproducible compiler, runtime, GC and HTTP measurements with equivalent workloads and environment details. [Report](docs/phases/phase-18.md) |
| 19 | Reference applications | Run the calculator, banking logic, PostgreSQL REST API, scheduler and streaming data service. Record language limitations. [Report](docs/phases/phase-19.md) |

For each phase, run the workspace checks, exercise real supported behavior, record negative cases, update the project documents and write a numbered phase report. Split large phases into numbered subphases without skipping acceptance criteria. Wait for explicit approval before starting the next major phase.
