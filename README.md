# Verum

A proof-oriented programming language with a Rust compiler, a reference interpreter and a native LLVM backend.

The Cargo workspace lives in [verum/](verum/). See the [build instructions and examples](verum/README.md), [project status](verum/STATUS.md), [language specification](verum/LANGUAGE_SPEC.md) and [roadmap](verum/ROADMAP.md).

After installing the [toolchain](verum/docs/environment.md), run

```sh
cd verum
cargo build --workspace --locked
./target/debug/verum run examples/fibonacci/main.vrm
```
