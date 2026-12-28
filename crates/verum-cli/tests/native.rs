//! Compare standalone, relocated executables with reference execution.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const VERUM: &str = env!("CARGO_BIN_EXE_verum");
const HELLO: &str = include_str!("../../../examples/hello_world/main.vrm");
const FIB: &str = include_str!("../../../examples/fibonacci/main.vrm");

struct Case(PathBuf);

impl Case {
    fn new(source: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "verum native {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("main.vrm"), source).unwrap();
        Self(dir)
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(VERUM)
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn compare(&self, expected: Option<&[u8]>, trap: Option<&str>) {
        let oracle = self.cli(&["run", "--max-steps", "1000000", "main.vrm"]);
        assert_eq!(
            oracle.status.code(),
            Some(i32::from(trap.is_some())),
            "{oracle:?}"
        );
        if let Some(bytes) = expected {
            assert_eq!(oracle.stdout, bytes);
        }
        let empty = self.0.join("standalone");
        fs::create_dir(&empty).unwrap();
        for profile in ["debug", "release"] {
            let args = if profile == "debug" {
                vec!["build"]
            } else {
                vec!["build", "--release"]
            };
            let build = self.cli(&args);
            assert!(build.status.success(), "{build:?}");
            assert!(build.stderr.is_empty());
            let original = self.0.join("target/verum").join(profile).join("main");
            let moved = empty.join("app");
            fs::rename(original, &moved).unwrap();
            let native = Command::new(&moved)
                .current_dir(&empty)
                .env_clear()
                .output()
                .unwrap();
            assert_eq!(native.status, oracle.status, "{profile}: {native:?}");
            assert_eq!(native.stdout, oracle.stdout, "{profile}");
            if let Some(code) = trap {
                assert!(String::from_utf8_lossy(&oracle.stderr).contains(code));
                let error = String::from_utf8(native.stderr).unwrap();
                assert!(error.starts_with(&format!("[{code}]")), "{error}");
                let range = error.trim().split_once("at bytes ").unwrap().1;
                let span = range.split_once("..").unwrap();
                let text = fs::read_to_string(self.0.join("main.vrm")).unwrap();
                let op = &text[span.0.parse::<usize>().unwrap()..span.1.parse::<usize>().unwrap()];
                if code == "E0306" {
                    assert_eq!(op, "i");
                } else {
                    assert!(
                        matches!(
                            op,
                            "+" | "-" | "*" | "/" | "%" | "+=" | "-=" | "*=" | "/=" | "%="
                        ),
                        "{op}"
                    );
                }
            } else {
                assert_eq!(native.stderr, oracle.stderr);
            }
            fs::remove_file(moved).unwrap();
        }
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn standalone_hello_and_fibonacci() {
    Case::new(HELLO).compare(Some(b"Hello, Verum!\n"), None);
    Case::new(FIB).compare(Some(b"55\n"), None);
}

#[test]
fn branches_loops_mutation_and_early_returns() {
    for source in [
        include_str!("../../../examples/loops/main.vrm"),
        include_str!("../../../tests/compile_pass/flow.vrm"),
        include_str!("../../verum-parser/tests/fixtures/control.vrm"),
    ] {
        Case::new(source).compare(None, None);
    }
}

#[test]
fn literal_interning_preserves_utf8_and_embedded_zeroes() {
    let source = r#"
        fn echo(π:String)->String{return π;}
        fn empty(){}
        fn unit(x:Unit)->Unit{return x;}
        fn main(){
            println(echo("π\0\"\\\n"),"",echo("\u{3c0}")=="π","e\u{301}"!="é");
            println("x\0y"!="x\0z",unit(empty())==empty(),false!=true);
        }"#;
    Case::new(source).compare(
        Some("π\0\"\\\n  true true\ntrue true true\n".as_bytes()),
        None,
    );
}

#[test]
fn float_width_rounding_signed_zero_and_unordered_comparisons() {
    let source = "
        fn f(x:f32)->f32{return x+1.0-x;}
        fn g(x:f64)->f64{return x+1.0-x;}
        fn main(){
            let n=0.0/0.0;
            let mut x:f32=1.5; x*=2.0; x/=0.5;
            println(f(16777216.0),g(16777216.0),+x,-x,x>=6.0);
            println(n,n==n,n!=n,n<1.0,n>=1.0,-0.0,1.0/-0.0,1.0/0.0);
        }";
    Case::new(source).compare(
        Some(b"0 1 6 -6 true\nNaN false true false false -0 -inf inf\n"),
        None,
    );
}

#[test]
fn evaluation_order_and_short_circuit_preserve_effects() {
    Case::new(
        "
        fn even(x:i32)->bool{if x==0{return true;}return odd(x-1);}
        fn odd(x:i32)->bool{if x==0{return false;}return even(x-1);}
        fn mark(x:i32)->bool{println(x);return 4/x>0;}
        fn main(){
            println(false&&mark(0),true||mark(0),mark(1)&&!mark(-1),even(50));
        }",
    )
    .compare(Some(b"1\n-1\nfalse true true true\n"), None);
}

#[test]
fn integer_widths_and_signedness() {
    let mut source = String::new();
    let mut calls = String::new();
    for width in [8, 16, 32, 64] {
        for signed in [false, true] {
            let ty = format!("{}{width}", if signed { "i" } else { "u" });
            let top = (1_i128 << (width - i32::from(signed))) - 1;
            let low = if signed { -top - 1 } else { 0 };
            source += &format!(
                "fn f{ty}(x:{ty},y:{ty}){{
                let mut n=x/4; n*=2; n-=1; n+=2; n/=2; n%=17;
                println(x,y,x>y,y<x,y<=x,x>=y,x/3,y/3,y%3,x%3,n);
            }}"
            );
            calls += &format!("f{ty}({top},{low});");
        }
    }
    Case::new(&format!("{source}fn main(){{{calls}}}")).compare(None, None);
}

#[test]
fn dynamic_arithmetic_traps_preserve_prior_output() {
    for (source, code) in [
        (include_str!("../../../tests/runtime/overflow.vrm"), "E0301"),
        (
            include_str!("../../../tests/runtime/divide_by_zero.vrm"),
            "E0302",
        ),
    ] {
        Case::new(source).compare(None, Some(code));
    }
    for (ty, a, b, stmt, code) in [
        ("i64", "-9223372036854775808", "-1", "x/=b", "E0301"),
        ("i8", "-128", "-1", "x%=b", "E0301"),
        ("i16", "-32768", "0", "x=-x", "E0301"),
        ("u64", "18446744073709551615", "2", "x*=b", "E0301"),
        ("u32", "0", "1", "x-=b", "E0301"),
        ("u8", "255", "1", "x+=b", "E0301"),
        ("u16", "42", "0", "x%=b", "E0302"),
    ] {
        let src = format!(
            "fn test(a:{ty},b:{ty}){{let mut x=a;println(7);{stmt};println(x);}} fn main(){{test({a},{b});}}"
        );
        Case::new(&src).compare(Some(b"7\n"), Some(code));
    }
}

#[test]
fn llvm_text_is_deterministic_and_contains_checked_control_flow() {
    let case = Case::new(FIB);
    let ir = case.cli(&["emit-llvm", "main.vrm"]);
    assert!(ir.status.success(), "{ir:?}");
    assert_eq!(ir.stdout, case.cli(&["emit-llvm", "main.vrm"]).stdout);
    let s = String::from_utf8(ir.stdout).unwrap();
    for marker in [
        "target triple",
        "target datalayout",
        "define i32 @main()",
        "llvm.sadd.with.overflow.i64",
        "br i1",
        "call void @vr1_trap",
        "alloca i64",
    ] {
        assert!(s.contains(marker), "{marker}");
    }
    let optimized = case.cli(&["emit-llvm", "--release", "main.vrm"]);
    assert!(optimized.status.success());
    assert!(
        !String::from_utf8(optimized.stdout)
            .unwrap()
            .contains("alloca i64")
    );
}

#[test]
fn frontend_errors_and_missing_entry_point_block_artifacts() {
    for source in [
        "@",
        "fn main(){return}",
        "fn main(){println(1/0);}",
        "fn helper(){}",
    ] {
        let case = Case::new(source);
        let check = case.cli(&["check", "main.vrm"]);
        for args in [&["build", "main.vrm"], &["emit-llvm", "main.vrm"]] {
            let result = case.cli(args);
            assert_eq!(result.status.code(), Some(1));
            assert!(result.stdout.is_empty());
            if check.status.success() {
                assert!(String::from_utf8_lossy(&result.stderr).contains("E0300"));
            } else {
                assert_eq!(result.stderr, check.stderr);
            }
        }
        assert!(!case.0.join("target").exists());
    }
}

#[test]
fn link_failures_preserve_source_and_previous_executable() {
    let case = Case::new(HELLO);
    let output = Path::new("with spaces/app");
    let args = ["build", "main.vrm", "-o", output.to_str().unwrap()];
    let first = case.cli(&args);
    assert!(first.status.success(), "{first:?}");
    let before = fs::read(case.0.join(output)).unwrap();
    let failure = Command::new(VERUM)
        .current_dir(&case.0)
        .args(args)
        .env("PATH", &case.0)
        .output()
        .unwrap();
    assert_eq!(failure.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failure.stderr).contains("cc"));
    assert_eq!(fs::read(case.0.join(output)).unwrap(), before);
    assert_eq!(fs::read_dir(case.0.join("with spaces")).unwrap().count(), 1);
    assert_eq!(
        case.cli(&["build", "-o", "main.vrm"]).status.code(),
        Some(1)
    );
    assert_eq!(fs::read_to_string(case.0.join("main.vrm")).unwrap(), HELLO);
    assert_eq!(case.cli(&["build", "-o"]).status.code(), Some(2));
    assert_eq!(case.cli(&["emit-llvm"]).status.code(), Some(2));
}

