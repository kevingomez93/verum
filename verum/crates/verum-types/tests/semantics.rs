use verum_diagnostics::{Diagnostic, FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::{Parsed, parse};
use verum_types::{Callee, LocalId, Type, check};

fn parsed(text: &str) -> Parsed {
    let source = SourceFile::new(FileId(9), text);
    parse(&source, &lex(&source))
}

fn valid(text: &str) -> Vec<Type> {
    let ast = parsed(text);
    let typed = check(&ast).unwrap_or_else(|errors| panic!("{text}\n{errors:#?}"));
    typed.local_types
}

fn rejected(text: &str, code: &str) -> Vec<Diagnostic> {
    let ast = parsed(text);
    assert!(ast.errors.is_empty(), "test input must parse: {text}");
    let errors = check(&ast).unwrap_err();
    assert!(errors.iter().any(|d| d.code == code), "{text}: {errors:?}");
    assert!(
        errors
            .iter()
            .all(|d| d.span.file() == FileId(9) && text.get(d.span.range()).is_some())
    );
    errors
}

#[test]
fn previous_examples_check_without_rewriting_source() {
    for text in [
        include_str!("../../../examples/hello_world/main.vrm"),
        include_str!("../../../examples/fibonacci/main.vrm"),
        include_str!("../../verum-lexer/tests/fixtures/mixed.vrm"),
        include_str!("../../verum-parser/tests/fixtures/control.vrm"),
        include_str!("../../../tests/compile_pass/flow.vrm"),
    ] {
        valid(text);
    }
}

#[test]
fn erroneous_frontend_results_never_produce_typed_programs() {
    for text in ["fn main() { @ }", "fn f(){let x = ;} fn main(){}"] {
        let ast = parsed(text);
        assert!(!ast.errors.is_empty());
        assert_eq!(check(&ast).unwrap_err(), ast.errors);
    }
}

#[test]
fn stable_local_ids_distinguish_shadowing_and_initializer_scope() {
    let text = "fn f(x: i32) { {let x = x; println(x);} println(x); }";
    let ast = parsed(text);
    let typed = check(&ast).unwrap();
    assert_eq!(check(&ast).unwrap(), typed);
    let ids: Vec<_> = typed.resolved.names.values().map(|id| id.0).collect();
    assert_eq!(ids, [0, 1, 0, 1, 0]);
    assert_eq!(typed.local_types, [Type::I32; 2]);
    assert_eq!(
        typed.resolved.calls.values().copied().collect::<Vec<_>>(),
        [Callee::Println; 2]
    );
    assert_eq!(
        typed
            .expression_types
            .values()
            .filter(|&&t| t == Type::Unit)
            .count(),
        2
    );
    assert_eq!(
        typed.resolved.names[&typed.resolved.locals[1].declaration],
        LocalId(1)
    );
}

#[test]
fn scope_leaks_self_reference_and_duplicates_are_errors() {
    for text in [
        "fn f(){let x=x;}",
        "fn f(){println(y);let y=0;}",
        "fn f(){{let x=1;}x=2;}",
        "fn f(a:i32){} fn g(){println(a);}",
    ] {
        rejected(text, "E0202");
    }
    for text in [
        "fn f(){} fn f(){}",
        "fn f(a:i8,a:i8){}",
        "fn f(a:i8){let a=1;}",
        "fn f(){let x=1;let x=2;}",
        "fn println(){}",
    ] {
        rejected(text, "E0201");
    }
    valid("fn f(){let x=1;{let x=true;println(x);}println(x);}");
}

#[test]
fn direct_forward_recursive_and_mutual_calls_resolve_by_index() {
    let ast = parsed(
        "fn odd(n:i32)->bool { if n==0 {return false;} return even(n-1); }
        fn even(n:i32)->bool { if n==0 {return true;} return (odd)(n-1); }",
    );
    let typed = check(&ast).unwrap();
    assert_eq!(
        typed.resolved.calls.values().copied().collect::<Vec<_>>(),
        [Callee::Function(1), Callee::Function(0)]
    );
    assert_eq!(typed.resolved.signatures[0].result, Type::Bool);
    assert_eq!(typed.resolved.signatures[0].params, [Type::I32]);
}

#[test]
fn names_and_call_targets_are_checked() {
    rejected("fn f(){g();}", "E0203");
    rejected("fn f(){let f=true;f();}", "E0204");
    rejected("fn f(){f()();}", "E0204");
    rejected("fn f(){let a=f;}", "E0205");
    rejected("fn f(){f=1;}", "E0205");
    rejected("fn f(){let x: Mystery;}", "E0200");
    rejected("fn f(x: number)->nothing{}", "E0200");
    rejected("fn f(){let ℤ=2; println(Z);}", "E0202");
}

#[test]
fn entry_and_call_signatures() {
    valid("fn main()->Unit{return;}");
    valid("fn library_only(){}");
    rejected("fn main(n:i32){}", "E0206");
    rejected("fn main()->i32{return 0;}", "E0206");
    rejected("fn f(a:i32){} fn g(){f();}", "E0207");
    rejected("fn f(){} fn g(){f(1);}", "E0207");
    rejected("fn f(){println();}", "E0207");
    rejected("fn f(){println(f());}", "E0212");
    rejected("fn f(a:i32){} fn g(){ f(true); }", "E0210");
    valid("fn f() {let u: Unit = println(1, true, x());} fn x()->String{return \"x\";}");
}

#[test]
fn literal_unification_propagates_later_context_through_aliases() {
    let types = valid(
        "fn f()->u64 {
        let x=1; let y=2; let z=x+y; let mut k=z;
        k+=3; let v=4+k; return v;
    }",
    );
    assert_eq!(types, [Type::U64; 5]);
    let types = valid("fn f(x:i8){} fn g(){let n=1+2; f(n); let a=1.5; let b:f32 = a+1.0;}");
    assert_eq!(types, [Type::I8, Type::I8, Type::F32, Type::F32]);
    assert_eq!(
        valid("fn f(){let x=1;let y=1.2;let z=true;let s=\"hi\";}"),
        [Type::I32, Type::F64, Type::Bool, Type::String]
    );
    rejected("fn f(){let x=1;let a:i16=x;let b:u16=x;}", "E0210");
    rejected("fn f(){let x=1;let y=-x;let z:u8=x;}", "E0211");
}

