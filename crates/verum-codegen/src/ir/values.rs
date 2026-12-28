use std::fmt::Write;

use super::{Emitter, Function, Slot, Type, llvm, signed};
use verum_mir::{Callee, Instruction, Operation, Projection, Value};

impl Emitter {
    pub(super) fn operation(&mut self, f: &Function, inst: &Instruction) -> String {
        match &inst.operation {
            Operation::Pack { parts, array, .. } => {
                let t = llvm(f.locals[inst.destination.0].ty);
                let mut aggregate = "zeroinitializer".to_owned();
                for &(i, s) in parts {
                    let value = self.load(f, s);
                    let ty = llvm(f.locals[s.0].ty);
                    let prefix = if *array { "0, " } else { "" };
                    aggregate = self.value(format!(
                        "insertvalue {t} {aggregate}, {ty} {value}, {prefix}{i}"
                    ));
                }
                aggregate
            }
            Operation::Read(base, at) | Operation::Write(base, at, _) => {
                let t = llvm(f.locals[base.0].ty);
                let indices = match at {
                    Projection::Field(i) => format!("i32 {i}"),
                    Projection::Index { slot, len } => {
                        let index = self.load(f, *slot);
                        // Unsigned comparison rejects negative i32 values too.
                        let invalid = self.value(format!("icmp uge i32 {index}, {len}"));
                        self.guard(invalid, 306, inst.span);
                        format!("i32 0, i32 {index}")
                    }
                };
                let ptr = self.value(format!(
                    "getelementptr {t}, ptr %s{}, i32 0, {indices}",
                    base.0
                ));
                if let Operation::Write(_, _, src) = inst.operation {
                    let v = self.load(f, src);
                    let ty = llvm(f.locals[src.0].ty);
                    writeln!(self.body, "  store {ty} {v}, ptr {ptr}").unwrap();
                    self.load(f, *base)
                } else {
                    let ty = llvm(f.locals[inst.destination.0].ty);
                    self.value(format!("load {ty}, ptr {ptr}"))
                }
            }
            Operation::Constant(value) => self.constant(value),
            Operation::Copy(s) => self.load(f, *s),
            Operation::Unary(op, s) => {
                let a = self.load(f, *s);
                self.unary(*op, f.locals[s.0].ty, &a, inst.span)
            }
            Operation::Binary(op, l, r) => {
                let a = self.load(f, *l);
                let b = self.load(f, *r);
                self.binary(*op, f.locals[l.0].ty, &a, &b, inst.span)
            }
            Operation::Call(Callee::Function(id), args) => {
                let params = args
                    .iter()
                    .map(|&s| format!("{} {}", llvm(f.locals[s.0].ty), self.load(f, s)))
                    .collect::<Vec<_>>();
                let ret = llvm(f.locals[inst.destination.0].ty);
                self.value(format!("call {ret} @v{id}({})", params.join(", ")))
            }
            Operation::Call(Callee::Builtin(op), args) => {
                let name = Callee::builtin_name(*op);
                if !name.starts_with("gc_") {
                    return self.standard(f, name, args, f.locals[inst.destination.0].ty);
                }
                let mut values = ["0".to_owned(), "0".to_owned()];
                for (v, &s) in values.iter_mut().zip(args) {
                    *v = self.load(f, s);
                }
                let result = self.value(format!(
                    "call i64 @vr1_gc_op(i32 {op}, i64 {}, i64 {})",
                    values[0], values[1]
                ));
                if f.locals[inst.destination.0].ty == Type::Unit {
                    "0".into()
                } else {
                    result
                }
            }
            Operation::Call(Callee::Println, args) => {
                for (i, &arg) in args.iter().enumerate() {
                    if i != 0 {
                        self.body.push_str("  call void @vr1_space()\n");
                    }
                    self.print(f, arg);
                }
                self.body.push_str("  call void @vr1_newline()\n");
                "0".into()
            }
        }
    }

    fn standard(&mut self, f: &Function, name: &str, args: &[Slot], ret: Type) -> String {
        let mut strings = ["ptr null,i64 0".to_string(), "ptr null,i64 0".to_string()];
        let mut n = "0".into();
        for (i, &s) in args.iter().enumerate() {
            let v = self.load(f, s);
            let ty = f.locals[s.0].ty;
            let t = llvm(ty);
            if ty == Type::String {
                if name == "key_string" {
                    return v;
                }
                let p = self.value(format!("extractvalue {t} {v}, 0"));
                let len = self.value(format!("extractvalue {t} {v}, 1"));
                strings[i] = format!("ptr {p},i64 {len}");
            } else if t == "i64" {
                n = v;
            } else {
                let ext = if signed(ty) { "sext" } else { "zext" };
                n = self.value(format!("{ext} {t} {v} to i64"));
            }
        }
        let next = self.literals.len();
        let id = *self.literals.entry(name.into()).or_insert(next);
        let pair = llvm(Type::String);
        let result = self.value(format!(
            "call {pair} @vr1_std(ptr @str{id},i64 {},{},{},i64 {n})",
            name.len(),
            strings[0],
            strings[1]
        ));
        if ret == Type::String {
            return result;
        }
        let value = self.value(format!("extractvalue {pair} {result}, 1"));
        if ret == Type::I64 {
            value
        } else {
            self.value(format!("trunc i64 {value} to {}", llvm(ret)))
        }
    }

    fn constant(&mut self, v: &Value) -> String {
        match v {
            Value::Aggregate(_) => unreachable!("aggregates are constructed by Pack"),
            Value::Unit => "0".into(),
            Value::Bool(b) => b.to_string(),
            Value::Int(n) => n.to_string(),
            // LLVM hexadecimal float literals encode the exact value in
            // double format, even for a value already rounded to binary32.
            Value::F32(n) => format!("0x{:016X}", f64::from(*n).to_bits()),
            Value::F64(n) => format!("0x{:016X}", n.to_bits()),
            Value::String(text) => {
                let next = self.literals.len();
                let id = self.literals.entry(text.to_string()).or_insert(next);
                format!("{{ ptr @str{id}, i64 {} }}", text.len())
            }
        }
    }

    fn print(&mut self, f: &Function, arg: Slot) {
        let v = self.load(f, arg);
        let ty = f.locals[arg.0].ty;
        let t = llvm(ty);
        let call = match ty {
            Type::String => {
                let ptr = self.value(format!("extractvalue {t} {v}, 0"));
                let len = self.value(format!("extractvalue {t} {v}, 1"));
                format!("bytes(ptr {ptr}, i64 {len})")
            }
            Type::Bool => {
                let b = self.value(format!("zext i1 {v} to i32"));
                format!("bool(i32 {b})")
            }
            Type::F32 | Type::F64 => format!("{ty}({t} {v})"),
            Type::Unit => unreachable!("Unit cannot be printed"),
            _ => {
                let (prefix, ext) = if signed(ty) {
                    ("i", "sext")
                } else {
                    ("u", "zext")
                };
                let n = if t == "i64" {
                    v
                } else {
                    self.value(format!("{ext} {t} {v} to i64"))
                };
                format!("{prefix}64(i64 {n})")
            }
        };
        writeln!(self.body, "  call void @vr1_{call}").unwrap();
    }
}