#[test]
fn every_i8_dividend_matches_a_wider_reference() {
    use std::fmt::Write;
    let mut calls = String::new();
    let mut expected = String::new();
    for y in [-128, -7, -2, -1, 1, 2, 7, 127] {
        write!(calls, "sweep({y});").unwrap();
        for x in -128..=127 {
            if !(x == -128 && y == -1) {
                writeln!(expected, "{} {}", x / y, x % y).unwrap();
            }
        }
    }
    let source = format!(
        "
        fn sweep(y:i8){{
            let mut x:i8=-128;
            while true {{
                if x != -128 || y != -1 {{println(x/y,x%y);}}
                if x==127 {{return;}}
                x+=1;
            }}
        }}
        fn main(){{{calls}}}"
    );
    Case::new(&source).compare(Some(expected.as_bytes()), None);
}

#[test]
fn non_executable_destinations_are_not_overwritten() {
    let case = Case::new(HELLO);
    let dest = case.0.join("notes");
    fs::write(&dest, "keep me").unwrap();
    let out = case.cli(&["build", "--output", "notes"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(fs::read_to_string(dest).unwrap(), "keep me");
}

#[test]
fn aggregate_examples_and_sibling_modules() {
    Case::new(include_str!("../../../examples/values/main.vrm"))
        .compare(Some(b"7 12\n42 Active\n4\nzero divisor\n"), None);
    let case = Case::new(include_str!("../../../examples/modules/main.vrm"));
    fs::write(
        case.0.join("geometry.vrm"),
        include_str!("../../../examples/modules/geometry.vrm"),
    )
    .unwrap();
    case.compare(Some(b"7 14\n"), None);
}

#[test]
fn nested_aggregates_copy_values_and_evaluate_indices_once() {
    Case::new(
        r#"
        struct Box<T>{item:T}
        enum Choice<T> { Pair(T,T), Empty }
        fn pick<T>(x:Choice<T>,fallback:T)->T {
            match x {Choice::Pair(_,b)=>b,Choice::Empty=>fallback}
        }
        fn idx()->i32{println("index");return 1;}
        fn main(){
            let mut x:Box<[[i32;2];2]>=Box{item:[[1,2],[3,4]]};
            let copy=x;
            x.item[idx()][0]*=5;
            println(copy.item[1][0],x.item[1][0]);
            let y:Choice<String>=Choice::Pair("a","b");
            println(pick(y,"empty"),pick(Choice::<i32>::Empty,8));
        }
    "#,
    )
    .compare(Some(b"index\n3 15\nb 8\n"), None);
}

#[test]
fn match_is_lazy_and_the_scrutinee_runs_once() {
    Case::new(
        r#"
        fn source()->Option<i32>{println("source");return Some(7);}
        fn bad(x:i32)->i32{return 1/x;}
        fn main(){
            let n=match source(){Some(v)=>v,None=>bad(0)};
            let x:Result<i32,String>=Err("none");
            println(n,match x{Err(s)=>s,_=>"wrong"},match n>0{true=>n,false=>bad(0)});
        }
    "#,
    )
    .compare(Some(b"source\n7 none 7\n"), None);
}

#[test]
fn invalid_indices_trap_before_assignment_side_effects() {
    Case::new(include_str!("../../../tests/runtime/bounds.vrm"))
        .compare(Some(b"30\n"), Some("E0306"));
    Case::new("fn v()->i32{println(0);return 3;} fn main(){let mut a=[1];let mut i=-1;a[i]=v();}")
        .compare(Some(b""), Some("E0306"));
}

#[test]
fn imported_errors_point_to_their_own_file() {
    let case = Case::new("mod other; use other::read; fn main(){println(read(3));}");
    let missing = case.cli(&["check", "main.vrm"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("E0250"));
    for (stage, text, code) in [
        ("check", "fn read( {", "E0102"),
        ("check", "fn read(n:i32)->i32{return unknown;}", "E0202"),
        ("run", "fn read(n:i32)->i32{return [1,2][n];}", "E0306"),
    ] {
        fs::write(case.0.join("other.vrm"), text).unwrap();
        let out = case.cli(&[stage, "main.vrm"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{err}");
        assert!(err.contains(code) && err.contains("other.vrm:1:"), "{err}");
    }
    let build = case.cli(&["build", "--release", "-o", "app"]);
    assert!(build.status.success(), "{build:?}");
    let failure = Command::new(case.0.join("app")).output().unwrap();
    assert_eq!(failure.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failure.stderr).contains("module file #1 at bytes"));
}

#[test]
fn ill_typed_aggregates_never_reach_the_backend() {
    for (name, code) in [
        ("immutable", "E0220"),
        ("types", "E0210"),
        ("recursive", "E0242"),
        ("non_exhaustive", "E0246"),
        ("import", "E0250"),
    ] {
        let text = fs::read_to_string(format!("../../tests/phase6/{name}.vrm")).unwrap();
        let case = Case::new(&text);
        let expected = case.cli(&["check", "main.vrm"]);
        assert!(
            String::from_utf8_lossy(&expected.stderr).contains(code),
            "{name}"
        );
        for stage in ["mir", "run", "emit-llvm", "build"] {
            let out = case.cli(&[stage, "main.vrm"]);
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(out.stderr, expected.stderr);
        }
        assert!(!case.0.join("target").exists());
    }
}

#[test]
fn erased_proofs_keep_function_indices_and_effects_in_both_profiles() {
    Case::new(include_str!("../../../examples/contracts/main.vrm"))
        .compare(Some(b"7 9 42 10 5 55 0\n"), None);
    Case::new(
        "proof fn ok() ensures true {}
        fn emit(x:i32)->i32 ensures result==x {println(x);return x;}
        fn main(){proof ok(); let n=emit(42); assert n==42; println(n);}",
    )
    .compare(Some(b"42\n42\n"), None);
}

#[test]
fn gc_stress_roots_cycles_and_recursive_returns() {
    let c = Case::new(include_str!("../../../examples/gc/main.vrm"));
    let expected = b"42 7\n0\n32 31 33\n";
    c.compare(Some(expected), None);
    for args in [&["build"][..], &["build", "--release"][..]] {
        assert!(c.cli(args).status.success());
    }
    for exe in [
        VERUM,
        "./target/verum/debug/main",
        "./target/verum/release/main",
    ] {
        let mut cmd = Command::new(c.0.join(exe));
        if exe == VERUM {
            cmd.args(["run", "main.vrm"]);
        }
        let out = cmd
            .current_dir(&c.0)
            .env("VERUM_GC_STRESS", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected);
        let oom = cmd.env("VERUM_GC_LIMIT", "1").output().unwrap();
        assert_eq!(oom.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&oom.stderr).contains("E0307"));
    }
}
#[test]
fn managed_handles_are_opaque() {
    for source in [
        "fn main(){gc_value(1);}",
        "fn main(){println(gc_new(1));}",
        "fn main(){let a=[gc_new(1)];}",
        "fn main(){gc_new();}",
    ] {
        assert!(
            !Case::new(source)
                .cli(&["check", "main.vrm"])
                .status
                .success()
        );
    }
    let c = Case::new("fn main(){gc_next(gc_new(0));}");
    for out in [c.cli(&["run", "main.vrm"]), {
        assert!(c.cli(&["build"]).status.success());
        Command::new(c.0.join("target/verum/debug/main"))
            .output()
            .unwrap()
    }] {
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stderr).contains("E0307"));
    }
}

#[test]
fn standard_library_values_and_collisions() {
    Case::new(include_str!("../../../examples/stdlib/main.vrm")).compare(
        Some(b"0 1 42 true\n2 7 9\ntrue false\ntrue 2 1 \"Verum\"\n42 true 9\n"),
        None,
    );
}

#[test]
fn bounded_collections() {
    Case::new(
        r#"mod std;
    fn main(){
        let mut m = std::map<i32, String>();
        let mut v = std::vector<i32>();
        let mut i = 0;
        while i < 8 {
            m = match std::put(m, i, "old") {Ok(x)=>x,Err(_)=>m};
            v = match std::push(v,i) {Ok(x)=>x,Err(_)=>v};
            i += 1;
        }
        m = match std::put(m, 0, "new") {Ok(x)=>x,Err(_)=>m};
        println(m.len, match std::lookup(m,0){Some(x)=>x,None=>"missing"},
            match std::put(m,9,"extra"){Ok(_)=>"wrong",Err(e)=>e},
            match std::push(v,9){Ok(_)=>"wrong",Err(e)=>e},
            match std::get(v,-1){Some(x)=>x,None=>-1});
    }"#,
    )
    .compare(Some(b"8 new capacity capacity -1\n"), None);
}

#[test]
fn standard_io_and_error_paths() {
    Case::new(
        r#"mod std;
    fn main(){
        let data = concat("test", "✓");
        println(match std::write("sample",data){Ok(ok)=>ok,Err(_)=>false},
            match std::read("sample"){Ok(x)=>x=="test✓",Err(_)=>false},
            match std::read("missing"){Ok(_)=>false,Err(_)=>true},
            match std::env("VERUM_NONEXISTENT_7501"){Ok(_)=>false,Err(_)=>true},
            unix_seconds()>0,log_info("test"));
        println(match std::sqrt(-1){Ok(_)=>false,Err(_)=>true},
            json_text(json_quote(data))==data, concat("", "") != "a");
    }"#,
    )
    .compare(
        Some(b"true true true true true true\ntrue true true\n"),
        None,
    );
}

#[test]
fn reject_unchecked_json_and_invalid_keys() {
    for (text, code) in [
        (
            "type Positive = i64 where self > 0; fn main(){let n: Positive = json_number(environment(\"N\"));}",
            "E0401",
        ),
        (
            "mod std; fn main(){let m=std::set<f64>();println(std::contains(m,1.0));}",
            "E0253",
        ),
    ] {
        let out = Case::new(text).cli(&["check", "main.vrm"]);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(code),
            "{out:?}"
        );
    }
}

