use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
const CLI: &str = env!("CARGO_BIN_EXE_verum");

struct Case(PathBuf);
impl Case {
    fn new(src: &str) -> Self {
        static SERIAL: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "verum-vc-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("main.vrm"), src).unwrap();
        Self(dir)
    }
    fn command(&self, stage: &str) -> Command {
        let mut c = Command::new(CLI);
        c.current_dir(&self.0).args([stage, "main.vrm"]);
        c
    }
    fn run(&self, stage: &str) -> Output {
        self.command(stage).output().unwrap()
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn success(o: Output) -> String {
    assert!(o.status.success() && o.stderr.is_empty(), "{o:?}");
    String::from_utf8(o.stdout).unwrap()
}
fn fails(o: Output, why: &str) {
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert!(
        o.stdout.is_empty() && String::from_utf8_lossy(&o.stderr).contains(why),
        "{o:?} expected {why}"
    );
}
fn prove(src: &str) {
    success(Case::new(src).run("verify"));
}
fn reject(src: &str, why: &str) {
    fails(Case::new(src).run("verify"), why);
}

#[test]
fn annotations_gate_every_executable_stage() {
    let bad = Case::new(include_str!(
        "../../../tests/verification_fail/positive.vrm"
    ));
    for stage in ["check", "mir", "run", "build", "emit-llvm", "verify"] {
        fails(bad.run(stage), "value = -1");
    }
    assert!(!bad.0.join("target").exists());
    assert!(success(bad.run("ast")).contains("Refinement Positive: i64"));
    let good = Case::new(include_str!(
        "../../../tests/verification_pass/positive.vrm"
    ));
    success(good.run("check"));
    assert!(success(good.run("verify")).contains("1 obligation proven"));
}

#[test]
fn contracts_and_refinements_cover_each_boundary() {
    let alias = "type P = i32 where self > 0;";
    for code in [
        "fn main(){ let mut x:P=1; x -= 1; }",
        "fn main(){ let x:P; x = 0; }",
        "fn f(x:P){} fn main(){ f(-1); }",
        "fn f(x:i32)->P { return x; }",
        "fn main(){ let x:P=1; { let x:P=0; } }",
    ] {
        reject(&format!("{alias}{code}"), "refinement: Disproven");
    }
    prove(
        "type Flag=bool where self; fn f(x:Flag)->Flag ensures result {return x;} fn main(){f(true);}",
    );
    reject("fn main() requires false {}", "precondition: Disproven");
    reject(
        include_str!("../../../tests/verification_fail/precondition.vrm"),
        "amount = 4",
    );
    reject(
        "fn f(b:bool)->bool ensures result { if b {return true;} return false; }",
        "b = false",
    );
}

#[test]
fn mathematical_specs_and_machine_arithmetic_have_distinct_widths() {
    prove("fn f(x:u64)->u64 ensures result+1>x ensures x<=u64::MAX { return x; }");
    prove("fn f(x:i64)->i64 requires x>i64::MIN ensures result == -x { return -x; }");
    reject(
        "fn f(x:i64)->i64 { return -x; }",
        "x = -9223372036854775808",
    );
    reject("fn f(x:u64)->u64 {return x+1;}", "x = 18446744073709551615");
    reject("fn f(x:u8)->u8 {return x-1;}", "x = 0");
    reject("fn f(x:i16)->i16 {return x*2;}", "integer overflow");
    prove("fn f(x:u16)->u16 requires x<=255 ensures result==x*x {return x*x;}");
    prove("fn f(x:u32)->u32 requires x>0 ensures result<x {return x-1;}");
    reject("fn f(x:i32)->i32 {return x % -1;}", "x = -2147483648");
    reject("fn f(x:i8)->i8 { return 5 / x; }", "x = 0");
    prove("fn f(x:i8)->i8 requires x == -5 ensures result == -1 {return x % 2;}");
}

#[test]
fn paths_retain_short_circuit_state_and_call_returns() {
    prove(include_str!("../../../tests/verification_pass/paths.vrm"));
    prove(
        "fn bump(x:i32)->i32 requires x<i32::MAX {return x+1;}
    fn safe(x:i32)->bool ensures result {return x==2147483647 || bump(x)>x;}",
    );
    reject(
        "fn f(x:i32)->bool {return x==0 && 1/x==0;}",
        "division by zero",
    );
    reject(
        "fn f(a:[i32;2],i:i32)->i32 requires i<2 {return a[i];}",
        "array bounds",
    );
    reject(
        "fn f(a:[u8;2],i:i32) requires i==2 {let mut b=a; b[i]=1;}",
        "i = 2",
    );
}

#[test]
fn unsupported_reasoning_and_malformed_clauses_are_never_ignored() {
    for src in [
        "type P=i32 where self + 1;",
        "type P=i32 where missing == 0;",
        "fn f() ensures result == 0 {}",
        "fn f(x:i32) requires x/2>0 {}",
        "fn f(x:f32){}",
        "async fn main(){}",
        "fn f(x:i32)->i32 ensures result==await old(x) {return x;}",
        "fn f<T>(x:T) requires true {}",
        "fn f(){g();} fn g(){f();}",
        "fn f(x:bool) {while x {println(0);}}",
        "fn f(result:i32)->i32 ensures result>0 {return result;}",
    ] {
        let case = Case::new(src);
        for cmd in ["verify", "emit-smt"] {
            fails(case.run(cmd), "Unsupported");
        }
    }
    for src in [
        "type P=i32 where self>0;fn f(x:[P;2]){}",
        "type i32=i32 where true;",
        "type P=i32 where ;",
        "fn f() ensures {}",
    ] {
        fails(Case::new(src).run("check"), "Error");
    }
}

#[test]
fn solver_free_export_replays_with_both_verdicts() {
    for (src, expected) in [
        (
            include_str!("../../../examples/verified_arithmetic/main.vrm"),
            // The contracted withdrawal body is verified once. Its caller
            // now consumes the postconditions instead of repeating three VCs.
            "unsat\n".repeat(10),
        ),
        (
            include_str!("../../../tests/verification_fail/positive.vrm"),
            "sat\n".into(),
        ),
    ] {
        let case = Case::new(src);
        let script = success(
            case.command("emit-smt")
                .env("PATH", &case.0)
                .output()
                .unwrap(),
        );
        assert!(script.contains("QF_BV") && script.contains("BitVec 64"));
        let mut z3 = Command::new("z3")
            .args(["-in", "-smt2"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        z3.stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        assert_eq!(success(z3.wait_with_output().unwrap()), expected);
    }
}

#[test]
fn modes_preserve_unannotated_programs_and_enforce_machine_safety() {
    let c = Case::new("fn f(x:i8)->i8{return x+1;}");
    success(c.command("check").env("PATH", &c.0).output().unwrap());
    for m in ["strict", "verified"] {
        fails(
            c.command("check").args(["--mode", m]).output().unwrap(),
            "x = 127",
        );
    }
    let c = Case::new("fn f() ensures true {}");
    fails(
        c.command("check")
            .args(["--mode", "standard"])
            .env("PATH", &c.0)
            .output()
            .unwrap(),
        "Unknown",
    );
    assert_eq!(
        c.command("verify")
            .args(["--timeout-ms", "0"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}

#[cfg(unix)]
#[test]
fn bad_solver_responses_and_watchdog_block_compilation() {
    use std::os::unix::fs::PermissionsExt;
    let case = Case::new("fn main() ensures true {}");
    let exe = case.0.join("z3");
    for (script, why) in [
        (
            "echo unknown; echo '(:reason-unknown \"incomplete\")'",
            "Unknown",
        ),
        (
            "echo unknown; echo '(:reason-unknown \"timeout\")'",
            "Timeout",
        ),
        ("echo unsat; echo bad", "Unknown"),
        (
            "echo unsat; echo '(:reason-unknown \"\")'; exit 1",
            "Unknown",
        ),
        (
            "echo unsat; echo '(:reason-unknown \"\")'; echo bad >&2",
            "Unknown",
        ),
        ("exec /bin/sleep 2", "Timeout"),
    ] {
        fs::write(&exe, format!("#!/bin/sh\n/bin/cat >/dev/null\n{script}\n")).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        fails(
            case.command("build")
                .args([
                    "--timeout-ms",
                    if script.starts_with("exec ") {
                        "300"
                    } else {
                        "5000"
                    },
                ])
                .env("PATH", &case.0)
                .output()
                .unwrap(),
            why,
        );
    }
}

#[test]
fn sibling_contracts_survive_module_loading() {
    let c = Case::new("mod math; fn main(){ math::f(0); }");
    fs::write(c.0.join("math.vrm"), "fn f(x:i32) requires x>0 {}").unwrap();
    fails(c.run("check"), "precondition: Disproven");
    fs::write(c.0.join("math.vrm"), "fn f(x:i32) ensures false {}").unwrap();
    fails(c.run("check"), "math.vrm");
    fs::write(c.0.join("math.vrm"), "type P=i32 where true; fn f(x:i32){}").unwrap();
    fails(c.run("check"), "module refinement");
}

#[test]
fn differential_i8_bounds_against_checked_rust() {
    let mut program = String::new();
    let mut expected = String::new();
    let edges = [i8::MIN, -1, 0, 1, i8::MAX];
    for x in edges {
        for y in edges {
            for (op, value) in [
                ("+", x.checked_add(y)),
                ("-", x.checked_sub(y)),
                ("*", x.checked_mul(y)),
                ("/", x.checked_div(y)),
                ("%", x.checked_rem(y)),
            ] {
                let name = program.len();
                program.push_str(&format!(
                    "fn test{name}(x:i8,y:i8)->i8 requires x=={x} && y=={y} "
                ));
                if let Some(v) = value {
                    program.push_str(&format!("ensures result=={v} "));
                }
                program.push_str(&format!("{{return x {op} y;}}\n"));
                if matches!(op, "/" | "%") {
                    expected.push_str(if y == 0 {
                        "sat\nunsat\n"
                    } else if value.is_none() {
                        "unsat\nsat\n"
                    } else {
                        "unsat\nunsat\n"
                    });
                } else {
                    expected.push_str(if value.is_some() { "unsat\n" } else { "sat\n" });
                }
                if value.is_some() {
                    expected.push_str("unsat\n");
                }
            }
        }
    }
    let case = Case::new(&program);
    let script = success(case.run("emit-smt"));
    fs::write(case.0.join("suite.smt2"), script).unwrap();
    let out = Command::new("z3")
        .current_dir(&case.0)
        .arg("suite.smt2")
        .output()
        .unwrap();
    assert_eq!(success(out), expected);
}

#[test]
fn contract_examples_are_verified_and_fail_for_the_right_reasons() {
    for src in [
        include_str!("../../../examples/contracts/main.vrm"),
        include_str!("../../../tests/contracts/pass/naturals.vrm"),
        include_str!("../../../tests/contracts/pass/nested.vrm"),
        include_str!("../../../tests/contracts/pass/snapshot.vrm"),
    ] {
        prove(src);
    }
    for (case, why) in [
        ("maximum", "postcondition"),
        ("withdraw", "postcondition"),
        ("absolute", "integer overflow"),
        ("sum", "integer overflow"),
        ("counter", "invariant preservation"),
        ("entry", "invariant initialization"),
        ("termination", "strict decrease"),
        ("recursion", "strict decrease"),
        ("assertion", "assertion"),
        ("index", "array bounds"),
        ("lemma", "postcondition"),
    ] {
        let path = format!("../../tests/contracts/fail/{case}.vrm");
        reject(
            &fs::read_to_string(path).unwrap(),
            &format!("{why}: Disproven"),
        );
    }
}

#[test]
fn false_assertions_block_artifacts_even_without_function_contracts() {
    let case = Case::new("fn main(){ println(1); assert false; }");
    for stage in ["check", "verify", "mir", "run", "emit-llvm", "build"] {
        fails(case.run(stage), "assertion: Disproven");
    }
    assert!(!case.0.join("target").exists());
    let script = success(case.run("emit-smt"));
    assert!(script.contains("; assertion"));
}

#[test]
fn modular_calls_use_only_the_declared_summary_and_check_every_body() {
    // The implementation returns 3, but the exposed contract permits 4 too.
    reject(
        "fn f()->i32 ensures result>0 {return 3;}
        fn main(){let x=f(); assert x==3;}",
        "abstract counterexample",
    );
    prove(
        "fn f()->i32 ensures result==3 {return 3;}
        fn main(){let x=f(); assert x==3;}",
    );
    reject(
        "fn f()->i32 ensures result==3 {return 4;}
        fn main(){let x=f(); assert x==3;}",
        "postcondition: Disproven",
    );
    reject(
        "fn f(x:u8)->u8 requires x>0 ensures result==x{return x;}
        fn main(){let x=f(0); assert x==0;}",
        "precondition: Disproven",
    );
    reject(
        "fn f(x:u8) ensures false {g(x);} fn g(x:u8) ensures false {f(x);}",
        "mutually recursive",
    );
}

#[test]
fn loops_use_arbitrary_invariant_states_and_check_every_path() {
    reject(
        "fn f(n:u8){let mut i:u8=0; while i<n invariant i<=n decreases n-i {assert i==0; i+=1;}}",
        "assertion: Disproven",
    );
    reject(
        "fn f(b:bool){let mut i:u8=0;while i<2 invariant i<=2 decreases 2-i {if b {i+=1;}}}",
        "strict decrease",
    );
    reject(
        "fn f(){let mut i:u8=0;while i<2 invariant i<=2 decreases -1-i {i+=1;}}",
        "nonnegative measure",
    );
    reject(
        "fn f(){while true invariant true {}}",
        "loop requires decreases",
    );
    reject(
        "fn f(){while true decreases true {}}",
        "decreases requires an integer",
    );
    prove(
        "fn f(n:u8)->u8 ensures result==n {
        let mut i:u8=0; while i<n invariant i<=n decreases n-i {
          if i==n {return i;} i+=1;
        } return i; }",
    );
}

#[test]
fn loop_writes_are_fresh_even_for_array_copies_and_nested_scopes() {
    reject(
        "fn f(n:u8){
        let mut a=[0,1]; let mut i:u8=0;
        while i<n invariant i<=n decreases n-i {
            let index = a[0]; assert index==0; a[0]=1; i+=1;
        }}",
        "assertion: Disproven",
    );
    prove(
        "fn f(n:u8){let mut i:u8=0;let mut x=3;
        while i<n invariant i<=n decreases n-i {
            {let mut x=0; x+=1; assert x==1;} assert x==3; i+=1;
        } assert x==3;}",
    );
}

#[test]
fn old_and_ghost_snapshots_are_lexical_and_checked() {
    prove(
        "fn f(x:i8) requires x<127 {let mut y=x; ghost let prior=y;
        y+=1; assert y==prior+1 && y==old(x)+1;}",
    );
    reject(
        "fn f(){let x=1; assert old(x)==1;}",
        "unknown specification name",
    );
    reject(
        "fn f(x:i8) ensures old(result)==x {}",
        "unknown specification name",
    );
    reject("fn f(x:i8) {ghost let y:u8=x;}", "proof value range");
    reject("fn f(){ghost let y:bool=0;}", "matching scalar types");
    reject(
        "fn f(){ {ghost let g=1;} assert g==1;}",
        "unknown specification name",
    );
    reject("fn f(){ghost let g=1; println(g);}", "unknown variable");
    reject("fn f(x:i32){ghost let x=1;}", "shadow");
    reject("fn f(){if false {assert false;}}", "discarded branch");
}

#[test]
fn recursion_requires_a_well_founded_decrease() {
    prove(
        "fn f(n:i32)->i32 requires n>=0 ensures result==n decreases n {
        if n==0 {return 0;} return f(n-1)+1;}",
    );
    reject(
        "fn f(n:i32)->i32 ensures result==0 decreases n {return 0;}",
        "nonnegative measure",
    );
    reject(
        "fn f(n:u8)->u8 ensures result==0 {return f(n);}",
        "recursion needs",
    );
    reject(
        "fn f(n:u8)->u8 ensures result==1 decreases n {
        if n==0 {return 0;} return f(n-1);}",
        "postcondition: Disproven",
    );
}

#[test]
fn pure_helpers_have_checked_domains_and_no_io() {
    prove(
        "pure fn eq(x:i8,y:i8)->bool {return x==y;}
        fn f(x:i8) ensures eq(x,x) {assert eq(-1,-1);}",
    );
    reject("pure fn f(){if false {println(1);}}", "I/O in pure");
    reject(
        "fn emit(){println(1);} pure fn f(){emit();}",
        "only call pure",
    );
    reject(
        "pure fn bad(x:i8)->i8 {return x+1;}
        fn main(){assert bad(0)==1;}",
        "integer overflow",
    );
    reject(
        "pure fn f(x:u8)->bool requires x>0 {return true;} fn main(){assert f(0);}",
        "Unsupported",
    );
    reject(
        "pure fn f(x:u8)->bool{return true;} fn main(){assert f(256);}",
        "Unsupported",
    );
    reject(
        "fn f(x:i8)->bool{return true;} fn main(){assert f(1);}",
        "pure function",
    );
}

#[test]
fn lemmas_are_proven_once_with_no_runtime_observations() {
    let source = "proof fn positive(x:i8) requires x>0 ensures x>=1 {}
      proof fn lemma(x:i8) requires x>0 ensures x>=1 {proof positive(x);}
      fn main(){ghost let y:i8=2; proof lemma(y+1); println(7);}";
    let c = Case::new(source);
    assert!(success(c.run("ast")).contains("Proof Function lemma"));
    let mir = success(c.run("mir"));
    assert!(!mir.contains("lemma") && !mir.contains("positive"));
    assert_eq!(success(c.run("run")), "7\n");
    reject(
        "proof fn p(x:u8) requires x>0 ensures true {} fn main(){proof p(0);}",
        "precondition",
    );
    reject("proof fn p() ensures true {proof p();}", "earlier lemmas");
    reject("proof fn p() ensures true {println(1);}", "Unit lemma");
    reject(
        "proof fn p() ensures true {} fn main(){p();}",
        "call a lemma",
    );
    reject("proof fn main() ensures true {}", "Unit lemma");
}
