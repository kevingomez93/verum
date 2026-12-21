use std::io::{self, Write};
use verum_diagnostics::{Diagnostic, FileId, SourceFile};
use verum_interpreter::{MAX_FRAMES, run};
use verum_lexer::lex;
use verum_mir::{Program, lower};
use verum_parser::parse;
use verum_types::check;

fn program(source: &str) -> Program {
    let file = SourceFile::new(FileId(5), source);
    let parsed = parse(&file, &lex(&file));
    let typed = check(&parsed).unwrap_or_else(|errors| panic!("{source}\n{errors:#?}"));
    lower(&typed)
}

fn output(source: &str) -> String {
    let mut bytes = Vec::new();
    run(&program(source), &mut bytes, Some(1_000_000)).unwrap();
    String::from_utf8(bytes).unwrap()
}

fn fails(source: &str, code: &str) -> Diagnostic {
    let err = run(&program(source), &mut io::sink(), Some(1_000_000)).unwrap_err();
    assert_eq!(err.code, code, "{source}");
    assert_eq!(err.span.file(), FileId(5));
    assert!(source.get(err.span.range()).is_some());
    err
}

#[test]
fn direct_and_mutual_recursion_use_independent_frames() {
    assert_eq!(
        output(include_str!("../../../examples/fibonacci/main.vrm")),
        "55\n"
    );
    assert_eq!(
        output(
            "
        fn even(n:i32)->bool { if n==0 {return true;} return odd(n-1); }
        fn main(){println(even(2000),odd(2000));}
        fn odd(n:i32)->bool { if n==0 {return false;} else {return even(n-1);} }
    "
        ),
        "true false\n"
    );
}

#[test]
fn calls_and_operands_evaluate_once_in_source_order() {
    assert_eq!(
        output(
            "
        fn mark(n:i32)->i32{println(n);return n;}
        fn main(){println((mark)(1)+mark(2),mark(3)*mark(4));}
    "
        ),
        "1\n2\n3\n4\n3 12\n"
    );
}

#[test]
fn short_circuit_skips_effects_and_traps() {
    let source = "
        fn test(n:i32)->bool{println(n);return 10/n>0;}
        fn main(){
            println(false && test(0), true || test(0));
            println(true && (test(2) || test(0)), false || test(-2));
        }";
    assert_eq!(output(source), "false true\n2\n-2\ntrue false\n");
    fails(&source.replace("false &&", "true &&"), "E0302");
}

#[test]
fn nested_loops_reinitialize_locals_and_recheck_the_condition() {
    assert_eq!(
        output(
            "
        fn main(){
            let mut i=0;
            while i<3 {
                let mut j=0;
                while j<3 && j<=i {
                    let x:i32;
                    if j==0 {x=i;} else {x=i*j;}
                    {let x=x+1;println(x);}
                    j+=1;
                }
                i+=1;
            }
        }"
        ),
        "1\n2\n2\n3\n3\n5\n"
    );
}

#[test]
fn returns_exit_loops_and_skip_fallthrough() {
    assert_eq!(
        output(
            "
        fn f(n:i32)->i32 {
            while n>0 { if n>1 {return 1;} else {return 2;} }
            if n<0 {return -1;} else if n==0 {return 0;}
            return 9;
        }
        fn main(){println(f(2),f(1),f(0),f(-1));}"
        ),
        "1 2 0 -1\n"
    );
}

#[test]
fn primitive_values_and_utf8_output() {
    assert_eq!(
        output(
            r#"
        fn empty(){}
        fn done()->Unit{return;}
        fn echo(x:String)->String{return x;}
        fn main(){
            let a=empty();
            println(a==done(),!false);
            println(echo("λ\0\t"), "\u{3c0}"=="π", "e\u{301}"!="é");
        }
    "#
        ),
        "true true\nλ\0\t true true\n"
    );
}

#[test]
fn binary32_rounds_each_operation_and_binary64_preserves_more_digits() {
    assert_eq!(
        output(
            "
        fn narrow(n:f32)->f32 {return n+1.0-n;}
        fn wide(n:f64)->f64 {return n+1.0-n;}
        fn main(){
            println(narrow(16_777_216.0),wide(16_777_216.0));
            let mut x:f32=1.5; x*=2.0; x/=0.5;
            println(+x,-x,x>=6.0,x<6.0);
        }"
        ),
        "0 1\n6 -6 true false\n"
    );
}

#[test]
fn floating_point_zero_and_nan_follow_ieee_comparisons() {
    assert_eq!(
        output(
            "
        fn main(){
            let n=0.0/0.0;
            println(n,n==n,n!=n,n<0.0,n>=0.0);
            println(-0.0,1.0/0.0,1.0/-0.0,0.0==-0.0);
        }"
        ),
        "NaN false true false false\n-0 inf -inf true\n"
    );
}

