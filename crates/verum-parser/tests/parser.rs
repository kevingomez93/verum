use std::fmt::Write;

use verum_ast::{AssignOp, BinaryOp, Expr, Expression, Statement};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::{Parsed, parse};

fn parse_text(text: &str) -> Parsed {
    let file = SourceFile::new(FileId(7), text);
    parse(&file, &lex(&file))
}

fn valid(text: &str) -> Parsed {
    let parsed = parse_text(text);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    parsed
}

#[test]
fn valid_tree_snapshots() {
    for (source, snapshot) in [
        (
            include_str!("../../../examples/hello_world/main.vrm"),
            include_str!("snapshots/hello.ast"),
        ),
        (
            include_str!("../../../examples/fibonacci/main.vrm"),
            include_str!("snapshots/fibonacci.ast"),
        ),
        (
            include_str!("fixtures/control.vrm"),
            include_str!("snapshots/control.ast"),
        ),
    ] {
        assert_eq!(valid(source).program.to_string(), snapshot);
    }
}

#[test]
fn invalid_diagnostics_and_recovered_tree_snapshot() {
    let parsed = parse_text(include_str!("fixtures/invalid.vrm"));
    let mut actual = String::new();
    for diagnostic in parsed.errors {
        writeln!(
            actual,
            "{} @{:?} {}",
            diagnostic.code,
            diagnostic.span.range(),
            diagnostic.message
        )
        .unwrap();
    }
    write!(actual, "{}", parsed.program).unwrap();
    assert_eq!(actual, include_str!("snapshots/invalid.txt"));
}

#[test]
fn program_spans_include_trivia_and_operator_spans_are_exact() {
    let file = SourceFile::new(
        FileId(22),
        " // doc\nfn f(π: i32) { let x = π /*gap*/ + 1; }\n",
    );
    let result = parse(&file, &lex(&file));
    assert!(result.errors.is_empty());
    assert_eq!(file.slice(result.program.span), Some(file.text()));
    let function = &result.program.functions[0];
    assert_eq!(
        file.slice(function.span),
        Some("fn f(π: i32) { let x = π /*gap*/ + 1; }")
    );
    assert_eq!(file.slice(function.value.params[0].span), Some("π: i32"));
    let stmt = &function.value.body.value[0];
    assert_eq!(file.slice(stmt.span), Some("let x = π /*gap*/ + 1;"));
    let Statement::Let {
        init: Some(expr), ..
    } = &stmt.value
    else {
        panic!()
    };
    assert_eq!(file.slice(expr.span), Some("π /*gap*/ + 1"));
    let Expression::Binary { left, op, right } = &expr.value else {
        panic!()
    };
    assert_eq!(file.slice(left.span), Some("π"));
    assert_eq!(file.slice(op.span), Some("+"));
    assert_eq!(file.slice(right.span), Some("1"));
    assert_eq!(op.span.file(), FileId(22));
}

fn tree(expr: &Expr) -> String {
    use Expression::*;
    match &expr.value {
        Applied(..) | Record { .. } | Index(..) | Match(..) | Field(..) | Array(_) => {
            panic!("unexpected expression in precedence test")
        }
        Name(s) | Integer(s) | Float(s) | String(s) => s.clone(),
        Boolean(b) => b.to_string(),
        Binary { left, op, right } => format!("({:?} {} {})", op.value, tree(left), tree(right)),
        Unary { op, operand } => format!("({:?} {})", op.value, tree(operand)),
        Group(e) => format!("(group {})", tree(e)),
        Call { callee, args, .. } => format!(
            "{}({})",
            tree(callee),
            args.iter().map(tree).collect::<Vec<_>>().join(",")
        ),
    }
}

fn shape(text: &str) -> String {
    let parsed = valid(&format!("fn f() {{ {text}; }}"));
    let Statement::Expr(expr) = &parsed.program.functions[0].value.body.value[0].value else {
        panic!()
    };
    tree(expr)
}

#[test]
fn pratt_binding_power_and_left_association() {
    assert_eq!(
        shape("a || b && c == d < e + f * -g()"),
        "(Or a (And b (Equal c (Less d (Add e (Multiply f (Negate g())))))))"
    );
    assert_eq!(
        shape("1 - 2 + 3 - 4"),
        "(Subtract (Add (Subtract 1 2) 3) 4)"
    );
    assert_eq!(
        shape("a / b * c % d"),
        "(Remainder (Multiply (Divide a b) c) d)"
    );
    assert_eq!(
        shape("!(a || b) && !!c"),
        "(And (Not (group (Or a b))) (Not (Not c)))"
    );
    assert_eq!(
        shape("+(a+b)*c"),
        "(Multiply (Positive (group (Add a b))) c)"
    );
    assert_eq!(shape("f()(1, g(2),) + 3"), "(Add f()(1,g(2)) 3)");
}

