//! Package the runtime with its locked dependencies in the relocatable CLI.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    for file in [
        "../verum-runtime/src",
        "../verum-runtime/Cargo.toml",
        "../../Cargo.lock",
        "../../Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let dir = out.join("native");
    let status = Command::new(env::var_os("CARGO").unwrap())
        .args([
            "build",
            "--locked",
            "--release",
            "--lib",
            "-p",
            "verum-runtime",
            "--target",
            &target,
            "--target-dir",
        ])
        .arg(&dir)
        .status()
        .expect("build runtime");
    assert!(status.success(), "runtime build failed");
    let archive = "libverum_runtime.a";
    fs::copy(
        dir.join(target).join("release").join(archive),
        out.join(archive),
    )
    .unwrap();
}