#[test]
fn signed_division_truncates_toward_zero_and_remainder_follows_dividend() {
    assert_eq!(
        output(
            "
        fn main(){
            let mut n=-7;
            println(n/3,n%3,n/-3,n%-3,7/-3,7%-3);
            n+=10; n*=8; n-=2; n/=3; n%=4; println(n);
        }"
        ),
        "-2 -1 2 -1 -2 1\n3\n"
    );
}

#[test]
fn integer_extremes_and_radices_survive_calls() {
    assert_eq!(
        output(
            "
        fn show(a:i64,b:u64){println(a,b,b/2,b%2);}
        fn main(){show(-(0x8000_0000_0000_0000),0xffff_ffff_ffff_ffff);println(0b10+0o10);}
    "
        ),
        "-9223372036854775808 18446744073709551615 9223372036854775807 1\n10\n"
    );
}

#[test]
fn dynamic_overflow_is_checked_at_every_integer_width() {
    for bits in [8, 16, 32, 64] {
        for signed in [true, false] {
            let ty = format!("{}{bits}", if signed { 'i' } else { 'u' });
            let limit = 1_i128 << (bits - i32::from(signed));
            let min = if signed { -limit } else { 0 };
            let max = limit - 1;
            for (n, expr) in [(max, "x+1"), (min, "x-1"), (max, "x*2")] {
                fails(
                    &format!("fn main(){{let mut x:{ty}={n};println({expr});}}"),
                    "E0301",
                );
            }
            if signed {
                for expr in ["-x", "x/-1", "x%-1"] {
                    fails(
                        &format!("fn main(){{let mut x:{ty}={min};println({expr});}}"),
                        "E0301",
                    );
                }
            }
        }
    }
}

#[test]
fn compound_traps_report_the_exact_operator() {
    for (op, rhs, code) in [
        ("+=", 1, "E0301"),
        ("-=", -1, "E0301"),
        ("*=", 2, "E0301"),
        ("/=", 0, "E0302"),
        ("%=", 0, "E0302"),
    ] {
        let source = format!("fn main(){{let mut π:i8=127;let mut n={rhs};π {op} n;}}");
        let error = fails(&source, code);
        assert_eq!(&source[error.span.range()], op);
    }
}

#[test]
fn no_entry_point_is_an_execution_error() {
    for source in ["", "fn helper(){}"] {
        fails(source, "E0300");
    }
}

#[test]
fn step_budget_includes_terminators_and_callee_steps() {
    let mir = program("fn f(){} fn main(){f();}");
    let mut out = io::sink();
    run(&mir, &mut out, Some(3)).unwrap();
    assert_eq!(run(&mir, &mut out, Some(2)).unwrap_err().code, "E0304");
    let endless = program("fn main(){while true{}}");
    assert_eq!(
        run(&endless, &mut out, Some(100)).unwrap_err().code,
        "E0304"
    );
}

#[test]
fn depth_guard_includes_the_entry_frame() {
    let source = |n| format!("fn f(n:i32){{if n>0{{f(n-1);}}}} fn main(){{f({n});}}");
    assert_eq!(output(&source(MAX_FRAMES - 2)), "");
    fails(&source(MAX_FRAMES - 1), "E0303");
}

#[test]
fn write_failures_are_located_at_the_print_call() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let source = "fn main(){println(1);}";
    let err = run(&program(source), &mut Broken, None).unwrap_err();
    assert_eq!(err.code, "E0305");
    assert_eq!(&source[err.span.range()], "println(1)");
}

// Use wider intermediates and explicit bounds, independently of the
// interpreter's machine-width checked operations. Parameters keep the
// operator dynamic so this exercises execution, including traps.
#[test]
fn dynamic_i8_results_match_a_wider_integer_model() {
    for a in -128_i32..=127 {
        for b in [-128, -2, -1, 0, 1, 2, 127] {
            for op in ["+", "-", "*", "/", "%"] {
                let expected = match op {
                    "/" | "%" if b == 0 => Err("E0302"),
                    "/" | "%" if a == -128 && b == -1 => Err("E0301"),
                    "+" => Ok(a + b),
                    "-" => Ok(a - b),
                    "*" => Ok(a * b),
                    "/" => Ok(a / b),
                    "%" => Ok(a % b),
                    _ => unreachable!(),
                }
                .and_then(|n| i8::try_from(n).map_err(|_| "E0301"));
                let source = format!(
                    "fn calc(x:i8,y:i8)->i8{{return x{op}y;}} fn main(){{println(calc({a},{b}));}}"
                );
                let mut bytes = Vec::new();
                let result = run(&program(&source), &mut bytes, Some(20)).map_err(|e| e.code);
                assert_eq!(result, expected.map(|_| ()), "{source}");
                match expected {
                    Ok(n) => assert_eq!(bytes, format!("{n}\n").as_bytes(), "{source}"),
                    Err(_) => assert!(bytes.is_empty(), "{source}"),
                }
            }
        }
    }
}