#[test]
fn comparison_operator_mapping() {
    for (spelling, expected) in [
        ("==", BinaryOp::Equal),
        ("!=", BinaryOp::NotEqual),
        ("<", BinaryOp::Less),
        ("<=", BinaryOp::LessEqual),
        (">", BinaryOp::Greater),
        (">=", BinaryOp::GreaterEqual),
    ] {
        assert_eq!(
            shape(&format!("a {spelling} b")),
            format!("({expected:?} a b)")
        );
    }
}

#[test]
fn bindings_and_assignment_forms() {
    let parsed = valid("fn f(){let mut x:i32; x=1; x+=1; x-=1; x*=1; x/=1; x%=1;}");
    let stmts = &parsed.program.functions[0].value.body.value;
    assert!(matches!(
        &stmts[0].value,
        Statement::Let {
            mutable: true,
            ty: Some(_),
            init: None,
            ..
        }
    ));
    let actual: Vec<_> = stmts[1..]
        .iter()
        .map(|s| {
            let Statement::Assign { target, op, .. } = &s.value else {
                panic!()
            };
            assert_eq!(target.value, "x");
            op.value
        })
        .collect();
    use AssignOp::*;
    assert_eq!(actual, [Set, Add, Subtract, Multiply, Divide, Remainder]);
}

