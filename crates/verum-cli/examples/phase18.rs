//! Stage timings exclude process startup and source construction.
use serde_json::json;
use std::{hint::black_box, time::Instant};
use verum_diagnostics::{FileId, SourceFile};

fn measure(name: &str, count: usize, mut f: impl FnMut()) {
    let mut ns = Vec::new();
    for _ in 0..count {
        let start = Instant::now();
        f();
        ns.push(start.elapsed().as_nanos() as u64);
    }
    println!("{}", json!({"stage":name,"nanoseconds":ns}));
}

fn main() {
    let source = include_str!("../../../examples/verified_arithmetic/main.vrm");
    let file = SourceFile::new(FileId(0), source);
    let lexed = verum_lexer::lex(&file);
    let parsed = verum_parser::parse(&file, &lexed);
    let typed = verum_types::check(&parsed).unwrap();
    let mir = verum_mir::lower(&typed);
    println!("{}", json!({"source_bytes":source.len()}));
    measure("lex", 20, || {
        black_box(verum_lexer::lex(black_box(&file)));
    });
    measure("parse", 20, || {
        black_box(verum_parser::parse(black_box(&file), &lexed));
    });
    measure("typecheck", 20, || {
        black_box(verum_types::check(black_box(&parsed)).unwrap());
    });
    measure("verify", 3, || {
        let (_, groups) = verum_verify::generate(black_box(&typed)).unwrap();
        for g in groups {
            for vc in &g.obligations {
                assert!(matches!(
                    verum_verify::Solver::check(&verum_verify::Z3 { timeout_ms: 5000 }, &g, vc),
                    verum_verify::Outcome::Proven
                ));
            }
        }
    });
    measure("llvm_object_O2", 5, || {
        black_box(
            verum_codegen::emit(
                black_box(&mir),
                verum_codegen::Profile::Release,
                verum_codegen::Emit::Object,
            )
            .unwrap(),
        );
    });
}
