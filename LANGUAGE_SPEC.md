# Verum language specification · v1.0.0

**Status** — v1.0.0 implements Phases 0–19, including modular contracts, checked induction for loops and direct recursion, and proof-only statements. The [project brief](docs/PROJECT_BRIEF.txt) preserves the larger collection of examples. The [EBNF grammar](docs/language/grammar.ebnf) specifies the parser's accepted forms.

## Lexical rules · implemented

Source is UTF-8. Token spans use zero-based half-open byte ranges. Whitespace, `//` through the end of a line and nested `/* … */` comments separate tokens and do not appear in the stream. A single empty EOF token follows all source bytes, including trailing whitespace. The lexer recognizes CRLF as one line ending and also accepts LF, CR, vertical tab, form feed, NEL, U+2028 and U+2029.

### Names and reserved words

Identifiers start with `_` or a Unicode XID_Start scalar and continue with XID_Continue scalars. The lexer preserves the original spelling and case without normalization. `true` and `false` are boolean literals. The reserved words are

```text
fn let mut return if else while for in break continue
struct enum match use type where self async await
proof requires ensures invariant decreases ghost assert
```

Primitive type names, `println` and `result` are identifiers. Recognizing a keyword does not establish support for its syntax.

### Literals

- Decimal integers use ASCII digits. Lowercase prefixes `0b`, `0o` and `0x` select binary, octal and hexadecimal. Hex digits accept either case. A single underscore may separate consecutive digits of the same component, as in `0xff_FF`.
- Decimal floats need digits on both sides of a decimal point or an exponent, or both. An exponent uses `e` or `E`, an optional sign and one or more decimal digits. Examples include `1.25`, `1_000e-2` and `2.0E+3`. A dot outside this pattern is separate, so `1.foo` begins with an integer and a dot.
- Leading signs are separate operators. Numeric suffixes are unsupported. The lexer preserves arbitrary-length digit sequences without machine conversion. A malformed number such as `0b2`, `1__2`, `42abc` or `1e+` is an error.
- Double-quoted strings occupy one source line. Escapes are `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and `\u{H}` with one to six hexadecimal digits denoting a Unicode scalar. Surrogate code points and values above U+10FFFF are invalid. The token carries the decoded string and its span covers both quotes.

### Operators and punctuation

Choose the longest supported spelling at each position. Comment openers take priority over division. The following lists the complete set.

```text
+  -  *  /  %
==  !=  <  <=  >  >=  !  &&  ||
=  +=  -=  *=  /=  %=
(  )  {  }  [  ]  ,  ;  :  ::  .  ->  =>  #
```

### Errors

| Code | Meaning | Recovery |
| --- | --- | --- |
| E0001 | Unexpected character | Advance one scalar. |
| E0002 | Unterminated string | Resume at a line break or EOF. |
| E0003 | Invalid escape | Discard the invalid string. Continue checking escapes within it. Suppress a redundant E0002 for that string. |
| E0004 | Malformed numeric literal | Consume the malformed number and any adjacent identifier suffix. |
| E0005 | Unterminated block comment | Report the span from the unmatched opener through EOF. |

## Syntax · implemented

A source file contains functions, data declarations, refinements, modules and imports. Parameters require type annotations. A return type after `->` is optional. Parameter and argument lists allow trailing commas. Empty blocks are valid. No entry point is required to parse a file.

- Bindings start with `let`, optional `mut` and an identifier. Supply a type, an initializer, or both. A type without an initializer is valid syntax. Definite initialization is checked by `verum check`.
- A variable, field or indexed element can be assigned with `=`, `+=`, `-=`, `*=`, `/=` or `%=`. Assignments are statements. Bindings, assignments, expression statements and `return` require a semicolon. A return may omit the value.
- A standalone block, `if`, `else if`, `else` and `while` use braces. Conditions need no outer parentheses. A final `match` expression without a semicolon is shorthand for returning its value. Other expressions require a semicolon.
- Calls accept an expression as the callee, allowing `f()(x)` syntactically. Grouping parentheses survive as explicit nodes. The parser retains raw number spellings and decoded strings.
- A type is a primitive, a type parameter, a qualified or local data type with optional type arguments, or an array type. Root scalar annotations also accept refinement names. A function signature may end with zero or more `requires` expressions followed by zero or more `ensures` expressions and an optional `decreases` expression. `pure` is contextual before `fn`. A `proof fn` declares an erased lemma.

### Expression precedence

The first row binds most tightly. Binary operators at one level group from the left. For example, `a - b - c` groups as `(a - b) - c`.

| Power | Operators | Form |
| ---: | --- | --- |
| 8 | `(...)`, `.field`, `[index]` | Postfix call, projection or indexing |
| 7 | `!`, `-`, `+` | Prefix, right to left |
| 6 | `*`, `/`, `%` | Product |
| 5 | `+`, `-` | Sum |
| 4 | `<`, `<=`, `>`, `>=` | Comparison |
| 3 | `==`, `!=` | Equality |
| 2 | `&&` | Logical AND |
| 1 | `\|\|` | Logical OR |

### Syntax diagnostics

| Code | Meaning |
| --- | --- |
| E0100 | Expected a top-level declaration |
| E0101 | Missing or misplaced syntax, such as a delimiter, colon or semicolon |
| E0102 | Expected an identifier |
| E0103 | Expected an expression |
| E0104 | Binding lacks both type and initializer |
| E0105 | Invalid assignment target |
| E0106 | Statement nesting, expression recursion or expression tree height exceeded the current implementation limit of 64 |

Recovery may omit malformed statements and functions. Any diagnostic prevents a successful AST dump. The nesting limit is an implementation safeguard. No name, type, mutability, entry point or control-flow checks are implied.

## Static semantics · implemented

`verum check <FILE>` checks a root file and its declared modules. It also accepts a compilation unit with no entry point. If declared, `main` takes no parameters and returns `Unit`. The parser accepts programs that the checker rejects. A checker success supplies type information and resolved names for later compilation stages.

### Names and calls

- Collect every function signature before resolving bodies. Calls can refer to later declarations, including mutual recursion. A function name is unique within its module. `println` is a reserved built-in function in this namespace.
- Names compare by exact UTF-8 spelling without normalization. Function parameters and outermost body locals share one scope. Each nested block introduces a scope. Reject duplicates in one scope. A nested binding may shadow an outer one. Its initializer sees the enclosing binding because the new name becomes visible after initialization syntax.
- Look up a variable in the innermost enclosing scope first. Local names can hide function names. In this subset a call target must denote a function or variant constructor by name, optionally parenthesized. Function values and indirect calls are unsupported.
- User-defined calls require the declared number of arguments and matching argument types. `println` accepts one or more integer, float, boolean or string arguments and returns `Unit`.

### Inference and operators

Each parameter has a declared type. A local with an annotation is checked against it. A local with only an initializer takes its type. A binding has one type across all uses, independent of control flow. Calls, returns, assignments, operands and annotations constrain numeric literals across the function, including through aliases. An unsolved integer defaults to `i32` and a float defaults to `f64`. A numeric literal never changes class from integer to float or vice versa.

| Form | Required operands | Result |
| --- | --- | --- |
| `+`, `-`, `*`, `/` | Two numbers of the same type | Operand type |
| `%` | Two integers of the same type | Operand type |
| Prefix `+` | Number | Operand type |
| Prefix `-` | Signed integer or float | Operand type |
| `<`, `<=`, `>`, `>=` | Two numbers of the same type | `bool` |
| `==`, `!=` | Two values of the same primitive type | `bool` |
| Logical AND, OR and NOT | Boolean operands | `bool` |

Plain assignment requires the binding's type. Compound assignment also requires the underlying arithmetic operator to be valid. There is no implicit string concatenation or truthiness.

### Initialization, reachability and returns

- Parameters are initialized and immutable. A `let` binding with no initializer may receive a first plain assignment. A read, including the left side of compound assignment, requires initialization on every continuing path. Any possible prior assignment prevents writing an immutable binding again.
- At a branch join, intersect definite initialization and union possible writes across paths that can reach the join. A returning branch contributes no fallthrough state. An omitted `else` normally retains the incoming state.
- A loop can run zero times. An assignment to an outer immutable binding cannot reach a loop back edge because a later iteration could repeat it. Loop-local declarations start fresh. With no `break` in the grammar, `while true` has no normal exit.
- Literal `true` and `false` conditions, including parentheses, affect fallthrough. Other conditions are conservative. All syntactic branches and both boolean operands are statically checked, even where execution can skip evaluation.
- A bare return supplies `Unit`. An omitted function result means `Unit`. Every explicit return must match the result type. Reject a non-Unit function that can reach its closing brace. Reject statements after an unconditional return, a diverging loop or branches that both terminate.

## Value types and modules · v0.2.0

### Structs, enums and copies

```text
struct Pair<T> { left: T, right: T }
enum Message<T> { Empty, Data(T), Range(T, T) }

