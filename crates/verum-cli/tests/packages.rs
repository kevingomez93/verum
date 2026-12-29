//! Exercise package commands in isolated directories.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "verum-packages-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn cli(&self, dir: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_verum"))
            .current_dir(self.0.join(dir))
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, dir: &str, args: &[&str]) -> String {
        let out = self.cli(dir, args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn fail(&self, dir: &str, args: &[&str], message: &str) {
        let out = self.cli(dir, args);
        assert!(!out.status.success(), "{args:?}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{out:?}"
        );
    }

    fn package(&self, name: &str, source: &str, dependencies: &str) {
        self.put(
            &format!("{name}/Verum.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n[dependencies]\n{dependencies}\n"),
        );
        self.put(&format!("{name}/lib.vrm"), source);
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn local_dependencies_lock_and_invalidate() {
    let s = Sandbox::new();
    s.package("base", "fn answer() -> i32 { return 21; }", "");
    s.package(
        "math",
        "use base::answer; fn double() -> i32 { return answer() * 2; }",
        "base = { path = \"../base\", version = \"^0.1.0\" }",
    );
    s.ok("", &["new", "app"]);
    s.put(
        "app/main.vrm",
        "use math::double; fn main() { println(double()); }",
    );
    s.ok("app", &["add", "../math"]);
    assert_eq!(s.ok("app", &["run"]), "42\n");
    assert!(s.ok("app", &["build"]).contains("Built"));
    assert!(s.ok("app", &["build"]).contains("Cached"));
    s.put("base/lib.vrm", "fn answer() -> i32 { return 22; }");
    s.fail("app", &["run"], "stale Verum.lock");
    s.ok("app", &["update"]);
    assert_eq!(s.ok("app", &["run"]), "44\n");
    assert!(s.ok("app", &["build"]).contains("Built"));
    let binary = s.0.join("app/target/verum/debug/main");
    assert_eq!(Command::new(&binary).output().unwrap().stdout, b"44\n");
    fs::write(&binary, b"corrupt").unwrap();
    assert!(s.ok("app", &["build"]).contains("Built"));
    s.ok("app", &["remove", "math"]);
    s.fail("app", &["run"], "unknown import");
}

#[test]
fn rejects_conflicts_and_cycles_without_changing_manifest() {
    let s = Sandbox::new();
    s.package("base", "fn value() -> i32 { return 1; }", "");
    s.ok("", &["new", "app"]);
    let manifest = s.0.join("app/Verum.toml");
    let before = fs::read(&manifest).unwrap();
    s.fail(
        "app",
        &["add", "../base", "--require", "^2.0.0"],
        "does not satisfy",
    );
    assert_eq!(fs::read(&manifest).unwrap(), before);
    s.ok("app", &["add", "../base"]);
    s.package(
        "base",
        "fn value() -> i32 { return 1; }",
        "app = { path = \"../app\", version = \"^0.1.0\" }",
    );
    s.fail("app", &["update"], "cycle");
}

#[test]
fn workspace_build_and_tests() {
    let s = Sandbox::new();
    s.put(
        "Verum.toml",
        "[workspace]\nmembers = [\"one\", \"two\", \"base\"]\n",
    );
    s.package("base", "fn answer() -> i32 { return 42; }", "");
    s.put(
        "base/tests/smoke.vrm",
        "use base::answer; fn main() { println(answer()); }",
    );
    for name in ["one", "two"] {
        s.ok("", &["new", name]);
        s.put(
            &format!("{name}/tests/smoke.vrm"),
            "fn main() { println(42); }",
        );
    }
    let built = s.ok("", &["build", "--release"]);
    assert_eq!(built.matches("Built").count(), 3);
    assert!(s.0.join("base/target/verum/release/lib.o").is_file());
    assert_eq!(s.ok("", &["test"]).matches("42").count(), 3);
    s.put(
        "two/tests/smoke.vrm",
        "fn main() { let x = 0; println(1 / x); }",
    );
    s.fail("", &["test"], "failed in");
}

#[test]
fn init_preserves_existing_sources() {
    let s = Sandbox::new();
    let dir = Path::new("existing");
    s.put("existing/main.vrm", "fn main() { println(9); }");
    s.ok(dir.to_str().unwrap(), &["init"]);
    assert_eq!(s.ok("existing", &["run"]), "9\n");
    s.fail("existing", &["init"], "exists");
}
