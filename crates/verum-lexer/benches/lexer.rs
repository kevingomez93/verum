use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;

fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("lex");
    for (name, text) in [
        (
            "hello",
            include_str!("../../../examples/hello_world/main.vrm").to_owned(),
        ),
        (
            "mixed",
            include_str!("../tests/fixtures/mixed.vrm").repeat(1024),
        ),
    ] {
        let file = SourceFile::new(FileId(0), text);
        assert!(lex(&file).errors.is_empty());
        group.throughput(Throughput::Bytes(file.text().len() as u64));
        group.bench_function(name, |b| b.iter(|| lex(black_box(&file))));
    }
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