#[test]
fn literal_spelling_survives_and_strings_are_decoded() {
    assert_eq!(
        shape("18_446_744_073_709_551_616"),
        "18_446_744_073_709_551_616"
    );
    assert_eq!(shape("0xF_F"), "0xF_F");
    assert_eq!(shape("1.0e-3"), "1.0e-3");
    assert_eq!(shape(r#""π\n\u{1F980}""#), "π\n🦀");
    assert_eq!(shape("false"), "false");
}

#[test]
fn empty_sources_blocks_and_future_semantic_errors_are_syntactically_valid() {
    assert!(valid("// no declarations").program.functions.is_empty());
    valid("fn f() {} fn f(a: Unknown,) { {} let x = true + 1; x = missing(); return; }");
    valid(include_str!("../../verum-lexer/tests/fixtures/mixed.vrm"));
}

#[test]
fn rejects_unsupported_or_malformed_constructs() {
    for text in [
        "let x = 1;",
        "async fn f() { await 1; }",
        "fn f(x) {}",
        "fn f(,x: T) {}",
        "fn f() -> {}",
        "fn f() requires {}",
        "fn f() { let x; }",
        "fn f(){ let = 1; }",
        "fn f(){ x + 1 = 2; }",
        "fn f(){ x = y = z; }",
        "fn f(){ (x) = y; }",
        "fn f(){ call(,); }",
        "fn f(){ f(x,,y); }",
        "fn f(){ x }",
        "fn f(){if true {} else return;}",
        "fn f(){ while {} }",
        "fn f(){ while true return; }",
        "fn f(){ let z = (); }",
        "fn f(){ if true { return; } else }",
        "fn f(){ 1 + ; }",
    ] {
        let result = parse_text(text);
        assert!(!result.errors.is_empty(), "{text}");
        assert!(
            result.errors.iter().all(|d| d.code.starts_with("E01")),
            "{text}"
        );
    }
}

#[test]
fn lexical_errors_block_recovered_token_streams() {
    let file = SourceFile::new(FileId(0), "fn g(){let x = @1;}");
    let lexed = lex(&file);
    let parsed = parse(&file, &lexed);
    assert_eq!(parsed.errors, lexed.errors);
    assert!(!parsed.errors.is_empty());
    assert!(parsed.program.functions.is_empty());
}

#[test]
fn recovery_keeps_following_statements_and_functions() {
    let parsed = parse_text("fn f(){ let x = 1\n foo(); return; } fn g(){ if true { fn h(){}");
    assert_eq!(parsed.errors.len(), 2);
    assert_eq!(parsed.program.functions.len(), 2);
    let body = &parsed.program.functions[0].value.body.value;
    assert!(matches!(&body[0].value, Statement::Expr(_)));
    assert!(matches!(&body[1].value, Statement::Return(None)));
    assert_eq!(parsed.program.functions[1].value.name.value, "h");
}

#[test]
fn unexpected_eof_has_a_valid_empty_span() {
    for text in [
        "fn",
        "fn f(",
        "fn f() {",
        "fn f(){ f(1",
        "fn f(){ (π",
        "fn f(){ let π = ",
        "fn f(){ return 1;\r\n",
    ] {
        let parsed = parse_text(text);
        assert_eq!(parsed.errors.len(), 1, "{text}");
        assert_eq!(parsed.errors[0].span.range(), text.len()..text.len());
    }
}

#[test]
fn excessive_recursion_or_tree_height_returns_a_diagnostic() {
    for input in [
        "!".repeat(10_000) + "x;",
        "x".to_owned() + &"()".repeat(10_000) + ";",
        "1+".repeat(10_000) + "1;",
        "(".repeat(10_000) + "x;",
        "f(".repeat(10_000) + "x;",
        "{".repeat(10_000),
        "if true {} else ".repeat(10_000),
    ] {
        let parsed = parse_text(&format!("fn f(){{ {input} }} fn ok(){{}}"));
        assert_eq!(parsed.errors.len(), 1);
        assert_eq!(parsed.errors[0].code, "E0106");
        assert_eq!(parsed.program.functions[0].value.name.value, "ok");
    }
}

#[test]
fn every_utf8_prefix_of_valid_input_is_safe_to_parse() {
    let text = include_str!("fixtures/control.vrm");
    for (i, _) in text.char_indices() {
        let parsed = parse_text(&text[..i]);
        assert!(parsed.errors.iter().all(|d| d.span.range().end <= i));
    }
}

#[test]
fn deterministic_token_fuzz_cases_recover_with_valid_spans() {
    let fragments = [
        "fn",
        "if",
        "else",
        "let",
        "mut",
        "true",
        "π",
        "while",
        "a",
        "=",
        "1",
        "(",
        ")",
        ";",
        "{",
        "}",
        ":",
        "return",
        "+",
        "!",
        ",",
        "&&",
        "->",
        "*=",
        "2.0",
        r#""text""#,
    ];
    let mut seed = 98765u32;
    for n in 0..4096 {
        let mut text = String::from("fn fuzz() { ");
        for _ in 0..n % 80 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            text.push_str(fragments[(seed >> 16) as usize % fragments.len()]);
            text.push(' ');
        }
        text.push_str("} fn last(){}");
        let file = SourceFile::new(FileId(10), text);
        let lexed = lex(&file);
        assert!(lexed.errors.is_empty());
        let result = parse(&file, &lexed);
        assert_eq!(result, parse(&file, &lexed));
        assert_eq!(
            result.program.functions.last().unwrap().value.name.value,
            "last"
        );
        assert!(result.errors.iter().all(|d| file.slice(d.span).is_some()));
        assert!(
            result
                .errors
                .windows(2)
                .all(|pair| pair[0].span.range().start <= pair[1].span.range().start)
        );
    }
}

#[test]
fn accepted_nesting_boundary_can_be_printed_and_dropped() {
    let input = format!(
        "fn f() {{ {}{}0{};{} }}",
        "{".repeat(63),
        "f(".repeat(63),
        ")".repeat(63),
        "}".repeat(63)
    );
    let result = valid(&input);
    assert_eq!(result.program.to_string().matches("Call ").count(), 63);
}

#[test]
fn type_arguments_do_not_consume_comparisons() {
    assert_eq!(shape("a < b >= c"), "(GreaterEqual (Less a b) c)");
    let p = valid("fn f<T>(x:T)->T{return x;} fn main(){let a:Option<i32>=Some(f<i32>(1));}");
    assert_eq!(p.program.functions[0].value.generics[0].value, "T");
    assert!(p.program.to_string().contains("Apply f<i32>"));
}

#[test]
fn new_syntax_preserves_nested_members_and_match_arms() {
    let p = valid(include_str!("../../../examples/values/main.vrm"));
    assert_eq!(p.program.data.len(), 2);
    let text = p.program.to_string();
    for part in [
        "Struct Pair",
        "Enum Status",
        "Match",
        "Pattern Status::Active",
        "Field left",
        "Update Add",
        "Index",
        "Array",
    ] {
        assert!(text.contains(part), "{part}");
    }
    let m = valid(include_str!("../../../examples/modules/main.vrm"));
    assert!(m.program.modules[0].external);
    assert_eq!(m.program.imports.len(), 2);
    assert!(m.program.to_string().contains("Function scale::twice"));
}

#[test]
fn malformed_aggregate_syntax_and_deep_types_are_bounded() {
    for source in [
        "struct A{x}",
        "enum E{A(,)}",
        "fn f<>(){}",
        "use a::;",
        "fn f(){let a=[1,,2];}",
        "fn f(){match x{A -> 1}}",
    ] {
        assert!(!parse_text(source).errors.is_empty(), "{source}");
    }
    let deep = format!(
        "fn f(a:{}i32{}){{}}",
        "Option<".repeat(120),
        ">".repeat(120)
    );
    assert!(parse_text(&deep).errors.iter().any(|d| d.code == "E0106"));
}