#[test]
fn differing_concrete_types_do_not_coerce() {
    for text in [
        "fn f(){let a:i16=1;let b:i64=a;}",
        "fn f(){let x:f32=1;}",
        "fn f(){let x:i32=1.0;}",
        "fn f(){let x=1+2.0;}",
        "fn f(a:i64,b:u64){println(a+b);}",
        "fn f(a:i64,b:u64){println(a==b);}",
        "fn f(){let mut x=1;x=false;}",
    ] {
        rejected(text, "E0210");
    }
}

#[test]
fn operators_have_primitive_domains_and_boolean_results() {
    for text in [
        "fn f(){let x=true+false;}",
        r#"fn f(){let x="hi"<"z";}"#,
        "fn f(){let x=1.0%2.0;}",
        "fn f(){let mut x=true;x+=true;}",
        "fn f(){let a:u8=1;println(-a);}",
        "fn f(){let mut a=1.0;a%=1.0;}",
    ] {
        rejected(text, "E0211");
    }
    for text in [
        "fn f(){if 1{}}",
        "fn f(){while 0{}}",
        "fn f(){let x=!1;}",
        "fn f(){let x=true&&1;}",
        "fn f(){let x:i32=1<2;}",
    ] {
        rejected(text, "E0210");
    }
    assert_eq!(
        valid(r#"fn f(){let x=1<2 && "a"!="b";let y=!(true==x);}"#),
        [Type::Bool; 2]
    );
}

#[test]
fn immutable_parameters_and_repeated_writes_are_rejected() {
    valid("fn f(){let x:i32;x=1;println(x);let mut y=x;y=3;y*=2;}");
    rejected("fn f(n:i32){n+=1;}", "E0220");
    rejected("fn f(){let x=1;x=2;}", "E0220");
    rejected("fn f(c:bool){let x:i32;if c{x=1;}x=2;}", "E0220");
    rejected("fn f(){let x:i32;x=1;{x=2;}}", "E0220");
}

#[test]
fn branch_joins_require_definite_initialization_on_live_paths() {
    valid("fn f(a:bool,b:bool)->i32{let x:i32;if a{x=1;}else if b{x=2;}else{return 3;}return x;}");
    valid("fn f(a:bool)->i32{let x:i32;if a{return 0;}else{x=1;}return x;}");
    valid("fn f()->i32{let x:i32;if true{x=3;}return x;}");
    rejected("fn f(a:bool)->i32{let x:i32;if a{x=1;}return x;}", "E0221");
    rejected("fn f(){let mut x:i32;x+=1;}", "E0221");
    rejected("fn f(){let x:i32;x=x+1;}", "E0221");
    rejected("fn f(){let x:i32;{let x=1;}println(x);}", "E0221");
}

#[test]
fn loops_include_zero_iterations_and_repeated_immutable_writes() {
    rejected(
        "fn f(a:bool)->i32{let mut x:i32;while a{x=1;}return x;}",
        "E0221",
    );
    rejected("fn f(a:bool){let x:i32;while a{x=1;}}", "E0220");
    rejected(
        "fn f(a:bool,b:bool){let x:i32;while a{if b{x=1;}}}",
        "E0220",
    );
    valid("fn f(a:bool){while a{let x:i32;x=2;println(x);}}");
    valid("fn f(a:bool)->i32{let x:i32;while a{x=1;return x;}x=2;return x;}");
    valid("fn f(a:bool){let mut x:i32;while a{x=0;}x=1;println(x);}");
}

#[test]
fn returns_and_termination_of_control_flow() {
    valid("fn f(a:bool)->bool{if a{return false;}else{return true;}}");
    valid("fn f()->i32{while (true) {}}");
    rejected("fn f(a:bool)->i32{if a{return 1;}}", "E0222");
    rejected("fn f()->i32{while false{return 1;}}", "E0222");
    rejected("fn f()->i32{return;}", "E0210");
    rejected("fn f()->String{return false;}", "E0210");
    rejected("fn f(){return 3;}", "E0210");
    rejected("fn f(){return;println(1);}", "E0223");
    rejected("fn f(a:bool){if a{return;}else{return;}let x=1;}", "E0223");
    rejected("fn f(){while true{}return;}", "E0223");
}

#[test]
fn primitive_boundaries_and_narrowing() {
    for (name, lo, hi) in [
        ("i8", -128i128, 127i128),
        ("i16", -32768, 32767),
        ("i32", i32::MIN as i128, i32::MAX as i128),
        ("i64", i64::MIN as i128, i64::MAX as i128),
        ("u8", 0, 255),
        ("u16", 0, 65535),
        ("u32", 0, u32::MAX as i128),
        ("u64", 0, u64::MAX as i128),
    ] {
        valid(&format!(
            "fn f(){{let min:{name}={lo};let max:{name}={hi};}}"
        ));
        rejected(&format!("fn f(){{let x:{name}={};}}", hi + 1), "E0230");
        rejected(
            &format!("fn f(){{let x:{name}={};}}", lo - 1),
            if lo == 0 { "E0211" } else { "E0230" },
        );
        rejected(&format!("fn f(){{let x:{name}={hi}+1;}}"), "E0231");
        rejected(&format!("fn f(){{let x:{name}={lo}-1;}}"), "E0231");
    }
    valid(
        "fn f(){let x:i8=-(0x80);let y:u64=0xffff_ffff_ffff_ffff;let a:u8=0o377;let b:u8=0b1111;}",
    );
    rejected(
        &format!("fn f(){{let x={};}}", "9".repeat(100_000)),
        "E0230",
    );
    rejected("fn f(){let x=2147483648;}", "E0230");
}

#[test]
fn checked_integer_intermediates_cannot_wrap() {
    for expr in [
        "127+1-1",
        "--128",
        "-128 / -1",
        "-128 % -1",
        "64*2",
        "-(-128)",
    ] {
        rejected(&format!("fn f(){{let x:i8={expr};}}"), "E0231");
    }
    rejected(
        "fn f(){let x:u64=18446744073709551615 * 18446744073709551615;}",
        "E0231",
    );
    rejected("fn f(){let x:i8=127;let y=x+1;}", "E0231");
    rejected("fn f(){let mut x:i8=127+1;}", "E0231");
    valid("fn f(x:i8)->i8{return x+1;}");
}

#[test]
fn division_and_remainder_truncate_toward_zero() {
    // Both denominators reduce to zero precisely under truncation toward zero.
    rejected("fn f(){let x=1 / (-7/3 + 2);}", "E0232");
    rejected("fn f(){let x=1 % (-7%3 + 1);}", "E0232");
    rejected("fn f(n:i64){let z=2-2;println(n/z);}", "E0232");
    rejected("fn f(){let mut n=3;n/=0;}", "E0232");
    rejected("fn f(){let mut n=3;n%=0;}", "E0232");
    valid("fn f(x:i64,y:i64)->i64{return x/y;}");
}

#[test]
fn float_literal_checks_use_inferred_precision() {
    valid("fn f(){let x:f32=3.4e38; let y:f64=1.7e308;let z=1.0/0.0;}");
    rejected("fn f(){let x:f32=3.5e38;}", "E0230");
    rejected("fn f(){let x=1e999;}", "E0230");
}

#[test]
fn diagnostics_are_ordered_deterministic_and_use_utf8_ranges() {
    let text = "fn f(){let π: i8=1;π=2;let x:bool=π;}";
    let errors = rejected(text, "E0210");
    assert_eq!(errors, check(&parsed(text)).unwrap_err());
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].code, "E0220");
    assert!(errors[0].span.range().start < errors[1].span.range().start);
    assert_eq!(&text[errors[1].span.range()], "π");
    assert!(errors[1].message.contains("expected bool, found i8"));
}

