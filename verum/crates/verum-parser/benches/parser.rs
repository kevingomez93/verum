use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::parse;

fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse");
    for (name, text) in [
        (
            "hello",
            include_str!("../../../examples/hello_world/main.vrm").to_owned(),
        ),
        (
            "fibonacci_1024",
            include_str!("../../../examples/fibonacci/main.vrm").repeat(1024),
        ),
    ] {
        let file = SourceFile::new(FileId(0), text);
        let input = lex(&file);
        assert!(parse(&file, &input).errors.is_empty());
        group.throughput(Throughput::Elements((input.tokens.len() - 1) as u64));
        group.bench_function(name, |b| {
            b.iter(|| parse(black_box(&file), black_box(&input)))
        });
    }
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