fn choose<T>(m: Message<T>, fallback: T) -> T {
    match m {
        Message::Empty => fallback,
        Message::Data(v) => v,
        Message::Range(_, last) => last,
    }
}
```

Types have nominal identity. Constructors for nonempty structs specify each named field exactly once, as in `Pair { right: 2, left: 1 }`. Evaluate expressions in written order. Store fields in declaration order. Project using `pair.left`. Enum variants may be empty or have positional payloads. Construct them with `Message::Empty` or `Message::Range(1, 2)`. Enums require at least one variant. Field, variant and generic parameter names must be distinct within their respective lists. Recursive inline containment is invalid.

Bindings, argument passing, pattern captures, assignments and returns copy values, including nested aggregates. Mutating an element or field requires a mutable, initialized root. The target path is evaluated once before the right side, including its bounds checks. A compound update uses checked arithmetic. The interpreter uses owned nested values. LLVM stores unpacked records with target padding, an i32 tag followed by the ordered payload fields of all variants, and inline array elements. Tags start at zero. Inactive payloads cannot be observed. These layouts are internal. There are no source references, borrowing, aliasing through aggregate copies, managed objects or stable external aggregate ABI. Sharing immutable string bytes is unobservable.

### Generic checking and specialization

Type parameters are declared in angle brackets on functions, structs or enums. Check each body with abstract parameters before specialization, including unused functions. Unconstrained parameters support copying and passing through typed values. Arithmetic, printing and equality require supported concrete operand types. `main` cannot be generic.

Infer type arguments from an expected result and then arguments in source order. Unconstrained numeric arguments may take their default width at a generic boundary. Use an annotation or explicit arguments such as `identity::<u8>(7)`, `identity<u8>(7)` or `Pair::<i32> { left: 1, right: 2 }` to remove ambiguity. Use `Message::<i32>::Empty` when the payload gives no information. Each concrete tuple of function definition and arguments has one specialized body. Recursive calls reuse their instance. [Implementation limits](KNOWN_LIMITATIONS.md) bound specialization and layout growth.

### Match and built-in enums

`match` evaluates the subject once. It accepts enum values or booleans. Select one arm by variant or boolean and evaluate only its expression. Variant names can be qualified or relative to the subject type. Payload positions bind immutable arm-local names or `_`. A standalone `_` covers all remaining cases. Reject unknown tags, incorrect payload arity, duplicate or unreachable arms, missing alternatives and unequal result types. Guards and nested patterns are outside this subset.

`Option<T>` provides `Some(T)` and `None`. `Result<T, E>` provides `Ok(T)` and `Err(E)`. Constructors accept a qualified path or an unqualified spelling when unshadowed. A missing payload type requires context, for example `let r: Result<i32, String> = Ok(42);`. Both types use the ordinary enum layout and coverage checks.

### Fixed arrays

Use `[T; N]` with a nonnegative decimal literal length and `[a, b, c]` for construction. All elements have the same type. An empty array needs contextual element type information. Indices are zero-based i32 expressions. Constant out-of-range indices produce E0248. A dynamic access outside `0 <= i < N` traps with E0306 before a read or write. This applies to nested updates such as `pairs[i].left += 1;`.

### Modules and imports

`mod geometry;` loads `geometry.vrm` beside the root file. `mod geometry { ... }` declares an inline namespace. `module` is also accepted in declaration position. Module declarations are root-only. A `use geometry::Point;` import brings the item into the current module under its final name. Qualified paths such as `geometry::sum(p)` also work without imports. Items are accessible by name across modules. Unqualified lookups stay local to the current module and its imports. Duplicate imports, unknown imports and collisions are errors. There are no globs, nested modules or visibility modifiers. `tokens` and `ast` inspect only the supplied snapshot. Checking and execution include declared siblings with separate file IDs.

## Execution · implemented

Verum source uses UTF-8 in `.vrm` files. The package manifest is `Verum.toml`. Functions use `fn`, typed parameters, an optional `->` return type and brace-delimited blocks. A program starts at a parameterless `main` returning `Unit`. Expressions evaluate left to right. Boolean `&&` and `||` short-circuit. Conditions require `bool`.

```text
fn add(a: i32, b: i32) -> i32 {
    return a + b;
}

