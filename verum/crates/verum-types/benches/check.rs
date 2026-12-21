use std::{fmt::Write, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::parse;
use verum_types::check;

fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("check");
    let mut functions = String::new();
    for n in 0..512 {
        writeln!(
            functions,
            "fn select{n}(x: i64, y: i64) -> i64 {{
            let value: i64;
            if x > y {{ value = x; }} else {{ value = y; }}
            return value + 1;
        }}"
        )
        .unwrap();
    }
    for (name, text) in [
        (
            "fibonacci",
            include_str!("../../../examples/fibonacci/main.vrm").to_owned(),
        ),
        ("branches_512", functions),
    ] {
        let file = SourceFile::new(FileId(0), text);
        let parsed = parse(&file, &lex(&file));
        check(&parsed).unwrap();
        group.throughput(Throughput::Elements(parsed.program.functions.len() as u64));
        group.bench_function(name, |b| b.iter(|| check(black_box(&parsed)).unwrap()));
    }
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