#[test]
fn runtime_refinement_boundary() {
    let case = Case::new(include_str!("../../../examples/validated_input/main.vrm"));
    for mode in ["run", "debug", "release"] {
        if mode != "run" {
            let mut args = vec!["build", "main.vrm", "-o", mode];
            if mode == "release" {
                args.push("--release")
            }
            let built = case.cli(&args);
            assert!(built.status.success(), "{built:?}");
        }
        for input in [
            "42",
            "-1",
            "0",
            "null",
            "1.5",
            "true",
            "\"5\"",
            "9223372036854775808",
            "{",
        ] {
            let mut cmd = if mode == "run" {
                let mut c = Command::new(VERUM);
                c.args(["run", "main.vrm"]);
                c
            } else {
                Command::new(case.0.join(mode))
            };
            let out = cmd
                .current_dir(&case.0)
                .env("VERUM_INPUT", input)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                if input == "42" { "42\n" } else { "invalid\n" }
            );
        }
    }
}

#[test]
fn asynchronous_scopes_keep_roots_and_cancel_jobs() {
    Case::new(include_str!("../../../examples/async/main.vrm")).compare(
        Some(b"ready\nchild\nfalse parent\nsnapshot\n42 true\n"),
        None,
    );
}
#[test]
fn asynchronous_io_failure_and_single_consumption() {
    Case::new(
        r#"async fn main(){
        file_write("data", "async ✓");
        let file = async_read("data");
        let missing = async_read("absent");
        println(await async_join(file),last_ok());
        await async_join(file);
        println(last_ok());
        await async_join(missing);
        println(last_ok(),async_cancel(0),async_after(-1));
        let ch=async_channel();
        let mut i=0;
        while i<33 {
            await async_join(async_send("a",ch));
            if i==32 { println(last_ok()); }
            i+=1;
        }
    }"#,
    )
    .compare(
        Some("async ✓ true\nfalse\nfalse false 0\nfalse\n".as_bytes()),
        None,
    );
}
#[test]
fn async_context_is_checked() {
    for text in [
        "fn main(){async_after(1);}",
        "async fn f(){} fn main(){await f();}",
        "async fn f(){} async fn main(){f();}",
        "async fn main(){async_join(1);}",
        "async fn main(){await println(1);}",
    ] {
        let out = Case::new(text).cli(&["check", "main.vrm"]);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("E0254"),
            "{out:?}"
        );
    }
}

