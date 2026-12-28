# VProof v1

The statement is that executing a specified finite sequence of integer register operations produces the listed results and intended output lines without a checked arithmetic trap. Printing describes a request to write, with no assumption that a device succeeds.

The UTF-8 JSON object carries `format` equal to `verum-i32-v1`, a boolean `release`, the entire `source` string and an ordered `steps` array. A step has a destination register `dst`, a tagged `rule` and a tagged `conclusion`. For example

```json
{"dst":0,"rule":{"Mul":[0,2]},"conclusion":{"Int":42}}
```

Start with all registers undefined. Resolve all premises before assigning the destination. Literal provides a signed i32. Copy and Neg read one defined integer register. Add, Sub, Mul, Div and Rem read two. Division truncates toward zero. Overflow, division by zero and the minimum signed value divided or reduced modulo minus one fail. An Int conclusion must equal that result. Print reads a nonempty list of registers, checks the Line list and clears the destination. Unit checks the Unit token and clears the destination. The kernel requires 1–4096 steps and indices below 4096. The file limit is 1 MiB and source limit is 64 KiB.

The CLI requires one unannotated synchronous main without imports, a single returning block and supported types and operations. Reflexivity becomes Unit. A validator checks each conclusion, reconstructs checked MIR from the embedded source, compares every destination and rule and links a private executable at the selected profile. The adjacent file must match its bytes. No file path comes from JSON. The binary is never invoked by verification.

## Assurance boundaries

Source-level refinements and contracts remain a separate Z3 workflow. This kernel checks an IR projection. Matching a rebuild detects substitution relative to that toolchain, with no publisher identity claim. A different valid proof and matching artifact may also pass. Compiler bugs could be reproduced identically.

A next translation-validation step would extract typed SSA before and after optimization, compare observable outputs and traps for each reachable input and reject unsupported LLVM operations. For the closed fragment, a separate evaluator could replay the generated straight-line subset and compare the same trace. Machine-code assurance would also need a target semantics, checked lowering and explicit models for the linked runtime, ABI and OS. Neither translation nor machine execution has been proved here.