fn main() {
    let mut counter = 0;
    counter += 1;
    println(add(counter, 41));
}
```

Running this example prints `42` and a newline. `mir`, `run`, `emit-llvm` and `build` require successful static checking. The latter three require the entry point. A normal return from `main` ends execution successfully.

- Evaluate arguments left to right before entering a function. Bind parameters by value in a fresh call frame. Each call resumes its caller at the next instruction after return. Falling off the end of a `Unit` function returns `Unit`.
- Evaluate the right operand of `&&` only if the left operand is true, and of `||` only if the left operand is false. Execute only the selected arm of an `if`. A `while` tests its condition before each iteration. A return exits the entire function immediately.
- Strings compare by exact decoded contents. `Unit` values always compare equal. `println` writes arguments separated by one ASCII space, followed by LF. Write strings as decoded UTF-8, integers in decimal and booleans as `true` or `false`. Float rendering follows Rust 1.93 primitive `Display`, including `-0`, `inf`, `-inf` and `NaN`.
- A runtime error stops execution at its first occurrence. Prior output is retained. The CLI reports the source location on stderr and exits 1. Invalid command syntax exits 2.

### Native compilation

`verum build [--release] [-o PATH] [FILE]` compiles a root file and its declared modules for the host. It defaults to `main.vrm` and writes `target/verum/<profile>/<stem>` relative to the working directory. Debug uses LLVM O0 and release uses O2. `verum emit-llvm [--release] <FILE>` prints the verified module. Both profiles follow the same evaluation, output and arithmetic rules as the interpreter.

A native executable returns 0 on normal completion. Integer and bounds traps return 1, preserve prior output and write an error code with the operator's half-open source byte range to stderr. The executable can report these offsets without the source file. Recursion uses the host stack. The interpreter's frame and step budgets apply only to `run`. See [ABI v1](docs/decisions/0007-llvm-aot.md) for details.

### Execution diagnostics and limits

| Code | Meaning |
| --- | --- |
| E0300 | No entry point |
| E0301 | Integer overflow at the inferred machine width |
| E0302 | Integer division or remainder by zero |
| E0303 | A call would exceed 4,096 active frames including `main` |
| E0304 | The next MIR step exceeds the supplied budget |
| E0305 | Writing program output failed |
| E0306 | Array index outside the valid range |

The frame limit and optional `run --max-steps N` are interpreter safeguards. The CLI accepts positive `u64` budgets. Charge one step for each executed instruction and each terminator, including jumps and returns. The budget is shared by all calls. No step limit applies by default. Step counts may change when lowering changes.

## Initial values and arithmetic

| Type | Meaning |
| --- | --- |
| `i8`, `i16`, `i32`, `i64` | Signed integers of width w with range −2^(w−1) through 2^(w−1)−1 |
| `u8`, `u16`, `u32`, `u64` | Unsigned integers from 0 through 2^w−1 |
| `f32`, `f64` | Binary32 and binary64. Decimal literals must round to a finite value at the inferred precision. |
| `bool` | `true` or `false` |
| `String` | Immutable Unicode text. UTF-8 with explicit byte length. No indexing. |
| `Unit` | One value representing absence of a useful result |

### Checked arithmetic

- Integer literals inherit an expected integer type or default to `i32` when unconstrained. Check range after accounting for unary minus so the signed minimum is expressible. Preserve literal spelling through lexing.
- No numeric conversions are available in this grammar. An annotation constrains an unspecialized literal and cannot convert an already typed value. Different widths, signedness or numeric classes require a matching source type. Future explicit integer conversions must preserve the mathematical value exactly or fail on range error. Wrapping, saturation, truncation and implicit narrowing are excluded.
- Check addition, subtraction, multiplication and negation for overflow. Integer division truncates toward zero. The remainder has the dividend's sign when nonzero. Division and remainder reject zero divisors and the signed minimum paired with −1.
- Integer constant checking covers literals, parentheses, unary signs, arithmetic subexpressions and constant initializers of immutable locals. Validate each intermediate against its inferred width. Reject a known zero divisor even with a dynamic numerator or compound assignment. For example, `let x: i8 = 127 + 1 - 1;` fails on the addition. Mutable reads, delayed assignments, parameters and calls remain dynamic.
- Dynamic integer violations must trap before an invalid operation in both debug and release execution. The constant checker leaves input-dependent arithmetic to execution and, when selected, verification. Both execution paths enforce these checks on dynamic integer operations, including compound assignments. No proof-based check elimination exists.
- Decimal float literals use the selected Rust primitive parser at the inferred width, allowing finite rounding and underflow to zero. Both execution paths use IEEE 754 binary32 or binary64 at the inferred width, rounding each operation separately to nearest with ties to even. Float division by zero and overflow follow floating-point rules and can produce infinities or NaN. Ordered comparisons with NaN and equality with NaN are false. Inequality with NaN is true. Positive and negative zero compare equal. NaN payloads are unspecified.

### Semantic diagnostics

| Codes | Meaning |
| --- | --- |
| E0200, E0201 | Unknown type, duplicate binding or function |
| E0202, E0203 | Unknown variable, unknown function |
| E0204, E0205 | Non-callable expression, function used as a variable |
| E0206, E0207 | Invalid main signature, incorrect argument count |
| E0210, E0211, E0212 | Type mismatch, invalid operator domain, unprintable argument |
| E0220, E0221 | Possible repeat assignment to an immutable binding, possibly uninitialized read |
| E0222, E0223 | Missing return on a reachable path, unreachable statement |
| E0230, E0231, E0232 | Literal out of range, constant integer overflow, known zero divisor |
| E0240, E0241, E0242 | Empty declaration, invalid or ambiguous type arguments, recursive or excessive layout |
| E0243, E0244 | Invalid constructor or field |
| E0245, E0246, E0247 | Invalid pattern, incomplete coverage, unreachable or duplicate arm |
| E0248, E0249 | Invalid indexing or constant bounds, specialization limit exceeded |
| E0250, E0251 | Invalid or missing module or import, conflicting import |

Resolution failures prevent dependent passes. Type errors prevent constant arithmetic checking. Fix the reported errors and check again to expose any remaining errors.

## Progressive verification

```text
type Money = i64 where self >= 0;

