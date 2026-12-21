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
            "unsat\n".repeat(13),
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
                .args(["--timeout-ms", "300"])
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
