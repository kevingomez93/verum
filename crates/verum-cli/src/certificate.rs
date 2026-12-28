//! VProof v1. Only the rule projection depends on MIR. The kernel has no
//! frontend or solver dependency. Never execute the supplied binary.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};
use verum_codegen::Profile;
use verum_diagnostics::{FileId, SourceFile};
use verum_mir::{
    BinaryOp as B, Callee, Operation as Op, Program, Terminator, Type, UnaryOp, Value,
};
use verum_proof::{Conclusion, Rule, Step};
const LIMIT: usize = 1 << 20;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Certificate {
    format: String,
    release: bool,
    source: String,
    steps: Vec<Step>,
}
fn invalid(reason: &str) -> io::Error {
    io::Error::other(format!("E0501: {reason}"))
}
fn unsupported() -> io::Error {
    invalid("VProof v1 requires one unannotated, straight-line i32 main")
}

fn project(program: &Program) -> io::Result<Vec<(usize, Rule)>> {
    let [f] = program.functions() else {
        return Err(unsupported());
    };
    let [block] = f.blocks.as_slice() else {
        return Err(unsupported());
    };
    if f.name != "main"
        || f.asynchronous
        || f.arity != 0
        || f.result != Type::Unit
        || block.end != Terminator::Return(None)
        || f.locals.len() > 4096
        || block.instructions.len() > 4096
        || f.locals
            .iter()
            .any(|l| !matches!(l.ty, Type::I32 | Type::Unit | Type::Equal(..)))
    {
        return Err(unsupported());
    }
    block
        .instructions
        .iter()
        .map(|i| {
            let rule = match &i.operation {
                Op::Constant(Value::Int(v)) => {
                    Rule::Literal((*v).try_into().map_err(|_| unsupported())?)
                }
                Op::Constant(Value::Unit) => Rule::Unit,
                Op::Copy(s) if f.locals[s.0].ty == Type::I32 => Rule::Copy(s.0),
                Op::Copy(_) => Rule::Unit,
                Op::Unary(UnaryOp::Negate, s) => Rule::Neg(s.0),
                Op::Unary(UnaryOp::Positive, s) => Rule::Copy(s.0),
                Op::Binary(op, a, b) => match op {
                    B::Add => Rule::Add(a.0, b.0),
                    B::Subtract => Rule::Sub(a.0, b.0),
                    B::Multiply => Rule::Mul(a.0, b.0),
                    B::Divide => Rule::Div(a.0, b.0),
                    B::Remainder => Rule::Rem(a.0, b.0),
                    _ => return Err(unsupported()),
                },
                Op::Call(Callee::Println, args) => Rule::Print(args.iter().map(|s| s.0).collect()),
                _ => return Err(unsupported()),
            };
            Ok((i.destination.0, rule))
        })
        .collect()
}

// Untrusted producer uses wider arithmetic. The kernel checks machine steps.
fn derive(program: &Program) -> io::Result<Vec<Step>> {
    let mut slots = vec![0i32; 4096];
    let mut steps = vec![];
    for (dst, rule) in project(program)? {
        let read = |i: usize| i64::from(slots[i]);
        use Rule::*;
        let conclusion = match &rule {
            Print(args) => Conclusion::Line(args.iter().map(|&i| slots[i]).collect()),
            Unit => Conclusion::Unit,
            op => {
                let v = match *op {
                    Literal(n) => i64::from(n),
                    Copy(i) => read(i),
                    Neg(i) => -read(i),
                    Add(i, j) => read(i) + read(j),
                    Sub(i, j) => read(i) - read(j),
                    Mul(i, j) => read(i) * read(j),
                    Div(i, j) => read(i)
                        .checked_div(read(j))
                        .ok_or_else(|| invalid("division by zero"))?,
                    Rem(i, j) => read(i)
                        .checked_rem(read(j))
                        .ok_or_else(|| invalid("remainder by zero"))?,
                    _ => return Err(unsupported()),
                };
                slots[dst] = v.try_into().map_err(|_| invalid("integer overflow"))?;
                Conclusion::Int(slots[dst])
            }
        };
        steps.push(Step {
            dst,
            rule,
            conclusion,
        });
    }
    verum_proof::check(&steps).map_err(invalid)?;
    Ok(steps)
}

fn reconstruct(text: &str) -> io::Result<Program> {
    if text.len() > 65536 {
        return Err(invalid("source exceeds 64 KiB"));
    }
    let file = SourceFile::new(FileId(0), text.to_owned());
    let parsed = verum_parser::parse(&file, &verum_lexer::lex(&file));
    let p = &parsed.program;
    if p.functions.len() != 1
        || !p.modules.is_empty()
        || !p.data.is_empty()
        || !p.imports.is_empty()
        || !p.functions[0].value.generics.is_empty()
    {
        return Err(unsupported());
    }
    let typed = verum_types::check(&parsed).map_err(|_| invalid("invalid embedded source"))?;
    if verum_verify::annotated(&typed) {
        return Err(unsupported());
    }
    Ok(verum_mir::lower(&typed))
}

pub fn build(program: &Program, profile: Profile, output: &Path, text: &str) -> io::Result<()> {
    let ir = reconstruct(text)?;
    let steps = derive(program)?;
    if project(&ir)? != project(program)? {
        return Err(invalid("source changed"));
    }
    let certificate = Certificate {
        format: "verum-i32-v1".into(),
        release: profile == Profile::Release,
        source: text.into(),
        steps,
    };
    let bytes = serde_json::to_vec_pretty(&certificate)?;
    if bytes.len() > LIMIT {
        return Err(invalid("proof exceeds 1 MiB"));
    }
    let mut name = output.as_os_str().to_owned();
    name.push(".vproof");
    if let Some(dir) = output.parent() {
        fs::create_dir_all(dir)?
    }
    // Reserve the sidecar exclusively before publishing a binary.
    let mut sidecar = fs::File::create_new(&name)?;
    if let Err(e) = sidecar
        .write_all(&bytes)
        .and_then(|_| verum_codegen::build(program, profile, output))
    {
        let _ = fs::remove_file(name);
        return Err(e);
    }
    Ok(())
}

pub fn verify(path: &Path) -> io::Result<usize> {
    if path.extension().is_none_or(|s| s != "vproof") {
        return Err(invalid("expected .vproof file"));
    }
    let mut bytes = vec![];
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(invalid("proof exceeds 1 MiB"));
    }
    let cert: Certificate =
        serde_json::from_slice(&bytes).map_err(|_| invalid("malformed certificate"))?;
    if cert.format != "verum-i32-v1" {
        return Err(invalid("unknown certificate format"));
    }
    verum_proof::check(&cert.steps).map_err(invalid)?;
    let ir = reconstruct(&cert.source)?;
    let rules = project(&ir)?;
    if !rules
        .iter()
        .map(|(dst, r)| (*dst, r))
        .eq(cert.steps.iter().map(|s| (s.dst, &s.rule)))
    {
        return Err(invalid("proof does not match source MIR"));
    }
    let profile = if cert.release {
        Profile::Release
    } else {
        Profile::Debug
    };
    let expected = verum_codegen::reproduce(&ir, profile)?;
    let binary = path.with_extension("");
    if !fs::symlink_metadata(&binary)?.is_file() {
        return Err(invalid("expected adjacent regular executable"));
    }
    let mut actual = vec![];
    fs::File::open(binary)?
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut actual)?;
    if expected != actual {
        return Err(invalid("artifact differs from local rebuild"));
    }
    Ok(rules.len())
}