fn withdraw(balance: Money, amount: Money) -> Money
    requires amount <= balance
    ensures result == balance - amount
    ensures result >= 0
{
    return balance - amount;
}
```

### Refinements and predicates

A root declaration `type P = T where predicate;` restricts an integer or boolean primitive `T`. The predicate binds `self` to a value of `T` and must have boolean type. The compiler validates even unused predicates. Refinements can annotate root function parameters, results and local bindings directly. Nested refined elements, fields, type arguments, generic verified functions and refinement declarations in modules are unsupported. A refined value uses its base representation. Ordinary inference operates on base types.

Every initialization and assignment to a refined local must satisfy its predicate. This includes delayed initialization and compound assignment. A caller must establish all parameter refinements and preconditions. Each normal return must satisfy the declared result refinement and all postconditions. Clauses are conjunctive. They may refer to immutable scalar parameters, plus `result` for a scalar return in `ensures`. A parameter named `result` conflicts with that binding. The verifier assumes the declared input domain when checking a function in isolation. An empty domain can make a conditional contract vacuously true. Every call must still prove entry conditions. The compiler proves any `main` precondition at program entry. External data must be validated at runtime before acquiring a refined type.

Predicates support grouping, booleans, integer literals with magnitude up to 2^127 − 1, integer `T::MIN` and `T::MAX`, unary signs, `!`, `+`, `-`, `*`, comparisons, equality, `&&` and `||`. Arithmetic in predicates has mathematical integer meaning. Exact intermediate widths above 512 bits are unsupported. Division, remainder, indexing and side effects in predicates are unsupported. The only logical calls are `old` and the restricted pure functions below. Refinement predicates admit neither kind of call.

### Assertions and proof code

- `assert expression;` requires a boolean expression proved under the current path conditions. A successful assertion is available to subsequent statements. Failure blocks compilation. Assertions have no runtime effect.
- `ghost let name = expression;` captures an immutable logical value in the current block. Its initializer uses the mathematical semantics above. An optional primitive integer or boolean annotation, as in `ghost let n: u8 = x + 1;`, checks type and exact representability. A ghost cannot shadow a visible binding or feed executable code.
- `old(expression)` evaluates against the scalar environment at function entry, including in postconditions. Within an annotated loop's invariants, measure and body specifications, it uses the snapshot immediately before that loop. A nested loop has its own snapshot. After exit the enclosing snapshot is restored. Nested `old`, missing entry bindings and `old(result)` are invalid.
- `pure fn` prohibits I/O and calls to functions without a purity declaration, including calls in statically discarded branches. Mutation of local copies is allowed. Logical calls can expand a root pure function with unrefined parameters, no preconditions and a single return of a supported call-free expression. The function is checked separately for machine safety. Arguments require the declared scalar sort or an in-range integer literal.
- A root `proof fn` has a Unit result and at least one `ensures` clause. Its body may contain assertions, ghost bindings and applications of earlier lemmas. `proof name(arguments);` materializes each scalar logical argument exactly, proves the lemma's entry conditions and uses its postconditions. The compiler checks every lemma, including unused ones. Proof declarations cannot define `main` or be called as executable functions. Erasure removes lemmas, proof calls, ghost bindings and assertions.

### Modular contracts and termination

A call with an explicit postcondition proves the parameter refinements and `requires` clauses, then uses an arbitrary return value constrained by the result refinement and `ensures` clauses. The compiler checks the body independently for all permitted inputs. A caller that needs a stronger fact must establish it from the contract. Calls without postconditions are expanded along the executable paths. Argument evaluation, executable effects and by-value copies remain unchanged at runtime.

A `while` may declare repeated `invariant` clauses followed by `decreases measure`. The invariant defaults to true. Cyclic control flow in verified code requires a measure. The verifier proves initialization, replaces each initialized loop-written binding with an arbitrary value of its type, assumes the invariants on this new header state and evaluates the guard. The false path establishes the exit facts. When the guard holds, the integer measure must be nonnegative. Every continuing path through the body must reestablish every invariant and strictly reduce the measure. Early returns instead establish the enclosing function's postconditions. This rule covers nested loops. The verifier never treats a fixed number of iterations as a proof.

Direct recursion in verified code requires both `ensures` and a function-level `decreases` measure. Entry measures must be nonnegative and each self-call must prove a strictly smaller measure and the new entry conditions before using the contract. Mutual recursion and lexicographic measures are unsupported. The termination argument assumes sufficient machine resources and returning external operations.

[Example](examples/contracts/main.vrm) and [negative cases](tests/contracts/fail) illustrate these rules. The [Nat example](tests/contracts/pass/naturals.vrm) explicitly declares a bounded `u64` refinement.

### Execution model and CLI policy

Executable arithmetic keeps the declared signedness and 8, 16, 32 or 64 bits. The verifier checks representability before narrowing, nonzero divisors, the signed minimum divided or reduced modulo −1, and `0 <= index < length` at every array access. It follows branch conditions and short-circuit paths, tracks local mutation, and applies the call rules above. It models flat, nonempty arrays of up to 256 scalars by value. Scalar `println` arguments are evaluated. Output and I/O success are outside the proof. String literals and standard primitive text results may flow as opaque values. String comparisons, floats and general aggregates in verified operations are unsupported. Runtime guards remain enabled.

`verum verify [FILE]` defaults to `main.vrm`. It checks all functions in the unit, including uncalled functions. `verum emit-smt <FILE>` exports the same obligations without invoking Z3. On `check`, `mir`, `run`, `build` and `emit-llvm`, `--mode standard` is the default. Any refinement, contract, assertion, ghost binding, proof code or pure declaration selects mandatory verification for the whole unit, even in Standard. Explicit `--mode verified` and `--mode strict` both apply the full Phase 8 policy. No mode bypasses annotations. `tokens` and `ast` inspect syntax only.

A goal is Proven only when Z3 reports unsatisfiability of the path assumptions and the negated goal. The CLI reports E0400 Unsupported, E0401 Disproven with available counterexample values, E0402 Unknown for inconclusive answers or solver errors, and E0403 Timeout. Each rejects compilation. An abstract counterexample can describe a state admitted by an insufficient invariant or postcondition. It may be unreachable in the concrete implementation. `--timeout-ms` accepts 1 through 600000 and defaults to 5000 per obligation. See the [verification policy](docs/verification/TRUSTED_COMPUTING_BASE.md).

## Later extensions and exclusions

Planned extensions include traits, closures and resizable collections. The initial indexed fragment is specified below.

The initial design excludes implicit nulls, implicit unsafe pointer manipulation, undefined overflow, unrestricted reflection, implicit mutable globals and unchecked memory access. Isolate future FFI and unsafe operations behind documented boundaries. Open language decisions include managed value representation, aliasing and concurrency.

## Managed nodes

The opaque type `Gc` is available in Standard programs. Copying a handle shares the node. A node stores a signed 64-bit integer and one initially empty edge. Direct bindings, function results, arguments and temporaries may hold handles. Arithmetic, comparison, direct printing and storage in aggregates are rejected.

| Built-in | Behavior |
| --- | --- |
| `gc_new(i64) -> Gc` | Allocate a new node |
| `gc_value(Gc) -> i64` | Read the payload |
| `gc_link(Gc, Gc)` | Replace the first node's edge with the second handle |
| `gc_next(Gc) -> Gc` | Follow the edge, trapping on an empty edge |
| `gc_collect()` | Run a complete collection synchronously |
| `gc_live() -> i64` | Count currently allocated cells, including unswept garbage |
| `gc_collections() -> i64` | Count completed collections |

E0307 covers missing edges and managed allocation failure. The collector retains typed slot values until replacement or frame exit. The verifier rejects managed operations. No program can depend on a specific physical address.

## Standard library · v0.5.0

A root `mod std;` loads a sibling std.vrm if present, then falls back on the [embedded module](stdlib/std.vrm) for missing files. All library collections have value semantics and eight slots. Fields remain public. Start with `std::vector<T>()`, `std::map<K,V>()` or `std::set<T>()`. Updates `push`, `put` and `insert` return a Result containing the new collection or the String error `capacity`. Replacement of a key works even in a full table. Use zero-based `get`, `lookup` and `contains`. Vector iterators use `iter`, `current` (Option) and `advance` (new iterator). Hashing uses the low 31 bits of FNV-1a over UTF-8 and linear probing. Keys use their string contents or decimal bit representation after extension to 64 bits and interpretation as i64. Boolean keys use 1 or 0. Other key specializations fail with E0253.

String primitives include `concat`, `byte_len`, `char_count` (Unicode scalars) and `int_string` (i64). Use `json_quote` to serialize a String and `json_encode` to parse and reserialize JSON text. `json_field` returns encoded JSON for a named field. `json_number` and `json_text` require a JSON i64 and string respectively. The Result wrappers are `std::field`, `std::decode_int` and `std::decode_string`. The JSON parser uses serde_json Value semantics, including last duplicate field wins and finite binary64 conversion for floating numbers. Validate schema and ranges separately.

`std::read` and `std::write` use whole UTF-8 files. Write creates or truncates. `std::env` reads Unicode environment variables. `std::sqrt` returns floor square root of a nonnegative i64. `unix_seconds()` returns Unix time and `log_info(text)` writes to stderr. Primitive failure sets a message and returns empty text, zero or false. Inspect `last_error()` or `last_ok()` immediately, before another standard operation resets status. Prefer the Result wrappers. No program may infer a refinement from parsing alone. The verifier models every standard scalar result as fresh and unconstrained. See [the guarded conversion](examples/validated_input/main.vrm).

## Async functions and scoped operations

An `async fn` can be the entry point. Other calls to async functions require `await f(args)` inside an async function. The result has the declared return type. Arguments evaluate before entry. Each invocation has a fresh local String and a separate set of jobs and channels. Returning cancels and drains remaining jobs. E0254 rejects incorrect await placement and asynchronous primitives in synchronous functions. Async verification is unsupported.

`async_after(ms)`, `async_read(path)` and `async_send(text, channel)` schedule jobs and return positive i64 handles. Timers accept 0 through 86400000 milliseconds. `await async_join(id)` consumes a handle and returns a String containing the timer's captured local value, UTF-8 file contents or an empty send acknowledgement. `async_cancel(id)` consumes an existing job and requests cancellation, including completed jobs that have yet to be joined. It cannot undo effects. A handle from a different invocation or a consumed handle fails. Use `last_ok()` or `last_error()` immediately.

`async_channel()` returns a handle to a FIFO for 32 strings. A send fails if the channel is full when the job executes. `await async_receive(channel)` waits up to five seconds. `async_get()` and `async_set(text)` access the current invocation's local value. Jobs progress when an await drives the executor. User-defined functions are awaited directly. There is no detached user task or parallel Verum code.

## HTTP/1 request loop

`http_listen(address)` binds a TCP address and returns the actual bound address. A thread owns one server. `http_next()` waits for a request and returns true on success. Only one request is active in Verum. `http_route(method, pattern)` matches exact methods and slash-delimited paths with nonempty `:name` segments. Every route test replaces captures. `http_param(name)`, `http_query(key)`, `http_header(name)` and `http_body()` return strings. Path and query values retain percent escapes. Query lookup selects the first matching key=value pair. Missing values report a standard error.

Call ordinary Verum functions for middleware. `http_set_header(name,value)` sets a response header and rejects framing headers. `http_respond(text,status)` accepts status 200 through 599 and completes the request. Call `http_stop()` after responding to close admission and drain the transport. Check `last_ok()` immediately for failures. The example uses JSON parsing plus runtime age checks. These checks have no proof annotation.

## Closed natural indices

There are two separate sorts. Ordinary types classify values. Natural index expressions classify sizes, bounds and equalities. Neither sort is itself a value or a member of itself. There is no universe polymorphism, subtyping or conversion from runtime data to type indices.

Index syntax admits nonnegative integer literals, parentheses, addition and multiplication. Multiplication binds tighter. Structural recursion evaluates subexpressions to u32 with checked arithmetic. Invalid inputs and overflowing intermediate results give E0260. Names, general functions, recursion and effects are excluded. Two closed indices are definitionally equal exactly when both normalize successfully to the same number.

* `Vector<T,N>` denotes `[T;N]`. `Matrix<T,R,C>` denotes R rows of C elements. Existing value layout limits apply. A user-defined or imported type with the same name takes precedence, including the separate `std::Vector<T>`.
* `Fin<N>` contains literals k with 0 ≤ k < N. There is no inhabitant literal for Fin<0>. The expected type checks the literal at initialization, assignment, argument or return sites. A finite index used on an array must have exactly its length as bound (E0261). It cannot participate in arithmetic. Ordinary i32 indices retain their dynamic checks.
* `Eq<A,B>` is an equality witness type over closed indices. The nullary `refl()` introduction checks against the expected equality and requires identical normal forms (E0262). Witnesses can be passed explicitly. They have no eliminator that changes types or imports runtime facts into the logic.

The checker synthesizes types for names, applications and unannotated literals. It propagates expected types into arguments, returns, annotated bindings and array elements. No symbolic index solving takes place. The explicit witness constructor lowers to Unit. LLVM uses an inert i1 placeholder in argument positions. The verifier rejects Fin and Eq expressions in SMT programs.

## VProof v1

`build --proof` requests a [finite derivation](docs/verification/VPROOF.md) for the supported MIR fragment. It appends .vproof to the executable path and refuses an existing sidecar. `verify-certificate` checks the derivation, source projection and adjacent binary. Unsupported terms and invalid derivations fail with E0501. These commands preserve the semantics of ordinary builds.

## Local packages and workspaces

The CLI reads `Verum.toml` in the current directory. A package declares
`[package]` with a name, semantic version and edition `2026`. Names
start with an ASCII letter or underscore. Hyphens in package names become
underscores in module names. Under `[dependencies]`, each entry names a
local directory and a semver requirement, for example
`math = { path = "../math", version = "^0.1.0" }`. Each dependency supplies
`lib.vrm`. The package library is available under its own name to applications and tests.
All resolved libraries share the module namespace and can be
imported with `use math::name;`. Inline module conflicts, cycles and
incompatible versions fail.

`verum new DIR` creates a package in a new directory. `verum init` creates
a manifest in the current directory and preserves existing source files.
`verum add PATH [--require REQ]` and `verum remove NAME` update the manifest
and lock. `verum update` refreshes the lock after local changes. A missing
lock is created on first load. A stale lock rejects compilation until updated.
The lock is deterministic JSON containing dependency versions and SHA-256
fingerprints of their manifests and library sources.

A workspace manifest contains `[workspace]
members = ["app", "math"]`.
Build, test and update visit members in listed order. A package build defaults
to `main.vrm`, or `lib.vrm` when no main file exists. Applications produce
native executables and libraries produce relocatable objects. A library
object's symbol names are private to the compiler. Test runs each
`tests/*.vrm` program in sorted order and stops on failure.

Builds without an explicit output cache their native result under
`target/verum/<profile>/`. The cache checks the compiler, linker version,
emitted object and output digest. Checking, verification and object generation
run on every build. Use relative dependency paths for movable workspaces.


## Developer tools

The formatter preserves the token stream and refuses invalid syntax.
The language server exposes compiler diagnostics and resolved source spans
through LSP. Its editor results do not authorize execution or replace
verification. See the [editor guide](docs/editor.md) for commands, supported
operations and rename restrictions.

## Input and PostgreSQL operations

`stdin_line() -> String` reads one physical UTF-8 line, removing its
line ending. End of input and read errors set `last_ok()` to false.
`csv_field(record, index) -> String` extracts a zero-based field, supporting
quoted commas and doubled quotes. Embedded newlines are outside this interface.
Malformed records and missing fields set the error status.

`pg_query(sql, params) -> String` runs a trusted SQL script using the local
psql executable. The second argument is a JSON array of up to four strings.
Use psql's `:'p1'` through `:'p4'` literal syntax for values. Connection
settings come from the PostgreSQL environment. The result is trimmed text
from standard output. A failed command sets the error status. SQL scripts
can include transactions. Scripts and psql commands must be trusted.
Parameters may be visible in process arguments. These operations have
external effects and are outside source-level proofs.

## Version compatibility

Version 1.x preserves documented syntax, source behavior and CLI contracts.
Internal Rust APIs, private runtime ABI, debugging dumps, experimental
VProof and editor extensions may change. See the
[release assurance review](docs/verification/RELEASE_ASSURANCE.md).