#[test]
fn text_returned_in_aggregates_survives_nested_pool_cleanup() {
    Case::new(
        r#"struct Message { content: String }
        fn make(s:String)->Message{return Message{content:concat(s,"!")};}
        fn nested(s:String)->bool{return concat(s,"?")=="hi!?";}
        fn main(){
            let m=make("hi");
            println(nested(m.content), m.content, m.content=="hi!");
        }"#,
    )
    .compare(Some(b"true hi! true\n"), None);
}

#[test]
fn indexed_vectors_matrices_and_explicit_proofs() {
    let case = Case::new(include_str!("../../../examples/indexed/main.vrm"));
    case.compare(Some(b"42 b\n"), None);
    let mir = case.cli(&["mir", "main.vrm"]);
    assert!(mir.status.success());
    assert!(!String::from_utf8_lossy(&mir.stdout).contains("call refl"));
}

#[test]
fn indices_are_checked_before_execution() {
    for (body, code) in [
        ("let n:Fin<0>=0;", "E0261"),
        ("let n:Fin<3>=3;", "E0261"),
        ("let n:Fin<3>=-1;", "E0210"),
        ("let n:Fin<2>=1; println([1,2,3][n]);", "E0261"),
        ("let n:Fin<3>=1;let k:Fin<4>=n;", "E0210"),
        ("let mut n:Fin<3>=1; n+=1;", "E0211"),
        ("let p:Eq<2+2,5>=refl();", "E0262"),
        ("let p=refl();", "E0262"),
        ("let p:Eq<4294967295+1,0>=refl();", "E0260"),
        ("let k=1; let p:Fin<k>=0;", "E0260"),
        ("let v:Vector<i32,1+2*3>=[1,2,3];", "E0210"),
        ("let v:Matrix<i32,2,1>=[[1,2]];", "E0210"),
    ] {
        let case = Case::new(&format!("fn main(){{{body}}}"));
        let out = case.cli(&["check", "main.vrm"]);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(code),
            "{body}: {out:?}"
        );
    }
}
#[test]
fn normalized_indices_survive_value_updates() {
    Case::new(
        r#"fn main(){
        let mut v:Vector<i32,(1+2)*2>=[1,2,3,4,5,6];
        let i:Fin<2*3>=5;
        let p:Eq<1+2*3,7>=refl();
        let q:Eq<7,7>=p;
        v[i]=42;
        println(v[i]);
    }"#,
    )
    .compare(Some(b"42\n"), None);
}