#[test]
fn generated_i8_arithmetic_matches_checked_rust_operations() {
    // Every i8 left operand, representative extreme values and divisors.
    // For a representable result, subtract the oracle value and use the
    // difference as a divisor. It must be diagnosed as exactly zero.
    for a in i8::MIN..=i8::MAX {
        for b in [i8::MIN, -7, -1, 0, 1, 2, i8::MAX] {
            for (op, result) in [
                ("+", a.checked_add(b)),
                ("-", a.checked_sub(b)),
                ("*", a.checked_mul(b)),
                ("/", a.checked_div(b)),
                ("%", a.checked_rem(b)),
            ] {
                let expr = format!("({a}) {op} ({b})");
                if let Some(expected) = result {
                    let text = format!("fn f(){{let n:i8={expr};let test:i8=1/(n-({expected}));}}");
                    let errors = rejected(&text, "E0232");
                    assert_eq!(errors.len(), 1, "{text} {errors:?}");
                } else {
                    let text = format!("fn f(){{let n:i8={expr};}}");
                    rejected(&text, if b == 0 { "E0232" } else { "E0231" });
                }
            }
        }
    }
}

#[test]
fn deep_valid_parser_input_survives_all_semantic_passes() {
    let text = format!(
        "fn f() {{ {}{}1{};{} }}",
        "{".repeat(63),
        "(".repeat(63),
        ")".repeat(63),
        "}".repeat(63)
    );
    valid(&text);
}
