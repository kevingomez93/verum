# v1.0.0 assurance review

## Stable scope

The 1.x compatibility commitment covers documented Verum syntax, source
semantics and CLI behavior in LANGUAGE_SPEC.md and the language grammar.
Unsupported constructs are rejected. Experimental VProof, internal Rust APIs,
the private runtime ABI, debugging dumps and editor protocol extensions may
change. The tested release host is macOS arm64 with LLVM 20.1 and Z3 4.15.1.
Other hosts require their own validation.

## Claims and evidence

| Area | Evidence | Boundary |
| --- | --- | --- |
| Scalar contracts and safety | Z3 discharges every generated negated goal, or compilation fails | Conditional on correct frontend, obligation generation, SMT encoding and Z3 |
| Loops and recursion | Induction and decreasing measures in the supported fragment | Assumes the declared domain, sufficient resources and returning external operations |
| GC | Lean proofs of the finite heap model, plus stress and parity tests | No refinement proof for Rust heap, shadow roots or native code |
| Closed indices | Lean normalization and reflection results, checked evaluator tests | Rust implementation correspondence remains trusted |
| VProof | Independent finite i32 MIR derivation replay and local binary comparison | Experimental, no proof of LLVM or machine semantics |
| Native execution | LLVM structural verification and differential tests | No end-to-end compiler correctness proof |
| External I/O | Runtime validation, integration tests and explicit failure status | No proof of database, HTTP, filesystem or OS behavior |

Only a Proven solver result discharges an obligation. Unknown, timeout,
unsupported reasoning and solver errors reject compilation. Standard programs
without annotations retain dynamic checks. Annotations trigger mandatory
verification. Strict and Verified currently check the same supported unit.

## Release gate

Run the commands in STATUS.md and the Phase 18 and 19 reports. Review the
[trusted computing base](TRUSTED_COMPUTING_BASE.md) and
[limitations](../../KNOWN_LIMITATIONS.md). The release does not claim
verification of arbitrary programs, absence of resource exhaustion,
or a verified native compiler. Tests and measurements are engineering evidence.