#[test]
fn certificates_bind_proof_program_and_binary() {
    let case = Case::new(include_str!("../../../examples/certificate/main.vrm"));
    let build = case.cli(&["build", "--proof", "-o", "app"]);
    assert!(build.status.success(), "{build:?}");
    let path = case.0.join("app.vproof");
    let verify = || case.cli(&["verify-certificate", "app.vproof"]);
    let out = verify();
    assert!(out.status.success(), "{out:?}");
    let proof = fs::read_to_string(&path).unwrap();
    for bad in [
        proof.replace("\"Int\": 42", "\"Int\": 0"),
        proof.replace("value *= 7", "value *= 8"),
        proof.replace("verum-i32-v1", "unknown"),
        "{}".into(),
    ] {
        assert_ne!(bad, proof);
        fs::write(&path, bad).unwrap();
        assert!(!verify().status.success());
    }
    fs::write(&path, proof).unwrap();
    fs::write(case.0.join("app"), b"altered").unwrap();
    assert!(!verify().status.success());
    assert!(
        !case
            .cli(&["build", "--proof", "-o", "app"])
            .status
            .success()
    );
    assert_eq!(fs::read(case.0.join("app")).unwrap(), b"altered");
}
#[test]
fn erased_witness_certifies_in_release() {
    let case = Case::new("fn main(){let p:Eq<3,1+2>=refl();println(7*6);}");
    let build = case.cli(&["build", "--proof", "--release", "-o", "app"]);
    assert!(build.status.success(), "{build:?}");
    let out = case.cli(&["verify-certificate", "app.vproof"]);
    assert!(out.status.success(), "{out:?}");
    let result = Command::new(case.0.join("app")).output().unwrap();
    assert_eq!(result.stdout, b"42\n");
    assert_eq!(result.stdout, case.cli(&["run", "main.vrm"]).stdout);
}
#[test]
fn unsupported_certificates_publish_nothing() {
    for source in [
        FIB,
        HELLO,
        "fn main(){let mut n:i32=2147483647;n+=1;println(n);}",
    ] {
        let case = Case::new(source);
        let out = case.cli(&["build", "--proof", "-o", "app"]);
        assert!(!out.status.success(), "{out:?}");
        assert!(!case.0.join("app").exists() && !case.0.join("app.vproof").exists());
    }
}
