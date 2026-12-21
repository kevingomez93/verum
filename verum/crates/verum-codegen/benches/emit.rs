use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use verum_codegen::{Emit, Profile, emit};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::parse;
use verum_types::check;

fn benchmark(c: &mut Criterion) {
    for (name, source) in [
        (
            "fib10",
            include_str!("../../../examples/fibonacci/main.vrm"),
        ),
        ("loops", include_str!("../../../examples/loops/main.vrm")),
        ("values", include_str!("../../../examples/values/main.vrm")),
    ] {
        let file = SourceFile::new(FileId(0), source);
        let parsed = parse(&file, &lex(&file));
        let graph = verum_mir::lower(&check(&parsed).unwrap());
        for (mode, profile) in [("O0", Profile::Debug), ("O2", Profile::Release)] {
            c.bench_function(&format!("object/{name}/{mode}"), |b| {
                b.iter(|| emit(black_box(&graph), profile, Emit::Object).unwrap());
            });
        }
    }
}
criterion_group!(benches, benchmark);
criterion_main!(benches);
