//! Build the dependency-free runtime for the compiler's target. Embedding
//! the archive keeps the CLI relocatable without a runtime search path.
use std::{env, path::PathBuf, process::Command};

fn main() {
    let source = "../verum-runtime/src/lib.rs";
    println!("cargo:rerun-if-changed=../verum-runtime/src");
    let archive = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("libverum_runtime.a");
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .args([
            "--crate-name",
            "verum_runtime",
            "--edition=2024",
            "--crate-type=staticlib",
            "-Cpanic=abort",
            "-Copt-level=2",
            "--target",
        ])
        .arg(env::var_os("TARGET").unwrap())
        .arg(source)
        .arg("-o")
        .arg(archive)
        .status()
        .expect("invoke rustc for the Verum runtime");
    assert!(status.success(), "failed to build the Verum runtime");
}
