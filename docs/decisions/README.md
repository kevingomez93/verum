# Architecture decisions

| ID | Decision | State |
| --- | --- | --- |
| [0001](0001-workspace.md) | Incremental workspace and dependency pins | Accepted |
| [0002](0002-stage-boundaries.md) | Compiler stages and assurance boundaries | Accepted |
| [0003](0003-lexer.md) | Lexical rules, source identity and recovery | Accepted |
| [0004](0004-parser.md) | Spanned syntax, Pratt parsing and recovery | Accepted |
| [0005](0005-static-semantics.md) | Resolved and typed HIR, flow analysis and arithmetic | Accepted |
| [0006](0006-mir-interpreter.md) | Typed control flow, reference execution and runtime traps | Accepted |
| [0007](0007-llvm-aot.md) | Host LLVM code generation and native runtime ABI v1 | Accepted |
| [0008](0008-value-types.md) | Value layouts, specialization and module boundaries | Accepted |
| [0009](0009-refinements.md) | Loop-free MIR verification with bit-vectors and Z3 | Accepted |
| [0010](0010-contracts.md) | Inductive contracts, modular calls and proof erasure | Accepted |
| [0011](0011-managed-heap.md) | Precise single-mutator collector and root ABI | Accepted |
| [0012](0012-finite-heap.md) | Finite heap model and refinement plan | Accepted |
| [0013](0013-standard-library.md) | Embedded standard library and input validation | Accepted |
| [0014](0014-async.md) | Scoped asynchronous execution | Accepted |
| [0015](0015-http.md) | Native HTTP API | Accepted |
| [0016](0016-indices.md) | Closed natural indices | Accepted |
| [0017](0017-certificates.md) | Experimental proof-carrying code | Accepted |
| [0018](0018-packages.md) | Local package graphs and build cache | Accepted |
| [0019](0019-editor-tools.md) | Formatter and language server | Accepted |
| [0020](0020-reference-io.md) | Reference application I/O | Accepted |
| [0021](0021-release-scope.md) | Stable release scope | Accepted |

For each consequential change, add a file named `NNNN-short-title.md` and link it here. Include date, status, context, decision, alternatives, consequences and validation evidence. Use Proposed, Accepted, Rejected or Superseded. Preserve historical decisions and link both records when replacing one.
