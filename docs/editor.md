# Editor tools

Build with `cargo build --workspace --locked`. The language server is
`target/debug/verum lsp`. It speaks LSP over standard input and output with
UTF-8 Content-Length frames and UTF-16 positions. Open documents are sent as
full snapshots. Open sibling modules override their disk contents. Package
resolution is read-only and never creates or updates a lockfile.

## VS Code

Open an extension development window from the repository root with

```sh
code --extensionDevelopmentPath="$PWD/editors/vscode" "$PWD"
```

Set `verum.executablePath` to the absolute path of `target/debug/verum`.
The default is `verum` on PATH. Install Z3 on PATH for verification diagnostics.
Open a file with the `.vrm` extension. Use Format Document, Go to Definition,
Find All References, Rename Symbol, or hover over a binding or function.
Inferred binding types appear as inlay hints. Documentation comments directly
above a function may use `///`. The command palette entry
**Verum: Show Verification Counterexamples** opens a table of model values.

An abstract counterexample can represent a state permitted by a weak
invariant or contract. Check the diagnostic and the relevant assumptions
before treating the values as a reachable execution.

## Formatter

```sh
./target/debug/verum fmt FILE.vrm
./target/debug/verum fmt --check FILE.vrm
```

Formatting edits the named file in place. Check mode never writes. The
formatter normalizes indentation and unambiguous token spacing, preserves
literal spelling and comments, and adds a final newline. It refuses invalid
syntax or a change to the token stream. Angle brackets and some unary
operator spacing are preserved when their role is ambiguous.

## Language server scope

The server supports formatting, completion, hover, definition, references,
rename and inlay hints. Compiler diagnostics carry codes, ranges and help.
Annotated programs also run the existing Z3 verification checks. The custom
`verum/counterexamples` request returns model assignments for the active
document. The server does not emit proof artifacts.

Navigation requires a successfully resolved compilation unit. During
incomplete edits completion falls back to declaration tokens and keywords.
Rename is limited to local bindings and root functions whose occurrences
are confined to the current file. It refuses names used in untracked syntax,
including some specifications, and rejects collisions. Rename changes are
rechecked before being returned. Cross-file rename and a persistent workspace
index remain future work.

The server currently processes requests and verification synchronously.
Large verification workloads can delay editor responses. The VS Code client
implements the advertised subset of LSP and has no external npm dependencies.

## Checks

```sh
./scripts/check-ide.py
node --test editors/vscode/test/*.test.js
node --check editors/vscode/extension.js
```

The Python check launches the built server and exercises real protocol
requests, diagnostics, formatting, navigation, rename and unsaved modules.
The Node tests exercise framing. Interactive VS Code UI behavior requires an
extension development host.
