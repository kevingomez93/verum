use criterion::{Criterion, criterion_group, criterion_main};
use std::{hint::black_box, io};
use verum_diagnostics::{FileId, SourceFile};
use verum_interpreter::run;
use verum_lexer::lex;
use verum_mir::lower;
use verum_parser::parse;
use verum_types::check;

fn benchmark(c: &mut Criterion) {
    for (name, source) in [
        (
            "fib10",
            include_str!("../../../examples/fibonacci/main.vrm"),
        ),
        (
            "sum1000",
            "fn main(){let mut i=0;let mut sum=0;while i<1000{i+=1;sum+=i;}println(sum);}",
        ),
    ] {
        let file = SourceFile::new(FileId(0), source);
        let parsed = parse(&file, &lex(&file));
        let typed = check(&parsed).unwrap();
        let mir = lower(&typed);
        c.bench_function(&format!("lower/{name}"), |b| {
            b.iter(|| lower(black_box(&typed)))
        });
        c.bench_function(&format!("execute/{name}"), |b| {
            b.iter(|| run(black_box(&mir), &mut io::sink(), None).unwrap())
        });
    }
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
